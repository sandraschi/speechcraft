//! Audio input and output for live sessions. The session talks to an
//! `AudioIo`; `CpalAudio` is the real one (chosen microphone, default
//! speaker), tests use a silent fake.

use super::mic;
use speechcraft_dsp::capture::AudioCaptureManager;
use speechcraft_dsp::stream_player::StreamPlayer;
use speechcraft_dsp::AudioRingBuffer;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::{self, JoinHandle};

/// Samples in one 100 ms microphone chunk at 16 kHz.
pub const MIC_CHUNK: usize = 1600;
/// How long to wait for a microphone to open by default. The first open after
/// boot can spend several seconds in WASAPI `IAudioClient::Initialize` while
/// the audio stack starts (measured about 8 s on Windows 11 build 29716);
/// later opens take under 100 ms.
const MIC_OPEN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);
/// After an open times out, that microphone is skipped for this long, then
/// tried again. A late open that succeeds clears the mark at once.
const MIC_HUNG_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(120);
/// Env override in seconds (1..=60), for slow devices or a service starting at boot.
pub const MIC_OPEN_TIMEOUT_ENV: &str = "SPEECHCRAFT_MIC_OPEN_TIMEOUT_S";

fn mic_open_timeout() -> std::time::Duration {
    std::env::var(MIC_OPEN_TIMEOUT_ENV)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|s| (1..=60).contains(s))
        .map_or(MIC_OPEN_TIMEOUT, std::time::Duration::from_secs)
}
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
    /// A device that stopped working mid-session (unplugged, driver error);
    /// the session ends with its reason. `None` while all is well.
    fn failed(&self) -> Option<AudioFailure> {
        None
    }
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

/// Why audio could not be opened: `reason` is the session end reason
/// (`mic` or `speaker`), `message` the German text for the user.
#[derive(Clone, Debug)]
pub struct AudioFailure {
    pub reason: &'static str,
    pub message: String,
}

/// Microphones whose open timed out recently (with the time of the timeout)
/// and those with an open still in flight: neither is opened again until the
/// cooldown passes or the opening thread reports back.
struct MicBook {
    hung: HashMap<String, std::time::Instant>,
    opening: HashSet<String>,
}

fn mic_book() -> MutexGuard<'static, MicBook> {
    static BOOK: OnceLock<Mutex<MicBook>> = OnceLock::new();
    BOOK.get_or_init(|| {
        Mutex::new(MicBook {
            hung: HashMap::new(),
            opening: HashSet::new(),
        })
    })
    .lock()
    .unwrap_or_else(|p| p.into_inner())
}

/// True while a timeout entry is newer than `MIC_HUNG_COOLDOWN`.
fn hung_recently(hung: Option<&std::time::Instant>, now: std::time::Instant) -> bool {
    hung.is_some_and(|t| now.saturating_duration_since(*t) < MIC_HUNG_COOLDOWN)
}

fn unusable(name: &str) -> bool {
    let b = mic_book();
    hung_recently(b.hung.get(name), std::time::Instant::now()) || b.opening.contains(name)
}

/// A running capture: dropping `stop` ends it.
struct Capture {
    ring: Arc<Mutex<AudioRingBuffer>>,
    /// Set when the input stream fails (device unplugged, driver error).
    failed: Arc<AtomicBool>,
    stop: mpsc::Sender<()>,
    thread: JoinHandle<()>,
}

enum MicError {
    Hung,
    Failed(String),
}

/// Open one input device by its exact name, waiting at most `MIC_OPEN_TIMEOUT`.
fn open_mic(name: &str) -> Result<Capture, MicError> {
    {
        let mut b = mic_book();
        if hung_recently(b.hung.get(name), std::time::Instant::now()) || b.opening.contains(name) {
            return Err(MicError::Hung);
        }
        b.hung.remove(name);
        b.opening.insert(name.to_owned());
    }
    let ring = Arc::new(Mutex::new(AudioRingBuffer::new(RING_CAPACITY)));
    let (ready_tx, ready_rx) = mpsc::channel::<Result<Arc<AtomicBool>, String>>();
    let (stop_tx, stop_rx) = mpsc::channel::<()>();
    let cap_ring = Arc::clone(&ring);
    let dev = name.to_owned();
    // The cpal input stream is not Send everywhere, so it lives on its
    // own thread until `stop` is dropped.
    let spawned = thread::Builder::new()
        .name("speechcraft-live-mic".into())
        .spawn(move || {
            let mut mgr = AudioCaptureManager::new();
            let failed = mgr.failure_flag();
            let r = mgr.start_capture(Some(&dev), cap_ring);
            {
                let mut b = mic_book();
                b.opening.remove(&dev);
                // The device answered after the deadline: it is warm now, so
                // the next session may open it at once instead of waiting out
                // the cooldown.
                if r.is_ok() {
                    b.hung.remove(&dev);
                }
            }
            match r {
                Ok(_) => {
                    let _ = ready_tx.send(Ok(failed));
                    let _ = stop_rx.recv();
                    mgr.stop_capture();
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e.to_string()));
                }
            }
        });
    let thread = match spawned {
        Ok(t) => t,
        Err(e) => {
            mic_book().opening.remove(name);
            return Err(MicError::Failed(format!("Mikrofon-Thread: {e}")));
        }
    };
    // Opening a stuck input device can block inside the driver; do not hang
    // the session start with it. On timeout `stop` is dropped, so the capture
    // thread ends itself if the device ever answers.
    match ready_rx.recv_timeout(mic_open_timeout()) {
        Ok(Ok(failed)) => Ok(Capture {
            ring,
            failed,
            stop: stop_tx,
            thread,
        }),
        Ok(Err(e)) => Err(MicError::Failed(e)),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            mic_book()
                .hung
                .insert(name.to_owned(), std::time::Instant::now());
            Err(MicError::Hung)
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err(MicError::Failed("Mikrofon-Thread beendet".into()))
        }
    }
}

const CHOOSE_HINT: &str = "Mikrofon w\u{e4}hlen: SPEECHCRAFT_LIVE_MIC=<Teil des Namens> (oder speechcraft-mcp --serve --live-mic <Name>)";

fn mic_failure(message: String) -> AudioFailure {
    AudioFailure {
        reason: "mic",
        message,
    }
}

fn not_opening(name: &str, err: &MicError) -> String {
    match err {
        MicError::Hung => {
            format!("Mikrofon {name} \u{f6}ffnet nicht (von anderer App belegt?). {CHOOSE_HINT}")
        }
        MicError::Failed(e) => {
            format!("Mikrofon {name} \u{f6}ffnet nicht: {e}. {CHOOSE_HINT}")
        }
    }
}

/// Pick and open the microphone: `wanted` (part of a name) if given,
/// otherwise the default input, then one "Broadcast" input.
fn open_chosen_mic(wanted: Option<&str>) -> Result<(Capture, String), AudioFailure> {
    let devices = AudioCaptureManager::new().list_input_devices();
    let names: Vec<String> = devices.iter().map(|d| d.name.clone()).collect();
    let listed = if names.is_empty() {
        "keine".to_string()
    } else {
        names.join(", ")
    };
    if let Some(w) = wanted {
        let Some(name) = mic::find(&names, w) else {
            return Err(mic_failure(format!(
                "Kein Mikrofon passt zu \"{w}\". Vorhanden: {listed}. {CHOOSE_HINT}"
            )));
        };
        return open_mic(&name)
            .map(|c| (c, name.clone()))
            .map_err(|e| mic_failure(not_opening(&name, &e)));
    }
    let default = devices
        .iter()
        .find(|d| d.is_default)
        .map(|d| d.name.as_str());
    let candidates = mic::auto_candidates(&names, default, &unusable);
    let mut last =
        format!("Kein brauchbares Mikrofon gefunden. Vorhanden: {listed}. {CHOOSE_HINT}");
    for name in candidates {
        match open_mic(&name) {
            Ok(c) => return Ok((c, name)),
            Err(e) => last = not_opening(&name, &e),
        }
    }
    Err(mic_failure(last))
}

fn to_pcm16(s: f32) -> i16 {
    // Clamped to [-1, 1] first, so the product always fits in i16.
    (s.clamp(-1.0, 1.0) * 32767.0) as i16
}

/// The chosen microphone (captured, downmixed and resampled to 16 kHz by
/// `AudioCaptureManager`) and the default speaker (`StreamPlayer`). Dropping
/// it releases both devices.
pub struct CpalAudio {
    ring: Arc<Mutex<AudioRingBuffer>>,
    read_total: usize,
    pending: VecDeque<i16>,
    player: StreamPlayer,
    mic_failed: Arc<AtomicBool>,
    stop: Option<mpsc::Sender<()>>,
    capture: Option<JoinHandle<()>>,
    input_device: String,
}

impl CpalAudio {
    /// Open the default speaker and the automatically chosen microphone.
    pub fn open() -> Result<CpalAudio, String> {
        Self::open_with(None).map_err(|f| f.message)
    }

    /// Open the default speaker and the microphone `wanted` names (part of a
    /// device name, case ignored); `None` picks one as `mic` describes.
    pub fn open_with(wanted: Option<&str>) -> Result<CpalAudio, AudioFailure> {
        let player = StreamPlayer::open().map_err(|e| AudioFailure {
            reason: "speaker",
            message: format!("Lautsprecher \u{f6}ffnet nicht: {e}"),
        })?;
        let (cap, input_device) = open_chosen_mic(wanted)?;
        let read_total = lock(&cap.ring).total_written();
        Ok(Self {
            ring: cap.ring,
            read_total,
            pending: VecDeque::new(),
            player,
            mic_failed: cap.failed,
            stop: Some(cap.stop),
            capture: Some(cap.thread),
            input_device,
        })
    }

    /// Name of the microphone in use.
    pub fn input_device(&self) -> &str {
        &self.input_device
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

    fn failed(&self) -> Option<AudioFailure> {
        if self.mic_failed.load(Ordering::Relaxed) {
            return Some(AudioFailure {
                reason: "mic",
                message: format!("Mikrofon getrennt ({})", self.input_device),
            });
        }
        if self.player.failed() {
            return Some(AudioFailure {
                reason: "speaker",
                message: "Lautsprecher getrennt".into(),
            });
        }
        None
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn a_recent_timeout_is_skipped_and_an_old_one_is_forgotten() {
        let now = Instant::now();
        assert!(hung_recently(Some(&now), now));
        let old = now - (MIC_HUNG_COOLDOWN + Duration::from_secs(1));
        assert!(!hung_recently(Some(&old), now));
        assert!(!hung_recently(None, now));
    }

    #[test]
    fn a_timeout_inside_the_cooldown_still_skips() {
        let now = Instant::now();
        let recent = now - (MIC_HUNG_COOLDOWN - Duration::from_secs(1));
        assert!(hung_recently(Some(&recent), now));
    }
}
