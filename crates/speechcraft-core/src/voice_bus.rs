//! SpeechCraft Fleet Voice Command Bus client.
//!
//! Sends a [`SpeechIntent`] to fleet-agent (`POST /api/voice/intent`, port 10996) and
//! reports what the bus really answered. When the bus is not reachable the result says
//! so; no reply is ever made up. Timers ("set timer 10 minutes") are kept locally.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

use crate::listen::{post_intent, spoken_reply, BusIntent};
use crate::models::{SpeechIntent, VoiceBusConfig};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

/// How long one bus request may take.
pub const BUS_TIMEOUT: Duration = Duration::from_secs(10);
/// A timer without a spoken duration.
const DEFAULT_TIMER_SECS: u64 = 300;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudibleTimer {
    pub timer_id: String,
    pub label: String,
    pub target_epoch_sec: u64,
    pub is_triggered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceBusRouteResult {
    /// True only when the bus (or the local timer) really handled it.
    pub success: bool,
    /// Who the transcript addressed, as parsed locally.
    pub receiver: String,
    /// What to say back: the bus reply in speech-mcp phrasing, or the failure.
    pub reply_spoken_text: String,
    pub error_msg: Option<String>,
    /// `bus` (fleet-agent answered), `local-timer`, or `unreachable`.
    pub handled_by: String,
    /// The bus reply as received; `Null` when it never answered.
    pub raw_reply: Value,
}

#[derive(Debug, Clone, Default)]
pub struct VoiceBusManager {
    pub config: VoiceBusConfig,
    pub routed_intents: Vec<SpeechIntent>,
    pub active_timers: Vec<AudibleTimer>,
    pub last_reply: Option<String>,
}

/// Names the receiver of a typed or transcribed command. A first word that is a known
/// fleet entity is the receiver and the rest is the command; anything else goes to `fritz`.
#[must_use]
pub fn extract_intent(transcript: &str, current_epoch: u64) -> SpeechIntent {
    let trimmed = transcript.trim();
    let (entity, command) = if let Some((ent, cmd)) = trimmed.split_once(' ') {
        let ent_lower = ent.to_lowercase();
        match ent_lower.as_str() {
            "fritz" | "codercraft" | "robotcraft" | "opencode" | "calibre" | "plexy" | "dreame"
            | "boomy" => (ent_lower, cmd.to_string()),
            _ => ("fritz".to_string(), trimmed.to_string()),
        }
    } else {
        ("fritz".to_string(), trimmed.to_string())
    };
    SpeechIntent {
        intent_id: format!("INTENT-{current_epoch}"),
        receiver_entity: entity,
        raw_transcript: trimmed.to_string(),
        action_command: command,
        // Typed or already transcribed text: there is no recogniser score to report.
        confidence: 1.0,
        timestamp_epoch: current_epoch,
    }
}

/// Waits `seconds`, then rings on this computer's speakers. The thread ends with the
/// process, so a timer only rings while the program that set it is still running.
pub fn ring_after(seconds: u64) {
    let _ = std::thread::Builder::new()
        .name("speechcraft-timer".to_string())
        .spawn(move || {
            std::thread::sleep(Duration::from_secs(seconds));
            let _ = speechcraft_dsp::player::ring();
        });
}

/// Seconds for a spoken timer: "set timer 10m", "timer 90 seconds", "timer 1 hour".
/// `None` when the command names no duration.
#[must_use]
pub fn parse_timer_seconds(cmd: &str) -> Option<u64> {
    let lower = cmd.to_lowercase();
    let mut digits = String::new();
    let mut rest = "";
    for (i, ch) in lower.char_indices() {
        if ch.is_ascii_digit() {
            digits.push(ch);
        } else if !digits.is_empty() {
            rest = &lower[i..];
            break;
        }
    }
    let n: u64 = digits.parse().ok()?;
    let unit = rest.trim_start();
    let factor = if unit.starts_with('h') {
        3600
    } else if unit.starts_with('s') {
        1
    } else {
        60
    };
    Some(n.saturating_mul(factor))
}

impl VoiceBusManager {
    #[must_use]
    pub fn new(config: VoiceBusConfig) -> Self {
        Self {
            config,
            routed_intents: Vec::new(),
            active_timers: Vec::new(),
            last_reply: None,
        }
    }

    /// Sends a speech intent to the fleet voice bus and waits for its answer
    /// (at most [`BUS_TIMEOUT`]). Timer commands are handled here.
    pub fn route_intent(&mut self, intent: SpeechIntent) -> VoiceBusRouteResult {
        let receiver = intent.receiver_entity.clone();
        let cmd = intent.action_command.clone();

        if cmd.starts_with("set timer") || cmd.starts_with("timer") {
            let secs = parse_timer_seconds(&cmd).unwrap_or(DEFAULT_TIMER_SECS);
            self.active_timers.push(AudibleTimer {
                timer_id: format!("T-{}", intent.timestamp_epoch),
                label: cmd.clone(),
                target_epoch_sec: intent.timestamp_epoch.saturating_add(secs),
                is_triggered: false,
            });
            let reply = if secs.is_multiple_of(60) {
                format!("Timer set for {} minutes.", secs / 60)
            } else {
                format!("Timer set for {secs} seconds.")
            };
            self.last_reply = Some(reply.clone());
            self.routed_intents.push(intent);
            return VoiceBusRouteResult {
                success: true,
                receiver,
                reply_spoken_text: reply,
                error_msg: None,
                handled_by: "local-timer".to_string(),
                raw_reply: Value::Null,
            };
        }

        let body = BusIntent {
            wake: "typed".to_string(),
            transcript: intent.raw_transcript.clone(),
            speaker: String::new(),
            timestamp: chrono::Utc::now().to_rfc3339(),
            source: "speechcraft".to_string(),
        };
        let raw = post_intent(&self.config.router_url, &body, BUS_TIMEOUT);
        let success = raw.get("success").and_then(Value::as_bool).unwrap_or(false);
        let error_msg = raw.get("error").and_then(Value::as_str).map(str::to_owned);
        let unreachable = error_msg
            .as_deref()
            .is_some_and(|e| e.starts_with("voice bus not reachable"));
        let reply = if unreachable {
            format!(
                "The voice bus at {} is not reachable; nothing was sent.",
                self.config.router_url
            )
        } else {
            spoken_reply(&raw)
        };
        self.last_reply = Some(reply.clone());
        self.routed_intents.push(intent);

        VoiceBusRouteResult {
            success,
            receiver,
            reply_spoken_text: reply,
            error_msg,
            handled_by: if unreachable { "unreachable" } else { "bus" }.to_string(),
            raw_reply: if unreachable { Value::Null } else { raw },
        }
    }

    /// Checks if any active audible timers have expired.
    pub fn check_timers(&mut self, current_epoch_sec: u64) -> Vec<String> {
        let mut announcements = Vec::new();
        for timer in &mut self.active_timers {
            if !timer.is_triggered && current_epoch_sec >= timer.target_epoch_sec {
                timer.is_triggered = true;
                announcements.push(format!("Timer done: {}", timer.label));
            }
        }
        announcements
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intent(receiver: &str, command: &str, transcript: &str) -> SpeechIntent {
        SpeechIntent {
            intent_id: "INT-1".to_string(),
            receiver_entity: receiver.to_string(),
            raw_transcript: transcript.to_string(),
            action_command: command.to_string(),
            confidence: 1.0,
            timestamp_epoch: 1000,
        }
    }

    #[test]
    fn the_first_word_names_the_receiver_only_when_it_is_a_fleet_entity() {
        let a = extract_intent("robotcraft rotate 90", 7);
        assert_eq!(a.receiver_entity, "robotcraft");
        assert_eq!(a.action_command, "rotate 90");
        let b = extract_intent("  what time is it ", 7);
        assert_eq!(b.receiver_entity, "fritz");
        assert_eq!(b.action_command, "what time is it");
        assert_eq!(extract_intent("status", 7).receiver_entity, "fritz");
    }

    #[test]
    fn an_unreachable_bus_is_reported_and_no_reply_is_invented() {
        let mut bus = VoiceBusManager::default();
        // Port 9 (discard) on loopback: nothing listens there.
        bus.config.router_url = "http://127.0.0.1:9/api/voice/intent".to_string();
        let res = bus.route_intent(intent("fritz", "gpu status", "fritz gpu status"));
        assert!(!res.success);
        assert_eq!(res.handled_by, "unreachable");
        assert!(res.error_msg.is_some());
        assert!(res.reply_spoken_text.contains("not reachable"));
        assert!(!res.reply_spoken_text.contains("executed"));
    }

    #[test]
    fn timers_use_the_spoken_duration() {
        assert_eq!(parse_timer_seconds("set timer 10m"), Some(600));
        assert_eq!(parse_timer_seconds("timer 90 seconds"), Some(90));
        assert_eq!(parse_timer_seconds("set timer for 2 hours"), Some(7200));
        assert_eq!(parse_timer_seconds("set timer 5"), Some(300));
        assert_eq!(parse_timer_seconds("set timer"), None);

        let mut bus = VoiceBusManager::default();
        let res = bus.route_intent(intent("fritz", "set timer 10m", "set timer 10m"));
        assert!(res.success);
        assert_eq!(res.handled_by, "local-timer");
        assert_eq!(bus.active_timers.len(), 1);
        assert!(bus.check_timers(1599).is_empty());
        let expired = bus.check_timers(1600);
        assert_eq!(expired.len(), 1);
        assert!(expired[0].contains("Timer done: set timer 10m"));
    }
}
