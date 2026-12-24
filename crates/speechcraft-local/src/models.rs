//! Where the local models live. No machine-specific paths: env `SPEECHCRAFT_MODELS` wins, then
//! the per-user data folder of the platform.

use crate::{Error, Result};
use std::path::{Path, PathBuf};

pub const MODELS_ENV: &str = "SPEECHCRAFT_MODELS";

/// Open-vocabulary English keyword spotter (wake word), 3.3M parameters, streaming.
pub const KWS_DIR: &str = "sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01";
/// SenseVoice: Japanese, Chinese, Korean, Cantonese, English. No German.
pub const SENSE_VOICE_DIR: &str = "sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17";
/// NVIDIA Parakeet TDT 0.6B v3: English, German and 23 other European languages.
pub const PARAKEET_DIR: &str = "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8";
/// Cohere Transcribe 14-language offline ASR (sherpa-onnx export, int8 or fp32).
pub const COHERE_DIR: &str = "sherpa-onnx-cohere-transcribe-14-lang-int8-2026-04-01";
/// Silero voice activity detector.
pub const SILERO_VAD: &str = "silero_vad.onnx";

/// The folder that holds all local models.
#[must_use]
pub fn model_root() -> PathBuf {
    if let Some(p) = std::env::var_os(MODELS_ENV) {
        return PathBuf::from(p);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_DATA_HOME").map(PathBuf::from))
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
        });
    match base {
        Some(b) => b.join("speechcraft").join("models"),
        None => PathBuf::from("speechcraft-models"),
    }
}

/// `dir/name` as a string, or [`Error::MissingModel`] when the file is not there.
pub(crate) fn file(dir: &Path, name: &str) -> Result<String> {
    let p = dir.join(name);
    if p.is_file() {
        Ok(p.to_string_lossy().into_owned())
    } else {
        Err(Error::MissingModel(p))
    }
}

/// Returns the first existing candidate under `dir`, or [`Error::MissingModel`] for the first name.
pub(crate) fn file_any(dir: &Path, names: &[&str]) -> Result<String> {
    for name in names {
        let p = dir.join(name);
        if p.is_file() {
            return Ok(p.to_string_lossy().into_owned());
        }
    }
    let fallback = names.first().copied().unwrap_or("model.onnx");
    Err(Error::MissingModel(dir.join(fallback)))
}

/// Which local models are present under `root`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Inventory {
    pub root: PathBuf,
    pub wake: bool,
    pub vad: bool,
    pub parakeet: bool,
    pub sense_voice: bool,
    pub cohere_transcribe: bool,
    /// Ids of the installed offline voices (see `tts`). Empty means none.
    pub voices: Vec<String>,
    /// The trained speaker model (see `speaker`).
    pub speaker: bool,
    /// Languages with a streaming model for partial text (see `stream`).
    pub partial: Vec<String>,
}

#[must_use]
pub fn inventory(root: &Path) -> Inventory {
    let cohere_dir = root.join(COHERE_DIR);
    let cohere_present = cohere_dir.join("tokens.txt").is_file()
        && (cohere_dir.join("encoder.int8.onnx").is_file()
            || cohere_dir.join("encoder.onnx").is_file())
        && (cohere_dir.join("decoder.int8.onnx").is_file()
            || cohere_dir.join("decoder.onnx").is_file());
    Inventory {
        root: root.to_path_buf(),
        wake: root.join(KWS_DIR).join("tokens.txt").is_file(),
        vad: root.join(SILERO_VAD).is_file(),
        parakeet: root.join(PARAKEET_DIR).join("tokens.txt").is_file(),
        sense_voice: root.join(SENSE_VOICE_DIR).join("tokens.txt").is_file(),
        cohere_transcribe: cohere_present,
        voices: crate::tts::voices(root).into_iter().map(|v| v.id).collect(),
        speaker: root.join(crate::speaker::SPEAKER_MODEL).is_file(),
        partial: crate::stream::installed(root),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_detects_cohere_int8_model_files() {
        let dir =
            std::env::temp_dir().join(format!("speechcraft_models_test_{}", std::process::id()));
        let cohere = dir.join(COHERE_DIR);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&cohere).expect("create temp cohere dir");

        assert!(!inventory(&dir).cohere_transcribe);

        std::fs::write(cohere.join("tokens.txt"), b"").expect("tokens");
        std::fs::write(cohere.join("encoder.int8.onnx"), b"").expect("encoder");
        std::fs::write(cohere.join("decoder.int8.onnx"), b"").expect("decoder");

        assert!(inventory(&dir).cohere_transcribe);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
