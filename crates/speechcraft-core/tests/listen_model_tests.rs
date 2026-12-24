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

/// Enrolment through the engine, then the listener: an enrolled voice puts its name on the
/// command, and a voice nobody enrolled keeps the configured name. (The enrolled 3 s and the
/// command come from one clip and overlap; `speaker_errors_by_length` in speechcraft-local
/// measures separate pieces.)
#[test]
#[ignore = "needs local models and the speaker model"]
fn an_enrolled_voice_is_named_on_the_bus_intent() {
    use speechcraft_core::{Command, SpeechCraftEngine};
    let store = databasecraft_store::DatabaseStore::open_in_memory().expect("store");
    let mut engine = SpeechCraftEngine::new();
    for (name, file) in [("Reader", "0.wav"), ("Other", "1.wav")] {
        let res = engine.dispatch(
            Command::EnrollVoiceprint {
                profile_id: name.to_lowercase(),
                name: name.to_string(),
                gender: String::new(),
                accent: String::new(),
                samples: clip(file)[..48_000].to_vec(),
            },
            &store,
        );
        assert_eq!(res["success"], true, "{res}");
    }
    let silent = engine.dispatch(
        Command::EnrollVoiceprint {
            profile_id: "nobody".to_string(),
            name: "Nobody".to_string(),
            gender: String::new(),
            accent: String::new(),
            samples: vec![0.0; 48_000],
        },
        &store,
    );
    assert_eq!(silent["success"], false, "silence was enrolled");

    let speaker_with = |voices: Vec<speechcraft_core::VoiceprintProfile>| {
        let mut c = cfg(&["early nightfall"], &[]);
        c.speaker = "desk".into();
        let mut l = Listener::open(c).expect("listener");
        l.voices = voices;
        run(&mut l, &clip("0.wav"))
            .into_iter()
            .find_map(|a| match a {
                Action::Route(i) => Some(i.speaker),
                _ => None,
            })
            .expect("a routed command")
    };
    assert_eq!(speaker_with(engine.voiceprints.clone()), "Reader");
    assert_eq!(speaker_with(engine.voiceprints[1..].to_vec()), "desk");
    assert_eq!(speaker_with(Vec::new()), "desk");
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

/// The command shows up as partial text before the final transcript, and starts fresh after
/// the wake phrase.
#[test]
#[ignore = "needs local models and the English streaming model"]
fn partial_text_comes_before_the_final_text() {
    let mut l = Listener::open(cfg(&["early nightfall"], &[])).expect("listener");
    assert_eq!(l.partial_language(), Some("en"));
    let events: Vec<(String, String)> = run(&mut l, &clip("0.wav"))
        .into_iter()
        .filter_map(|a| match a {
            Action::Event(v) => Some((
                v["event"].as_str()?.to_string(),
                v["text"].as_str()?.to_lowercase(),
            )),
            _ => None,
        })
        .collect();
    println!("{events:#?}");
    let first_partial = events.iter().position(|(e, _)| e == "partial");
    let heard = events.iter().position(|(e, _)| e == "heard");
    assert!(
        first_partial.is_some() && first_partial < heard,
        "{events:?}"
    );
    assert!(
        events
            .iter()
            .all(|(e, t)| e != "partial" || !t.contains("nightfall")),
        "the wake phrase leaked into the partial text: {events:?}"
    );

    let mut c = cfg(&["early nightfall"], &[]);
    c.partial = String::new();
    let mut off = Listener::open(c).expect("listener");
    assert_eq!(off.partial_language(), None);
    assert_eq!(routes(&run(&mut off, &clip("0.wav"))).len(), 1);
}
