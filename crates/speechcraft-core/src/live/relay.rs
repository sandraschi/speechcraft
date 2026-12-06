//! Relay a model tool call to an app's local control port.
//!
//! Protocol (one connection per call): request line
//! `{"command": "...", "params": {...}}\n`, reply line
//! `{"ok": true, "result": ...}` or `{"ok": false, "error": "..."}`.

use super::proto::{LiveTool, ToolCall};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

/// Reply text for a tool call that the current mode does not allow.
pub const DENIED: &str = "In diesem Modus nicht erlaubt";
/// Default time to wait for the app's reply.
pub const RELAY_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// What happened to a tool call, so the session can react.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayOutcome {
    /// The app answered (result or error).
    Done,
    /// Refused: tool not allowed in the current mode; app not contacted.
    Denied,
    /// Refused: no such tool; app not contacted.
    Unknown,
    /// The app refused the connection or dropped it before replying.
    AppGone,
}

enum RelayErr {
    Gone(String),
    Failed(String),
}

impl RelayErr {
    fn into_message(self) -> String {
        match self {
            RelayErr::Gone(m) | RelayErr::Failed(m) => m,
        }
    }
}

/// A timeout or a reply that is not UTF-8 is a failed call (the app is still
/// there); anything else on the socket means the app went away.
fn io_failure(e: &std::io::Error, timeout: Duration) -> RelayErr {
    match e.kind() {
        ErrorKind::WouldBlock | ErrorKind::TimedOut => {
            RelayErr::Failed(format!("app timed out after {} ms", timeout.as_millis()))
        }
        ErrorKind::InvalidData => RelayErr::Failed(format!("bad reply from app: {e}")),
        _ => RelayErr::Gone(format!("app connection lost: {e}")),
    }
}

fn relay_inner(
    port: u16,
    command: &str,
    params: &Value,
    timeout: Duration,
) -> Result<Value, RelayErr> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)
        .map_err(|e| RelayErr::Gone(format!("app not reachable: {e}")))?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| RelayErr::Failed(format!("socket setup failed: {e}")))?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| RelayErr::Failed(format!("socket setup failed: {e}")))?;
    let mut line = json!({"command": command, "params": params}).to_string();
    line.push('\n');
    stream
        .write_all(line.as_bytes())
        .and_then(|()| stream.flush())
        .map_err(|e| io_failure(&e, timeout))?;
    let mut reply = String::new();
    match BufReader::new(stream).read_line(&mut reply) {
        Ok(0) => return Err(RelayErr::Gone("app closed the connection".into())),
        Ok(_) => {}
        Err(e) => return Err(io_failure(&e, timeout)),
    }
    let v: Value = serde_json::from_str(reply.trim())
        .map_err(|e| RelayErr::Failed(format!("bad reply from app: {e}")))?;
    if v.get("ok").and_then(Value::as_bool) == Some(true) {
        Ok(v.get("result").cloned().unwrap_or(Value::Null))
    } else {
        let msg = v
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("app reported an error");
        Err(RelayErr::Failed(msg.to_string()))
    }
}

/// Send one command to the app on `127.0.0.1:port` and return its result.
pub fn relay_call(
    port: u16,
    command: &str,
    params: &Value,
    timeout: Duration,
) -> Result<Value, String> {
    relay_inner(port, command, params, timeout).map_err(RelayErr::into_message)
}

/// Answer a model tool call. Returns the `response` object for
/// `tool_response_message` (`{"result": ...}` or `{"error": "..."}`) and an outcome.
/// A timeout (reading or writing) or a reply that is not UTF-8 is an error
/// response with outcome `Done`.
pub fn answer_tool_call(
    call: &ToolCall,
    tools: &[LiveTool],
    allowed: &HashSet<String>,
    port: u16,
    timeout: Duration,
) -> (Value, RelayOutcome) {
    let Some(tool) = tools.iter().find(|t| t.name == call.name) else {
        return (
            json!({"error": format!("unknown tool: {}", call.name)}),
            RelayOutcome::Unknown,
        );
    };
    if !allowed.contains(&call.name) {
        return (json!({"error": DENIED}), RelayOutcome::Denied);
    }
    match relay_inner(port, &tool.command, &call.args, timeout) {
        Ok(result) => (json!({"result": result}), RelayOutcome::Done),
        Err(RelayErr::Gone(m)) => (json!({"error": m}), RelayOutcome::AppGone),
        Err(RelayErr::Failed(m)) => (json!({"error": m}), RelayOutcome::Done),
    }
}
