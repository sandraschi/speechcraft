//! Session event log: transcript, state, tool, error and session events that
//! apps poll with `since`. Only the newest `EventLog::CAP` events are kept.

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
