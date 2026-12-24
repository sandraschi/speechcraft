//! Local speech for SpeechCraft, in process, no Python sidecar: speech to text, voice activity
//! detection, keyword spotting (wake word) and text to speech through k2-fsa's sherpa-onnx.
//!
//! Models are not bundled. They live under [`models::model_root`] (env `SPEECHCRAFT_MODELS`,
//! else the per-user data folder) and are fetched by `scripts/fetch-models.ps1`.
#![deny(clippy::todo)]

pub mod models;
pub mod speaker;
pub mod stream;
pub mod stt;
pub mod tts;
pub mod vad;
pub mod wake;

pub use sherpa_onnx;

use std::path::PathBuf;

/// Everything that can go wrong while loading or running a local speech model.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("model file missing: {0} (run scripts/fetch-models.ps1 or set SPEECHCRAFT_MODELS)")]
    MissingModel(PathBuf),
    #[error("sherpa-onnx could not create the {0}; check the model files")]
    Create(&'static str),
    #[error("could not read audio file {0}")]
    Audio(PathBuf),
    #[error("wake phrase tokenizer: {0}")]
    Tokenizer(String),
    #[error("{0}")]
    Recording(String),
    #[error("no wake phrase given")]
    NoKeywords,
}

pub type Result<T> = std::result::Result<T, Error>;

/// Sample rate every model here expects.
pub const SAMPLE_RATE: i32 = 16_000;
