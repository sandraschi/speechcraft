//! Session event log: transcript, state, tool, error and session events that
//! apps poll with `since`. Only the newest `EventLog::CAP` events are kept.
//! The log is emptied when a new session is reserved, but sequence numbers
//! keep counting, so a client that polls from the `since` of its start reply
//! never sees an earlier session's events.
//!
//! `data` per `kind`:
//!
//! - `session`: `{"event": "started", "session_id", "input_device"}` once audio
//!   and the Gemini connection are up (`input_device` is the microphone name,
//!   or null without one); `{"event": "resumed", "session_id", "reason"?}`
//!   after a reconnect (`reason: "no_handle"` when no resumption handle was
//!   known); `{"event": "ended", "session_id", "reason"}` with `reason` one of
//!   `stopped`, `app_gone` (control port gone or no poll within the lease),
//!   `connection_lost`, `mic`, `speaker`, `connect`, `no_key`.
//! - `state`: `{"state", "reason"?}` with `state` one of `listening`,
//!   `speaking`, `thinking`, `gated` (`reason`: `speaking` or `external`),
//!   `reconnecting`.
//! - `transcript`: `{"role": "user"|"model", "text", "final"}`; pieces with
//!   `final: false`, then the whole turn once with `final: true`.
//! - `tool`: `{"name", "command", "outcome"}` with `outcome` one of `done`,
//!   `denied`, `unknown`, `app_gone`.
//! - `error`: `{"message"}`, text meant for the user.

use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;

#[derive(Serialize, Clone, Debug)]
pub struct LiveEvent {
    pub seq: u64,
    pub kind: &'static str,
    pub data: Value,
}

#[derive(Debug, Default)]
pub struct EventLog {
    events: VecDeque<LiveEvent>,
    last_seq: u64,
}

impl EventLog {
    pub const CAP: usize = 2000;

    pub fn new() -> Self {
        Self::default()
    }

    /// Appends an event and returns its sequence number (the first is 1).
    pub fn push(&mut self, kind: &'static str, data: Value) -> u64 {
        self.last_seq += 1;
        if self.events.len() == Self::CAP {
            self.events.pop_front();
        }
        self.events.push_back(LiveEvent {
            seq: self.last_seq,
            kind,
            data,
        });
        self.last_seq
    }

    /// Drop every kept event; the sequence keeps counting from where it was.
    pub fn clear(&mut self) {
        self.events.clear();
    }

    /// The latest sequence number ever pushed (0 when nothing was pushed).
    pub fn last_seq(&self) -> u64 {
        self.last_seq
    }

    /// Events with a sequence number greater than `seq`, plus the latest
    /// sequence number ever pushed (0 when nothing was pushed).
    pub fn since(&self, seq: u64) -> (Vec<LiveEvent>, u64) {
        let events = self
            .events
            .iter()
            .filter(|e| e.seq > seq)
            .cloned()
            .collect();
        (events, self.last_seq)
    }
}
