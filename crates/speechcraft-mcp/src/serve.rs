//! The speak endpoints on 127.0.0.1:14132 (`speechcraft-mcp --serve`). Local only, JSON in and
//! out, one thread per request so `stop` can interrupt a voice that is speaking.
//!
//! - `GET  /api/v1/health`  version, key source (never the key), model
//! - `GET  /api/v1/voices`  the 30 Gemini voices with gender and character
//! - `POST /api/v1/speak`   `{text, voice?, style?, model?, wait?}` speaks on this computer
//! - `POST /api/v1/tts`     same body, returns `audio/wav` without playing
//! - `POST /api/v1/stop`    stops what is being said

use serde_json::{json, Value};
use speechcraft_core::speak::{self, SpeakRequest};
use speechcraft_core::APP_VERSION;
use std::io::Read;
use tiny_http::{Header, Method, Request, Response, Server};

const MAX_BODY: u64 = 256 * 1024;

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

fn read_speak(req: &mut Request) -> Result<SpeakRequest, String> {
    let mut body = String::new();
    req.as_reader()
        .take(MAX_BODY)
        .read_to_string(&mut body)
        .map_err(|e| format!("could not read the request: {e}"))?;
    serde_json::from_str(&body).map_err(|e| format!("body must be JSON {{\"text\": ...}}: {e}"))
}

/// Answer one request. Pure routing; the caller gives it its own thread.
pub fn handle(mut req: Request) {
    let path = req.url().split('?').next().unwrap_or("").to_owned();
    match (req.method().clone(), path.as_str()) {
        (Method::Get, "/api/v1/health" | "/health") => reply_json(
            req,
            200,
            &json!({
                "ok": true, "name": "speechcraft", "version": APP_VERSION,
                "model": speak::DEFAULT_MODEL, "key": speak::key_source(),
                "endpoints": ["/api/v1/speak", "/api/v1/tts", "/api/v1/stop", "/api/v1/voices"],
            }),
        ),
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

/// Serve until the process ends. Binds 127.0.0.1 only.
pub fn run(port: u16) -> Result<(), String> {
    let server = Server::http(("127.0.0.1", port)).map_err(|e| format!("port {port}: {e}"))?;
    eprintln!(
        "[speechcraft] speak endpoints on http://127.0.0.1:{port}/api/v1 (key: {})",
        speak::key_source()
    );
    for req in server.incoming_requests() {
        std::thread::spawn(move || handle(req));
    }
    Ok(())
}
