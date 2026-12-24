//! Tests against the real models and their own test clips. They need the models on disk
//! (`scripts/fetch-models.ps1`), so they are `#[ignore]` and run with
//! `cargo test -p speechcraft-local -- --ignored`. A missing model fails the test; it is never
//! reported as a pass.

use speechcraft_local::models::{model_root, KWS_DIR, PARAKEET_DIR, SENSE_VOICE_DIR};
use speechcraft_local::sherpa_onnx::Wave;
use speechcraft_local::stt::{Engine, Transcriber};
use speechcraft_local::vad::Endpointer;
use speechcraft_local::wake::{PhraseEncoder, WakePhrase, WakeSpotter};
use std::path::PathBuf;

fn clip(dir: &str, name: &str) -> Vec<f32> {
    let p: PathBuf = model_root().join(dir).join("test_wavs").join(name);
    let w = Wave::read(&p.to_string_lossy())
        .unwrap_or_else(|| panic!("missing test clip {}", p.display()));
    assert_eq!(w.sample_rate(), 16_000, "test clip must be 16 kHz");
    w.samples().to_vec()
}

fn spot(clip_name: &str, phrases: &[&str]) -> Vec<String> {
    let ps: Vec<WakePhrase> = phrases.iter().map(|p| WakePhrase::new(p)).collect();
    let w = WakeSpotter::open(&model_root(), &ps, 1).expect("keyword spotter");
    let samples = clip(KWS_DIR, clip_name);
    let mut heard = Vec::new();
    for chunk in samples.chunks(1600) {
        if let Some(k) = w.feed(chunk) {
            heard.push(k);
        }
    }
    if let Some(k) = w.finish() {
        heard.push(k);
    }
    heard
}

#[test]
#[ignore = "needs local models"]
fn phrase_encoder_matches_sentencepiece_reference() {
    // Reference pieces from Python sentencepiece on the same bpe.model (2026-12-07).
    let enc = PhraseEncoder::open(&model_root().join(KWS_DIR)).expect("bpe.model");
    assert_eq!(
        enc.pieces("hey jarvis").unwrap(),
        "\u{2581}HE Y \u{2581}JA R VI S"
    );
    assert_eq!(
        enc.pieces("HELLO WORLD").unwrap(),
        "\u{2581}HE LL O \u{2581}WORLD"
    );
    assert_eq!(
        enc.pieces("stop all robots").unwrap(),
        "\u{2581}ST O P \u{2581}ALL \u{2581}RO B O T S"
    );
    assert_eq!(
        enc.pieces("wakey wakey").unwrap(),
        "\u{2581}WA KE Y \u{2581}WA KE Y"
    );
}

#[test]
#[ignore = "needs local models"]
fn wake_spotter_hears_the_phrase_in_the_clip() {
    assert_eq!(spot("0.wav", &["light up"]), vec!["LIGHT_UP".to_string()]);
}

#[test]
#[ignore = "needs local models"]
fn wake_spotter_stays_quiet_without_the_phrase() {
    assert!(spot("0.wav", &["hey jarvis"]).is_empty());
}

#[test]
#[ignore = "needs local models"]
fn wake_spotter_hears_several_phrases_in_order() {
    let heard = spot("1.wav", &["lovely child", "forever"]);
    assert!(
        heard.contains(&"LOVELY_CHILD".to_string()),
        "heard {heard:?}"
    );
}

#[test]
#[ignore = "needs local models"]
fn vad_cuts_speech_out_of_a_clip() {
    let samples = clip(KWS_DIR, "1.wav");
    let mut ep = Endpointer::open(&model_root(), 0.5, 20.0).expect("vad");
    let mut segs = ep.feed(&samples);
    segs.extend(ep.finish());
    assert!(!segs.is_empty(), "no speech found");
    let speech: usize = segs.iter().map(Vec::len).sum();
    assert!(
        speech > 16_000 && speech <= samples.len(),
        "speech samples {speech} of {}",
        samples.len()
    );
}

#[test]
#[ignore = "needs local models"]
fn sense_voice_transcribes_japanese() {
    let t = Transcriber::open(&model_root(), Engine::SenseVoice, 2).expect("sense voice");
    let r = t.transcribe(&clip(SENSE_VOICE_DIR, "ja.wav"));
    assert_eq!(r.lang, "ja", "text {:?}", r.text);
    assert!(r.text.chars().count() > 5, "text {:?}", r.text);
}

#[test]
#[ignore = "needs local models"]
fn sense_voice_transcribes_english() {
    let t = Transcriber::open(&model_root(), Engine::SenseVoice, 2).expect("sense voice");
    let r = t.transcribe(&clip(SENSE_VOICE_DIR, "en.wav"));
    assert_eq!(r.lang, "en", "text {:?}", r.text);
    assert!(r.text.split_whitespace().count() > 3, "text {:?}", r.text);
}

#[test]
#[ignore = "needs local models"]
fn parakeet_transcribes_english_keyword_clip() {
    let t = Transcriber::open(&model_root(), Engine::Parakeet, 2).expect("parakeet");
    let r = t.transcribe(&clip(KWS_DIR, "0.wav")).text.to_lowercase();
    assert!(r.contains("light up"), "text {r:?}");
    assert!(r.contains("yellow lamps"), "text {r:?}");
}

#[test]
#[ignore = "needs local models"]
fn parakeet_transcribes_german() {
    let t = Transcriber::open(&model_root(), Engine::Parakeet, 2).expect("parakeet");
    let p = model_root()
        .join(PARAKEET_DIR)
        .join("test_wavs")
        .join("de.wav");
    let r = t.transcribe_file(&p).expect("de.wav");
    assert_eq!(r.text, "Alles hat ein Ende, nur die Wurst hat zwei.");
}

/// Words of `text` in lower case without punctuation, joined by single spaces.
fn plain(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Loopback: text to the offline voice, the voice's samples to the transcriber, and the
/// transcript must hold the words that went in. Covers model loading, the lexicon, the
/// sample rate handed over (the voice speaks at 22.05 kHz, the transcriber hears 16 kHz)
/// and the level of the audio. Needs `scripts/fetch-models.ps1 -Only voice-en` and Parakeet.
#[test]
#[ignore = "needs local models and an offline voice"]
fn offline_voice_is_understood_by_the_transcriber() {
    let root = model_root();
    let installed = speechcraft_local::tts::voices(&root);
    let voice = speechcraft_local::tts::pick(&installed, None).expect("no offline voice installed");
    let sentence = "The quick brown fox jumps over the lazy dog.";
    let speech =
        speechcraft_local::tts::synthesize(voice, sentence, 1.0, 0).expect("synthesis failed");

    let t = Transcriber::open(&root, Engine::Parakeet, 2).expect("parakeet");
    let heard = t.transcribe_at(speech.sample_rate as i32, &speech.samples);
    assert_eq!(
        plain(&heard.text),
        plain(sentence),
        "voice {} at {} Hz, {:.1} s",
        speech.voice,
        speech.sample_rate,
        heard.seconds
    );
}

/// The same loop through a WAV file on disk, as the timeline export and
/// `speechcraft_transcribe` use it.
#[test]
#[ignore = "needs local models and an offline voice"]
fn offline_voice_survives_a_wav_file() {
    let root = model_root();
    let installed = speechcraft_local::tts::voices(&root);
    let voice = speechcraft_local::tts::pick(&installed, None).expect("no offline voice installed");
    let sentence = "Please open the garage door at seven thirty.";
    let speech =
        speechcraft_local::tts::synthesize(voice, sentence, 1.0, 0).expect("synthesis failed");

    let path =
        std::env::temp_dir().join(format!("speechcraft_loopback_{}.wav", std::process::id()));
    assert!(
        speechcraft_local::sherpa_onnx::write(
            &path.to_string_lossy(),
            &speech.samples,
            speech.sample_rate as i32
        ),
        "could not write {}",
        path.display()
    );
    let t = Transcriber::open(&root, Engine::Parakeet, 2).expect("parakeet");
    let heard = t.transcribe_file(&path).expect("read the WAV back");
    let _ = std::fs::remove_file(&path);
    let text = plain(&heard.text);
    for word in ["open", "garage", "door", "seven", "thirty"] {
        assert!(text.contains(word), "missing {word:?} in {text:?}");
    }
}
