//! SpeechCraft Core Domain Models.
//!
//! Encompasses wake words, speech intents, voice command bus, STT/TTS providers,
//! prosody shaping, and voiceprint biometric profiles.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

use serde::{Deserialize, Serialize};

// The template wake detector (`WakeKeyword`, `WakeWordConfig`) was removed on 2026-12-24:
// it could not recognise words. The working wake word is `speechcraft-local` (sherpa-onnx).

/// Dispatched speech intent routed through the fleet voice command bus.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeechIntent {
    pub intent_id: String,
    pub receiver_entity: String, // "fritz", "codercraft", "robotcraft", "opencode", "calibre", "plexy"
    pub raw_transcript: String,
    pub action_command: String,
    pub confidence: f32,
    pub timestamp_epoch: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceBusConfig {
    pub router_url: String, // Default "http://127.0.0.1:10996/api/voice/intent"
    pub default_entity: String, // "fritz"
    pub speak_reply: bool,
    pub auto_start_listener: bool,
}

impl Default for VoiceBusConfig {
    fn default() -> Self {
        Self {
            router_url: "http://127.0.0.1:10996/api/voice/intent".to_string(),
            default_entity: "fritz".to_string(),
            speak_reply: true,
            auto_start_listener: true,
        }
    }
}

/// Expressive vocal prosody shaping parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VocalProsody {
    pub pitch_semitones: f32, // -12.0 .. +12.0
    pub rate_multiplier: f32, // 0.5 .. 2.0
    pub warmth: f32,          // 0.0 .. 1.0 (Low-mid formant boost)
    pub breathiness: f32,     // 0.0 .. 1.0 (Airy high-frequency aspiration)
    pub gravity: f32,         // 0.0 .. 1.0 (Chest resonance)
}

impl Default for VocalProsody {
    fn default() -> Self {
        Self {
            pitch_semitones: 0.0,
            rate_multiplier: 1.0,
            warmth: 0.5,
            breathiness: 0.2,
            gravity: 0.5,
        }
    }
}

/// Spoken literature paragraph timeline item (e.g. from WriterCraft).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpokenTimelineItem {
    pub id: String,
    pub paragraph_idx: usize,
    pub raw_text: String,
    pub phonetic_override: Option<String>,
    pub speaker_voice_id: String,
    pub prosody: VocalProsody,
    pub target_lufs: f32,
    pub audio_duration_ms: u64,
    pub is_rendered: bool,
}

/// Voiceprint biometric profile (local enclave).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceprintProfile {
    pub profile_id: String,
    pub name: String,
    pub gender: String,
    pub accent: String,
    pub sample_count: usize,
    pub similarity_confidence: f32,
    /// How `embedding` was made: `speechcraft_local::speaker::METHOD` for the trained
    /// speaker model, empty for the earlier 32-value loudness method.
    #[serde(default)]
    pub method: String,
    pub embedding: Vec<f32>,
}

/// Which engine speaks text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeechEngine {
    /// Google Gemini Flash TTS: needs a key and a network.
    #[default]
    Gemini,
    /// The offline voice in `speechcraft-local` (sherpa-onnx): needs the voice model.
    Local,
}

impl SpeechEngine {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            SpeechEngine::Gemini => "gemini",
            SpeechEngine::Local => "local",
        }
    }

    /// `gemini` or `local`; anything else is `None`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "gemini" => Some(SpeechEngine::Gemini),
            "local" | "offline" => Some(SpeechEngine::Local),
            _ => None,
        }
    }
}

/// Persisted studio settings (audio, bus, speech engine, UI).
/// Stored as JSON in `%LOCALAPPDATA%\speechcraft\settings.json` (see `storage`).
///
/// Files written before 2026-12-24 also carry `keyword`, `sensitivity`, `wake_greeting`,
/// `sleep_keyword`, `listen_command_seconds`, `stt_provider` and `tts_provider`. Those
/// selected nothing; they are ignored on load and dropped on the next save.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeechCraftSettings {
    pub input_device_name: Option<String>,
    /// Where speech and tones are played. `None` is the Windows default output.
    pub output_device_name: Option<String>,
    /// RMS level above which the Cockpit shows "speech" (0.005..0.2).
    pub vad_threshold: f32,
    pub router_url: String,
    pub speak_reply: bool,
    /// The engine used when a caller does not name one.
    pub speech_engine: SpeechEngine,
    /// The offline voice used when a caller names none (a voice id); `None` picks the
    /// first English voice installed.
    pub local_voice: Option<String>,
    pub locale_code: String,
    pub dark_theme: bool,
}

impl Default for SpeechCraftSettings {
    fn default() -> Self {
        let bus = VoiceBusConfig::default();
        Self {
            input_device_name: None,
            output_device_name: None,
            vad_threshold: 0.02,
            router_url: bus.router_url,
            speak_reply: bus.speak_reply,
            speech_engine: SpeechEngine::Gemini,
            local_voice: None,
            locale_code: "en".to_string(),
            dark_theme: true,
        }
    }
}

/// Synthesized audio clip metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SynthesizedClip {
    pub clip_id: String,
    pub text: String,
    pub voice_id: String,
    pub prosody: VocalProsody,
    pub sample_rate: u32,
    pub duration_ms: u64,
    pub lufs: f32,
    pub pcm_sample_count: usize,
}
