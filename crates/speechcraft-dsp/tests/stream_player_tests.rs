use speechcraft_dsp::stream_player::PlayQueue;

fn ramp(n: usize) -> Vec<i16> {
    (1..=n).map(|i| (i as i16) * 10).collect()
}

#[test]
fn queued_ms_counts_frames_at_output_rate() {
    let mut q = PlayQueue::new(48_000, 2);
    q.push(&vec![1000i16; 2400]);
    assert_eq!(q.queued_ms(), 100);
}

#[test]
fn fill_drains_then_writes_silence() {
    let mut q = PlayQueue::new(48_000, 2);
    q.push(&vec![16384i16; 2400]);
    let mut out = vec![1.0f32; 9600];
    q.fill(&mut out);
    // 2400 samples at 24 kHz are 4800 frames at 48 kHz, stereo: 9600 floats, all drained.
    assert!(out.iter().take(9000).all(|s| (s - 0.5).abs() < 1e-6));
    assert_eq!(q.queued_ms(), 0);
    let mut more = vec![1.0f32; 100];
    q.fill(&mut more);
    assert!(more.iter().all(|s| *s == 0.0));
}

#[test]
fn partial_drain_then_silence_in_same_buffer() {
    let mut q = PlayQueue::new(48_000, 2);
    q.push(&vec![16384i16; 1200]);
    let mut out = vec![1.0f32; 9600];
    q.fill(&mut out);
    assert!(out[..4800].iter().all(|s| (s - 0.5).abs() < 1e-3));
    assert!(out[4800..].iter().all(|s| *s == 0.0));
}

#[test]
fn flush_empties_at_once() {
    let mut q = PlayQueue::new(48_000, 2);
    q.push(&vec![1000i16; 2400]);
    q.flush();
    assert_eq!(q.queued_ms(), 0);
    let mut out = vec![1.0f32; 64];
    q.fill(&mut out);
    assert!(out.iter().all(|s| *s == 0.0));
}

#[test]
fn push_during_fill_keeps_order() {
    let mut q = PlayQueue::new(24_000, 1);
    q.push(&ramp(100));
    let mut first = vec![0.0f32; 40];
    q.fill(&mut first);
    q.push(&ramp(100));
    let mut rest = vec![0.0f32; 160];
    q.fill(&mut rest);
    let all: Vec<f32> = first.into_iter().chain(rest).collect();
    // First batch ascends 10..1000 (60 left after 40), then the second restarts at 10.
    assert!((all[0] - 10.0 / 32768.0).abs() < 1e-9);
    assert!((all[39] - 400.0 / 32768.0).abs() < 1e-9);
    assert!((all[40] - 410.0 / 32768.0).abs() < 1e-9);
    assert!((all[99] - 1000.0 / 32768.0).abs() < 1e-9);
    assert!((all[100] - 10.0 / 32768.0).abs() < 1e-9);
    assert!(all[200..].iter().all(|s| *s == 0.0));
}
