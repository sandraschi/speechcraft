//! Microphone choice: name matching and the loopback exclusion list.

use speechcraft_core::live::mic::{auto_candidates, find, is_loopback, wanted};

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn wanted_takes_the_first_non_blank_in_order() {
    assert_eq!(
        wanted(Some("C922"), Some("Broadcast"), Some("x")).as_deref(),
        Some("C922")
    );
    assert_eq!(
        wanted(Some("  "), Some("Broadcast"), Some("x")).as_deref(),
        Some("Broadcast")
    );
    assert_eq!(wanted(None, None, Some("x")).as_deref(), Some("x"));
    assert_eq!(wanted(None, Some(""), None), None);
}

#[test]
fn find_matches_part_of_a_name_ignoring_case() {
    let n = names(&[
        "Microphone (C922 Pro Stream Webcam)",
        "Microphone (NVIDIA Broadcast)",
    ]);
    assert_eq!(
        find(&n, "nvidia broadcast").as_deref(),
        Some("Microphone (NVIDIA Broadcast)")
    );
    assert_eq!(
        find(&n, "c922").as_deref(),
        Some("Microphone (C922 Pro Stream Webcam)")
    );
    assert_eq!(find(&n, "Yeti"), None);
    assert_eq!(find(&n, " "), None);
}

#[test]
fn find_prefers_an_exact_name_over_a_part() {
    let n = names(&["Mic 2", "Mic"]);
    assert_eq!(find(&n, "mic").as_deref(), Some("Mic"));
}

#[test]
fn loopback_inputs_are_recognised() {
    for n in [
        "Stereo Mix (Realtek Audio)",
        "Stereomix (Realtek)",
        "CABLE Output (VB-Audio Virtual Cable)",
        "What U Hear (Sound Blaster)",
        "Loopback Audio",
    ] {
        assert!(is_loopback(n), "{n}");
    }
    assert!(!is_loopback("Microphone (NVIDIA Broadcast)"));
    assert!(!is_loopback("Microphone (C922 Pro Stream Webcam)"));
}

#[test]
fn auto_tries_default_then_one_broadcast_and_never_loopback() {
    let n = names(&[
        "Stereo Mix (Realtek Audio)",
        "Microphone (C922 Pro Stream Webcam)",
        "Microphone (NVIDIA Broadcast)",
        "Speakers Broadcast Loopback",
        "Another Broadcast Mic",
    ]);
    let none = |_: &str| false;
    let c = auto_candidates(&n, Some("Microphone (C922 Pro Stream Webcam)"), &none);
    assert_eq!(
        c,
        names(&[
            "Microphone (C922 Pro Stream Webcam)",
            "Microphone (NVIDIA Broadcast)"
        ])
    );
    // A loopback default is never used.
    let c = auto_candidates(&n, Some("Stereo Mix (Realtek Audio)"), &none);
    assert_eq!(c, names(&["Microphone (NVIDIA Broadcast)"]));
}

#[test]
fn auto_skips_devices_that_hung_before() {
    let n = names(&["Mic A", "Microphone (NVIDIA Broadcast)"]);
    let hung = |name: &str| name == "Mic A";
    let c = auto_candidates(&n, Some("Mic A"), &hung);
    assert_eq!(c, names(&["Microphone (NVIDIA Broadcast)"]));
    // The default itself being a Broadcast device is not tried twice.
    let none = |_: &str| false;
    let c = auto_candidates(&n, Some("Microphone (NVIDIA Broadcast)"), &none);
    assert_eq!(c, names(&["Microphone (NVIDIA Broadcast)"]));
}

#[test]
fn virtual_mixer_inputs_count_as_loopback_in_any_case() {
    for n in [
        "VoiceMeeter Output (VB-Audio VoiceMeeter VAIO)",
        "VOICEMEETER Aux Output",
        "Hi-Fi Output (vb-audio Hi-Fi Cable)",
    ] {
        assert!(is_loopback(n), "{n}");
    }
    let n = names(&[
        "VoiceMeeter Output (VB-Audio VoiceMeeter VAIO)",
        "Microphone (USB Mic)",
    ]);
    assert_eq!(
        auto_candidates(
            &n,
            Some("VoiceMeeter Output (VB-Audio VoiceMeeter VAIO)"),
            &|_| false
        ),
        Vec::<String>::new(),
        "a virtual mixer default is never picked by itself"
    );
}
