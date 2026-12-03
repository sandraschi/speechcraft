//! Audio input and output for live sessions. The session talks to an
//! `AudioIo`; `CpalAudio` is the real one (default microphone and speaker),
//! tests use a silent fake.

use speechcraft_dsp::capture::AudioCaptureManager;
use speechcraft_dsp::stream_player::StreamPlayer;
use speechcraft_dsp::AudioRingBuffer;
use std::collections::VecDeque;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};

/// Samples in one 100 ms microphone chunk at 16 kHz.
pub const MIC_CHUNK: usize = 1600;
/// How long to wait for the microphone to open.
const MIC_OPEN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);
/// Two seconds of 16 kHz capture.
const RING_CAPACITY: usize = 32_000;
/// Never hold more than two seconds of unsent microphone audio.
const MAX_PENDING: usize = MIC_CHUNK * 20;

/// What a live session needs from the sound hardware.
pub trait AudioIo: Send {
    /// The next 100 ms of microphone audio (1600 samples, 16-bit PCM, 16 kHz
    /// mono), or `None` when no full chunk is ready yet.
    fn mic_chunk(&mut self) -> Option<Vec<i16>>;
    /// Queue model audio (16-bit PCM, 24 kHz mono) for playback.
    fn play(&mut self, pcm24k: &[i16]);
    /// Drop everything queued for playback.
    fn flush(&mut self);
    /// Milliseconds of playback still queued.
    fn queued_ms(&self) -> u64;
}

/// Audio with no devices: silent microphone, playback discarded. For tests
/// and debug builds that must never open real hardware.
pub struct NullAudio;

impl AudioIo for NullAudio {
    fn mic_chunk(&mut self) -> Option<Vec<i16>> {
        None
    }
    fn play(&mut self, _pcm24k: &[i16]) {}
    fn flush(&mut self) {}
    fn queued_ms(&self) -> u64 {
        0
    }
}

fn lock(ring: &Mutex<AudioRingBuffer>) -> MutexGuard<'_, AudioRingBuffer> {
    ring.lock().unwrap_or_else(|p| p.into_inner())
}

fn to_pcm16(s: f32) -> i16 {
    // Clamped to [-1, 1] first, so the product always fits in i16.
    (s.clamp(-1.0, 1.0) * 32767.0) as i16
}

/// Default microphone (captured, downmixed and resampled to 16 kHz by
/// `AudioCaptureManager`) and default speaker (`StreamPlayer`). Dropping it
/// releases both devices.
pub struct CpalAudio {
    ring: Arc<Mutex<AudioRingBuffer>>,
    read_total: usize,
    pending: VecDeque<i16>,
    player: StreamPlayer,
    stop: Option<mpsc::Sender<()>>,
    capture: Option<JoinHandle<()>>,
}

impl CpalAudio {
    /// Open the default speaker and microphone.
    pub fn open() -> Result<CpalAudio, String> {
        let player = StreamPlayer::open().map_err(|e| format!("speaker: {e}"))?;
        let ring = Arc::new(Mutex::new(AudioRingBuffer::new(RING_CAPACITY)));
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();
        let cap_ring = Arc::clone(&ring);
        // The cpal input stream is not Send everywhere, so it lives on its
        // own thread until `stop` is dropped.
        let capture = thread::Builder::new()
            .name("speechcraft-live-mic".into())
            .spawn(move || {
                let mut mgr = AudioCaptureManager::new();
                match mgr.start_capture(None, cap_ring) {
                    Ok(_) => {
                        let _ = ready_tx.send(Ok(()));
                        let _ = stop_rx.recv();
                        mgr.stop_capture();
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("microphone: {e}")));
                    }
                }
            })
            .map_err(|e| format!("microphone thread: {e}"))?;
        // Opening a stuck input device can block inside the driver; do not
        // hang the caller (an HTTP request) with it. On timeout `stop` is
        // dropped, so the capture thread ends itself if the device ever answers.
        ready_rx
            .recv_timeout(MIC_OPEN_TIMEOUT)
            .map_err(|e| match e {
                mpsc::RecvTimeoutError::Timeout => format!(
                    "microphone did not open within {} s (another app holding it?)",
                    MIC_OPEN_TIMEOUT.as_secs()
                ),
                mpsc::RecvTimeoutError::Disconnected => "microphone thread ended".to_string(),
            })??;
        let read_total = lock(&ring).total_written();
        Ok(Self {
            ring,
            read_total,
            pending: VecDeque::new(),
            player,
            stop: Some(stop_tx),
            capture: Some(capture),
        })
    }
}

impl AudioIo for CpalAudio {
    fn mic_chunk(&mut self) -> Option<Vec<i16>> {
        let fresh = {
            let ring = lock(&self.ring);
            let total = ring.total_written();
            let n = total.saturating_sub(self.read_total);
            self.read_total = total;
            ring.read_recent(n)
        };
        self.pending.extend(fresh.into_iter().map(to_pcm16));
        if self.pending.len() > MAX_PENDING {
            let excess = self.pending.len() - MAX_PENDING;
            self.pending.drain(..excess);
        }
        if self.pending.len() >= MIC_CHUNK {
            Some(self.pending.drain(..MIC_CHUNK).collect())
        } else {
            None
        }
    }

    fn play(&mut self, pcm24k: &[i16]) {
        self.player.push(pcm24k);
    }

    fn flush(&mut self) {
        self.player.flush();
    }

    fn queued_ms(&self) -> u64 {
        self.player.queued_ms()
    }
}

impl Drop for CpalAudio {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(t) = self.capture.take() {
            let _ = t.join();
        }
    }
}
