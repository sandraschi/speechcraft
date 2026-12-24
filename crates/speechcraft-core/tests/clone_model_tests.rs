//! A voice made from a recording, through the calls the app, the MCP server and the timeline
//! use. Needs the models: `scripts/fetch-models.ps1 -Only vad,speaker,voice-clone`, then
//! `cargo test -p speechcraft-core --test clone_model_tests -- --ignored`. No sound is played.

use speechcraft_core::speak::{
    clone_voice, is_clone, local_voices, remove_cloned_voice, synthesize, SpeakRequest,
};

#[test]
#[ignore = "needs the voice cloning and speaker models"]
fn a_cloned_voice_can_be_asked_for_by_name() {
    let clip = speechcraft_local::models::model_root()
        .join(speechcraft_local::tts::CLONE_DIR)
        .join("test_wavs")
        .join("bria.wav");
    let made = clone_voice("Core Test", &clip).expect("clone");
    let listed = local_voices().iter().any(|v| v.id == made.id);
    let spoken = synthesize(&SpeakRequest {
        text: "Hello from a cloned voice.".to_string(),
        voice: Some("core-test".to_string()),
        engine: Some("local".to_string()),
        ..Default::default()
    });
    assert!(remove_cloned_voice(&made.id));
    assert!(is_clone(&made.id) && listed);
    assert!(made.likeness.is_some_and(|l| l > 0.35), "{made:?}");
    let spoken = spoken.expect("speech");
    assert_eq!(spoken.voice, made.id);
    assert_eq!(spoken.model, "pocket-tts");
    assert!(clone_voice("x", std::path::Path::new("no-such-file.wav")).is_err());
}
