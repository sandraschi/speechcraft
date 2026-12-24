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
use speechcraft_core::{Command, SpeechCraftEngine, VocalProsody, APP_VERSION, CONTROL_PORT};
use std::io::{BufRead, Write};

use speechcraft_mcp::serve;

mod catalog;
mod llm_tools;
mod local_cli;

use catalog::tools_list;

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

fn models_tool() -> Value {
    let root = speechcraft_local::models::model_root();
    json!({
        "success": true,
        "model_root": root,
        "models": speechcraft_local::models::inventory(&root)
    })
}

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

    /// Speak this text now with Gemini 3.8 Flash TTS on this computer's speakers.
    #[arg(long)]
    say: Option<String>,

    /// Gemini voice for --say (Orus, Charon, Kore...; see speechcraft_voices).
    #[arg(long)]
    voice: Option<String>,

    /// Delivery for --say, e.g. "deep, slow, dignified bass voice". Not spoken.
    #[arg(long)]
    style: Option<String>,

    /// Read a Gemini API key from stdin and keep it in Windows Credential Manager
    /// (an empty line removes it).
    #[arg(long)]
    set_gemini_key: bool,

    /// Read a Fish Audio API key from stdin and keep it in Windows Credential
    /// Manager (an empty line removes it).
    #[arg(long)]
    set_fish_key: bool,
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
        "speechcraft_configure_wake" => {
            let keyword = args
                .get("keyword")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let sensitivity = args
                .get("sensitivity")
                .and_then(|v| v.as_f64())
                .map(|f| f as f32);
            let vad_threshold = args
                .get("vad_threshold")
                .and_then(|v| v.as_f64())
                .map(|f| f as f32);
            let wake_greeting = args
                .get("wake_greeting")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let sleep_keyword = args
                .get("sleep_keyword")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            engine.dispatch(
                Command::ConfigureWakeWord {
                    keyword,
                    vad_threshold,
                    sensitivity,
                    wake_greeting,
                    sleep_keyword,
                    listen_command_seconds: None,
                },
                store,
            )
        }
        "speechcraft_route_intent" => {
            let transcript = args
                .get("transcript")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            engine.dispatch(Command::RouteVoiceBus { transcript }, store)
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
            if samples.len() < 8_000 {
                return json!({
                    "success": false,
                    "error": format!("need at least 8000 samples (0.5 s at 16 kHz), got {}", samples.len())
                });
            }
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

/// `speechcraft-mcp live-try`: a short manual live conversation (Gemini Live
/// or Fish Audio Realtime1-Mini) on this computer's default microphone and
/// speaker. German test persona, no tools.
#[derive(Parser, Debug)]
#[command(name = "speechcraft-mcp live-try")]
struct LiveTryArgs {
    /// How long to run, in seconds.
    #[arg(long, default_value_t = 30)]
    seconds: u64,

    /// Service: gemini (Gemini 4 Live, default) or fish (Fish Audio
    /// Realtime1-Mini via the OpenAI Realtime protocol).
    #[arg(long, default_value = "gemini")]
    provider: String,

    /// Headphones: the microphone stays open while the model speaks. Without
    /// it (speaker mode) the microphone is gated while he speaks.
    #[arg(long)]
    headphones: bool,

    /// No microphone and no speaker: only checks that the connection and
    /// setup work (TLS, key, model), nothing is heard.
    #[arg(long)]
    no_audio: bool,

    /// Microphone (part of its name, case ignored); default SPEECHCRAFT_LIVE_MIC,
    /// then the automatic choice (default input, then a "Broadcast" input).
    #[arg(long)]
    mic: Option<String>,
}

fn live_try(a: &LiveTryArgs) -> Result<(), Box<dyn std::error::Error>> {
    use speechcraft_core::live::audio::{AudioIo, CpalAudio, NullAudio};
    use speechcraft_core::live::mic;
    use speechcraft_core::live::proto::{AudioMode, LiveProvider};
    use speechcraft_core::live::session::{manager, LiveStart};
    use std::time::{Duration, Instant};

    let provider = match a.provider.to_ascii_lowercase().as_str() {
        "gemini" => LiveProvider::Gemini,
        "fish" | "realtime-1-mini" => LiveProvider::Fish,
        other => return Err(format!("unknown provider {other}: use gemini or fish").into()),
    };

    let audio: Box<dyn AudioIo> = if a.no_audio {
        Box::new(NullAudio)
    } else {
        let env_mic = std::env::var(mic::MIC_ENV).ok();
        let wanted = mic::wanted(a.mic.as_deref(), env_mic.as_deref(), None);
        let audio = CpalAudio::open_with(wanted.as_deref()).map_err(|f| f.message)?;
        eprintln!("[live-try] microphone: {}", audio.input_device());
        Box::new(audio)
    };
    let start = LiveStart {
        app: "live-try".into(),
        system_instruction: "Du bist ein freundlicher Gespraechspartner fuer einen kurzen \
            Test. Sprich Deutsch, mit tiefer, ruhiger Stimme, in ein oder zwei kurzen Saetzen."
            .into(),
        voice: None,
        model: None,
        tools: Vec::new(),
        tool_port: 0,
        allowed_tools: Vec::new(),
        audio_mode: if a.headphones {
            AudioMode::Headphones
        } else {
            AudioMode::Speaker
        },
        provider,
        input_device: None,
        thinking_level: None,
        translation: None,
        endpoint: None,
        lease: None,
    };
    let m = manager();
    let id = m.start(start, audio).map_err(|e| e.to_string())?;
    eprintln!(
        "[live-try] session {id} on {} for {} s ({} mode); speak now",
        provider.label(),
        a.seconds,
        if a.headphones {
            "headphones"
        } else {
            "speaker"
        }
    );
    let end = Instant::now() + Duration::from_secs(a.seconds);
    let mut since = 0;
    let show = |since: &mut u64| {
        let (events, next) = m.events(*since);
        *since = next;
        for e in events {
            if e.kind == "transcript" && e.data["final"] != true {
                continue;
            }
            println!("[{}] {}", e.kind, e.data);
        }
    };
    while Instant::now() < end && m.status()["active"] == true {
        show(&mut since);
        std::thread::sleep(Duration::from_millis(100));
    }
    m.stop();
    show(&mut since);
    Ok(())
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
        let req = speechcraft_core::speak::SpeakRequest {
            text,
            voice: args.voice,
            style: args.style,
            model: None,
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
