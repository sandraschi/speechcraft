//! Offline text to speech: Piper (VITS) and Kokoro voices through sherpa-onnx, in process.
//!
//! A voice is a folder under the model root, as unpacked from a sherpa-onnx `tts-models`
//! archive: `vits-piper-<locale>-<name>-<quality>` (one speaker, one language) or
//! `kokoro-<...>` (several speakers). Nothing here needs a network or a key.
//!
//! sherpa-onnx 2.x has no built-in phonemizer (the espeak-ng one was removed), so a voice
//! also needs a pronunciation lexicon: a `lexicon*.txt` in its own folder, or for English
//! voices [`LEXICON_EN`] in the model root. Upstream publishes an English (US) lexicon only;
//! a Piper voice of another language is not listed here because it could not speak.

use crate::{Error, Result};
use sherpa_onnx::{
    GenerationConfig, OfflineTts, OfflineTtsConfig, OfflineTtsKokoroModelConfig,
    OfflineTtsModelConfig, OfflineTtsVitsModelConfig,
};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The English voice `scripts/fetch-models.ps1 -Only voice-en` installs.
pub const DEFAULT_VOICE_EN: &str = "vits-piper-en_US-lessac-medium";
/// The English pronunciation lexicon in the model root, installed with the voice.
pub const LEXICON_EN: &str = "lexicon-en-us.txt";

/// The model family of a voice folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceKind {
    Piper,
    Kokoro,
}

/// One installed offline voice.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LocalVoice {
    /// The folder name, which is also the id callers pass.
    pub id: String,
    pub kind: VoiceKind,
    /// Locale from the folder name ("en_US", "de_DE"); empty when it carries none.
    pub locale: String,
    #[serde(skip)]
    pub dir: PathBuf,
}

/// Locale part of a Piper folder name: `vits-piper-de_DE-thorsten-medium` gives `de_DE`.
fn locale_of(id: &str) -> String {
    id.strip_prefix("vits-piper-")
        .and_then(|rest| rest.split('-').next())
        .filter(|l| l.len() == 5 && l.as_bytes()[2] == b'_')
        .unwrap_or("")
        .to_string()
}

fn onnx_in(dir: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "onnx"))
        .collect();
    found.sort();
    found.into_iter().next()
}

/// The lexicons a voice speaks with: those in its own folder, else the English one in the
/// model root for an English voice. Empty when it has none and so cannot speak.
fn lexicons_for(dir: &Path, id: &str) -> Vec<PathBuf> {
    let mut own: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("lexicon") && n.ends_with(".txt"))
                })
                .collect()
        })
        .unwrap_or_default();
    own.sort();
    if !own.is_empty() {
        return own;
    }
    let english = locale_of(id).starts_with("en") || id.starts_with("kokoro-en");
    let shared = dir.parent().map(|root| root.join(LEXICON_EN));
    match shared {
        Some(p) if english && p.is_file() => vec![p],
        _ => Vec::new(),
    }
}

/// The offline voices under `root` that can speak (model files and a lexicon), sorted by id.
#[must_use]
pub fn voices(root: &Path) -> Vec<LocalVoice> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let Some(id) = dir.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
            continue;
        };
        if !dir.join("tokens.txt").is_file() {
            continue;
        }
        let kind = if id.starts_with("vits-piper-") && onnx_in(&dir).is_some() {
            VoiceKind::Piper
        } else if id.starts_with("kokoro-")
            && dir.join("model.onnx").is_file()
            && dir.join("voices.bin").is_file()
        {
            VoiceKind::Kokoro
        } else {
            continue;
        };
        if lexicons_for(&dir, &id).is_empty() {
            continue;
        }
        out.push(LocalVoice {
            locale: locale_of(&id),
            id,
            kind,
            dir,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// Chooses a voice: the one asked for (exact id, or the id contains the text, any case),
/// else the first English one, else the first installed.
#[must_use]
pub fn pick<'a>(installed: &'a [LocalVoice], want: Option<&str>) -> Option<&'a LocalVoice> {
    if let Some(want) = want.map(str::trim).filter(|w| !w.is_empty()) {
        let lower = want.to_lowercase();
        return installed.iter().find(|v| v.id == want).or_else(|| {
            installed
                .iter()
                .find(|v| v.id.to_lowercase().contains(&lower))
        });
    }
    installed
        .iter()
        .find(|v| v.locale.starts_with("en"))
        .or_else(|| installed.first())
}

fn path_string(p: PathBuf) -> String {
    p.to_string_lossy().into_owned()
}

fn config_for(voice: &LocalVoice, threads: i32) -> Result<OfflineTtsConfig> {
    let dir = &voice.dir;
    let tokens = crate::models::file(dir, "tokens.txt")?;
    let lexicons: Vec<String> = lexicons_for(dir, &voice.id)
        .into_iter()
        .map(path_string)
        .collect();
    if lexicons.is_empty() {
        return Err(Error::MissingModel(dir.join(LEXICON_EN)));
    }
    let lexicon = Some(lexicons.join(","));
    let mut model = OfflineTtsModelConfig {
        num_threads: threads.max(1),
        ..Default::default()
    };
    match voice.kind {
        VoiceKind::Piper => {
            let onnx = onnx_in(dir).ok_or_else(|| Error::MissingModel(dir.join("model.onnx")))?;
            model.vits = OfflineTtsVitsModelConfig {
                model: Some(path_string(onnx)),
                tokens: Some(tokens),
                lexicon,
                ..Default::default()
            };
        }
        VoiceKind::Kokoro => {
            // The multi-language packs add a dictionary folder.
            let dict = dir.join("dict");
            model.kokoro = OfflineTtsKokoroModelConfig {
                model: Some(crate::models::file(dir, "model.onnx")?),
                voices: Some(crate::models::file(dir, "voices.bin")?),
                tokens: Some(tokens),
                dict_dir: dict.is_dir().then(|| path_string(dict)),
                lexicon,
                ..Default::default()
            };
        }
    }
    Ok(OfflineTtsConfig {
        model,
        max_num_sentences: 1,
        ..Default::default()
    })
}

/// Speech made by an offline voice: mono samples in -1..1.
#[derive(Debug, Clone)]
pub struct LocalSpeech {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub voice: String,
    pub speakers: i32,
}

/// The voice loaded last, kept so the next sentence does not load the model again.
static LOADED: Mutex<Option<(PathBuf, OfflineTts)>> = Mutex::new(None);

/// Speaks `text` with `voice`. `speed` 1.0 is normal (0.5 to 2.0); `speaker` picks one of
/// a Kokoro pack's speakers and is ignored by single-speaker voices.
pub fn synthesize(voice: &LocalVoice, text: &str, speed: f32, speaker: i32) -> Result<LocalSpeech> {
    let mut slot = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    let reuse = slot.as_ref().is_some_and(|(dir, _)| dir == &voice.dir);
    if !reuse {
        // Drop the old model before loading the next one: both would not fit a small machine.
        *slot = None;
        let tts =
            OfflineTts::create(&config_for(voice, 2)?).ok_or(Error::Create("offline voice"))?;
        *slot = Some((voice.dir.clone(), tts));
    }
    let Some((_, tts)) = slot.as_ref() else {
        return Err(Error::Create("offline voice"));
    };
    let speakers = tts.num_speakers();
    let gen = GenerationConfig {
        speed: speed.clamp(0.5, 2.0),
        sid: speaker.clamp(0, (speakers - 1).max(0)),
        ..Default::default()
    };
    let audio = tts
        .generate_with_config(text, &gen, None::<fn(&[f32], f32) -> bool>)
        .ok_or(Error::Create("offline speech"))?;
    Ok(LocalSpeech {
        samples: audio.samples().to_vec(),
        sample_rate: audio.sample_rate().max(1) as u32,
        voice: voice.id.clone(),
        speakers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(root: &Path, id: &str, files: &[&str]) {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).expect("voice dir");
        for f in files {
            std::fs::write(dir.join(f), b"").expect("voice file");
        }
    }

    #[test]
    fn voices_are_found_by_their_files_and_picked_by_name_or_language() {
        let root =
            std::env::temp_dir().join(format!("speechcraft_tts_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("root");
        std::fs::write(root.join(LEXICON_EN), b"").expect("lexicon");
        // A German Piper voice with its own lexicon can speak; one without cannot.
        const DEFAULT_VOICE_DE: &str = "vits-piper-de_DE-thorsten-medium";
        fake(
            &root,
            DEFAULT_VOICE_DE,
            &["tokens.txt", "de_DE-thorsten-medium.onnx", "lexicon.txt"],
        );
        fake(
            &root,
            "vits-piper-de_DE-kerstin-low",
            &["tokens.txt", "de_DE-kerstin-low.onnx"],
        );
        fake(
            &root,
            DEFAULT_VOICE_EN,
            &["tokens.txt", "en_US-lessac-medium.onnx"],
        );
        fake(
            &root,
            "kokoro-en-v0_19",
            &["tokens.txt", "model.onnx", "voices.bin"],
        );
        // Not voices: a speech-to-text model, and a Piper folder whose model is missing.
        fake(
            &root,
            "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8",
            &["tokens.txt"],
        );
        fake(&root, "vits-piper-fr_FR-broken-low", &["tokens.txt"]);

        let found = voices(&root);
        let ids: Vec<&str> = found.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["kokoro-en-v0_19", DEFAULT_VOICE_DE, DEFAULT_VOICE_EN]);
        assert_eq!(found[1].locale, "de_DE");
        assert_eq!(found[0].kind, VoiceKind::Kokoro);

        // No wish: English first. A wish: exact id, then a part of it, any case.
        assert_eq!(
            pick(&found, None).map(|v| v.id.as_str()),
            Some(DEFAULT_VOICE_EN)
        );
        assert_eq!(
            pick(&found, Some("THORSTEN")).map(|v| v.id.as_str()),
            Some(DEFAULT_VOICE_DE)
        );
        assert_eq!(
            pick(&found, Some("kokoro-en-v0_19")).map(|v| v.kind),
            Some(VoiceKind::Kokoro)
        );
        assert!(pick(&found, Some("klingon")).is_none());
        assert!(pick(&[], None).is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Needs a real voice: `scripts/fetch-models.ps1 -Only voice-en`.
    #[test]
    #[ignore = "needs an installed offline voice"]
    fn an_installed_voice_speaks_a_sentence() {
        let installed = voices(&crate::models::model_root());
        let voice = pick(&installed, None).expect("no offline voice installed");
        let speech = synthesize(voice, "This is a test of the offline voice.", 1.0, 0)
            .expect("synthesis failed");
        let seconds = speech.samples.len() as f32 / speech.sample_rate as f32;
        assert!((1.0..8.0).contains(&seconds), "{seconds} s");
        let peak = speech.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.05, "silent output, peak {peak}");
    }
}
