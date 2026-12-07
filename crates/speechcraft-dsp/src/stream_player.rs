//! Streaming speaker output for live speech. Model audio arrives as small 24 kHz 16-bit mono
//! chunks; `PlayQueue` holds them (resampled to the device) and `StreamPlayer` plays the queue
//! on the default output device. `flush` drops everything queued so an interruption is instant.
//!
//! Chunks are resampled one by one with `player::resample_linear`, so tiny seams can occur at
//! chunk boundaries. That is acceptable for speech.

use crate::player::resample_linear;
use crate::SynthError;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

const SOURCE_RATE: u32 = 24_000;

/// Device-free queue of interleaved f32 output samples.
#[derive(Debug)]
pub struct PlayQueue {
    out_rate: u32,
    channels: usize,
    samples: VecDeque<f32>,
}

impl PlayQueue {
    #[must_use]
    pub fn new(out_rate: u32, channels: usize) -> Self {
        Self {
            out_rate,
            channels: channels.max(1),
            samples: VecDeque::new(),
        }
    }

    /// Append 24 kHz mono 16-bit PCM, resampled to the output rate and channel count.
    pub fn push(&mut self, pcm24k: &[i16]) {
        let mono: Vec<f32> = pcm24k.iter().map(|&s| f32::from(s) / 32768.0).collect();
        self.samples.extend(resample_linear(
            &mono,
            SOURCE_RATE,
            self.out_rate,
            self.channels,
        ));
    }

    /// Fill `out` from the queue; whatever the queue cannot supply is silence.
    pub fn fill(&mut self, out: &mut [f32]) {
        for slot in out.iter_mut() {
            *slot = self.samples.pop_front().unwrap_or(0.0);
        }
    }

    /// Drop everything queued.
    pub fn flush(&mut self) {
        self.samples.clear();
    }

    /// Frames (not interleaved samples) still queued, in milliseconds at the output rate.
    #[must_use]
    pub fn queued_ms(&self) -> u64 {
        let frames = (self.samples.len() / self.channels) as u64;
        frames * 1000 / u64::from(self.out_rate.max(1))
    }
}

fn lock(q: &Mutex<PlayQueue>) -> MutexGuard<'_, PlayQueue> {
    q.lock().unwrap_or_else(|p| p.into_inner())
}

/// Plays a shared `PlayQueue` on the default output device. The cpal stream lives on its own
/// thread (a `Stream` is not `Send` on every platform), so `StreamPlayer` itself is `Send`.
pub struct StreamPlayer {
    queue: Arc<Mutex<PlayQueue>>,
    /// Set by the stream's error callback (device unplugged, driver error).
    failed: Arc<AtomicBool>,
    shutdown: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl StreamPlayer {
    /// Open the default output device with its default config and start playing the queue.
    pub fn open() -> Result<Self, SynthError> {
        let failed = Arc::new(AtomicBool::new(false));
        let cb_failed = Arc::clone(&failed);
        let (ready_tx, ready_rx) = mpsc::channel::<Result<Arc<Mutex<PlayQueue>>, SynthError>>();
        let (shutdown_tx, shutdown_rx) = mpsc::channel::<()>();
        let thread = std::thread::Builder::new()
            .name("speechcraft-stream-player".into())
            .spawn(move || {
                let built = Self::build_stream(cb_failed);
                match built {
                    Ok((stream, queue)) => {
                        let _ = ready_tx.send(Ok(queue));
                        // Hold the stream until the player is dropped.
                        let _ = shutdown_rx.recv();
                        drop(stream);
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| SynthError::DeviceUnavailable(e.to_string()))?;
        let queue = ready_rx
            .recv()
            .map_err(|_| SynthError::DeviceUnavailable("player thread ended".into()))??;
        Ok(Self {
            queue,
            failed,
            shutdown: Some(shutdown_tx),
            thread: Some(thread),
        })
    }

    fn build_stream(
        failed: Arc<AtomicBool>,
    ) -> Result<(cpal::Stream, Arc<Mutex<PlayQueue>>), SynthError> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| SynthError::DeviceUnavailable("no default output device".into()))?;
        let default_config = device
            .default_output_config()
            .map_err(|e| SynthError::ConfigError(e.to_string()))?;
        let channels = usize::from(default_config.channels());
        let rate = default_config.sample_rate().0;
        let config: cpal::StreamConfig = default_config.into();
        let queue = Arc::new(Mutex::new(PlayQueue::new(rate, channels)));
        let cb_queue = Arc::clone(&queue);
        let stream = device
            .build_output_stream(
                &config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    lock(&cb_queue).fill(data);
                },
                move |err| {
                    failed.store(true, Ordering::Relaxed);
                    eprintln!("[speechcraft] stream playback error: {err}");
                },
                None,
            )
            .map_err(|e| SynthError::BuildStreamError(e.to_string()))?;
        stream
            .play()
            .map_err(|e| SynthError::PlayStreamError(e.to_string()))?;
        Ok((stream, queue))
    }

    pub fn push(&self, pcm24k: &[i16]) {
        lock(&self.queue).push(pcm24k);
    }

    pub fn flush(&self) {
        lock(&self.queue).flush();
    }

    #[must_use]
    pub fn queued_ms(&self) -> u64 {
        lock(&self.queue).queued_ms()
    }

    /// True once the output stream reported an error (device unplugged,
    /// driver error); playback has stopped then.
    #[must_use]
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }
}

impl Drop for StreamPlayer {
    fn drop(&mut self) {
        drop(self.shutdown.take());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
