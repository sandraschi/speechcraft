//! Blocking playback of mono PCM at any sample rate on the chosen output device (see `output`), with a stop
//! flag that ends it early. Used for real speech (Gemini TTS) rather than the test synth.

use crate::SynthError;
use cpal::traits::{DeviceTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What happened to one playback.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayReport {
    pub seconds_played: f32,
    pub seconds_total: f32,
    pub stopped_early: bool,
}

/// Linear-interpolating resample of mono speech to the device rate, copied to every channel.
pub fn resample_linear(mono: &[f32], src_rate: u32, dst_rate: u32, channels: usize) -> Vec<f32> {
    if mono.is_empty() || src_rate == 0 || dst_rate == 0 || channels == 0 {
        return Vec::new();
    }
    let step = f64::from(src_rate) / f64::from(dst_rate);
    // Integer arithmetic: a float division can land a hair below a whole frame count.
    let frames = (mono.len() as u64 * u64::from(dst_rate) / u64::from(src_rate)) as usize;
    let mut out = Vec::with_capacity(frames * channels);
    for f in 0..frames {
        let pos = f as f64 * step;
        let i = pos.floor() as usize;
        let frac = (pos - i as f64) as f32;
        let a = mono.get(i).copied().unwrap_or(0.0);
        let b = mono.get(i + 1).copied().unwrap_or(a);
        let s = a + (b - a) * frac;
        for _ in 0..channels {
            out.push(s);
        }
    }
    out
}

/// Play `samples` (mono, `source_rate` Hz) and return when they have been heard or `stop` was
/// set. Clears nothing: the caller owns `stop`.
pub fn play_blocking(
    samples: &[f32],
    source_rate: u32,
    stop: &AtomicBool,
) -> Result<PlayReport, SynthError> {
    let total = samples.len() as f32 / source_rate.max(1) as f32;
    let (device, _fell_back) = crate::output::output_device()
        .ok_or_else(|| SynthError::DeviceUnavailable("no output device".into()))?;
    let default_config = device
        .default_output_config()
        .map_err(|e| SynthError::ConfigError(e.to_string()))?;
    let channels = usize::from(default_config.channels());
    let target_rate = default_config.sample_rate().0;
    let config: cpal::StreamConfig = default_config.into();
    let buffer = Arc::new(resample_linear(samples, source_rate, target_rate, channels));
    let cursor = Arc::new(AtomicUsize::new(0));
    let (b, c) = (Arc::clone(&buffer), Arc::clone(&cursor));
    let stream = device
        .build_output_stream(
            &config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let start = c.load(Ordering::Relaxed);
                for (i, out) in data.iter_mut().enumerate() {
                    *out = b.get(start + i).copied().unwrap_or(0.0);
                }
                c.store(start + data.len(), Ordering::Relaxed);
            },
            |err| eprintln!("[speechcraft] playback error: {err}"),
            None,
        )
        .map_err(|e| SynthError::BuildStreamError(e.to_string()))?;
    stream
        .play()
        .map_err(|e| SynthError::PlayStreamError(e.to_string()))?;
    let started = Instant::now();
    // Allow for device latency beyond the buffer itself.
    let deadline = Duration::from_secs_f32(total + 2.0);
    let mut stopped_early = false;
    loop {
        if stop.load(Ordering::SeqCst) {
            stopped_early = true;
            break;
        }
        if cursor.load(Ordering::Relaxed) >= buffer.len() || started.elapsed() > deadline {
            // Let the device drain what it has already been given.
            std::thread::sleep(Duration::from_millis(120));
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    drop(stream);
    let played = (cursor.load(Ordering::Relaxed).min(buffer.len()) as f32)
        / (target_rate.max(1) as f32 * channels.max(1) as f32);
    Ok(PlayReport {
        seconds_played: played.min(total),
        seconds_total: total,
        stopped_early,
    })
}

/// Three short beeps, the sound of a timer that is due. Mono, 24 kHz.
#[must_use]
pub fn ring_samples() -> Vec<f32> {
    const RATE: u32 = 24_000;
    let beep = (RATE as f32 * 0.18) as usize;
    let gap = (RATE as f32 * 0.12) as usize;
    let mut out = Vec::with_capacity(3 * (beep + gap));
    for _ in 0..3 {
        for i in 0..beep {
            // A short fade at both ends so the beep does not click.
            let edge = (i.min(beep - 1 - i) as f32 / (RATE as f32 * 0.01)).min(1.0);
            let t = i as f32 / RATE as f32;
            out.push(0.3 * edge * (2.0 * std::f32::consts::PI * 880.0 * t).sin());
        }
        out.extend(std::iter::repeat_n(0.0, gap));
    }
    out
}

/// Plays [`ring_samples`] on the chosen output device and returns when it has been heard.
pub fn ring() -> Result<PlayReport, SynthError> {
    play_blocking(&ring_samples(), 24_000, &AtomicBool::new(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_is_three_beeps_that_start_and_end_silent() {
        let r = ring_samples();
        assert_eq!(r.len(), 3 * (4320 + 2880));
        assert!(r[0].abs() < 1e-6 && r[4319].abs() < 0.01);
        assert!(r[4320..7200].iter().all(|s| *s == 0.0));
        let peak = r.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.25 && peak <= 0.3);
    }

    #[test]
    fn resampling_keeps_duration_and_interpolates() {
        let src: Vec<f32> = (0..24_000).map(|i| i as f32 / 24_000.0).collect();
        let out = resample_linear(&src, 24_000, 48_000, 2);
        assert_eq!(out.len(), 48_000 * 2);
        // Frame 1 at 48 kHz lies halfway between source samples 0 and 1.
        assert!((out[2] - 0.5 / 24_000.0).abs() < 1e-7);
        assert_eq!(out[2], out[3]);
        assert!(resample_linear(&[], 24_000, 48_000, 2).is_empty());
        assert_eq!(resample_linear(&src, 24_000, 44_100, 1).len(), 44_100);
    }
}
