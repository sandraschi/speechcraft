//! SpeechCraft MCP server and voice service (hand-written JSON-RPC, no framework).
//!
//! MCP (2026-07-28, negotiated) over stdio; `--serve` runs the HTTP voice service on port 14132.
//! Stdout is 100% pure JSON-RPC in MCP mode. All diagnostics go to stderr.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

use clap::Parser;
use databasecraft_store::DatabaseStore;
use serde_json::{json, Value};
use speechcraft_core::{Command, SpeechCraftEngine, APP_VERSION, CONTROL_PORT};
use std::io::{BufRead, Write};

use speechcraft_mcp::serve;

mod catalog;
mod live_try;
mod llm_tools;
mod local_cli;
mod tools;

use catalog::tools_list;
use live_try::{live_try, LiveTryArgs};
use tools::call_tool;

#[derive(Parser, Debug)]
#[command(
    name = "speechcraft-mcp",
    about = "SpeechCraft FastMCP Voice Bus & Acoustic Engine",
    version = APP_VERSION
)]
struct Args {
    #[arg(long, default_value_t = CONTROL_PORT)]
    control: u16,

    #[arg(long)]
    smoke: bool,

    #[arg(long)]
    list_devices: bool,

    /// Print the health report as JSON (speech, models, audio devices, listener) and
    /// exit 0 when nothing is missing, 1 when something is. With --deep the voice bus
    /// router is probed too.
    #[arg(long)]
    health: bool,

    /// With --health: also try a TCP connect to the voice bus router.
    #[arg(long)]
    deep: bool,

    #[arg(long)]
    synthesize: Option<String>,

    /// Run as standard MCP stdio JSON-RPC server (default if no other flag is given)
    #[arg(long)]
    mcp: bool,

    /// Serve the speak endpoints (/api/v1/speak, /tts, /stop, /voices, /health) on
    /// 127.0.0.1:<control port> until stopped.
    #[arg(long)]
    serve: bool,

    /// With --serve: microphone for live sessions (part of its name, case ignored),
    /// used when neither the request nor SPEECHCRAFT_LIVE_MIC names one.
    #[arg(long)]
    live_mic: Option<String>,

    /// Speak this text now on this computer's speakers (Gemini, or the offline voice).
    #[arg(long)]
    say: Option<String>,

    /// Gemini voice for --say (Orus, Charon, Kore...; see speechcraft_voices).
    #[arg(long)]
    voice: Option<String>,

    /// Delivery for --say, e.g. "deep, slow, dignified bass voice". Not spoken.
    #[arg(long)]
    style: Option<String>,

    /// Engine for --say: gemini or local (an installed offline voice). Default: the
    /// saved setting, or local when no Gemini key is stored and a voice is installed.
    #[arg(long)]
    engine: Option<String>,

    /// Read a Gemini API key from stdin and keep it in Windows Credential Manager
    /// (an empty line removes it).
    #[arg(long)]
    set_gemini_key: bool,

    /// Read a Fish Audio API key from stdin and keep it in Windows Credential
    /// Manager (an empty line removes it).
    #[arg(long)]
    set_fish_key: bool,
}

/// Newest MCP revision this server speaks.
const PROTOCOL_VERSION: &str = "2026-07-28";
/// Revisions this server can answer in. On `initialize` the client's requested version is
/// echoed when listed, else [`PROTOCOL_VERSION`] (MCP version negotiation, as in devcraft).
/// Claude Code rejected a fixed 2026-07-28 reply ("protocol version is not supported"), BUG-098.
const SUPPORTED_PROTOCOL_VERSIONS: &[&str] = &[
    PROTOCOL_VERSION,
    "2025-11-25",
    "2025-06-18",
    "2025-03-26",
    "2024-11-05",
];

fn negotiate_protocol(params: Option<&serde_json::Value>) -> &'static str {
    let asked = params
        .and_then(|p| p.get("protocolVersion"))
        .and_then(serde_json::Value::as_str);
    SUPPORTED_PROTOCOL_VERSIONS
        .iter()
        .copied()
        .find(|v| Some(*v) == asked)
        .unwrap_or(PROTOCOL_VERSION)
}

/// Hand-rolled MCP 2026-07-28 line-delimited stdio framing loop.
/// Stdio invariant: stdout is 100% JSON-RPC. Diagnostics go to stderr.
fn run_mcp_stdio(engine: &mut SpeechCraftEngine, store: &DatabaseStore) {
    eprintln!(
        "[speechcraft-mcp] Starting MCP server stdio loop (MCP 2026-07-28, Port {CONTROL_PORT})"
    );
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();

    for line in stdin.lock().lines() {
        let text = match line {
            Ok(t) => t,
            Err(_) => break,
        };
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }

        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("[speechcraft-mcp] JSON parse error: {e}");
                continue;
            }
        };

        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let id = req.get("id").cloned();

        let response = match method {
            "initialize" => {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": negotiate_protocol(req.get("params")),
                        "capabilities": {
                            "tools": { "listChanged": false },
                            "resources": { "listChanged": false }
                        },
                        "serverInfo": {
                            "name": "speechcraft",
                            "version": APP_VERSION
                        }
                    }
                })
            }
            "notifications/initialized" => {
                continue;
            }
            "ping" => {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {}
                })
            }
            "tools/list" => {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "tools": tools_list()
                    }
                })
            }
            "resources/list" => {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "resources": llm_tools::resources_list()
                    }
                })
            }
            "resources/read" => {
                let uri = req
                    .get("params")
                    .and_then(|p| p.get("uri"))
                    .and_then(|u| u.as_str())
                    .unwrap_or("");
                match llm_tools::read_resource(uri) {
                    Ok(contents) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": { "contents": contents }
                    }),
                    Err((code, message)) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": { "code": code, "message": message }
                    }),
                }
            }
            "tools/call" => {
                let params = req.get("params").cloned().unwrap_or(Value::Null);
                let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                let tool_res = call_tool(engine, store, tool_name, &args);

                let is_error = tool_res
                    .get("success")
                    .and_then(|v| v.as_bool())
                    .map(|s| !s)
                    .unwrap_or(false);

                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [
                            {
                                "type": "text",
                                "text": tool_res.to_string()
                            }
                        ],
                        "isError": is_error
                    }
                })
            }
            _ => {
                if id.is_some() {
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {
                            "code": -32601,
                            "message": format!("Method not found: {method}")
                        }
                    })
                } else {
                    continue;
                }
            }
        };

        if let Ok(serialized) = serde_json::to_string(&response) {
            let _ = writeln!(stdout, "{serialized}");
            let _ = stdout.flush();
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("live-try") => return live_try(&LiveTryArgs::parse_from(std::env::args().skip(1))),
        Some("listen") => {
            return local_cli::listen(local_cli::ListenArgs::parse_from(std::env::args().skip(1)))
                .await
        }
        Some("transcribe") => {
            return local_cli::transcribe(&local_cli::TranscribeArgs::parse_from(
                std::env::args().skip(1),
            ))
        }
        Some("clone") => {
            return local_cli::clone_voice(&local_cli::CloneArgs::parse_from(
                std::env::args().skip(1),
            ))
        }
        Some("models") => return local_cli::models(),
        _ => {}
    }
    let args = Args::parse();
    let store = DatabaseStore::open_in_memory()?;
    // The smoke run must not depend on (or touch) what the user saved.
    let mut engine = if args.smoke {
        SpeechCraftEngine::new()
    } else {
        SpeechCraftEngine::load()
    };

    if args.set_gemini_key {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        speechcraft_core::speak::set_key(line.trim())?;
        println!(
            "{}",
            json!({ "success": true, "key": speechcraft_core::speak::key_source() })
        );
        return Ok(());
    }

    if args.set_fish_key {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        speechcraft_core::speak::set_fish_key(line.trim())?;
        println!(
            "{}",
            json!({ "success": true, "key": speechcraft_core::speak::fish_key_source() })
        );
        return Ok(());
    }

    if let Some(text) = args.say {
        speechcraft_core::speak::apply_saved_settings();
        let req = speechcraft_core::speak::SpeakRequest {
            text,
            voice: args.voice,
            style: args.style,
            model: None,
            engine: args.engine,
            speed: None,
        };
        let res = speechcraft_core::speak::speaker().say(&req);
        let failed = res.is_err();
        let v = res.unwrap_or_else(|e| json!({ "success": false, "error": e }));
        println!("{}", serde_json::to_string_pretty(&v)?);
        if failed {
            std::process::exit(1);
        }
        return Ok(());
    }

    if args.serve {
        if let Some(name) = args.live_mic.as_deref() {
            serve::set_live_mic(name);
        }
        serve::run(args.control)?;
        return Ok(());
    }

    if let Some(text) = args.synthesize {
        let synth_res = engine.dispatch(
            Command::SynthesizeVoice {
                text,
                voice_id: Some("VP-MISTRESS".to_string()),
                prosody: None,
                play_audio: Some(true),
            },
            &store,
        );
        println!("{}", serde_json::to_string_pretty(&synth_res)?);
        return Ok(());
    }

    if args.health {
        speechcraft_core::speak::apply_saved_settings();
        let report = speechcraft_core::health::report(args.deep);
        println!("{}", serde_json::to_string_pretty(&report)?);
        if report["ok"] != true {
            std::process::exit(1);
        }
        return Ok(());
    }

    if args.list_devices {
        let dev_status = engine.dispatch(Command::ListAudioDevices, &store);
        println!("{}", serde_json::to_string_pretty(&dev_status)?);
        return Ok(());
    }

    if args.smoke {
        // 1. Verify tools list
        let tools = tools_list();
        let tools_len = tools.as_array().map(|a| a.len()).unwrap_or(0);
        if tools_len < 11 {
            return Err("speechcraft-mcp smoke failed: incomplete tools list".into());
        }

        // 2. Verify all core tools via call_tool (need >= 11 tools now)
        let status = call_tool(&mut engine, &store, "speechcraft_status", &json!({}));
        let ok = status
            .get("success")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !ok {
            return Err("speechcraft-mcp smoke failed: status tool".into());
        }

        let dev_status = call_tool(
            &mut engine,
            &store,
            "speechcraft_list_audio_devices",
            &json!({}),
        );
        let dev_ok = dev_status
            .get("success")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !dev_ok {
            return Err("speechcraft-mcp smoke failed: list audio devices tool".into());
        }

        // No bus is assumed to run during a smoke test: a local timer exercises the
        // route tool without the network, and an unreachable bus must be reported as such.
        let route_res = call_tool(
            &mut engine,
            &store,
            "speechcraft_route_intent",
            &json!({ "transcript": "set timer 2 minutes" }),
        );
        if route_res["handled_by"] != "local-timer" || route_res["success"] != true {
            return Err("speechcraft-mcp smoke failed: route intent tool (timer)".into());
        }
        engine.voice_bus.config.router_url = "http://127.0.0.1:9/api/voice/intent".to_string();
        let down = call_tool(
            &mut engine,
            &store,
            "speechcraft_route_intent",
            &json!({ "transcript": "robotcraft forward 10" }),
        );
        if down["success"] != false || down["handled_by"] != "unreachable" {
            return Err("speechcraft-mcp smoke failed: an unreachable bus was not reported".into());
        }
        let models = call_tool(&mut engine, &store, "speechcraft_models", &json!({}));
        if models["success"] != true {
            return Err("speechcraft-mcp smoke failed: models tool".into());
        }

        let synth = call_tool(
            &mut engine,
            &store,
            "speechcraft_synthesize",
            &json!({ "text": "Testing MCP synthesis", "play_audio": false }),
        );
        let synth_ok = synth
            .get("success")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !synth_ok {
            return Err("speechcraft-mcp smoke failed: synthesis tool".into());
        }

        let wav = call_tool(
            &mut engine,
            &store,
            "speechcraft_export_wav",
            &json!({ "text": "Mastered WAV broadcast test" }),
        );
        let wav_ok = wav
            .get("success")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if !wav_ok {
            return Err("speechcraft-mcp smoke failed: wav export tool".into());
        }

        // Three samples are not a voice: the tool must refuse, not "authenticate".
        let vp = call_tool(
            &mut engine,
            &store,
            "speechcraft_verify_voiceprint",
            &json!({ "profile_id": "nobody", "samples": [0.1, 0.1, 0.1] }),
        );
        if vp["success"] != false {
            return Err(
                "speechcraft-mcp smoke failed: voiceprint verify accepted 3 samples".into(),
            );
        }

        println!(
            "speechcraft-mcp smoke: OK (control port {}, {} MCP tools verified)",
            args.control, tools_len
        );
        return Ok(());
    }

    // Default or --mcp: run line-delimited stdio MCP server
    run_mcp_stdio(&mut engine, &store);
    Ok(())
}

#[cfg(test)]
mod bug098_negotiate_tests {
    use super::*;

    #[test]
    fn initialize_echoes_a_supported_client_version() {
        let p = |v: &str| serde_json::json!({ "protocolVersion": v });
        assert_eq!(negotiate_protocol(Some(&p("2024-11-05"))), "2024-11-05");
        assert_eq!(negotiate_protocol(Some(&p("2025-06-18"))), "2025-06-18");
        assert_eq!(negotiate_protocol(Some(&p("1999-01-01"))), PROTOCOL_VERSION);
        assert_eq!(negotiate_protocol(None), PROTOCOL_VERSION);
    }
}
