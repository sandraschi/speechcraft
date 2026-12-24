use databasecraft_store::DatabaseStore;
use speechcraft_core::{Command, SpeechCraftEngine, CONTROL_PORT};

#[test]
fn test_speechcraft_control_port_and_status() {
    let store = DatabaseStore::open_in_memory().unwrap();
    let mut engine = SpeechCraftEngine::new();

    let res = engine.dispatch(Command::Status, &store);
    assert_eq!(res["success"], true);
    assert_eq!(res["app"], "speechcraft");
    assert_eq!(res["control_port"], CONTROL_PORT);
}

#[test]
fn test_speechcraft_devices_and_routing() {
    let store = DatabaseStore::open_in_memory().unwrap();
    let mut engine = SpeechCraftEngine::new();

    let dev_res = engine.dispatch(Command::ListAudioDevices, &store);
    assert_eq!(dev_res["success"], true);

    // 3. Route speech intent through voice bus
    // No bus is assumed in a unit test run: an unreachable one must be reported,
    // with no invented reply, and the receiver still named from the alias table.
    engine.voice_bus.config.router_url = "http://127.0.0.1:9/api/voice/intent".to_string();
    let route_res = engine.dispatch(
        Command::RouteVoiceBus {
            transcript: "robotcraft patrol perimeter".to_string(),
        },
        &store,
    );
    assert_eq!(route_res["success"], false);
    assert_eq!(route_res["handled_by"], "unreachable");
    assert_eq!(route_res["receiver"], "robotcraft");
    let timer_res = engine.dispatch(
        Command::RouteVoiceBus {
            transcript: "set timer 3 minutes".to_string(),
        },
        &store,
    );
    assert_eq!(timer_res["success"], true);
    assert_eq!(timer_res["handled_by"], "local-timer");
    assert_eq!(timer_res["timer_seconds"], 180);
    assert!(route_res["timer_seconds"].is_null());
}

#[test]
fn test_speechcraft_spoken_timeline_and_voiceprints() {
    let store = DatabaseStore::open_in_memory().unwrap();
    let mut engine = SpeechCraftEngine::new();

    let list_tl = engine.dispatch(Command::ListTimelineItems, &store);
    // A new engine holds nothing the user did not create.
    assert!(list_tl["timeline"].as_array().unwrap().is_empty());

    let add_res = engine.dispatch(
        Command::AddTimelineItem {
            text: "Chapter 1: The Sovereign Echoes.".to_string(),
            speaker_id: "fritz_sovereign".to_string(),
        },
        &store,
    );
    assert_eq!(add_res["success"], true);

    let vp_res = engine.dispatch(Command::ListVoiceprints, &store);
    assert!(vp_res["voiceprints"].as_array().unwrap().is_empty());
    assert_eq!(
        engine.dispatch(Command::ListTimelineItems, &store)["timeline"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // 2. Synthesize voice with prosody
    let synth_res = engine.dispatch(
        Command::SynthesizeVoice {
            text: "Sovereign voice synthesis online.".to_string(),
            voice_id: Some("VP-MISTRESS".to_string()),
            prosody: None,
            play_audio: Some(false),
        },
        &store,
    );
    assert_eq!(synth_res["success"], true);
    assert!(synth_res["duration_ms"].as_u64().unwrap() > 400);

    // 3. Export WAV
    let wav_res = engine.dispatch(
        Command::ExportWav {
            text: "Testing broadcast master.".to_string(),
            voice_id: Some("VP-FRITZ".to_string()),
            prosody: None,
        },
        &store,
    );
    assert_eq!(wav_res["success"], true);
    assert!(wav_res["byte_count"].as_u64().unwrap() > 44);

    // 4. Voiceprint comparison: an unknown profile is an error, not a match.
    let verify_res = engine.dispatch(
        Command::VerifyVoiceprint {
            profile_id: "nobody".to_string(),
            samples: vec![0.1f32; 16_000],
        },
        &store,
    );
    assert_eq!(verify_res["success"], false);
}
