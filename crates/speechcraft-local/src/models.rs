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

/// Which local models are present under `root`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Inventory {
    pub root: PathBuf,
    pub wake: bool,
    pub vad: bool,
    pub parakeet: bool,
    pub sense_voice: bool,
}

#[must_use]
pub fn inventory(root: &Path) -> Inventory {
    Inventory {
        root: root.to_path_buf(),
        wake: root.join(KWS_DIR).join("tokens.txt").is_file(),
        vad: root.join(SILERO_VAD).is_file(),
        parakeet: root.join(PARAKEET_DIR).join("tokens.txt").is_file(),
        sense_voice: root.join(SENSE_VOICE_DIR).join("tokens.txt").is_file(),
    }
}
