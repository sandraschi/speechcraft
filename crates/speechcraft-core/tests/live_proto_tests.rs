use serde_json::json;
use speechcraft_core::live::proto::*;

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/live/{}.json",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn cfg() -> LiveConfig {
    LiveConfig {
        app: "t".into(),
        model: "gemini-4-live".into(),
        voice: "Algenib".into(),
        system_instruction: "S".into(),
        tools: vec![LiveTool {
            name: "organ_console".into(),
            command: "organ.console".into(),
            description: "d".into(),
            parameters: json!({"type":"object","properties":{}}),
            non_blocking: false,
        }],
        thinking_level: None,
        translation: None,
    }
}

#[test]
fn endpoint_is_v1beta() {
    let u = endpoint_url("K");
    assert!(u.starts_with("wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent?key="));
    assert!(u.ends_with("key=K"));
}

#[test]
fn setup_carries_model_voice_tools_and_transcription() {
    let cfg = cfg();
    let m = setup_message(&cfg, None);
    assert_eq!(m["setup"]["model"], "models/gemini-4-live");
    assert_eq!(
        m["setup"]["generationConfig"]["speechConfig"]["voiceConfig"]["prebuiltVoiceConfig"]
            ["voiceName"],
        "Algenib"
    );
    assert_eq!(
        m["setup"]["generationConfig"]["responseModalities"][0],
        "AUDIO"
    );
    assert_eq!(m["setup"]["systemInstruction"]["parts"][0]["text"], "S");
    assert_eq!(
        m["setup"]["tools"][0]["functionDeclarations"][0]["name"],
        "organ_console"
    );
    assert!(m["setup"]["tools"][0]["functionDeclarations"][0]
        .get("command")
        .is_none());
    assert!(
        m["setup"]["inputAudioTranscription"].is_object()
            && m["setup"]["outputAudioTranscription"].is_object()
    );
    assert!(m["setup"]["generationConfig"]
        .get("thinkingConfig")
        .is_none());
    assert!(m["setup"]["sessionResumption"].is_object());
    assert!(m["setup"]["sessionResumption"].get("handle").is_none());
    assert_eq!(
        setup_message(&cfg, Some("H"))["setup"]["sessionResumption"]["handle"],
        "H"
    );
}

#[test]
fn setup_without_tools_omits_tools() {
    let mut c = cfg();
    c.tools.clear();
    assert!(setup_message(&c, None)["setup"].get("tools").is_none());
}

#[test]
fn audio_message_is_base64_le_pcm16_at_16k() {
    let m = audio_message(&[1, -2]);
    assert_eq!(
        m["realtimeInput"]["audio"]["mimeType"],
        "audio/pcm;rate=16000"
    );
    assert_eq!(m["realtimeInput"]["audio"]["data"], "AQD+/w==");
}

#[test]
fn text_message_shape() {
    assert_eq!(text_message("hi")["realtimeInput"]["text"], "hi");
}

#[test]
fn tool_response_shape() {
    let m = tool_response_message("i1", "organ_console", json!({"ok":true}));
    assert_eq!(m["toolResponse"]["functionResponses"][0]["id"], "i1");
    assert_eq!(
        m["toolResponse"]["functionResponses"][0]["name"],
        "organ_console"
    );
    assert_eq!(
        m["toolResponse"]["functionResponses"][0]["response"]["ok"],
        true
    );
}

#[test]
fn audio_mode_serializes_lowercase() {
    assert_eq!(
        serde_json::to_string(&AudioMode::Speaker).unwrap(),
        "\"speaker\""
    );
    let m: AudioMode = serde_json::from_str("\"headphones\"").unwrap();
    assert_eq!(m, AudioMode::Headphones);
}

#[test]
fn setup_supports_thinking_level_translation_and_non_blocking_tools() {
    let mut c = cfg();
    c.thinking_level = Some(ThinkingLevel::Medium);
    c.translation = Some(TranslationConfig {
        target_language_code: "de".into(),
        echo_target_language: true,
    });
    c.tools[0].non_blocking = true;
    let m = setup_message(&c, None);
    assert_eq!(
        m["setup"]["generationConfig"]["thinkingConfig"]["thinkingLevel"],
        "MEDIUM"
    );
    assert_eq!(
        m["setup"]["generationConfig"]["translationConfig"]["targetLanguageCode"],
        "de"
    );
    assert_eq!(
        m["setup"]["generationConfig"]["translationConfig"]["echoTargetLanguage"],
        true
    );
    assert_eq!(
        m["setup"]["tools"][0]["functionDeclarations"][0]["behavior"],
        "NON_BLOCKING"
    );
}

#[test]
fn video_and_context_update_messages_match_wire_schema() {
    let v = video_message(&[0xFF, 0xD8, 0xFF]);
    assert_eq!(v["realtimeInput"]["video"]["mimeType"], "image/jpeg");
    assert_eq!(v["realtimeInput"]["video"]["data"], "/9j/");

    let u = context_update_message("user", "focus on the organ stops", false);
    assert_eq!(u["clientContent"]["turns"][0]["role"], "user");
    assert_eq!(
        u["clientContent"]["turns"][0]["parts"][0]["text"],
        "focus on the organ stops"
    );
    assert_eq!(u["clientContent"]["turnComplete"], false);
}

#[test]
fn parses_interaction_status_event() {
    let ev = parse_server(r#"{"interactionStatus":"IN_PROGRESS"}"#);
    assert_eq!(
        ev,
        vec![ServerEvent::InteractionStatus("IN_PROGRESS".into())]
    );
}

#[test]
fn parses_every_recorded_fixture() {
    let ev = parse_server(&fixture("setup_complete"));
    assert!(matches!(ev[..], [ServerEvent::SetupComplete]));

    let ev = parse_server(&fixture("audio_and_transcript"));
    assert!(ev
        .iter()
        .any(|e| matches!(e, ServerEvent::Audio(a) if !a.is_empty())));
    assert!(ev
        .iter()
        .any(|e| matches!(e, ServerEvent::OutputTranscript(t) if !t.is_empty())));

    let ev = parse_server(&fixture("tool_call"));
    match &ev[..] {
        [ServerEvent::ToolCalls(c)] => {
            assert_eq!(c.len(), 1);
            assert_eq!(c[0].name, "organ_console");
            assert!(!c[0].id.is_empty());
        }
        other => panic!("unexpected {other:?}"),
    }

    assert!(matches!(
        parse_server(&fixture("interrupted"))[..],
        [ServerEvent::Interrupted]
    ));
    assert!(parse_server(&fixture("turn_complete"))
        .iter()
        .any(|e| matches!(e, ServerEvent::TurnComplete)));
    assert!(parse_server(&fixture("resumption_update"))
        .iter()
        .any(|e| matches!(e, ServerEvent::Resumption(h) if !h.is_empty())));
    assert!(matches!(
        parse_server(&fixture("go_away"))[..],
        [ServerEvent::GoAway]
    ));
}

#[test]
fn audio_decodes_le_i16() {
    let ev = parse_server(
        r#"{"serverContent":{"modelTurn":{"parts":[{"inlineData":{"mimeType":"audio/pcm;rate=24000","data":"AQD+/w=="}}]}}}"#,
    );
    assert!(matches!(&ev[..], [ServerEvent::Audio(a)] if a == &[1i16, -2]));
}

#[test]
fn input_transcript_and_mixed_message() {
    let ev = parse_server(
        r#"{"serverContent":{"inputTranscription":{"text":"hallo"},"turnComplete":true}}"#,
    );
    assert!(matches!(&ev[0], ServerEvent::InputTranscript(t) if t == "hallo"));
    assert!(matches!(ev[1], ServerEvent::TurnComplete));
}

#[test]
fn resumption_requires_handle_and_resumable() {
    let ev = parse_server(r#"{"sessionResumptionUpdate":{"resumable":false,"newHandle":"x"}}"#);
    assert!(!ev.iter().any(|e| matches!(e, ServerEvent::Resumption(_))));
    let ev = parse_server(r#"{"sessionResumptionUpdate":{"resumable":true}}"#);
    assert!(!ev.iter().any(|e| matches!(e, ServerEvent::Resumption(_))));
}

#[test]
fn unknown_json_is_other_and_garbage_is_empty() {
    assert!(matches!(
        parse_server(r#"{"usageMetadata":{}}"#)[..],
        [ServerEvent::Other]
    ));
    assert!(parse_server("not json").is_empty());
}

#[test]
fn audio_stream_end_shape() {
    assert_eq!(
        audio_stream_end_message(),
        json!({"realtimeInput": {"audioStreamEnd": true}})
    );
}
