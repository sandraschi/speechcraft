use speechcraft_core::live::gate::Gate;
use speechcraft_core::live::proto::AudioMode;

#[test]
fn headphones_always_send() {
    let mut g = Gate::new(AudioMode::Headphones);
    g.external_sound = true;
    g.model_audio_ends_at(10_000);
    assert!(g.should_send(5_000));
}

#[test]
fn speaker_closes_while_he_speaks_and_for_the_tail() {
    let mut g = Gate::new(AudioMode::Speaker);
    g.model_audio_ends_at(1_000);
    assert!(!g.should_send(900));
    assert!(!g.should_send(1_299));
    assert!(g.should_send(1_300));
    assert_eq!(g.reason(900), Some("speaking"));
}

#[test]
fn speaker_closes_while_organ_sounds() {
    let mut g = Gate::new(AudioMode::Speaker);
    g.external_sound = true;
    assert!(!g.should_send(0));
    assert_eq!(g.reason(0), Some("external"));
}

#[test]
fn talk_key_overrides_everything() {
    let mut g = Gate::new(AudioMode::Speaker);
    g.external_sound = true;
    g.model_audio_ends_at(10_000);
    g.talk_down = true;
    assert!(g.should_send(5_000));
}

#[test]
fn switching_to_headphones_opens_mid_speech() {
    let mut g = Gate::new(AudioMode::Speaker);
    g.model_audio_ends_at(10_000);
    g.mode = AudioMode::Headphones;
    assert!(g.should_send(5_000));
}
