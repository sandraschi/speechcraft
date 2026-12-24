//! The MCP tool handlers: one match arm per tool in the catalog. Split out of `main.rs`.

use crate::{llm_tools, local_cli};
use databasecraft_store::DatabaseStore;
use serde_json::{json, Value};
use speechcraft_core::{Command, SpeechCraftEngine, VocalProsody, CONTROL_PORT};

/// `speechcraft_transcribe`: one WAV file through a local model.
fn transcribe_tool(args: &Value) -> Value {
    let Some(path) = args
        .get("path")
        .and_then(Value::as_str)
        .filter(|p| !p.trim().is_empty())
    else {
        return json!({ "success": false, "error": "path is required" });
    };
    let path = std::path::PathBuf::from(path.trim().trim_matches('"'));
    if !path.is_file() {
        return json!({ "success": false, "error": format!("no such file: {}", path.display()) });
    }
    let engine_name = args
        .get("engine")
        .and_then(Value::as_str)
        .unwrap_or("parakeet");
    let engine = match local_cli::engine(engine_name) {
        Ok(e) => e,
        Err(e) => return json!({ "success": false, "error": e }),
    };
    let root = speechcraft_local::models::model_root();
    let started = std::time::Instant::now();
    let transcriber = match speechcraft_local::stt::Transcriber::open(&root, engine, 4) {
        Ok(t) => t,
        Err(e) => {
            return json!({
                "success": false,
                "error": format!("cannot open the {engine_name} model: {e}"),
                "hint": "Install the models from the desktop app's Dashboard or run scripts\\fetch-models.ps1.",
                "models": speechcraft_local::models::inventory(&root)
            })
        }
    };
    match transcriber.transcribe_file(&path) {
        Ok(r) => json!({
            "success": true,
            "file": path,
            "text": r.text,
            "lang": r.lang,
            "engine": r.engine,
            "audio_seconds": r.seconds,
            "elapsed_ms": started.elapsed().as_millis() as u64
        }),
        Err(e) => json!({ "success": false, "error": format!("transcription failed: {e}") }),
    }
}

pub(crate) fn clone_tool(args: &Value) -> Value {
    let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or("").trim();
    let Some(id) = speechcraft_local::tts::clone_id(text("name")) else {
        return json!({ "success": false, "error": "name is required" });
    };
    if args.get("remove").and_then(Value::as_bool).unwrap_or(false) {
        // Both "anna" and the id "clone-anna" name the voice.
        let given = text("name");
        let id = if speechcraft_core::speak::is_clone(given) {
            given
        } else {
            id.as_str()
        };
        let removed = speechcraft_core::speak::remove_cloned_voice(id);
        return json!({
            "success": removed,
            "voice": id,
            "error": if removed { Value::Null } else { json!("no such cloned voice") }
        });
    }
    let path = text("path").trim_matches('"');
    if path.is_empty() {
        return json!({ "success": false, "error": "path is required" });
    }
    match speechcraft_core::speak::clone_voice(text("name"), std::path::Path::new(path)) {
        Ok(v) => json!({ "success": true, "voice": v.id, "likeness": v.likeness }),
        Err(e) => json!({ "success": false, "error": e }),
    }
}

fn models_tool() -> Value {
    let root = speechcraft_local::models::model_root();
    json!({
        "success": true,
        "model_root": root,
        "models": speechcraft_local::models::inventory(&root)
    })
}

pub fn call_tool(
    engine: &mut SpeechCraftEngine,
    store: &DatabaseStore,
    name: &str,
    args: &Value,
) -> Value {
    match name {
        "speechcraft_speak" => {
            let s = |k: &str| args.get(k).and_then(|v| v.as_str()).map(str::to_owned);
            let req = speechcraft_core::speak::SpeakRequest {
                text: s("text").unwrap_or_default(),
                voice: s("voice"),
                style: s("style"),
                model: s("model"),
                engine: s("engine"),
                speed: args
                    .get("speed")
                    .and_then(serde_json::Value::as_f64)
                    .map(|v| v as f32),
            };
            speechcraft_core::speak::speaker()
                .say(&req)
                .unwrap_or_else(|e| json!({ "success": false, "error": e }))
        }
        "speechcraft_stop_speaking" => {
            speechcraft_core::speak::speaker().stop();
            json!({ "success": true, "stopped": true })
        }
        "speechcraft_voices" => {
            let mut v = speechcraft_core::speak::voices_json();
            v["success"] = json!(true);
            v
        }
        "speechcraft_transcribe" => transcribe_tool(args),
        "speechcraft_clone_voice" => clone_tool(args),
        "speechcraft_models" => models_tool(),
        "speechcraft_status" => {
            let mut status = engine.dispatch(Command::Status, store);
            let root = speechcraft_local::models::model_root();
            status["gemini_key"] = json!(speechcraft_core::speak::key_source());
            status["fish_key"] = json!(speechcraft_core::speak::fish_key_source());
            status["local_models"] = json!(speechcraft_local::models::inventory(&root));
            status["http_service"] =
                json!(format!("speechcraft-mcp --serve (127.0.0.1:{CONTROL_PORT}); this stdio server opens no port"));
            status
        }
        "speechcraft_list_audio_devices" => engine.dispatch(Command::ListAudioDevices, store),
        "speechcraft_route_intent" => {
            let transcript = args
                .get("transcript")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let mut res = engine.dispatch(Command::RouteVoiceBus { transcript }, store);
            // A timer set here rings on this computer's speakers, as long as this
            // server process is still running when it is due.
            if let Some(secs) = res["timer_seconds"].as_u64() {
                speechcraft_core::voice_bus::ring_after(secs);
                res["rings"] = json!(
                    "on this computer's speakers when due, if this MCP server is still running then"
                );
            }
            res
        }
        "speechcraft_synthesize" => {
            let text = args
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let voice_id = args
                .get("voice_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let pitch = args
                .get("pitch_semitones")
                .and_then(|v| v.as_f64())
                .map(|f| f as f32)
                .unwrap_or(0.0);
            let rate = args
                .get("rate_multiplier")
                .and_then(|v| v.as_f64())
                .map(|f| f as f32)
                .unwrap_or(1.0);
            let warmth = args
                .get("warmth")
                .and_then(|v| v.as_f64())
                .map(|f| f as f32)
                .unwrap_or(0.5);
            let breathiness = args
                .get("breathiness")
                .and_then(|v| v.as_f64())
                .map(|f| f as f32)
                .unwrap_or(0.2);
            let gravity = args
                .get("gravity")
                .and_then(|v| v.as_f64())
                .map(|f| f as f32)
                .unwrap_or(0.5);
            let play_audio = args.get("play_audio").and_then(|v| v.as_bool());

            let prosody = VocalProsody {
                pitch_semitones: pitch,
                rate_multiplier: rate,
                warmth,
                breathiness,
                gravity,
            };

            engine.dispatch(
                Command::SynthesizeVoice {
                    text,
                    voice_id,
                    prosody: Some(prosody),
                    play_audio,
                },
                store,
            )
        }
        "speechcraft_export_wav" => {
            let text = args
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let voice_id = args
                .get("voice_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            engine.dispatch(
                Command::ExportWav {
                    text,
                    voice_id,
                    prosody: None,
                },
                store,
            )
        }
        "speechcraft_verify_voiceprint" => {
            let profile_id = args
                .get("profile_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            // No samples used to be replaced by a made-up constant buffer that then "matched".
            let Some(samples) = args.get("samples").and_then(|v| v.as_array()).map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_f64().map(|f| f as f32))
                    .collect::<Vec<f32>>()
            }) else {
                return json!({ "success": false, "error": "samples are required (16 kHz mono)" });
            };
            engine.dispatch(
                Command::VerifyVoiceprint {
                    profile_id,
                    samples,
                },
                store,
            )
        }
        "speechcraft_list_voiceprints" => engine.dispatch(Command::ListVoiceprints, store),
        "speechcraft_list_output_devices" => engine.dispatch(Command::ListOutputDevices, store),
        "speechcraft_get_settings" => engine.dispatch(Command::GetSettings, store),
        "speechcraft_probe_router" => engine.dispatch(Command::ProbeRouter, store),
        "speechcraft_timeline_manage" => {
            let action = args
                .get("action")
                .and_then(|v| v.as_str())
                .unwrap_or("list");
            match action {
                "add" => {
                    let text = args
                        .get("text")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let speaker_id = args
                        .get("speaker_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or(speechcraft_core::speak::DEFAULT_VOICE)
                        .to_string();
                    engine.dispatch(Command::AddTimelineItem { text, speaker_id }, store)
                }
                "remove" => match args.get("index").and_then(Value::as_u64) {
                    Some(index) => engine.dispatch(
                        Command::RemoveTimelineItem {
                            index: index as usize,
                        },
                        store,
                    ),
                    None => json!({ "success": false, "error": "index is required for remove" }),
                },
                "list" => engine.dispatch(Command::ListTimelineItems, store),
                other => json!({
                    "success": false,
                    "error": format!("unknown action '{other}': use list, add or remove")
                }),
            }
        }
        unknown => {
            if let Some(res) = llm_tools::try_call_tool(unknown, args) {
                res
            } else {
                json!({ "success": false, "error": format!("Unknown tool '{unknown}'") })
            }
        }
    }
}
