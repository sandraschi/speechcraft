//! The always-on listener against real models and recorded clips, no microphone and no network.
//! Needs the local models (`scripts/fetch-models.ps1`): `cargo test -p speechcraft-core --test
//! listen_model_tests -- --ignored`. A missing model fails; it is never a silent pass.

use speechcraft_core::listen::{Action, ListenConfig, Listener, State};
use speechcraft_local::models::{model_root, KWS_DIR};
use speechcraft_local::sherpa_onnx::Wave;
use speechcraft_local::stt::Engine;

fn clip(name: &str) -> Vec<f32> {
    let p = model_root().join(KWS_DIR).join("test_wavs").join(name);
    let w = Wave::read(&p.to_string_lossy());
    assert!(w.is_some(), "missing test clip {}", p.display());
    w.map(|w| w.samples().to_vec()).unwrap_or_default()
}

fn cfg(wake: &[&str], emergency: &[&str]) -> ListenConfig {
    ListenConfig {
        wake: wake.iter().map(|s| (*s).to_string()).collect(),
        emergency: emergency.iter().map(|s| (*s).to_string()).collect(),
        resume: vec!["wakey wakey".into()],
        greeting: "Yes?".into(),
        engine: Engine::SenseVoice,
        silence_s: 0.6,
        command_timeout_s: 4.0,
        ..ListenConfig::default()
    }
}

fn run(listener: &mut Listener, samples: &[f32]) -> Vec<Action> {
    let mut out = Vec::new();
    for chunk in samples.chunks(1600) {
        out.extend(listener.feed(chunk));
    }
    out.extend(listener.finish());
    out
}

fn routes(actions: &[Action]) -> Vec<(String, String)> {
    actions
        .iter()
        .filter_map(|a| match a {
            Action::Route(i) => Some((i.wake.clone(), i.transcript.to_lowercase())),
            _ => None,
        })
        .collect()
}

#[test]
#[ignore = "needs local models"]
fn wake_phrase_then_command_goes_to_the_bus() {
    let mut l = Listener::open(cfg(&["early nightfall"], &[])).expect("listener");
    let actions = run(&mut l, &clip("0.wav"));
    assert!(
        actions.contains(&Action::Speak("Yes?".into())),
        "no greeting: {actions:?}"
    );
    let r = routes(&actions);
    assert_eq!(r.len(), 1, "routes {r:?} actions {actions:?}");
    assert_eq!(r[0].0, "early_nightfall");
    assert!(r[0].1.contains("light up"), "transcript {:?}", r[0].1);
    assert_eq!(l.state(), State::Waiting);
}

#[test]
#[ignore = "needs local models"]
fn no_wake_phrase_means_nothing_is_sent() {
    let mut l = Listener::open(cfg(&["hey jarvis"], &[])).expect("listener");
    let actions = run(&mut l, &clip("0.wav"));
    assert!(routes(&actions).is_empty(), "actions {actions:?}");
}

#[test]
#[ignore = "needs local models"]
fn emergency_phrase_needs_no_wake_phrase() {
    let mut l = Listener::open(cfg(&["hey jarvis"], &["lovely child"])).expect("listener");
    let actions = run(&mut l, &clip("1.wav"));
    let r = routes(&actions);
    assert_eq!(
        r,
        vec![("emergency".to_string(), "lovely child".to_string())],
        "actions {actions:?}"
    );
}
