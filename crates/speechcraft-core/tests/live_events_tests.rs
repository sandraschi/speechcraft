use serde_json::json;
use speechcraft_core::live::events::EventLog;

#[test]
fn new_log_is_empty_and_since_zero_is_zero() {
    let log = EventLog::new();
    let (events, next) = log.since(0);
    assert!(events.is_empty());
    assert_eq!(next, 0);
}

#[test]
fn push_starts_at_one_and_since_zero_returns_all_in_order() {
    let mut log = EventLog::new();
    assert_eq!(log.push("state", json!({"state": "listening"})), 1);
    assert_eq!(
        log.push(
            "transcript",
            json!({"role": "user", "text": "hallo", "final": true})
        ),
        2
    );
    assert_eq!(
        log.push(
            "tool",
            json!({"name": "craft.status", "command": "craft.status", "outcome": "done"})
        ),
        3
    );
    let (events, next) = log.since(0);
    let seqs: Vec<u64> = events.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, vec![1, 2, 3]);
    let kinds: Vec<&str> = events.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, vec!["state", "transcript", "tool"]);
    assert_eq!(events[1].data["text"], "hallo");
    assert_eq!(next, 3);
}

#[test]
fn since_returns_only_newer_events() {
    let mut log = EventLog::new();
    log.push("session", json!({"event": "started"}));
    log.push("state", json!({"state": "listening"}));
    log.push("session", json!({"event": "ended"}));
    let (events, next) = log.since(1);
    let seqs: Vec<u64> = events.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, vec![2, 3]);
    assert_eq!(next, 3);
}

#[test]
fn since_last_is_empty_and_keeps_latest_seq() {
    let mut log = EventLog::new();
    log.push("session", json!({"event": "started"}));
    log.push("session", json!({"event": "ended"}));
    let (events, next) = log.since(2);
    assert!(events.is_empty());
    assert_eq!(next, 2);
}

#[test]
fn caps_at_cap_dropping_oldest_and_seqs_keep_increasing() {
    let mut log = EventLog::new();
    let total = EventLog::CAP + 10;
    for i in 0..total {
        log.push("transcript", json!({"i": i}));
    }
    let (events, next) = log.since(0);
    assert_eq!(events.len(), EventLog::CAP);
    assert_eq!(events[0].seq, 11);
    assert_eq!(events[EventLog::CAP - 1].seq, total as u64);
    assert_eq!(next, total as u64);
    assert!(events.windows(2).all(|w| w[0].seq < w[1].seq));
}

#[test]
fn clear_drops_events_but_keeps_counting() {
    let mut log = EventLog::new();
    log.push("session", json!({"event": "ended"}));
    let before = log.last_seq();
    log.clear();
    assert!(log.since(0).0.is_empty(), "old events must be gone");
    assert_eq!(log.since(0).1, before);
    let next = log.push("session", json!({"event": "started"}));
    assert!(next > before, "sequence must keep counting after clear");
}
