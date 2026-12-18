//! Real speech for the fleet: Google Gemini 3.8 Flash TTS turns text into a voice, SpeechCraft
//! plays it on this computer. Other apps (OrganCraft, the fleet agents) call it over the speak
//! endpoints on port 14132 (`speechcraft-mcp --serve`) or as MCP tools.
//!
//! Delivery (how it is spoken) goes into `speech_metadata.style`, which Gemini 3.8 honours; the
//! text itself is read verbatim. Keys: Windows Credential Manager (`speechcraft-mcp
//! --set-gemini-key`), else `GOOGLE_API_KEY`, else `GEMINI_API_KEY`. A key is never logged.

use base64::Engine as _;
use serde::Serialize;
use serde_json::{json, Value};
use speechcraft_dsp::player::{play_blocking, PlayReport};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

pub const DEFAULT_MODEL: &str = "gemini-3.8-flash-tts";
pub const DEFAULT_VOICE: &str = "Kore";
const ENDPOINT: &str = "https://generativelanguage.googleapis.com/v1beta/models";
const KEYRING_SERVICE: &str = "speechcraft";
const KEYRING_USER: &str = "gemini";
const KEYRING_USER_FISH: &str = "fish";

/// A Gemini prebuilt voice: name, gender, one-word character (Google's own descriptions).
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Voice {
    pub name: &'static str,
    pub gender: &'static str,
    pub character: &'static str,
}

const fn v(name: &'static str, gender: &'static str, character: &'static str) -> Voice {
    Voice {
        name,
        gender,
        character,
    }
}

pub const VOICES: &[Voice] = &[
    v("Achernar", "female", "soft"),
    v("Achird", "male", "friendly"),
    v("Algenib", "male", "gravelly"),
    v("Algieba", "male", "smooth"),
    v("Alnilam", "male", "firm"),
    v("Aoede", "female", "breezy"),
    v("Autonoe", "female", "bright"),
    v("Callirrhoe", "female", "easy-going"),
    v("Charon", "male", "informative"),
    v("Despina", "female", "smooth"),
    v("Enceladus", "male", "breathy"),
    v("Erinome", "female", "clear"),
    v("Fenrir", "male", "excitable"),
    v("Gacrux", "female", "mature"),
    v("Iapetus", "male", "clear"),
    v("Kore", "female", "firm"),
    v("Laomedeia", "female", "upbeat"),
    v("Leda", "female", "youthful"),
    v("Orus", "male", "firm"),
    v("Puck", "male", "upbeat"),
    v("Pulcherrima", "female", "forward"),
    v("Rasalgethi", "male", "informative"),
    v("Sadachbia", "male", "lively"),
    v("Sadaltager", "male", "knowledgeable"),
    v("Schedar", "male", "even"),
    v("Sulafat", "female", "warm"),
    v("Umbriel", "male", "easy-going"),
    v("Vindemiatrix", "female", "gentle"),
    v("Zephyr", "female", "bright"),
    v("Zubenelgenubi", "male", "casual"),
];

pub fn voice(name: &str) -> Option<&'static Voice> {
    VOICES.iter().find(|v| v.name.eq_ignore_ascii_case(name))
}

/// One request to speak.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct SpeakRequest {
    pub text: String,
    #[serde(default)]
    pub voice: Option<String>,
    /// How to say it, e.g. "deep, slow, dignified bass voice". Not spoken.
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

/// Synthesised speech: mono samples plus the WAV Google sent.
#[derive(Debug, Clone)]
pub struct Speech {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub wav: Vec<u8>,
    pub voice: String,
    pub model: String,
}

impl Speech {
    pub fn seconds(&self) -> f32 {
        self.samples.len() as f32 / self.sample_rate.max(1) as f32
    }
}

fn err(msg: impl Into<String>) -> String {
    msg.into()
}

/// Where the key comes from, without revealing it.
pub fn key_source() -> &'static str {
    if stored_key().is_some() {
        "credential_store"
    } else if env_key("GOOGLE_API_KEY").is_some() {
        "GOOGLE_API_KEY"
    } else if env_key("GEMINI_API_KEY").is_some() {
        "GEMINI_API_KEY"
    } else {
        "missing"
    }
}

fn env_key(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|k| !k.trim().is_empty())
}

fn stored_key() -> Option<String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .ok()?
        .get_password()
        .ok()
        .filter(|k| !k.trim().is_empty())
}

pub(crate) fn api_key() -> Result<String, String> {
    stored_key()
        .or_else(|| env_key("GOOGLE_API_KEY"))
        .or_else(|| env_key("GEMINI_API_KEY"))
        .ok_or_else(|| {
            err("no Gemini key: run `speechcraft-mcp --set-gemini-key` (Credential Manager) or set GOOGLE_API_KEY")
        })
}

/// Where the Fish Audio key comes from, without revealing it.
pub fn fish_key_source() -> &'static str {
    if fish_stored_key().is_some() {
        "credential_store"
    } else if env_key("FISH_API_KEY").is_some() {
        "FISH_API_KEY"
    } else {
        "missing"
    }
}

fn fish_stored_key() -> Option<String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER_FISH)
        .ok()?
        .get_password()
        .ok()
        .filter(|k| !k.trim().is_empty())
}

pub(crate) fn fish_api_key() -> Result<String, String> {
    fish_stored_key()
        .or_else(|| env_key("FISH_API_KEY"))
        .ok_or_else(|| {
            err("no Fish Audio key: set FISH_API_KEY or run `speechcraft-mcp --set-fish-key` (Credential Manager)")
        })
}

/// Store the Fish Audio key in Windows Credential Manager; an empty key removes it.
pub fn set_fish_key(key: &str) -> Result<(), String> {
    let entry =
        keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER_FISH).map_err(|e| e.to_string())?;
    if key.trim().is_empty() {
        return match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    entry.set_password(key.trim()).map_err(|e| e.to_string())
}

/// Store the key in Windows Credential Manager; an empty key removes it.
pub fn set_key(key: &str) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())?;
    if key.trim().is_empty() {
        return match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    entry.set_password(key.trim()).map_err(|e| e.to_string())
}

/// The JSON body for one generateContent TTS request (Gemini 3.8 schema).
pub fn request_body(text: &str, voice: &str, style: Option<&str>) -> Value {
    let mut part = json!({ "text": text });
    if let Some(s) = style.filter(|s| !s.trim().is_empty()) {
        part["speech_metadata"] = json!({ "style": s.trim() });
    }
    json!({
        "contents": [{ "role": "user", "parts": [part] }],
        "generationConfig": {
            "responseModalities": ["AUDIO"],
            "speechConfig": { "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": voice } } },
        },
    })
}

/// Mono float samples and rate from WAV bytes (16-bit PCM, any channel count) or from headerless
/// 16-bit little-endian PCM (`audio/L16;rate=24000`).
pub fn decode_audio(bytes: &[u8], mime: &str) -> Result<(Vec<f32>, u32), String> {
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
        let mut pos = 12;
        let (mut channels, mut rate, mut bits) = (1u16, 24_000u32, 16u16);
        while pos + 8 <= bytes.len() {
            let id = &bytes[pos..pos + 4];
            let size = u32::from_le_bytes([
                bytes[pos + 4],
                bytes[pos + 5],
                bytes[pos + 6],
                bytes[pos + 7],
            ]) as usize;
            let body = pos + 8;
            if id == b"fmt " && body + 16 <= bytes.len() {
                channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]).max(1);
                rate = u32::from_le_bytes([
                    bytes[body + 4],
                    bytes[body + 5],
                    bytes[body + 6],
                    bytes[body + 7],
                ]);
                bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
            } else if id == b"data" {
                if bits != 16 {
                    return Err(format!("unsupported WAV: {bits}-bit"));
                }
                let end = (body + size).min(bytes.len());
                return Ok((
                    pcm16_to_mono(&bytes[body..end], usize::from(channels)),
                    rate,
                ));
            }
            pos = body + size + (size & 1);
        }
        return Err(err("WAV without a data chunk"));
    }
    if mime.to_ascii_lowercase().contains("l16") {
        let rate = mime
            .split(';')
            .find_map(|p| p.trim().strip_prefix("rate="))
            .and_then(|r| r.parse().ok())
            .unwrap_or(24_000);
        return Ok((pcm16_to_mono(bytes, 1), rate));
    }
    Err(format!("unexpected audio format {mime}"))
}

fn pcm16_to_mono(data: &[u8], channels: usize) -> Vec<f32> {
    data.chunks_exact(2 * channels)
        .map(|frame| {
            let sum: f32 = frame
                .as_chunks::<2>()
                .0
                .iter()
                .map(|s| f32::from(i16::from_le_bytes(*s)) / 32_768.0)
                .sum();
            sum / channels as f32
        })
        .collect()
}

/// Ask Gemini for speech. Errors carry Google's own message, never the key.
pub fn synthesize(req: &SpeakRequest) -> Result<Speech, String> {
    let text = req.text.trim();
    if text.is_empty() {
        return Err(err("nothing to say"));
    }
    let voice_name = req
        .voice
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or(DEFAULT_VOICE);
    let voice_name = voice(voice_name).map_or(voice_name, |v| v.name).to_owned();
    let model = req
        .model
        .as_deref()
        .filter(|m| !m.trim().is_empty())
        .unwrap_or(DEFAULT_MODEL)
        .to_owned();
    let key = api_key()?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut resp = agent
        .post(&format!("{ENDPOINT}/{model}:generateContent"))
        .header("x-goog-api-key", &key)
        .send_json(request_body(text, &voice_name, req.style.as_deref()))
        .map_err(|e| format!("Gemini is not reachable: {e}"))?;
    let status = resp.status().as_u16();
    let body: Value = resp
        .body_mut()
        .with_config()
        .limit(64 * 1024 * 1024)
        .read_json()
        .map_err(|e| format!("Gemini reply unreadable (HTTP {status}): {e}"))?;
    if let Some(e) = body.get("error") {
        let msg = e["message"].as_str().unwrap_or("unknown error");
        return Err(format!(
            "Gemini said HTTP {status}: {msg} (key from {})",
            key_source()
        ));
    }
    let inline = body["candidates"][0]["content"]["parts"]
        .as_array()
        .and_then(|parts| parts.iter().find_map(|p| p.get("inlineData")))
        .ok_or_else(|| err("Gemini returned no audio"))?;
    let mime = inline["mimeType"].as_str().unwrap_or("audio/wav");
    let wav = base64::engine::general_purpose::STANDARD
        .decode(inline["data"].as_str().unwrap_or(""))
        .map_err(|e| format!("audio was not valid base64: {e}"))?;
    let (samples, sample_rate) = decode_audio(&wav, mime)?;
    if samples.is_empty() {
        return Err(err("Gemini returned empty audio"));
    }
    Ok(Speech {
        samples,
        sample_rate,
        wav,
        voice: voice_name,
        model,
    })
}

/// One voice at a time on this computer: a new request stops the one before.
pub struct Speaker {
    stop: AtomicBool,
    busy: Mutex<()>,
}

pub fn speaker() -> &'static Speaker {
    static S: OnceLock<Speaker> = OnceLock::new();
    S.get_or_init(|| Speaker {
        stop: AtomicBool::new(false),
        busy: Mutex::new(()),
    })
}

impl Speaker {
    /// Stop what is being said now.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// Play synthesised speech and return when it has been heard (or stopped).
    pub fn play(&self, speech: &Speech) -> Result<PlayReport, String> {
        self.stop();
        let _guard = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        self.stop.store(false, Ordering::SeqCst);
        play_blocking(&speech.samples, speech.sample_rate, &self.stop).map_err(|e| e.to_string())
    }

    /// Synthesise and play.
    pub fn say(&self, req: &SpeakRequest) -> Result<Value, String> {
        let speech = synthesize(req)?;
        let report = self.play(&speech)?;
        Ok(json!({
            "success": true,
            "provider": "gemini",
            "model": speech.model,
            "voice": speech.voice,
            "gender": voice(&speech.voice).map(|v| v.gender),
            "style": req.style,
            "seconds": report.seconds_total,
            "seconds_played": report.seconds_played,
            "stopped_early": report.stopped_early,
        }))
    }
}

pub fn voices_json() -> Value {
    json!({ "model": DEFAULT_MODEL, "key": key_source(), "voices": VOICES })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_goes_into_speech_metadata_not_the_text() {
        let b = request_body("Hochgeehrte Frau", "Orus", Some("deep, slow bass"));
        assert_eq!(b["contents"][0]["parts"][0]["text"], "Hochgeehrte Frau");
        assert_eq!(
            b["contents"][0]["parts"][0]["speech_metadata"]["style"],
            "deep, slow bass"
        );
        assert_eq!(
            b["generationConfig"]["speechConfig"]["voiceConfig"]["prebuiltVoiceConfig"]
                ["voiceName"],
            "Orus"
        );
        assert_eq!(b["generationConfig"]["responseModalities"][0], "AUDIO");
        assert!(request_body("x", "Kore", Some("  "))
            .to_string()
            .find("speech_metadata")
            .is_none());
    }

    #[test]
    fn voices_know_their_gender() {
        assert_eq!(VOICES.len(), 30);
        assert_eq!(voice("orus").map(|v| v.gender), Some("male"));
        assert_eq!(voice("Gacrux").map(|v| v.gender), Some("female"));
        assert_eq!(VOICES.iter().filter(|v| v.gender == "male").count(), 16);
    }

    #[test]
    fn wav_and_raw_pcm_decode_to_mono() {
        // 2 stereo frames, 24 kHz, 16-bit.
        let mut wav = Vec::new();
        let data: [i16; 4] = [16_384, 0, -32_768, -32_768];
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36u32 + 8).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&24_000u32.to_le_bytes());
        wav.extend_from_slice(&(24_000u32 * 4).to_le_bytes());
        wav.extend_from_slice(&4u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&8u32.to_le_bytes());
        for s in data {
            wav.extend_from_slice(&s.to_le_bytes());
        }
        let (mono, rate) = decode_audio(&wav, "audio/wav").unwrap_or_default();
        assert_eq!(rate, 24_000);
        assert_eq!(mono, vec![0.25, -1.0]);
        let raw: Vec<u8> = [8_192i16].iter().flat_map(|s| s.to_le_bytes()).collect();
        assert_eq!(
            decode_audio(&raw, "audio/L16;codec=pcm;rate=16000"),
            Ok((vec![0.25], 16_000))
        );
        assert!(decode_audio(b"nope", "audio/mpeg").is_err());
        assert!(synthesize(&SpeakRequest::default()).is_err());
    }
}
