//! Which output device sound is played on.
//!
//! One process-wide choice, by device name. Every player in this crate (speech, the live
//! stream, test tones) asks [`output_device`] instead of taking the host default, so the
//! speaker picked in Settings is the one that is used. A name that is no longer present
//! falls back to the default output.

use cpal::traits::{DeviceTrait, HostTrait};
use std::sync::{Mutex, PoisonError};

static PREFERRED: Mutex<Option<String>> = Mutex::new(None);

/// Sets the output device by name. `None`, or an empty name, means the system default.
pub fn set_preferred_output(name: Option<String>) {
    let name = name.filter(|n| !n.trim().is_empty());
    *PREFERRED.lock().unwrap_or_else(PoisonError::into_inner) = name;
}

/// The name set with [`set_preferred_output`], if any.
#[must_use]
pub fn preferred_output() -> Option<String> {
    PREFERRED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Picks `want` from `names`, else `None`. Split out so the choice can be tested without
/// an audio device.
#[must_use]
pub fn pick_by_name(names: &[String], want: Option<&str>) -> Option<usize> {
    let want = want?.trim();
    if want.is_empty() {
        return None;
    }
    names.iter().position(|n| n == want)
}

/// The sound system. Use this instead of cpal's own `default_host`.
///
/// On Windows cpal keeps one device list for the whole program, made by the first thread that
/// asks. Windows takes it away when that thread ends and no other one uses the sound system; on
/// a computer without a sound device the next question then ends the program (BUG-148). So the
/// first question comes from a thread that stays.
pub fn sound_host() -> cpal::Host {
    static KEEPER: std::sync::Once = std::sync::Once::new();
    KEEPER.call_once(|| {
        let (ready, wait) = std::sync::mpsc::channel();
        let keeper = std::thread::Builder::new()
            .name("sound-system".into())
            .spawn(move || {
                let _ = cpal::default_host().default_output_device();
                let _ = ready.send(());
                loop {
                    std::thread::park();
                }
            });
        if keeper.is_ok() {
            let _ = wait.recv();
        }
    });
    cpal::default_host()
}

/// The device to play on: the preferred one when it is present, else the default output.
/// The flag is `true` when a preferred device was set but not found.
#[must_use]
pub fn output_device() -> Option<(cpal::Device, bool)> {
    let host = sound_host();
    let want = preferred_output();
    if let Some(want) = want.as_deref() {
        if let Ok(devices) = host.output_devices() {
            let devices: Vec<cpal::Device> = devices.collect();
            let names: Vec<String> = devices
                .iter()
                .map(|d| d.name().unwrap_or_default())
                .collect();
            if let Some(i) = pick_by_name(&names, Some(want)) {
                return devices.into_iter().nth(i).map(|d| (d, false));
            }
        }
        return host.default_output_device().map(|d| (d, true));
    }
    host.default_output_device().map(|d| (d, false))
}

/// Name of the device [`output_device`] would return now.
#[must_use]
pub fn active_output_name() -> Option<String> {
    output_device().and_then(|(d, _)| d.name().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_device_is_picked_and_a_missing_one_is_not() {
        let names = vec!["Speakers".to_string(), "Headphones".to_string()];
        assert_eq!(pick_by_name(&names, Some("Headphones")), Some(1));
        assert_eq!(pick_by_name(&names, Some("Gone")), None);
        assert_eq!(pick_by_name(&names, Some("  ")), None);
        assert_eq!(pick_by_name(&names, None), None);
    }

    #[test]
    fn an_empty_name_clears_the_choice() {
        set_preferred_output(Some("  ".to_string()));
        assert_eq!(preferred_output(), None);
    }
}
