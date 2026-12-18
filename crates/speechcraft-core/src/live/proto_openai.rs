//! Fish Audio Realtime (Realtime1-Mini) wire messages: the OpenAI Realtime GA
//! event protocol over one WebSocket. Builders for what we send, a parser for
//! what the server sends, and the endpoint helper.
//!
//! `config` goes in `session.update` after the server's `session.created`.
//! Audio is 16-bit mono PCM: 16 kHz in, 24 kHz out (what `AudioIo` uses).

use super::proto::{LiveConfig, ServerEvent, ToolCall};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};

pub const DEFAULT_MODEL: &str = "realtime-1-mini";
pub const DEFAULT_URL: &str = "wss://api.fish.audio/v1/realtime";
/// Full endpoint override for a self-hosted OpenAI-Realtime-compatible server;
/// a `model` query parameter is added unless the URL already names one.
pub const URL_ENV: &str = "SPEECHCRAFT_FISH_URL";
pub const INPUT_RATE: u32 = 16_000;
pub const OUTPUT_RATE: u32 = 24_000;

/// The endpoint for `model`: `SPEECHCRAFT_FISH_URL` if set (a self-hosted
/// server), else Fish Audio's hosted Realtime endpoint. The model is a query
/// parameter.
#[must_use]
pub fn endpoint_url(model: &str) -> String {
    let base = std::env::var(URL_ENV)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_URL.to_string());
    with_model(&base, model)
}

fn with_model(base: &str, model: &str) -> String {
    if base.contains("model=") {
        return base.to_string();
    }
    let sep = if base.contains('?') { '&' } else { '?' };
    format!("{base}{sep}model={model}")
}

/// Fish voice IDs are 32 lowercase hex characters. The server ignores any
/// other value (the Reese default stays), so only valid IDs are sent.
#[must_use]
pub fn is_voice_id(v: &str) -> bool {
    v.len() == 32
        && v.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `session.update`: instructions, tools, audio formats (16 kHz in, 24 kHz
/// out), caller transcripts on, semantic turn detection, and the voice if it
/// is a Fish voice ID.
#[must_use]
pub fn session_update_message(cfg: &LiveConfig, voice: Option<&str>) -> Value {
    let mut session = json!({
        "type": "realtime",
        "instructions": cfg.system_instruction,
        "audio": {
            "input": {
                "format": { "type": "audio/pcm", "rate": INPUT_RATE },
                "turn_detection": { "type": "semantic_vad", "eagerness": "auto" },
                "transcription": {}
            },
            "output": {
                "format": { "type": "audio/pcm", "rate": OUTPUT_RATE }
            }
        }
    });
    if let Some(v) = voice.filter(|v| is_voice_id(v)) {
        session["audio"]["output"]["voice"] = json!(v);
    }
    if !cfg.tools.is_empty() {
        let tools: Vec<Value> = cfg
            .tools
            .iter()
            .map(|t| {
                json!({
                    "type": "function",
                    "name": t.name,
                    "description": t.description,
                    "parameters": t.parameters,
                })
            })
            .collect();
        session["tools"] = json!(tools);
    }
    json!({ "type": "session.update", "session": session })
}

#[must_use]
pub fn audio_message(pcm16: &[i16]) -> Value {
    let bytes: Vec<u8> = pcm16.iter().flat_map(|s| s.to_le_bytes()).collect();
    json!({
        "type": "input_audio_buffer.append",
        "audio": STANDARD.encode(bytes)
    })
}

/// A text note from the app, added to the conversation as a user message.
#[must_use]
pub fn text_message(text: &str) -> Value {
    message_item("user", "input_text", text)
}

/// Mid-session context: `role` is `"user"` or `"model"` (mapped to
/// `"assistant"`). Fish has no `turn_complete`; the argument is ignored.
#[must_use]
pub fn context_update_message(role: &str, text: &str, _turn_complete: bool) -> Value {
    if role == "model" {
        message_item("assistant", "output_text", text)
    } else {
        message_item("user", "input_text", text)
    }
}

fn message_item(role: &str, content_type: &str, text: &str) -> Value {
    json!({
        "type": "conversation.item.create",
        "item": {
            "type": "message",
            "role": role,
            "content": [{ "type": content_type, "text": text }]
        }
    })
}

/// Tool result for a `function_call` item. The server continues by itself.
#[must_use]
pub fn tool_response_message(call_id: &str, response: &Value) -> Value {
    json!({
        "type": "conversation.item.create",
        "item": {
            "type": "function_call_output",
            "call_id": call_id,
            "output": response.to_string(),
        }
    })
}

fn decode_pcm(b64: &str) -> Option<Vec<i16>> {
    let bytes = STANDARD.decode(b64).ok()?;
    let (chunks, _rest) = bytes.as_chunks::<2>();
    Some(chunks.iter().map(|c| i16::from_le_bytes(*c)).collect())
}

fn tool_calls(v: &Value) -> Option<Vec<ToolCall>> {
    let id = v["call_id"].as_str()?;
    let name = v["name"].as_str()?;
    let args = v["arguments"]
        .as_str()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .unwrap_or_else(|| json!({}));
    Some(vec![ToolCall {
        id: id.to_string(),
        name: name.to_string(),
        args,
    }])
}

/// Parse one server frame (JSON text). Accepts the GA event names and the
/// older `response.audio.*` aliases. Invalid JSON yields no events.
#[must_use]
pub fn parse_server(text: &str) -> Vec<ServerEvent> {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let kind = v["type"].as_str().unwrap_or("");
    let mut out = Vec::new();
    match kind {
        "session.created" | "session.updated" => out.push(ServerEvent::SetupComplete),
        "response.output_audio.delta" | "response.audio.delta" => {
            if let Some(b64) = v["delta"].as_str() {
                if let Some(pcm) = decode_pcm(b64) {
                    out.push(ServerEvent::Audio(pcm));
                }
            }
        }
        "response.output_audio_transcript.delta" | "response.audio_transcript.delta" => {
            if let Some(t) = v["delta"].as_str() {
                out.push(ServerEvent::OutputTranscript(t.to_string()));
            }
        }
        "conversation.item.input_audio_transcription.completed" => {
            if let Some(t) = v["transcript"].as_str() {
                out.push(ServerEvent::InputTranscript(t.to_string()));
            }
        }
        "input_audio_buffer.speech_started" => out.push(ServerEvent::Interrupted),
        "response.function_call_arguments.done" => {
            if let Some(calls) = tool_calls(&v) {
                out.push(ServerEvent::ToolCalls(calls));
            }
        }
        "response.done" => {
            let status = v["response"]["status"].as_str().unwrap_or("");
            if status == "failed" {
                let msg = v["response"]["status_details"]["error"]["message"]
                    .as_str()
                    .or_else(|| v["response"]["status_details"]["error"]["code"].as_str())
                    .unwrap_or("response failed");
                out.push(ServerEvent::Error(msg.to_string()));
            }
            if matches!(status, "completed" | "cancelled" | "failed") {
                out.push(ServerEvent::TurnComplete);
            }
        }
        "error" => {
            let code = v["error"]["code"].as_str().unwrap_or("error");
            let msg = v["error"]["message"].as_str().unwrap_or("server error");
            out.push(ServerEvent::Error(format!("{code}: {msg}")));
        }
        _ => {}
    }
    if out.is_empty() && v.is_object() {
        out.push(ServerEvent::Other);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_is_added_once() {
        assert_eq!(
            with_model(DEFAULT_URL, "realtime-1-mini"),
            "wss://api.fish.audio/v1/realtime?model=realtime-1-mini"
        );
        assert_eq!(
            with_model("ws://127.0.0.1:9000/v1/realtime?x=1", "m"),
            "ws://127.0.0.1:9000/v1/realtime?x=1&model=m"
        );
        assert_eq!(
            with_model("ws://h/r?model=already", "m"),
            "ws://h/r?model=already"
        );
    }
}
