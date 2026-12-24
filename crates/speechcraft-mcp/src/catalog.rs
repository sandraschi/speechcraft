//! The MCP tool catalog: names, descriptions that say what a tool really does,
//! input schemas, and a `readOnlyHint` annotation on every tool.
//!
//! `mcpb/manifest.json` lists the same tools; `manifest_lists_every_tool` keeps the
//! two in step.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

use serde_json::{json, Value};

/// Tools that change nothing: no sound, no file, no setting, no network write.
pub const READ_ONLY_TOOLS: &[&str] = &[
    "speechcraft_voices",
    "speechcraft_status",
    "speechcraft_list_audio_devices",
    "speechcraft_list_output_devices",
    "speechcraft_list_voiceprints",
    "speechcraft_get_settings",
    "speechcraft_probe_router",
    "speechcraft_models",
    "speechcraft_transcribe",
    "speechcraft_skill_read",
    "speechcraft_llm_status",
    "speechcraft_llm_list_models",
    "speechcraft_llm_test",
];

fn core_tools() -> Value {
    json!([
        {
            "name": "speechcraft_speak",
            "description": "Speak text aloud on this computer. Engine gemini is Google Gemini 3.8 Flash TTS (needs a Gemini key and a network); engine local is an offline Piper, Kokoro or cloned voice (needs an installed voice, see speechcraft_voices). With no engine named, the saved default is used, or the offline voice when no key is stored. Returns when it has been spoken; the result names the provider used. Changes nothing but sound.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "What to say, read verbatim." },
                    "voice": { "type": "string", "description": "Gemini voice name (Orus, Charon, Kore...; default Kore), or for engine local the id of an installed offline voice or a part of it (e.g. thorsten)." },
                    "engine": { "type": "string", "enum": ["gemini", "local"], "description": "Which engine speaks. Leave out for the default." },
                    "speed": { "type": "number", "description": "Offline voice only: speaking rate, 0.5 to 2.0, default 1.0." },
                    "style": { "type": "string", "description": "Gemini only: how to say it, e.g. 'deep, slow, dignified bass voice'. Not spoken. The offline voice ignores it." }
                },
                "required": ["text"]
            }
        },
        {
            "name": "speechcraft_stop_speaking",
            "description": "Stop what SpeechCraft is saying right now.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "speechcraft_voices",
            "description": "The 30 Gemini voices with gender and character, the installed offline voices (local_voices), the default engine, and where the Gemini key would come from (never the key).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "speechcraft_transcribe",
            "description": "Transcribe a WAV file offline with a local sherpa-onnx model (no cloud). Returns text, language, engine and timings. Fails with a clear error when the model is not installed (see speechcraft_models).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Absolute path of a WAV file (mono, any sample rate)." },
                    "engine": { "type": "string", "description": "parakeet (German, English and 23 more European languages; default), sense_voice (Japanese, Chinese, Korean, Cantonese, English) or cohere_transcribe (14 languages)." }
                },
                "required": ["path"]
            }
        },
        {
            "name": "speechcraft_clone_voice",
            "description": "Make an English offline voice from a recording the user gives you, on this computer (Pocket TTS, no cloud). Use a clear recording of 3 to 30 s, of the user or of someone who agreed. Returns the voice id for speechcraft_speak (engine local) and a measured likeness: about 0.45 or more sounds like the recording, about 0.2 does not. The same name replaces the earlier voice. Takes some seconds. With remove true, deletes the voice and its recording.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Name of the voice; the id becomes clone-<name>." },
                    "path": { "type": "string", "description": "Absolute path of the WAV recording (mono, 24 kHz or more is best). Not needed with remove." },
                    "remove": { "type": "boolean", "description": "Delete this voice instead of making it." }
                },
                "required": ["name"]
            }
        },
        {
            "name": "speechcraft_models",
            "description": "Which local speech models are installed (wake word, Silero VAD, Parakeet, SenseVoice, Cohere Transcribe) and the folder they live in.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "speechcraft_status",
            "description": "SpeechCraft status: version, Gemini and Fish key sources (never the keys), installed local models, timeline and voiceprint counts. This stdio server opens no port; the HTTP voice service is `speechcraft-mcp --serve` on 14132.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "speechcraft_list_audio_devices",
            "description": "List this computer's audio input devices (microphones, audio interfaces).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "speechcraft_list_output_devices",
            "description": "List this computer's audio output devices. Empty means the OS shows none.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "speechcraft_route_intent",
            "description": "Send a command transcript to the fleet voice bus (fleet-agent, POST /api/voice/intent on 127.0.0.1:10996) and return its real answer. Fails with handled_by 'unreachable' when the bus is down; nothing is simulated. 'set timer 10 minutes' sets a local timer instead: it rings on this computer's speakers when due, as long as this MCP server is still running then (timer_seconds in the result).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "transcript": { "type": "string", "description": "The command as spoken, e.g. 'fritz gpu status'." }
                },
                "required": ["transcript"]
            }
        },
        {
            "name": "speechcraft_probe_router",
            "description": "TCP-probe the fleet voice-bus router (default 127.0.0.1:10996). Returns mode 'live-router' or 'unreachable'.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "speechcraft_timeline_manage",
            "description": "The narration timeline (saved on disk, shared with the desktop app): list paragraphs, add one, or remove one by position. Durations are reading-time estimates until the desktop app exports the timeline.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "add", "remove"], "description": "list, add or remove" },
                    "text": { "type": "string", "description": "Paragraph text (add)" },
                    "speaker_id": { "type": "string", "description": "Gemini voice name for the paragraph (add); default Kore" },
                    "index": { "type": "integer", "description": "0-based position (remove)" }
                },
                "required": ["action"]
            }
        },
        {
            "name": "speechcraft_get_settings",
            "description": "The saved studio settings (devices, bus router URL, locale) and the file they are stored in, with notes on which provider fields are legacy labels.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "speechcraft_synthesize",
            "description": "TEST TONE, NOT SPEECH: makes a shaped tone whose length follows the text and whose pitch and timbre follow the prosody values. Use speechcraft_speak for words. Useful to check an output device or to hear a prosody setting.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "Sets the tone's length (syllable count); it is not spoken." },
                    "voice_id": { "type": "string", "description": "'high' for a 220 Hz base tone, anything else 135 Hz." },
                    "pitch_semitones": { "type": "number", "description": "-12.0 to +12.0" },
                    "rate_multiplier": { "type": "number", "description": "0.5 to 2.0" },
                    "warmth": { "type": "number", "description": "0.0 to 1.0 (350 Hz component)" },
                    "breathiness": { "type": "number", "description": "0.0 to 1.0 (noise component)" },
                    "gravity": { "type": "number", "description": "0.0 to 1.0 (110 Hz component)" },
                    "play_audio": { "type": "boolean", "description": "Play it on the default output (default false)" }
                },
                "required": ["text"]
            }
        },
        {
            "name": "speechcraft_export_wav",
            "description": "TEST TONE, NOT SPEECH: renders the speechcraft_synthesize tone at -16 LUFS (measured after ITU-R BS.1770) and returns its length, byte count and loudness. No file is written. For spoken narration use the desktop app's timeline export.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "Sets the tone's length; it is not spoken." },
                    "voice_id": { "type": "string", "description": "'high' or anything else" }
                },
                "required": ["text"]
            }
        },
        {
            "name": "speechcraft_verify_voiceprint",
            "description": "NOT AUTHENTICATION: tells whether 16 kHz samples sound like an enrolled person, with a trained speaker model (WeSpeaker CAM++) on this computer. A recording of that person matches too; never gate anything on it. Needs the speaker model and Silero VAD (scripts/fetch-models.ps1).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "profile_id": { "type": "string", "description": "An enrolled profile id (see speechcraft_list_voiceprints)" },
                    "samples": { "type": "array", "items": { "type": "number" }, "description": "16 kHz mono samples with at least 1 s of speech" }
                },
                "required": ["profile_id", "samples"]
            }
        },
        {
            "name": "speechcraft_list_voiceprints",
            "description": "The voiceprint profiles the user enrolled in the desktop app (see speechcraft_verify_voiceprint), without the voice vectors. usable is false for profiles from before the trained model; those must be enrolled again. Empty until someone enrolls.",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

/// Every tool this server answers, with `annotations.readOnlyHint` set on each.
#[must_use]
pub fn tools_list() -> Value {
    let mut list = core_tools();
    if let Some(arr) = list.as_array_mut() {
        arr.extend(crate::llm_tools::extra_tool_schemas());
        for tool in arr.iter_mut() {
            let read_only = tool["name"]
                .as_str()
                .is_some_and(|n| READ_ONLY_TOOLS.contains(&n));
            tool["annotations"] = json!({ "readOnlyHint": read_only });
        }
    }
    list
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn names(v: &Value) -> BTreeSet<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn every_tool_has_a_schema_and_a_read_only_flag() {
        let tools = tools_list();
        for t in tools.as_array().unwrap() {
            let name = t["name"].as_str().unwrap();
            assert!(name.starts_with("speechcraft_"), "{name}");
            assert!(t["description"].as_str().unwrap().len() > 20, "{name}");
            assert_eq!(t["inputSchema"]["type"], "object", "{name}");
            assert!(t["annotations"]["readOnlyHint"].is_boolean(), "{name}");
        }
        let all = names(&tools);
        for ro in READ_ONLY_TOOLS {
            assert!(
                all.contains(*ro),
                "read-only list names a tool that does not exist: {ro}"
            );
        }
        assert_eq!(
            all.len(),
            tools.as_array().unwrap().len(),
            "duplicate tool name"
        );
    }

    #[test]
    fn manifest_lists_every_tool() {
        let manifest: Value =
            serde_json::from_str(include_str!("../../../mcpb/manifest.json")).unwrap();
        let listed = names(&manifest["tools"]);
        let served = names(&tools_list());
        assert_eq!(
            listed, served,
            "mcpb/manifest.json and the tool catalog differ"
        );
        let count = served.len().to_string();
        assert!(
            manifest["description"].as_str().unwrap().contains(&count),
            "manifest description should say {count} tools"
        );
    }

    #[test]
    fn scaffolding_tools_say_so_first() {
        let tools = tools_list();
        let desc = |n: &str| {
            tools
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == n)
                .unwrap()["description"]
                .as_str()
                .unwrap()
                .to_string()
        };
        assert!(desc("speechcraft_synthesize").starts_with("TEST TONE"));
        assert!(desc("speechcraft_export_wav").starts_with("TEST TONE"));
        assert!(desc("speechcraft_verify_voiceprint").starts_with("NOT AUTHENTICATION"));
        assert!(!names(&tools).contains("speechcraft_configure_wake"));
    }
}
