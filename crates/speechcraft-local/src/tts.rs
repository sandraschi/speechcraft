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
//!
//! Pocket TTS ([`CLONE_DIR`], English, no lexicon) speaks in the voice of a recording. Each
//! recording saved by [`add_clone`] is one more voice, named `clone-<name>`.

use crate::{Error, Result};
use sherpa_onnx::{
    GenerationConfig, OfflineTts, OfflineTtsConfig, OfflineTtsKokoroModelConfig,
    OfflineTtsModelConfig, OfflineTtsPocketModelConfig, OfflineTtsVitsModelConfig, Wave,
};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The English voice `scripts/fetch-models.ps1 -Only voice-en` installs.
pub const DEFAULT_VOICE_EN: &str = "vits-piper-en_US-lessac-medium";
/// The English pronunciation lexicon in the model root, installed with the voice.
pub const LEXICON_EN: &str = "lexicon-en-us.txt";

/// The model that speaks with cloned voices (`scripts/fetch-models.ps1 -Only voice-clone`).
pub const CLONE_DIR: &str = "sherpa-onnx-pocket-tts-int8-2026-01-26";
/// Folder in the model root with one reference recording (`clone-<name>.wav`) per voice.
pub const CLONES: &str = "cloned-voices";
/// Start of every cloned voice id.
pub const CLONE_PREFIX: &str = "clone-";
/// Seconds of speech a recording needs, and the most that is kept of it.
pub const CLONE_MIN_SECONDS: f32 = 3.0;
pub const CLONE_MAX_SECONDS: f32 = 30.0;

/// The model family of a voice folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceKind {
    Piper,
    Kokoro,
    /// Pocket TTS speaking in the voice of a recording.
    Cloned,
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
    /// The recording a cloned voice sounds like.
    #[serde(skip)]
    pub reference: Option<PathBuf>,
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
            reference: None,
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    // Last, so "the first installed voice" stays an ordinary one.
    out.extend(clones(root));
    out
}

/// Whether the model for cloned voices is under `root`.
#[must_use]
pub fn can_clone(root: &Path) -> bool {
    root.join(CLONE_DIR).join("vocab.json").is_file()
}

fn clones(root: &Path) -> Vec<LocalVoice> {
    if !can_clone(root) {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(root.join(CLONES)) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    files.sort();
    files
        .into_iter()
        .filter(|p| p.extension().is_some_and(|x| x == "wav"))
        .filter_map(|p| {
            let id = p.file_stem()?.to_str()?.to_string();
            id.starts_with(CLONE_PREFIX).then(|| LocalVoice {
                id,
                kind: VoiceKind::Cloned,
                // Empty on purpose: a clone speaks English, but it is never picked as
                // "the English voice" when nobody asked for it.
                locale: String::new(),
                dir: root.join(CLONE_DIR),
                reference: Some(p),
            })
        })
        .collect()
}

/// `clone-` and the name in lowercase letters, digits and dashes; `None` for an empty name.
#[must_use]
pub fn clone_id(name: &str) -> Option<String> {
    let mut id = String::new();
    for ch in name.trim().chars() {
        if ch.is_alphanumeric() {
            id.extend(ch.to_lowercase());
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    let id = id.trim_end_matches('-');
    (!id.is_empty()).then(|| format!("{CLONE_PREFIX}{id}"))
}

fn to_16k(rate: i32, samples: &[f32]) -> Result<Vec<f32>> {
    if rate == crate::SAMPLE_RATE {
        return Ok(samples.to_vec());
    }
    Ok(
        sherpa_onnx::LinearResampler::create(rate, crate::SAMPLE_RATE)
            .ok_or(Error::Create("resampler"))?
            .resample(samples, true),
    )
}

/// Index of the first sample with speech, less a short run-up; the end when there is none.
fn speech_start(root: &Path, rate: i32, samples: &[f32]) -> Result<usize> {
    let mut vad = crate::vad::Endpointer::open(root, 0.3, 30.0)?;
    let step = crate::vad::WINDOW;
    for (i, chunk) in to_16k(rate, samples)?.chunks(step).enumerate() {
        vad.feed(chunk);
        if vad.speaking() {
            // The detector needs a quarter second of speech before it answers.
            let seconds = (i * step) as f32 / crate::SAMPLE_RATE as f32 - 0.4;
            return Ok(((seconds.max(0.0) * rate as f32) as usize).min(samples.len()));
        }
    }
    Ok(samples.len())
}

/// How much a cloned voice sounds like its recording: it says a sentence, and the speaker
/// model compares the two (cosine, 1 is identical). `None` without the speaker model.
///
/// Measured on 2026-12-24: clones of clear English recordings scored 0.45 to 0.67, and
/// clones of a French speaker about 0.2, which is no likeness.
pub fn likeness(root: &Path, voice: &LocalVoice) -> Result<Option<f32>> {
    let Some(path) = &voice.reference else {
        return Ok(None);
    };
    if !root.join(crate::speaker::SPEAKER_MODEL).is_file() {
        return Ok(None);
    }
    let text = "The quick brown fox jumps over the lazy dog, and then it walks home along \
                the river before dark.";
    let spoken = synthesize(voice, text, 1.0, 0)?;
    let recording =
        Wave::read(&path.to_string_lossy()).ok_or_else(|| Error::Audio(path.clone()))?;
    let model = crate::speaker::SpeakerModel::open(root, 2)?;
    let made = model.embed(spoken.sample_rate as i32, &spoken.samples);
    let from = model.embed(recording.sample_rate(), recording.samples());
    Ok(made.zip(from).map(|(a, b)| crate::speaker::cosine(&a, &b)))
}

/// Saves a recording (mono, any rate) as a voice to speak with. The same name replaces the
/// earlier recording.
pub fn add_clone(root: &Path, name: &str, rate: i32, samples: &[f32]) -> Result<LocalVoice> {
    if !can_clone(root) {
        return Err(Error::MissingModel(root.join(CLONE_DIR)));
    }
    let id = clone_id(name).ok_or_else(|| Error::Recording("the voice needs a name".into()))?;
    if rate < 8_000 {
        return Err(Error::Recording(format!(
            "the sample rate {rate} is too low"
        )));
    }
    // The model copies what comes first: three seconds of room noise before the voice took
    // the likeness of a good clone from about 0.55 to about 0.15.
    let start = speech_start(root, rate, samples)?;
    let samples = &samples[start..];
    // Kept at its own rate: a 24 kHz recording brought down to 16 kHz lost its likeness too.
    let kept = &samples[..samples
        .len()
        .min((CLONE_MAX_SECONDS * rate as f32) as usize)];
    let at_16k = to_16k(rate, kept)?;
    let speech = crate::speaker::speech_only(root, &at_16k)?;
    let seconds = speech.len() as f32 / crate::SAMPLE_RATE as f32;
    if seconds < CLONE_MIN_SECONDS {
        return Err(Error::Recording(format!(
            "the recording has {seconds:.1} s of speech, at least {CLONE_MIN_SECONDS:.0} s is needed"
        )));
    }
    let dir = root.join(CLONES);
    let path = dir.join(format!("{id}.wav"));
    if std::fs::create_dir_all(&dir).is_err()
        || !sherpa_onnx::write(&path.to_string_lossy(), kept, rate)
    {
        return Err(Error::Recording(format!(
            "could not write {}",
            path.display()
        )));
    }
    Ok(LocalVoice {
        id,
        kind: VoiceKind::Cloned,
        locale: String::new(),
        dir: root.join(CLONE_DIR),
        reference: Some(path),
    })
}

/// Deletes the recording behind a cloned voice. False when there is no such voice.
pub fn remove_clone(root: &Path, id: &str) -> bool {
    clones(root)
        .iter()
        .find(|v| v.id == id)
        .and_then(|v| v.reference.as_ref())
        .is_some_and(|p| std::fs::remove_file(p).is_ok())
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
    if voice.kind == VoiceKind::Cloned {
        let part = |name: &str| crate::models::file(dir, name).map(Some);
        return Ok(OfflineTtsConfig {
            model: OfflineTtsModelConfig {
                num_threads: threads.max(1),
                pocket: OfflineTtsPocketModelConfig {
                    lm_flow: part("lm_flow.int8.onnx")?,
                    lm_main: part("lm_main.int8.onnx")?,
                    encoder: part("encoder.onnx")?,
                    decoder: part("decoder.int8.onnx")?,
                    text_conditioner: part("text_conditioner.onnx")?,
                    vocab_json: part("vocab.json")?,
                    token_scores_json: part("token_scores.json")?,
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        });
    }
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
        // Returned above.
        VoiceKind::Cloned => {}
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
    let reference = match &voice.reference {
        Some(path) => {
            Some(Wave::read(&path.to_string_lossy()).ok_or_else(|| Error::Audio(path.clone()))?)
        }
        None => None,
    };
    let gen = GenerationConfig {
        reference_sample_rate: reference.as_ref().map_or(0, Wave::sample_rate),
        reference_audio: reference.map(|w| w.samples().to_vec()),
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

        // A cloned voice needs the clone model, is found by name, and is never the default.
        std::fs::create_dir_all(root.join(CLONES)).expect("clones");
        std::fs::write(root.join(CLONES).join("clone-anna.wav"), b"").expect("clone");
        assert!(pick(&voices(&root), Some("clone-anna")).is_none());
        fake(&root, CLONE_DIR, &["vocab.json"]);
        let found = voices(&root);
        assert_eq!(
            pick(&found, Some("Anna")).map(|v| v.kind),
            Some(VoiceKind::Cloned)
        );
        assert_eq!(
            pick(&found, None).map(|v| v.id.as_str()),
            Some(DEFAULT_VOICE_EN)
        );
        assert!(remove_clone(&root, "clone-anna"));
        assert!(!remove_clone(&root, "clone-anna"));
        assert!(!remove_clone(&root, "../clone-anna"));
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
