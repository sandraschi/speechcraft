//! SpeechCraft Universal Command Bus.
//!
//! Exposes typed commands over FastMCP and in-process egui studio,
//! orchestrating wake word detection, voice bus intent dispatch, and neural speech synthesis.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

use crate::models::{
    SpeechCraftSettings, SpokenTimelineItem, SttProvider, TtsProvider, VocalProsody,
    VoiceprintProfile, WakeKeyword,
};
use crate::voice_bus::VoiceBusManager;
use crate::wake::WakeWordCoordinator;
use databasecraft_store::DatabaseStore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "command", content = "params")]
pub enum Command {
    Status,
    ConfigureWakeWord {
        keyword: Option<String>,
        vad_threshold: Option<f32>,
        sensitivity: Option<f32>,
        wake_greeting: Option<String>,
        sleep_keyword: Option<String>,
        listen_command_seconds: Option<u32>,
    },
    TriggerWake,
    TriggerSleep,
    RouteVoiceBus {
        transcript: String,
    },
    CheckTimers {
        current_epoch_sec: u64,
    },
    ListAudioDevices,
    EvaluateAudioChunk {
        samples: Vec<f32>,
    },
    GetAcousticStatus,
    SynthesizeVoice {
        text: String,
        voice_id: Option<String>,
        prosody: Option<VocalProsody>,
        play_audio: Option<bool>,
    },
    ExportWav {
        text: String,
        voice_id: Option<String>,
        prosody: Option<VocalProsody>,
    },
    VerifyVoiceprint {
        profile_id: String,
        samples: Vec<f32>,
    },
    EnrollVoiceprint {
        profile_id: String,
        name: String,
        gender: String,
        accent: String,
        samples: Vec<f32>,
    },
    ListTimelineItems,
    AddTimelineItem {
        text: String,
        speaker_id: String,
    },
    /// Removes the paragraph at this position (0-based).
    RemoveTimelineItem {
        index: usize,
    },
    /// Moves the paragraph at `index` one place up (`up`) or down.
    MoveTimelineItem {
        index: usize,
        up: bool,
    },
    RemoveVoiceprint {
        profile_id: String,
    },
    ListVoiceprints,
    ListOutputDevices,
    GetSettings,
    UpdateSettings {
        settings: SpeechCraftSettings,
    },
    ProbeRouter,
}

pub struct SpeechCraftEngine {
    pub wake_coordinator: WakeWordCoordinator,
    pub voice_bus: VoiceBusManager,
    pub capture_manager: speechcraft_dsp::AudioCaptureManager,
    pub synth: speechcraft_dsp::AcousticSynthesizer,
    pub voiceprint_enclave: speechcraft_dsp::VoiceprintEnclave,
    pub timeline: Vec<SpokenTimelineItem>,
    pub voiceprints: Vec<VoiceprintProfile>,
    pub settings: SpeechCraftSettings,
    pub stt_provider: SttProvider,
    pub tts_provider: TtsProvider,
    /// When set, timeline and voiceprint changes are written to the data folder.
    pub persist: bool,
}

fn now_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Reading time of a text at a narrator's pace (about 150 words a minute).
#[must_use]
pub fn estimate_duration_ms(text: &str) -> u64 {
    (text.split_whitespace().count() as u64 * 400).max(400)
}

impl Default for SpeechCraftEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SpeechCraftEngine {
    #[must_use]
    pub fn new() -> Self {
        let wake = WakeWordCoordinator::default();
        let bus = VoiceBusManager::default();
        let capture = speechcraft_dsp::AudioCaptureManager::new();
        let synth = speechcraft_dsp::AcousticSynthesizer::new();
        let enclave = speechcraft_dsp::VoiceprintEnclave::default();

        // No seeded paragraphs and no seeded voiceprints: until 2026-12-24 two made-up
        // profiles ("42 samples, 99% confidence") and a "rendered" paragraph were shown
        // as if a user had created them.
        Self {
            wake_coordinator: wake,
            voice_bus: bus,
            capture_manager: capture,
            synth,
            voiceprint_enclave: enclave,
            timeline: Vec::new(),
            voiceprints: Vec::new(),
            settings: SpeechCraftSettings::default(),
            stt_provider: SttProvider::SherpaOnnx,
            tts_provider: TtsProvider::GeminiFlash,
            persist: false,
        }
    }

    /// The engine with what the user saved: settings, timeline and voiceprints from
    /// the data folder. Later timeline and voiceprint changes are written back.
    #[must_use]
    pub fn load() -> Self {
        let mut engine = Self::new();
        if let Some(saved) = crate::storage::load_settings() {
            engine.apply_settings(saved);
        }
        engine.timeline = crate::storage::load_timeline();
        engine.voiceprints = crate::storage::load_voiceprints();
        engine.persist = true;
        engine
    }

    /// Writes the timeline to the data folder when this engine persists. The error, if any.
    pub fn save_timeline(&self) -> Option<String> {
        if !self.persist {
            return None;
        }
        crate::storage::save_timeline(&self.timeline).err()
    }

    fn save_voiceprints(&self) -> Option<String> {
        if !self.persist {
            return None;
        }
        crate::storage::save_voiceprints(&self.voiceprints).err()
    }

    fn renumber_timeline(&mut self) {
        for (i, item) in self.timeline.iter_mut().enumerate() {
            item.paragraph_idx = i;
        }
    }

    pub fn dispatch(&mut self, cmd: Command, _store: &DatabaseStore) -> Value {
        match cmd {
            Command::Status => {
                json!({
                    "app": "speechcraft",
                    "version": crate::APP_VERSION,
                    "control_port": crate::CONTROL_PORT,
                    "status": "ready",
                    "wake_listening": self.wake_coordinator.config.is_listening,
                    "wake_keyword": self.wake_coordinator.config.keyword.as_str(),
                    "sensitivity": self.wake_coordinator.config.sensitivity,
                    "is_capturing": self.capture_manager.is_capturing(),
                    "active_device": self.capture_manager.active_device_name(),
                    "last_keyword_confidence": self.wake_coordinator.last_keyword_confidence,
                    "last_vad_rms": self.wake_coordinator.last_vad_rms,
                    "active_timers": self.voice_bus.active_timers.len(),
                    "timeline_paragraphs": self.timeline.len(),
                    "voiceprints_count": self.voiceprints.len(),
                    "success": true
                })
            }
            Command::ConfigureWakeWord {
                keyword,
                vad_threshold,
                sensitivity,
                wake_greeting,
                sleep_keyword,
                listen_command_seconds,
            } => {
                if let Some(kw) = keyword {
                    self.wake_coordinator.config.keyword = match kw.as_str() {
                        "hey_jarvis" => WakeKeyword::HeyJarvis,
                        "wakeywakey" => WakeKeyword::WakeyWakey,
                        "alexa" => WakeKeyword::Alexa,
                        "hey_mycroft" => WakeKeyword::HeyMycroft,
                        other => WakeKeyword::Custom(other.to_string()),
                    };
                }
                if let Some(thresh) = vad_threshold {
                    self.wake_coordinator.config.vad_threshold = thresh.clamp(0.01, 0.99);
                }
                if let Some(sens) = sensitivity {
                    self.wake_coordinator.config.sensitivity = sens.clamp(0.0, 1.0);
                }
                if let Some(greet) = wake_greeting {
                    self.wake_coordinator.config.wake_greeting = greet;
                }
                if let Some(sleep) = sleep_keyword {
                    self.wake_coordinator.config.sleep_keyword = sleep;
                }
                if let Some(sec) = listen_command_seconds {
                    self.wake_coordinator.config.listen_command_seconds = sec.clamp(1, 30);
                }

                json!({
                    "success": true,
                    "wake_keyword": self.wake_coordinator.config.keyword.as_str(),
                    "sensitivity": self.wake_coordinator.config.sensitivity,
                    "greeting": self.wake_coordinator.config.wake_greeting,
                    "sleep_keyword": self.wake_coordinator.config.sleep_keyword,
                    "vad_threshold": self.wake_coordinator.config.vad_threshold
                })
            }
            Command::TriggerWake => {
                let greeting = self.wake_coordinator.trigger_wake();
                json!({
                    "success": true,
                    "event": "wake",
                    "greeting": greeting
                })
            }
            Command::TriggerSleep => {
                let msg = self.wake_coordinator.trigger_sleep();
                json!({
                    "success": true,
                    "event": "sleep",
                    "message": msg
                })
            }
            Command::RouteVoiceBus { transcript } => {
                if transcript.trim().is_empty() {
                    return json!({ "success": false, "error": "transcript is empty" });
                }
                let intent = self
                    .wake_coordinator
                    .extract_intent(&transcript, now_epoch_secs());
                let route_res = self.voice_bus.route_intent(intent);
                json!({
                    "success": route_res.success,
                    "receiver": route_res.receiver,
                    "spoken_reply": route_res.reply_spoken_text,
                    "handled_by": route_res.handled_by,
                    "router_url": self.voice_bus.config.router_url,
                    "error": route_res.error_msg,
                    "bus_reply": route_res.raw_reply
                })
            }
            Command::CheckTimers { current_epoch_sec } => {
                let alerts = self.voice_bus.check_timers(current_epoch_sec);
                json!({
                    "success": true,
                    "alerts": alerts
                })
            }
            Command::ListAudioDevices => {
                let devices = self.capture_manager.list_input_devices();
                json!({
                    "success": true,
                    "devices": devices,
                    "active_device": self.capture_manager.active_device_name(),
                    "is_capturing": self.capture_manager.is_capturing()
                })
            }
            Command::EvaluateAudioChunk { samples } => {
                let current_epoch_ms = now_epoch_secs().saturating_mul(1000);
                let trigger_event = self
                    .wake_coordinator
                    .ingest_samples(&samples, current_epoch_ms);
                json!({
                    "success": true,
                    "trigger_event": trigger_event,
                    "wake_state": format!("{:?}", self.wake_coordinator.state),
                    "confidence": self.wake_coordinator.last_keyword_confidence,
                    "energy_rms": self.wake_coordinator.last_vad_rms
                })
            }
            Command::GetAcousticStatus => {
                json!({
                    "success": true,
                    "wake_state": format!("{:?}", self.wake_coordinator.state),
                    "keyword": self.wake_coordinator.config.keyword.as_str(),
                    "sensitivity": self.wake_coordinator.config.sensitivity,
                    "vad_threshold": self.wake_coordinator.config.vad_threshold,
                    "last_confidence": self.wake_coordinator.last_keyword_confidence,
                    "last_energy_rms": self.wake_coordinator.last_vad_rms,
                    "is_capturing": self.capture_manager.is_capturing(),
                    "active_device": self.capture_manager.active_device_name()
                })
            }
            Command::SynthesizeVoice {
                text,
                voice_id,
                prosody,
                play_audio,
            } => {
                let v_id = voice_id.unwrap_or_else(|| "fritz_sovereign".to_string());
                let p = prosody.unwrap_or_default();
                let clip = self.synth.synthesize(
                    &text,
                    &v_id,
                    p.pitch_semitones,
                    p.rate_multiplier,
                    p.warmth,
                    p.breathiness,
                    p.gravity,
                    -16.0,
                );

                let played = if play_audio.unwrap_or(false) {
                    self.synth.play_samples(&clip.pcm_samples).is_ok()
                } else {
                    false
                };

                json!({
                    "success": true,
                    "text": text,
                    "voice_id": v_id,
                    "prosody": p,
                    "duration_ms": clip.duration_ms,
                    "lufs": clip.integrated_lufs,
                    "peak_db": clip.peak_db,
                    "sample_rate": clip.sample_rate,
                    "pcm_sample_count": clip.pcm_samples.len(),
                    "played": played
                })
            }
            Command::ExportWav {
                text,
                voice_id,
                prosody,
            } => {
                let v_id = voice_id.unwrap_or_else(|| "fritz_sovereign".to_string());
                let p = prosody.unwrap_or_default();
                let clip = self.synth.synthesize(
                    &text,
                    &v_id,
                    p.pitch_semitones,
                    p.rate_multiplier,
                    p.warmth,
                    p.breathiness,
                    p.gravity,
                    -16.0,
                );
                let wav_bytes = speechcraft_dsp::AcousticSynthesizer::export_wav_bytes(
                    &clip.pcm_samples,
                    clip.sample_rate,
                );
                json!({
                    "success": true,
                    "duration_ms": clip.duration_ms,
                    "byte_count": wav_bytes.len(),
                    "lufs": clip.integrated_lufs
                })
            }
            Command::VerifyVoiceprint {
                profile_id,
                samples,
            } => {
                let profile = self.voiceprints.iter().find(|p| p.profile_id == profile_id);
                if let Some(prof) = profile {
                    let match_res =
                        self.voiceprint_enclave
                            .verify(&samples, &prof.embedding, &profile_id);
                    json!({
                        "success": true,
                        "profile_id": profile_id,
                        "similarity": match_res.similarity,
                        "is_match": match_res.is_authenticated,
                        "threshold": match_res.threshold,
                        "note": "Experimental acoustic similarity (32 energy and zero-crossing features), not a trained speaker model. Do not use it for authentication."
                    })
                } else {
                    json!({
                        "success": false,
                        "error": format!("Profile '{profile_id}' not enrolled")
                    })
                }
            }
            Command::EnrollVoiceprint {
                profile_id,
                name,
                gender,
                accent,
                samples,
            } => {
                if profile_id.trim().is_empty() {
                    return json!({ "success": false, "error": "profile_id is empty" });
                }
                // Under half a second of 16 kHz audio says nothing about a voice.
                if samples.len() < 8_000 {
                    return json!({
                        "success": false,
                        "error": format!(
                            "need at least 8000 samples (0.5 s at 16 kHz), got {}",
                            samples.len()
                        )
                    });
                }
                let embedding = self.voiceprint_enclave.extract_embedding(&samples);
                let prof = VoiceprintProfile {
                    profile_id: profile_id.clone(),
                    name,
                    gender,
                    accent,
                    sample_count: samples.len(),
                    // Not a measured value; kept at 0 so nothing displays a made-up confidence.
                    similarity_confidence: 0.0,
                    embedding,
                };
                self.voiceprints.retain(|p| p.profile_id != profile_id);
                self.voiceprints.push(prof);
                json!({
                    "success": true,
                    "enrolled_profile_id": profile_id,
                    "total_voiceprints": self.voiceprints.len(),
                    "save_error": self.save_voiceprints()
                })
            }
            Command::RemoveVoiceprint { profile_id } => {
                let before = self.voiceprints.len();
                self.voiceprints.retain(|p| p.profile_id != profile_id);
                let removed = before != self.voiceprints.len();
                json!({
                    "success": removed,
                    "error": if removed { Value::Null } else { json!(format!("Profile '{profile_id}' not enrolled")) },
                    "total_voiceprints": self.voiceprints.len(),
                    "save_error": if removed { json!(self.save_voiceprints()) } else { Value::Null }
                })
            }
            Command::ListTimelineItems => {
                json!({
                    "success": true,
                    "timeline": self.timeline
                })
            }
            Command::AddTimelineItem { text, speaker_id } => {
                let text = text.trim().to_string();
                if text.is_empty() {
                    return json!({ "success": false, "error": "text is empty" });
                }
                let idx = self.timeline.len();
                let item = SpokenTimelineItem {
                    id: format!("ITEM-{}-{idx}", now_epoch_secs()),
                    paragraph_idx: idx,
                    audio_duration_ms: estimate_duration_ms(&text),
                    raw_text: text,
                    phonetic_override: None,
                    speaker_voice_id: speaker_id,
                    prosody: VocalProsody::default(),
                    target_lufs: -16.0,
                    // Nothing is rendered until the timeline is exported.
                    is_rendered: false,
                };
                self.timeline.push(item.clone());
                json!({
                    "success": true,
                    "item": item,
                    "duration_is_estimate": true,
                    "save_error": self.save_timeline()
                })
            }
            Command::RemoveTimelineItem { index } => {
                if index >= self.timeline.len() {
                    return json!({
                        "success": false,
                        "error": format!("no paragraph {index}; the timeline has {}", self.timeline.len())
                    });
                }
                let removed = self.timeline.remove(index);
                self.renumber_timeline();
                json!({
                    "success": true,
                    "removed": removed,
                    "remaining": self.timeline.len(),
                    "save_error": self.save_timeline()
                })
            }
            Command::MoveTimelineItem { index, up } => {
                let len = self.timeline.len();
                let target = if up {
                    index.checked_sub(1)
                } else {
                    index.checked_add(1).filter(|t| *t < len)
                };
                match target {
                    Some(t) if index < len => {
                        self.timeline.swap(index, t);
                        self.renumber_timeline();
                        json!({ "success": true, "index": t, "save_error": self.save_timeline() })
                    }
                    _ => {
                        json!({ "success": false, "error": "cannot move past the end of the timeline" })
                    }
                }
            }
            Command::ListVoiceprints => {
                json!({
                    "success": true,
                    "voiceprints": self.voiceprints
                })
            }
            Command::ListOutputDevices => {
                let devices = self.synth.list_output_devices();
                json!({
                    "success": true,
                    "devices": devices,
                    "count": devices.len(),
                    "note": "Host speaker / output interfaces via CPAL. Empty list means no OS output device visible."
                })
            }
            Command::GetSettings => {
                json!({
                    "success": true,
                    "settings": self.settings,
                    "stt_provider": format!("{:?}", self.stt_provider),
                    "tts_provider": format!("{:?}", self.tts_provider),
                    "settings_path": crate::storage::settings_path(),
                    "stt_note": "Speech to text is local and in process (sherpa-onnx: Parakeet TDT v3, SenseVoice, Cohere Transcribe); see speechcraft_transcribe and speechcraft_models. The stt_provider field is a legacy label; only sherpa-onnx and Gemini Live exist.",
                    "tts_note": "Real speech is Gemini Flash TTS (speechcraft_speak). speechcraft_synthesize makes shaped tones, not words. The tts_provider field is a legacy label; Kokoro, Qwen3, Hume and ElevenLabs are not implemented."
                })
            }
            Command::UpdateSettings { settings } => {
                self.apply_settings(settings.clone());
                json!({
                    "success": true,
                    "settings": self.settings
                })
            }
            Command::ProbeRouter => {
                let (reachable, detail) = probe_router_url(&self.voice_bus.config.router_url);
                json!({
                    "success": true,
                    "router_url": self.voice_bus.config.router_url,
                    "reachable": reachable,
                    "detail": detail,
                    "mode": if reachable { "live-router" } else { "unreachable" },
                    "note": "A TCP connect only. When the router is unreachable, speechcraft_route_intent fails; nothing is simulated."
                })
            }
        }
    }

    /// Applies persisted settings to live engine sub-systems.
    pub fn apply_settings(&mut self, s: SpeechCraftSettings) {
        self.wake_coordinator.config.keyword = match s.keyword.as_str() {
            "hey_jarvis" => WakeKeyword::HeyJarvis,
            "wakeywakey" => WakeKeyword::WakeyWakey,
            "alexa" => WakeKeyword::Alexa,
            "hey_mycroft" => WakeKeyword::HeyMycroft,
            other => WakeKeyword::Custom(other.to_string()),
        };
        self.wake_coordinator.config.sensitivity = s.sensitivity.clamp(0.0, 1.0);
        self.wake_coordinator.config.vad_threshold = s.vad_threshold.clamp(0.01, 0.99);
        self.wake_coordinator.config.wake_greeting = s.wake_greeting.clone();
        self.wake_coordinator.config.sleep_keyword = s.sleep_keyword.clone();
        self.wake_coordinator.config.listen_command_seconds = s.listen_command_seconds.clamp(1, 30);
        self.voice_bus.config.router_url = s.router_url.clone();
        self.voice_bus.config.speak_reply = s.speak_reply;
        self.stt_provider = s.stt_provider;
        self.tts_provider = s.tts_provider;
        self.settings = s;
    }
}

/// Best-effort TCP reachability probe for the fleet voice-bus router.
/// Parses `http(s)://host:port/...`; returns (reachable, human detail). Never panics.
fn probe_router_url(url: &str) -> (bool, String) {
    use std::net::{SocketAddr, TcpStream};
    use std::time::Duration;
    let without_scheme = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
        .unwrap_or(url);
    let host_port = without_scheme.split('/').next().unwrap_or("");
    if host_port.is_empty() {
        return (false, "Router URL has no host:port".to_string());
    }
    let addr_str = if host_port.contains(':') {
        host_port.to_string()
    } else {
        format!("{host_port}:80")
    };
    let parsed: Result<SocketAddr, _> = addr_str.parse().or_else(|_| {
        // Fall back to localhost DNS for names like `localhost:10996`.
        use std::net::ToSocketAddrs;
        addr_str
            .to_socket_addrs()
            .ok()
            .and_then(|mut it| it.next())
            .ok_or(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "unresolvable",
            ))
    });
    match parsed {
        Ok(addr) => match TcpStream::connect_timeout(&addr, Duration::from_millis(600)) {
            Ok(_) => (true, format!("TCP connect OK to {addr}")),
            Err(e) => (false, format!("TCP connect failed to {addr}: {e}")),
        },
        Err(e) => (
            false,
            format!("Cannot parse router host:port '{host_port}': {e}"),
        ),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn test_engine_dispatch_lifecycle() {
        let store = DatabaseStore::open_in_memory().unwrap();
        let mut engine = SpeechCraftEngine::new();

        let status = engine.dispatch(Command::Status, &store);
        assert_eq!(status["status"], "ready");
        assert_eq!(status["control_port"], crate::CONTROL_PORT);

        let wake_res = engine.dispatch(Command::TriggerWake, &store);
        assert_eq!(wake_res["event"], "wake");

        // Nothing listens on the discard port: routing must fail, not invent a reply.
        engine.voice_bus.config.router_url = "http://127.0.0.1:9/api/voice/intent".to_string();
        let route_res = engine.dispatch(
            Command::RouteVoiceBus {
                transcript: "robotcraft rotate 90".to_string(),
            },
            &store,
        );
        assert_eq!(route_res["receiver"], "robotcraft");
        assert_eq!(route_res["success"], false);
        assert_eq!(route_res["handled_by"], "unreachable");

        let sleep_res = engine.dispatch(Command::TriggerSleep, &store);
        assert_eq!(sleep_res["event"], "sleep");
    }

    #[test]
    fn a_new_engine_holds_nothing_the_user_did_not_create() {
        let engine = SpeechCraftEngine::new();
        assert!(engine.timeline.is_empty());
        assert!(engine.voiceprints.is_empty());
        assert!(!engine.persist);
    }

    #[test]
    fn timeline_add_move_remove() {
        let store = DatabaseStore::open_in_memory().unwrap();
        let mut engine = SpeechCraftEngine::new();
        let add = |e: &mut SpeechCraftEngine, t: &str| {
            e.dispatch(
                Command::AddTimelineItem {
                    text: t.to_string(),
                    speaker_id: "Kore".to_string(),
                },
                &store,
            )
        };
        assert_eq!(add(&mut engine, "   ")["success"], false);
        let first = add(&mut engine, "one two three");
        assert_eq!(first["item"]["is_rendered"], false);
        assert_eq!(first["item"]["audio_duration_ms"], 1200);
        add(&mut engine, "second");

        let moved = engine.dispatch(Command::MoveTimelineItem { index: 1, up: true }, &store);
        assert_eq!(moved["success"], true);
        assert_eq!(engine.timeline[0].raw_text, "second");
        assert_eq!(engine.timeline[0].paragraph_idx, 0);
        let stuck = engine.dispatch(Command::MoveTimelineItem { index: 0, up: true }, &store);
        assert_eq!(stuck["success"], false);

        let gone = engine.dispatch(Command::RemoveTimelineItem { index: 0 }, &store);
        assert_eq!(gone["remaining"], 1);
        assert_eq!(engine.timeline[0].paragraph_idx, 0);
        let none = engine.dispatch(Command::RemoveTimelineItem { index: 5 }, &store);
        assert_eq!(none["success"], false);
    }

    #[test]
    fn voiceprint_enrollment_needs_real_audio_and_replaces_by_id() {
        let store = DatabaseStore::open_in_memory().unwrap();
        let mut engine = SpeechCraftEngine::new();
        let enroll = |e: &mut SpeechCraftEngine, n: usize| {
            e.dispatch(
                Command::EnrollVoiceprint {
                    profile_id: "me".to_string(),
                    name: "Me".to_string(),
                    gender: String::new(),
                    accent: String::new(),
                    samples: (0..n).map(|i| (i as f32 * 0.05).sin() * 0.3).collect(),
                },
                &store,
            )
        };
        assert_eq!(enroll(&mut engine, 3)["success"], false);
        assert_eq!(enroll(&mut engine, 16_000)["success"], true);
        assert_eq!(enroll(&mut engine, 16_000)["total_voiceprints"], 1);
        let missing = engine.dispatch(
            Command::VerifyVoiceprint {
                profile_id: "nobody".to_string(),
                samples: vec![0.1; 16_000],
            },
            &store,
        );
        assert_eq!(missing["success"], false);
        let removed = engine.dispatch(
            Command::RemoveVoiceprint {
                profile_id: "me".to_string(),
            },
            &store,
        );
        assert_eq!(removed["success"], true);
        assert!(engine.voiceprints.is_empty());
    }
}
