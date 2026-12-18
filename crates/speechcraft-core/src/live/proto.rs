//! Gemini Live (BidiGenerateContent, v1beta) wire messages: builders for what
//! we send and a parser for what the server sends.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// A tool offered to the model. `command` is the app-side catalog id the
/// relay maps the call to; it is never sent to Gemini.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LiveTool {
    pub name: String,
    pub command: String,
    pub description: String,
    pub parameters: Value,
    /// When true, declares `"behavior": "NON_BLOCKING"` so Gemini 4 Live
    /// continues streaming spoken fillers while the tool runs asynchronously.
    #[serde(default)]
    pub non_blocking: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioMode {
    Speaker,
    Headphones,
}

/// Which real-time voice service a live session talks to. `Gemini` is the
/// Gemini Live (BidiGenerateContent) wire; `Fish` is Fish Audio Realtime1-Mini,
/// whose WebSocket speaks the OpenAI Realtime GA event protocol (also used by
/// a self-hosted endpoint).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LiveProvider {
    #[default]
    Gemini,
    Fish,
}

impl LiveProvider {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            LiveProvider::Gemini => "Gemini Live",
            LiveProvider::Fish => "Fish Realtime",
        }
    }
}

/// Reasoning depth for Gemini 4 Live (`gemini-4-live`).
/// `None` omits `thinkingConfig` for minimum latency.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ThinkingLevel {
    Minimal,
    Low,
    Medium,
    High,
}

/// Real-time speech-to-speech translation config (`gemini-4-live-translate`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslationConfig {
    pub target_language_code: String,
    #[serde(default)]
    pub echo_target_language: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LiveConfig {
    pub app: String,
    pub model: String,
    pub voice: String,
    pub system_instruction: String,
    pub tools: Vec<LiveTool>,
    #[serde(default)]
    pub thinking_level: Option<ThinkingLevel>,
    #[serde(default)]
    pub translation: Option<TranslationConfig>,
}

pub fn endpoint_url(key: &str) -> String {
    format!(
        "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent?key={key}"
    )
}

pub fn setup_message(cfg: &LiveConfig, resume_handle: Option<&str>) -> Value {
    let mut setup = json!({
        "model": format!("models/{}", cfg.model),
        "generationConfig": {
            "responseModalities": ["AUDIO"],
            "speechConfig": {
                "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": cfg.voice } }
            }
        },
        "systemInstruction": { "parts": [{ "text": cfg.system_instruction }] },
        "inputAudioTranscription": {},
        "outputAudioTranscription": {},
        "sessionResumption": match resume_handle {
            Some(h) => json!({ "handle": h }),
            None => json!({}),
        },
    });
    if let Some(level) = cfg.thinking_level {
        setup["generationConfig"]["thinkingConfig"] = json!({ "thinkingLevel": level });
    }
    if let Some(tr) = &cfg.translation {
        setup["generationConfig"]["translationConfig"] = json!({
            "targetLanguageCode": tr.target_language_code,
            "echoTargetLanguage": tr.echo_target_language,
        });
    }
    if !cfg.tools.is_empty() {
        let decls: Vec<Value> = cfg
            .tools
            .iter()
            .map(|t| {
                let mut decl = json!({
                    "name": t.name,
                    "description": t.description,
                    "parameters": t.parameters,
                });
                if t.non_blocking {
                    decl["behavior"] = json!("NON_BLOCKING");
                }
                decl
            })
            .collect();
        setup["tools"] = json!([{ "functionDeclarations": decls }]);
    }
    json!({ "setup": setup })
}

pub fn audio_message(pcm16: &[i16]) -> Value {
    let bytes: Vec<u8> = pcm16.iter().flat_map(|s| s.to_le_bytes()).collect();
    json!({
        "realtimeInput": {
            "audio": { "mimeType": "audio/pcm;rate=16000", "data": STANDARD.encode(bytes) }
        }
    })
}

/// Tells the server the microphone stream paused (the speaker-mode gate
/// closed), so it ends the user's turn instead of waiting for more audio.
pub fn audio_stream_end_message() -> Value {
    json!({ "realtimeInput": { "audioStreamEnd": true } })
}

pub fn text_message(text: &str) -> Value {
    json!({ "realtimeInput": { "text": text } })
}

/// Send one JPEG video/screen frame for proactive video analysis.
pub fn video_message(jpeg_bytes: &[u8]) -> Value {
    json!({
        "realtimeInput": {
            "video": { "mimeType": "image/jpeg", "data": STANDARD.encode(jpeg_bytes) }
        }
    })
}

/// Inject a mid-session context turn (`role` is `"user"` or `"model"`).
pub fn context_update_message(role: &str, text: &str, turn_complete: bool) -> Value {
    json!({
        "clientContent": {
            "turns": [{ "role": role, "parts": [{ "text": text }] }],
            "turnComplete": turn_complete,
        }
    })
}

pub fn tool_response_message(id: &str, name: &str, response: Value) -> Value {
    json!({
        "toolResponse": {
            "functionResponses": [{ "id": id, "name": name, "response": response }]
        }
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub args: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ServerEvent {
    SetupComplete,
    /// Model audio, 16-bit PCM at 24 kHz.
    Audio(Vec<i16>),
    InputTranscript(String),
    OutputTranscript(String),
    Interrupted,
    TurnComplete,
    ToolCalls(Vec<ToolCall>),
    Resumption(String),
    GoAway,
    /// Background reasoning / async tool lifecycle (`IN_PROGRESS` or `IDLE`).
    InteractionStatus(String),
    /// An error the server reported for this session.
    Error(String),
    Other,
}

/// Parse one server message (JSON text; binary frames are decoded by the
/// caller). Invalid JSON yields no events; valid JSON we do not recognise
/// yields `[Other]`.
pub fn parse_server(text: &str) -> Vec<ServerEvent> {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();

    if v.get("setupComplete").is_some() {
        out.push(ServerEvent::SetupComplete);
    }

    if let Some(sc) = v.get("serverContent") {
        if let Some(t) = sc["inputTranscription"]["text"].as_str() {
            out.push(ServerEvent::InputTranscript(t.to_string()));
        }
        if let Some(parts) = sc["modelTurn"]["parts"].as_array() {
            for part in parts {
                if let Some(b64) = part["inlineData"]["data"].as_str() {
                    if let Ok(bytes) = STANDARD.decode(b64) {
                        let pcm = bytes
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|c| i16::from_le_bytes(*c))
                            .collect();
                        out.push(ServerEvent::Audio(pcm));
                    }
                }
            }
        }
        if let Some(t) = sc["outputTranscription"]["text"].as_str() {
            out.push(ServerEvent::OutputTranscript(t.to_string()));
        }
        if sc["interrupted"].as_bool() == Some(true) {
            out.push(ServerEvent::Interrupted);
        }
        if sc["turnComplete"].as_bool() == Some(true) {
            out.push(ServerEvent::TurnComplete);
        }
    }

    if let Some(calls) = v["toolCall"]["functionCalls"].as_array() {
        let calls: Vec<ToolCall> = calls
            .iter()
            .filter_map(|c| {
                Some(ToolCall {
                    id: c["id"].as_str()?.to_string(),
                    name: c["name"].as_str()?.to_string(),
                    args: c.get("args").cloned().unwrap_or_else(|| json!({})),
                })
            })
            .collect();
        if !calls.is_empty() {
            out.push(ServerEvent::ToolCalls(calls));
        }
    }

    if let Some(u) = v.get("sessionResumptionUpdate") {
        if u["resumable"].as_bool() != Some(false) {
            if let Some(h) = u["newHandle"].as_str() {
                out.push(ServerEvent::Resumption(h.to_string()));
            }
        }
    }

    if v.get("goAway").is_some() {
        out.push(ServerEvent::GoAway);
    }

    if let Some(status) = v.get("interactionStatus").and_then(Value::as_str) {
        out.push(ServerEvent::InteractionStatus(status.to_string()));
    }

    if out.is_empty() && v.is_object() {
        out.push(ServerEvent::Other);
    }
    out
}
