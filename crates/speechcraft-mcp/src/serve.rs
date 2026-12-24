//! The speak endpoints on 127.0.0.1:14132 (`speechcraft-mcp --serve`). Local only, JSON in and
//! out, one thread per request so `stop` can interrupt a voice that is speaking.
//!
//! - `GET  /api/v1/health`  version, key source (never the key), model, and what works now:
//!   speech engine, models, audio devices, listener, `ok` + `problems` (`?deep=true` also
//!   probes the voice bus router); see `speechcraft_core::health`
//! - `GET  /api/v1/voices`  the 30 Gemini voices with gender and character
//! - `POST /api/v1/speak`   `{text, voice?, style?, model?, wait?}` speaks on this computer
//! - `POST /api/v1/tts`     same body, returns `audio/wav` without playing
//! - `POST /api/v1/stop`    stops what is being said
//!
//! Live voice sessions (Gemini Live or Fish Audio Realtime1-Mini via
//! `provider: "fish"`, one at a time; OrganCraft is the first client):
//!
//! - `POST /api/v1/live/start`   `LiveStart` JSON (`provider` optional, default `gemini`); answers at once with 202 `{success, session_id, since}`
//!   and then opens audio and connects; the events from `since` on show `session started` or
//!   `error` + `session ended`. 409 `{success, error, owner}` when a session runs, 400 bad body,
//!   503 no key. Microphone: `input_device` in the body, else env `SPEECHCRAFT_LIVE_MIC`, else
//!   `--live-mic`, else automatic (see `live::mic`). A session ends (`app_gone`) when neither
//!   events nor status were polled for 15 s.
//! - `POST /api/v1/live/stop`    always 200; signals the session and waits up to 1.5 s for it to end,
//!   never longer (the worker may be in a reconnect; it ends by itself shortly after)
//! - `POST /api/v1/live/update`  `LiveUpdate` JSON; 200, or 409 when there is no session
//! - `POST /api/v1/live/context` `LiveContextUpdate` JSON `{text, role?, turn_complete?}`; 200, 400, or 409
//! - `POST /api/v1/live/video`   raw `image/jpeg` body or JSON `{"jpeg_base64": "..."}` (up to 2 MB); 200, 400, or 409
//! - `POST /api/v1/live/talk`    `{"down": bool}` hold-to-talk
//! - `POST /api/v1/live/gate`    `{"external_sound": bool}` the app's own sound is playing
//! - `GET  /api/v1/live/events?since=N`  `{events, next, status}`
//! - `GET  /api/v1/live/status`  the status object

use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use speechcraft_core::live::audio::{AudioFailure, CpalAudio, NullAudio};
use speechcraft_core::live::mic;
use speechcraft_core::live::session::{
    manager, LiveContextUpdate, LiveStart, LiveUpdate, OpenedAudio, StartError,
};
use speechcraft_core::speak::{self, SpeakRequest};
use std::io::Read;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tiny_http::{Header, Method, Request, Response, Server};

const MAX_BODY: u64 = 256 * 1024;
const MAX_VIDEO_BODY: u64 = 2 * 1024 * 1024;

fn header(name: &str, value: &str) -> Option<Header> {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).ok()
}

fn reply_json(req: Request, status: u16, v: &Value) {
    let mut r = Response::from_string(v.to_string()).with_status_code(status);
    if let Some(h) = header("Content-Type", "application/json") {
        r = r.with_header(h);
    }
    let _ = req.respond(r);
}

fn read_body(req: &mut Request) -> Result<String, String> {
    let mut body = String::new();
    req.as_reader()
        .take(MAX_BODY)
        .read_to_string(&mut body)
        .map_err(|e| format!("could not read the request: {e}"))?;
    Ok(body)
}

fn read_json<T: DeserializeOwned>(req: &mut Request) -> Result<T, String> {
    let body = read_body(req)?;
    serde_json::from_str(&body).map_err(|e| format!("bad request body: {e}"))
}

/// Debug builds only: `SPEECHCRAFT_LIVE_ENDPOINT` points sessions at a fake
/// server; release builds never read it.
#[cfg(debug_assertions)]
fn debug_endpoint() -> Option<String> {
    std::env::var("SPEECHCRAFT_LIVE_ENDPOINT")
        .ok()
        .filter(|s| !s.is_empty())
}

#[cfg(not(debug_assertions))]
fn debug_endpoint() -> Option<String> {
    None
}

/// How long a session may go without a poll of events or status.
const LEASE: Duration = Duration::from_secs(15);

/// The lease; debug builds read `SPEECHCRAFT_LIVE_LEASE_MS` (tests).
#[cfg(debug_assertions)]
fn lease() -> Duration {
    std::env::var("SPEECHCRAFT_LIVE_LEASE_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map_or(LEASE, Duration::from_millis)
}

#[cfg(not(debug_assertions))]
fn lease() -> Duration {
    LEASE
}

static LIVE_MIC: OnceLock<String> = OnceLock::new();

/// The `--live-mic` serve flag: the microphone to use when neither the
/// request nor `SPEECHCRAFT_LIVE_MIC` names one.
pub fn set_live_mic(name: &str) {
    let _ = LIVE_MIC.set(name.to_owned());
}

/// Real devices, or (with the debug endpoint override) a device-free audio so
/// tests never open hardware.
fn open_audio(debug: bool, wanted: Option<&str>) -> Result<OpenedAudio, AudioFailure> {
    if debug {
        return Ok(OpenedAudio {
            io: Box::new(NullAudio),
            input_device: None,
        });
    }
    let audio = CpalAudio::open_with(wanted)?;
    let name = audio.input_device().to_owned();
    Ok(OpenedAudio {
        io: Box::new(audio),
        input_device: Some(name),
    })
}

fn busy_reply(req: Request, owner: &str) {
    reply_json(
        req,
        409,
        &json!({
            "success": false,
            "error": format!("a live session is already running for {owner}"),
            "owner": owner,
        }),
    );
}

fn live_start(mut req: Request) {
    let mut start: LiveStart = match read_json(&mut req) {
        Ok(s) => s,
        Err(e) => return reply_json(req, 400, &json!({ "success": false, "error": e })),
    };
    let debug = debug_endpoint();
    let is_debug = debug.is_some();
    if debug.is_some() {
        start.endpoint = debug;
    }
    start.lease = Some(lease());
    let env_mic = std::env::var(mic::MIC_ENV).ok();
    let wanted = mic::wanted(
        start.input_device.as_deref(),
        env_mic.as_deref(),
        LIVE_MIC.get().map(String::as_str),
    );
    let m = manager();
    let reserved = match m.reserve(start) {
        Ok(r) => r,
        Err(StartError::Busy { owner }) => return busy_reply(req, &owner),
        Err(e) => {
            return reply_json(
                req,
                503,
                &json!({ "success": false, "error": e.to_string() }),
            )
        }
    };
    reply_json(
        req,
        202,
        &json!({ "success": true, "session_id": reserved.session_id, "since": reserved.since }),
    );
    // The request has its own thread; the caller already has its answer.
    let audio = open_audio(is_debug, wanted.as_deref());
    if let Err(e) = m.launch(reserved, audio) {
        eprintln!("[speechcraft] live session did not start: {e}");
    }
}

/// Signal the session to end and wait briefly for it to let go of the
/// devices. A worker stuck in a reconnect can take longer than the HTTP
/// caller should wait, so this never waits more than 1.5 s; the worker ends
/// by itself and `status` shows `active: false` once it has.
fn live_stop(req: Request) {
    let m = manager();
    m.request_stop();
    let deadline = Instant::now() + Duration::from_millis(1500);
    while m.status()["active"] == true && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(25));
    }
    let stopped = m.status()["active"] != true;
    reply_json(req, 200, &json!({ "success": true, "stopped": stopped }));
}

fn live_update(mut req: Request) {
    let u: LiveUpdate = match read_json(&mut req) {
        Ok(u) => u,
        Err(e) => return reply_json(req, 400, &json!({ "success": false, "error": e })),
    };
    match manager().update(u) {
        Ok(()) => reply_json(req, 200, &json!({ "success": true })),
        Err(e) => reply_json(req, 409, &json!({ "success": false, "error": e })),
    }
}

fn live_context(mut req: Request) {
    let u: LiveContextUpdate = match read_json(&mut req) {
        Ok(u) => u,
        Err(e) => return reply_json(req, 400, &json!({ "success": false, "error": e })),
    };
    match manager().send_context_update(u) {
        Ok(()) => reply_json(req, 200, &json!({ "success": true })),
        Err(e) if e == "no live session" => {
            reply_json(req, 409, &json!({ "success": false, "error": e }))
        }
        Err(e) => reply_json(req, 400, &json!({ "success": false, "error": e })),
    }
}

fn live_video(mut req: Request) {
    let is_jpeg = req.headers().iter().any(|h| {
        h.field.equiv("Content-Type") && h.value.as_str().to_lowercase().starts_with("image/jpeg")
    });
    let res = if is_jpeg {
        let mut bytes = Vec::new();
        match req.as_reader().take(MAX_VIDEO_BODY).read_to_end(&mut bytes) {
            Ok(_) => manager().send_video_frame(bytes),
            Err(e) => Err(format!("could not read jpeg body: {e}")),
        }
    } else {
        let mut body = String::new();
        match req
            .as_reader()
            .take(MAX_VIDEO_BODY)
            .read_to_string(&mut body)
        {
            Ok(_) => match serde_json::from_str::<Value>(&body) {
                Ok(v) => match v["jpeg_base64"].as_str() {
                    Some(b64) => manager().send_video_frame_base64(b64),
                    None => {
                        Err("body must be JSON {\"jpeg_base64\": \"...\"} or image/jpeg".into())
                    }
                },
                Err(e) => Err(format!("bad request body: {e}")),
            },
            Err(e) => Err(format!("could not read the request: {e}")),
        }
    };
    match res {
        Ok(()) => reply_json(req, 200, &json!({ "success": true })),
        Err(e) if e == "no live session" => {
            reply_json(req, 409, &json!({ "success": false, "error": e }))
        }
        Err(e) => reply_json(req, 400, &json!({ "success": false, "error": e })),
    }
}

fn live_flag(mut req: Request, field: &str, apply: fn(bool)) {
    let v: Value = match read_json(&mut req) {
        Ok(v) => v,
        Err(e) => return reply_json(req, 400, &json!({ "success": false, "error": e })),
    };
    match v[field].as_bool() {
        Some(b) => {
            apply(b);
            reply_json(req, 200, &json!({ "success": true }));
        }
        None => reply_json(
            req,
            400,
            &json!({ "success": false, "error": format!("body must be {{\"{field}\": true|false}}") }),
        ),
    }
}

fn live_events(req: Request) {
    let since = req
        .url()
        .split_once('?')
        .map(|(_, q)| q)
        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("since=")))
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let m = manager();
    m.touch();
    let (events, next) = m.events(since);
    reply_json(
        req,
        200,
        &json!({ "events": events, "next": next, "status": m.status() }),
    );
}

fn read_speak(req: &mut Request) -> Result<SpeakRequest, String> {
    let body = read_body(req)?;
    serde_json::from_str(&body).map_err(|e| format!("body must be JSON {{\"text\": ...}}: {e}"))
}

/// Answer one request. Pure routing; the caller gives it its own thread.
pub fn handle(mut req: Request) {
    let path = req.url().split('?').next().unwrap_or("").to_owned();
    match (req.method().clone(), path.as_str()) {
        (Method::Get, "/api/v1/health" | "/health") => {
            // Always 200 while the service answers; `ok` and `problems` say what works.
            // `model` and `key` stay at the top level for clients written before 0.3.1.
            let deep = req.url().contains("deep=true");
            let mut report = speechcraft_core::health::report(deep);
            report["model"] = json!(speak::DEFAULT_MODEL);
            report["key"] = json!(speak::key_source());
            report["endpoints"] = json!([
                "/api/v1/speak",
                "/api/v1/tts",
                "/api/v1/stop",
                "/api/v1/voices",
                "/api/v1/live/start",
                "/api/v1/live/stop",
                "/api/v1/live/update",
                "/api/v1/live/context",
                "/api/v1/live/video",
                "/api/v1/live/talk",
                "/api/v1/live/gate",
                "/api/v1/live/events",
                "/api/v1/live/status",
            ]);
            reply_json(req, 200, &report);
        }
        (Method::Post, "/api/v1/live/start") => live_start(req),
        (Method::Post, "/api/v1/live/stop") => live_stop(req),
        (Method::Post, "/api/v1/live/update") => live_update(req),
        (Method::Post, "/api/v1/live/context") => live_context(req),
        (Method::Post, "/api/v1/live/video") => live_video(req),
        (Method::Post, "/api/v1/live/talk") => live_flag(req, "down", |b| manager().talk(b)),
        (Method::Post, "/api/v1/live/gate") => {
            live_flag(req, "external_sound", |b| manager().gate(b));
        }
        (Method::Get, "/api/v1/live/events") => live_events(req),
        (Method::Get, "/api/v1/live/status") => {
            manager().touch();
            reply_json(req, 200, &manager().status());
        }
        (Method::Get, "/api/v1/voices") => reply_json(req, 200, &speak::voices_json()),
        (Method::Post, "/api/v1/stop") => {
            speak::speaker().stop();
            reply_json(req, 200, &json!({ "success": true, "stopped": true }));
        }
        (Method::Post, "/api/v1/speak") => {
            let parsed = read_speak(&mut req);
            // Default: answer once it has been spoken. `?wait=false` answers at once.
            let wait = !req.url().contains("wait=false");
            match parsed {
                Err(e) => reply_json(req, 400, &json!({ "success": false, "error": e })),
                Ok(sr) if wait => match speak::speaker().say(&sr) {
                    Ok(v) => reply_json(req, 200, &v),
                    Err(e) => reply_json(req, 502, &json!({ "success": false, "error": e })),
                },
                Ok(sr) => match speak::synthesize(&sr) {
                    Err(e) => reply_json(req, 502, &json!({ "success": false, "error": e })),
                    Ok(speech) => {
                        let seconds = speech.seconds();
                        let voice = speech.voice.clone();
                        std::thread::spawn(move || {
                            if let Err(e) = speak::speaker().play(&speech) {
                                eprintln!("[speechcraft] playback failed: {e}");
                            }
                        });
                        reply_json(
                            req,
                            200,
                            &json!({ "success": true, "voice": voice, "seconds": seconds, "playing": true }),
                        );
                    }
                },
            }
        }
        (Method::Post, "/api/v1/tts") => {
            match read_speak(&mut req).and_then(|sr| speak::synthesize(&sr)) {
                Err(e) => reply_json(req, 502, &json!({ "success": false, "error": e })),
                Ok(speech) => {
                    let mut r = Response::from_data(speech.wav);
                    for h in [
                        header("Content-Type", "audio/wav"),
                        header("X-Voice", &speech.voice),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        r = r.with_header(h);
                    }
                    let _ = req.respond(r);
                }
            }
        }
        (m, p) => reply_json(
            req,
            404,
            &json!({ "success": false, "error": format!("no route {m} {p}") }),
        ),
    }
}

/// Bind 127.0.0.1:`port` (0 picks a free port) and serve on a background
/// thread, one thread per request. Returns the bound port.
pub fn serve_on(port: u16) -> Result<u16, String> {
    let server = Server::http(("127.0.0.1", port)).map_err(|e| format!("port {port}: {e}"))?;
    let bound = server
        .server_addr()
        .to_ip()
        .map(|a| a.port())
        .ok_or_else(|| "listener has no IP address".to_string())?;
    std::thread::Builder::new()
        .name("speechcraft-http".into())
        .spawn(move || {
            for req in server.incoming_requests() {
                std::thread::spawn(move || handle(req));
            }
        })
        .map_err(|e| format!("http thread: {e}"))?;
    Ok(bound)
}

/// Serve until the process ends. Binds 127.0.0.1 only.
pub fn run(port: u16) -> Result<(), String> {
    speak::apply_saved_settings();
    let bound = serve_on(port)?;
    eprintln!(
        "[speechcraft] speak endpoints on http://127.0.0.1:{bound}/api/v1 (key: {})",
        speak::key_source()
    );
    loop {
        std::thread::park();
    }
}
