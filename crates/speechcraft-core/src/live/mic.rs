//! Which microphone a live session uses. Pure name matching; opening the
//! device is `audio::CpalAudio`'s job.
//!
//! Order: the app's `input_device`, then env `SPEECHCRAFT_LIVE_MIC`, then the
//! serve flag `--live-mic`. Each is a case-insensitive part of a device name.
//! With none set the default input is tried, then at most one device whose
//! name contains "Broadcast" (a noise-removal mic such as NVIDIA Broadcast
//! often holds the physical one). Loopback inputs are never picked by
//! themselves.

/// Env variable naming the live microphone (part of its name).
pub const MIC_ENV: &str = "SPEECHCRAFT_LIVE_MIC";

/// Inputs that record what the computer plays, not a person: picking one by
/// default would feed his own voice and the organ back to him.
const LOOPBACK: [&str; 7] = [
    "stereo mix",
    "stereomix",
    "cable",
    "what u hear",
    "loopback",
    "voicemeeter",
    "vb-audio",
];

/// True for loopback and virtual mixer inputs ("Stereo Mix", "CABLE Output",
/// "VoiceMeeter Output", ...), case ignored.
pub fn is_loopback(name: &str) -> bool {
    let n = name.to_lowercase();
    LOOPBACK.iter().any(|l| n.contains(l))
}

/// The first non-blank choice, in order: request, env, serve flag.
pub fn wanted(request: Option<&str>, env: Option<&str>, flag: Option<&str>) -> Option<String> {
    [request, env, flag]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|s| !s.is_empty())
        .map(str::to_owned)
}

/// The device the person asked for: an exact (case-insensitive) name first,
/// otherwise the first name containing `wanted`. An explicit choice may name
/// a loopback input; she asked for it.
pub fn find(names: &[String], wanted: &str) -> Option<String> {
    let w = wanted.trim().to_lowercase();
    if w.is_empty() {
        return None;
    }
    names
        .iter()
        .find(|n| n.to_lowercase() == w)
        .or_else(|| names.iter().find(|n| n.to_lowercase().contains(&w)))
        .cloned()
}

/// Devices to try when nothing was chosen, in order: the default input, then
/// one "Broadcast" input. Loopback inputs and names `skip` rejects (hung or
/// still opening) are left out.
pub fn auto_candidates(
    names: &[String],
    default: Option<&str>,
    skip: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let usable = |n: &str| !is_loopback(n) && !skip(n);
    let mut out = Vec::new();
    if let Some(d) = default.filter(|d| usable(d)) {
        out.push(d.to_owned());
    }
    if let Some(b) = names.iter().find(|n| {
        n.to_lowercase().contains("broadcast") && usable(n) && Some(n.as_str()) != default
    }) {
        out.push(b.clone());
    }
    out
}
