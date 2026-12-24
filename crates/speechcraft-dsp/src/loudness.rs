//! Programme loudness after ITU-R BS.1770-4 / EBU R128, mono.
//!
//! K-weighting (high shelf + high pass, coefficients derived for the actual
//! sample rate as libebur128 does), 400 ms blocks with 75% overlap, the absolute
//! gate at -70 LUFS and the relative gate 10 LU below the ungated mean.
//! This replaces the earlier "RMS minus 0.691" figure that was labelled LUFS.
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]

use std::f64::consts::PI;

/// Reported for silence and for clips too short to measure.
pub const SILENCE_LUFS: f32 = -70.0;
const ABSOLUTE_GATE_LUFS: f64 = -70.0;
const RELATIVE_GATE_LU: f64 = -10.0;

#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}

impl Biquad {
    fn run(&self, input: &[f64]) -> Vec<f64> {
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        input
            .iter()
            .map(|&x| {
                let y = self.b[0] * x + self.b[1] * x1 + self.b[2] * x2
                    - self.a[0] * y1
                    - self.a[1] * y2;
                x2 = x1;
                x1 = x;
                y2 = y1;
                y1 = y;
                y
            })
            .collect()
    }
}

/// The two K-weighting stages for `rate` Hz.
fn k_weighting(rate: f64) -> (Biquad, Biquad) {
    // Stage 1: high shelf, about +4 dB above 1.5 kHz (the head).
    let f0 = 1_681.974_450_955_533;
    let gain_db = 3.999_843_853_973_347;
    let q = 0.707_175_236_955_419_6;
    let k = (PI * f0 / rate).tan();
    let vh = 10f64.powf(gain_db / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b: [
            (vh + vb * k / q + k * k) / a0,
            2.0 * (k * k - vh) / a0,
            (vh - vb * k / q + k * k) / a0,
        ],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
    };
    // Stage 2: high pass at 38 Hz (RLB curve).
    let f0 = 38.135_470_876_024_44;
    let q = 0.500_327_037_323_877_3;
    let k = (PI * f0 / rate).tan();
    let a0 = 1.0 + k / q + k * k;
    let highpass = Biquad {
        b: [1.0, -2.0, 1.0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
    };
    (shelf, highpass)
}

fn to_lufs(mean_square: f64) -> f64 {
    -0.691 + 10.0 * mean_square.log10()
}

/// Mean square of every 400 ms block (75% overlap) of the K-weighted signal.
fn block_powers(samples: &[f32], rate: u32) -> Vec<f64> {
    if rate == 0 {
        return Vec::new();
    }
    let block = (f64::from(rate) * 0.4) as usize;
    let step = (block / 4).max(1);
    if block == 0 || samples.len() < block {
        return Vec::new();
    }
    let (shelf, highpass) = k_weighting(f64::from(rate));
    let input: Vec<f64> = samples.iter().map(|&s| f64::from(s)).collect();
    let weighted = highpass.run(&shelf.run(&input));
    let mut out = Vec::with_capacity(weighted.len() / step);
    let mut start = 0;
    while start + block <= weighted.len() {
        let sum: f64 = weighted[start..start + block].iter().map(|v| v * v).sum();
        out.push(sum / block as f64);
        start += step;
    }
    out
}

fn gated_loudness(powers: &[f64]) -> f32 {
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let above_absolute: Vec<f64> = powers
        .iter()
        .copied()
        .filter(|&p| p > 0.0 && to_lufs(p) > ABSOLUTE_GATE_LUFS)
        .collect();
    if above_absolute.is_empty() {
        return SILENCE_LUFS;
    }
    let relative_gate = to_lufs(mean(&above_absolute)) + RELATIVE_GATE_LU;
    let gated: Vec<f64> = above_absolute
        .iter()
        .copied()
        .filter(|&p| to_lufs(p) > relative_gate)
        .collect();
    if gated.is_empty() {
        return SILENCE_LUFS;
    }
    (to_lufs(mean(&gated)) as f32).max(SILENCE_LUFS)
}

/// Integrated (programme) loudness in LUFS. Needs at least 400 ms of audio;
/// shorter clips and silence report [`SILENCE_LUFS`].
#[must_use]
pub fn integrated_lufs(samples: &[f32], rate: u32) -> f32 {
    gated_loudness(&block_powers(samples, rate))
}

/// Loudness of the last 400 ms (momentary) in LUFS, ungated.
#[must_use]
pub fn momentary_lufs(samples: &[f32], rate: u32) -> f32 {
    let block = (f64::from(rate) * 0.4) as usize;
    if block == 0 || samples.len() < block {
        return SILENCE_LUFS;
    }
    block_powers(&samples[samples.len() - block..], rate)
        .first()
        .filter(|&&p| p > 0.0)
        .map_or(SILENCE_LUFS, |&p| (to_lufs(p) as f32).max(SILENCE_LUFS))
}

/// Highest sample magnitude in dBFS (sample peak, not oversampled true peak).
#[must_use]
pub fn sample_peak_db(samples: &[f32]) -> f32 {
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    if peak > 1e-7 {
        20.0 * peak.log10()
    } else {
        SILENCE_LUFS
    }
}

/// Taps on each side of the interpolation point for [`true_peak_db`].
const TP_HALF: usize = 12;

/// True peak in dBTP: the highest magnitude of the signal between the samples as well as
/// on them, estimated by 4x oversampling with a Hann-windowed sinc (ITU-R BS.1770-4
/// Annex 2 asks for at least 4x). A converter or a resampler reconstructs those in-between
/// values, so a clip whose samples all stay under the ceiling can still overshoot it.
#[must_use]
pub fn true_peak_db(samples: &[f32]) -> f32 {
    // One coefficient set per fractional offset 1/4, 2/4, 3/4. Offset 0 is the samples.
    let mut phases = [[0.0f32; 2 * TP_HALF]; 3];
    for (p, taps) in phases.iter_mut().enumerate() {
        let frac = (p as f32 + 1.0) / 4.0;
        for (k, tap) in taps.iter_mut().enumerate() {
            // Tap k sits at sample offset (k - TP_HALF + 1) from the left neighbour.
            let x = (k as f32 - TP_HALF as f32 + 1.0) - frac;
            let sinc = if x.abs() < 1e-6 {
                1.0
            } else {
                (std::f32::consts::PI * x).sin() / (std::f32::consts::PI * x)
            };
            let w = 0.5 + 0.5 * (std::f32::consts::PI * x / TP_HALF as f32).cos();
            *tap = sinc * w;
        }
    }
    let mut peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let n = samples.len() as isize;
    for i in 0..n {
        for taps in &phases {
            let mut acc = 0.0f32;
            for (k, tap) in taps.iter().enumerate() {
                let j = i + k as isize - TP_HALF as isize + 1;
                if j >= 0 && j < n {
                    acc += samples[j as usize] * tap;
                }
            }
            peak = peak.max(acc.abs());
        }
    }
    if peak > 1e-7 {
        20.0 * peak.log10()
    } else {
        SILENCE_LUFS
    }
}

/// What [`normalize`] did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Normalized {
    pub before_lufs: f32,
    pub after_lufs: f32,
    pub gain_db: f32,
    /// Sample peak after the gain, dBFS.
    pub peak_db: f32,
    /// True peak after the gain, dBTP (see [`true_peak_db`]).
    pub true_peak_db: f32,
    /// The gain was held back so the true peak stays under the ceiling; the target was not reached.
    pub peak_limited: bool,
}

/// Scales `samples` to `target_lufs` with one gain for the whole clip, never
/// lifting the true peak above `ceiling_db` (dBTP). No compression: when the
/// ceiling stops the gain, the result is quieter than the target and says so.
pub fn normalize(samples: &mut [f32], rate: u32, target_lufs: f32, ceiling_db: f32) -> Normalized {
    let before = integrated_lufs(samples, rate);
    let peak_before = sample_peak_db(samples);
    let true_before = true_peak_db(samples);
    if before <= SILENCE_LUFS {
        return Normalized {
            before_lufs: before,
            after_lufs: before,
            gain_db: 0.0,
            peak_db: peak_before,
            true_peak_db: true_before,
            peak_limited: false,
        };
    }
    let wanted = target_lufs - before;
    let headroom = ceiling_db - true_before;
    let gain_db = wanted.min(headroom);
    let gain = 10f32.powf(gain_db / 20.0);
    for s in samples.iter_mut() {
        *s *= gain;
    }
    Normalized {
        before_lufs: before,
        after_lufs: integrated_lufs(samples, rate),
        gain_db,
        peak_db: sample_peak_db(samples),
        true_peak_db: true_before + gain_db,
        peak_limited: wanted > headroom + 1e-3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, amplitude: f32, rate: u32, seconds: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .map(|i| amplitude * (2.0 * std::f32::consts::PI * freq * i as f32 / rate as f32).sin())
            .collect()
    }

    #[test]
    fn true_peak_finds_what_lies_between_the_samples() {
        // A sine at a quarter of the sample rate, sampled 45 degrees off its crests:
        // every sample is 0.707, the wave itself reaches 1.0.
        let rate = 48_000u32;
        let off_crest: Vec<f32> = (0..4800)
            .map(|i| {
                (2.0 * std::f32::consts::PI * 12_000.0 * i as f32 / rate as f32
                    + std::f32::consts::FRAC_PI_4)
                    .sin()
            })
            .collect();
        assert!((sample_peak_db(&off_crest) + 3.01).abs() < 0.05);
        let tp = true_peak_db(&off_crest);
        assert!(tp.abs() < 0.3, "true peak {tp} dBTP, expected about 0");
        // A slow sine has its crests on the samples: both readings agree.
        let slow = sine(100.0, 0.5, rate, 0.5);
        assert!((true_peak_db(&slow) - sample_peak_db(&slow)).abs() < 0.05);
        assert_eq!(true_peak_db(&[]), SILENCE_LUFS);
    }

    #[test]
    fn normalize_holds_the_true_peak_under_the_ceiling() {
        let rate = 48_000u32;
        let mut clip: Vec<f32> = (0..rate as usize * 2)
            .map(|i| {
                0.05 * (2.0 * std::f32::consts::PI * 12_000.0 * i as f32 / rate as f32
                    + std::f32::consts::FRAC_PI_4)
                    .sin()
            })
            .collect();
        let n = normalize(&mut clip, rate, 0.0, -1.0);
        assert!(n.peak_limited);
        assert!(true_peak_db(&clip) <= -0.9, "{}", true_peak_db(&clip));
        assert!((n.true_peak_db - true_peak_db(&clip)).abs() < 0.05);
        // The sample peak alone would have allowed about 3 dB more.
        assert!(n.peak_db < -3.5, "{}", n.peak_db);
    }

    #[test]
    fn full_scale_1k_sine_is_minus_3_lufs() {
        // BS.1770 reference: a 0 dBFS 997 Hz sine in one channel reads -3.01 LKFS.
        for rate in [16_000, 24_000, 48_000] {
            let l = integrated_lufs(&sine(997.0, 1.0, rate, 3.0), rate);
            assert!((l + 3.01).abs() < 0.15, "{rate} Hz: {l}");
        }
    }

    #[test]
    fn level_changes_track_one_to_one() {
        let loud = integrated_lufs(&sine(997.0, 0.5, 24_000, 2.0), 24_000);
        let quiet = integrated_lufs(&sine(997.0, 0.05, 24_000, 2.0), 24_000);
        assert!((loud - quiet - 20.0).abs() < 0.05, "{loud} vs {quiet}");
    }

    #[test]
    fn low_rumble_is_weighted_down() {
        let rumble = integrated_lufs(&sine(30.0, 0.5, 48_000, 3.0), 48_000);
        let voice = integrated_lufs(&sine(997.0, 0.5, 48_000, 3.0), 48_000);
        assert!(rumble < voice - 5.0, "{rumble} vs {voice}");
    }

    #[test]
    fn pauses_do_not_drag_the_programme_loudness_down() {
        let rate = 24_000;
        let mut clip = sine(997.0, 0.25, rate, 2.0);
        let speech_only = integrated_lufs(&clip, rate);
        clip.extend(std::iter::repeat_n(0.0, rate as usize * 4));
        let with_pause = integrated_lufs(&clip, rate);
        // Ungated, four seconds of silence after two of tone would cost 4.8 dB. Gated,
        // only the three blocks that straddle the edge count (about 0.35 dB).
        assert!(
            (speech_only - with_pause).abs() < 0.5,
            "{speech_only} vs {with_pause}"
        );
    }

    #[test]
    fn silence_and_short_clips_report_the_floor() {
        assert_eq!(integrated_lufs(&[], 16_000), SILENCE_LUFS);
        assert_eq!(integrated_lufs(&vec![0.0; 48_000], 16_000), SILENCE_LUFS);
        assert_eq!(
            integrated_lufs(&sine(997.0, 0.5, 16_000, 0.1), 16_000),
            SILENCE_LUFS
        );
        assert_eq!(integrated_lufs(&[0.1; 100], 0), SILENCE_LUFS);
    }

    #[test]
    fn normalize_reaches_the_target_or_says_why_not() {
        let rate = 24_000;
        let mut clip = sine(997.0, 0.05, rate, 2.0);
        let n = normalize(&mut clip, rate, -16.0, -1.0);
        assert!((n.after_lufs + 16.0).abs() < 0.1, "{n:?}");
        assert!(!n.peak_limited);

        // A target this sine cannot reach without clipping.
        let mut hot = sine(997.0, 0.05, rate, 2.0);
        let n = normalize(&mut hot, rate, -1.0, -1.0);
        assert!(n.peak_limited);
        assert!(n.peak_db <= -0.99, "{n:?}");
        assert!(n.after_lufs < -1.0);
    }
}
