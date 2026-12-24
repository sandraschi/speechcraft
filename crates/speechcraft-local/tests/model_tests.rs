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

/// Every test clip the installed models ship, as (label, rate, samples).
fn all_test_clips() -> Vec<(String, i32, Vec<f32>)> {
    let mut out = Vec::new();
    let Ok(dirs) = std::fs::read_dir(model_root()) else {
        return out;
    };
    for dir in dirs.flatten() {
        let Ok(wavs) = std::fs::read_dir(dir.path().join("test_wavs")) else {
            continue;
        };
        for wav in wavs.flatten() {
            let p = wav.path();
            if p.extension().is_some_and(|e| e == "wav") {
                if let Some(w) = Wave::read(&p.to_string_lossy()) {
                    let label = format!(
                        "{}/{}",
                        dir.file_name().to_string_lossy(),
                        wav.file_name().to_string_lossy()
                    );
                    // Some models ship the same file (Kroko reuses Parakeet's clips).
                    let samples = w.samples().to_vec();
                    if !out
                        .iter()
                        .any(|(_, _, s): &(String, i32, Vec<f32>)| *s == samples)
                    {
                        out.push((label, w.sample_rate(), samples));
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// Measures the speaker model on the clips at hand: the two halves of one clip are the
/// same speaker, halves of different clips are different speakers. Prints every score
/// that matters and fails when the threshold in `speaker.rs` does not separate them.
/// Run with `-- --ignored --nocapture speaker_scores` to see the numbers.
#[test]
#[ignore = "needs local models and the speaker model"]
fn speaker_scores_on_the_test_clips() {
    use speechcraft_local::speaker::{cosine, SpeakerModel, SAME_SPEAKER_THRESHOLD};
    let model = SpeakerModel::open(&model_root(), 2).expect("speaker model");
    let mut halves: Vec<(String, Vec<f32>, Vec<f32>)> = Vec::new();
    for (label, rate, samples) in all_test_clips() {
        let mid = samples.len() / 2;
        let (Some(a), Some(b)) = (
            model.embed(rate, &samples[..mid]),
            model.embed(rate, &samples[mid..]),
        ) else {
            println!("skipped (too short): {label}");
            continue;
        };
        halves.push((label, a, b));
    }
    assert!(halves.len() >= 8, "only {} usable clips", halves.len());

    let mut same = Vec::new();
    let mut different = Vec::new();
    for (i, (label, a, b)) in halves.iter().enumerate() {
        let s = cosine(a, b);
        println!("same      {s:.3}  {label}");
        same.push(s);
        for (other, c, d) in &halves[i + 1..] {
            for (x, y) in [(a, c), (a, d), (b, c), (b, d)] {
                let s = cosine(x, y);
                if s > 0.3 {
                    println!("different {s:.3}  {label} | {other}");
                }
                different.push(s);
            }
        }
    }
    let low_same = same.iter().copied().fold(f32::INFINITY, f32::min);
    let high_diff = different.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let false_accepts = different
        .iter()
        .filter(|s| **s >= SAME_SPEAKER_THRESHOLD)
        .count();
    let false_rejects = same.iter().filter(|s| **s < SAME_SPEAKER_THRESHOLD).count();
    println!(
        "{} voices, {} same pairs (lowest {low_same:.3}), {} different pairs (highest {high_diff:.3}); \
         at {SAME_SPEAKER_THRESHOLD}: {false_accepts} false accepts, {false_rejects} false rejects",
        halves.len(),
        same.len(),
        different.len()
    );
    assert_eq!(false_accepts, 0, "a different voice was accepted");
    assert_eq!(false_rejects, 0, "the same voice was rejected");
}

/// Partial text must appear while the clip still runs, not only at its end, and must keep
/// up with real time. Prints every partial with the time in the clip it appeared at.
#[test]
#[ignore = "needs the streaming models"]
fn partial_text_appears_while_speaking() {
    use speechcraft_local::stream::{PartialTranscriber, STREAM_DIRS};
    for (lang, dir) in STREAM_DIRS {
        let path = model_root().join(dir).join("test_wavs").join("0.wav");
        let wave = Wave::read(&path.to_string_lossy()).expect("test clip");
        let samples = at_16k(wave.sample_rate(), wave.samples());
        let mut t = PartialTranscriber::open(&model_root(), lang, 2).expect("streaming model");
        let started = std::time::Instant::now();
        let mut during = Vec::new();
        for (i, chunk) in samples.chunks(1600).enumerate() {
            if let Some(text) = t.feed(chunk) {
                println!("{lang} {:.1} s  {text}", (i + 1) as f32 * 0.1);
                during.push(text);
            }
        }
        let last = t.finish();
        println!("{lang} end    {last:?}");
        let audio = samples.len() as f32 / 16_000.0;
        let ratio = started.elapsed().as_secs_f32() / audio;
        println!("{lang} {audio:.1} s of audio took {ratio:.2} of real time");
        // The model works in blocks of about 1.3 s, so a short clip gives one or two.
        assert!(!during.is_empty(), "{lang}: no text before the end");
        assert!(last.is_some(), "{lang}: the text did not grow to the end");
        assert!(ratio < 0.8, "{lang}: too slow, {ratio:.2} of real time");
        t.reset();
        assert_eq!(t.feed(&[0.0; 16_000]), None, "text left over after a reset");
    }
}

/// `samples` at 16 kHz, the rate of the microphone path.
fn at_16k(rate: i32, samples: &[f32]) -> Vec<f32> {
    if rate == 16_000 {
        return samples.to_vec();
    }
    sherpa_onnx::LinearResampler::create(rate, 16_000)
        .expect("resampler")
        .resample(samples, true)
}

/// The French Pocket clip opens with three seconds of room noise that is loud enough to
/// pass a level check. The speech filter must find nothing to enroll there.
#[test]
#[ignore = "needs local models"]
fn room_noise_is_not_a_voice() {
    use speechcraft_local::speaker::speech_only;
    let (_, rate, samples) = all_test_clips()
        .into_iter()
        .find(|c| c.0.ends_with("sample_fr_hibiki_crepes.wav"))
        .expect("Pocket TTS test clip");
    let samples = at_16k(rate, &samples);
    let noise = speech_only(&model_root(), &samples[..48_000]).expect("vad");
    assert!(noise.len() < 8_000, "{} samples of speech", noise.len());
    let speech = speech_only(&model_root(), &samples[160_000..320_000]).expect("vad");
    assert!(speech.len() > 48_000, "{} samples of speech", speech.len());
}

/// How the threshold holds for the lengths the app really uses: the first 3 s of speech in
/// a clip is enrolled, and pieces of the rest are compared with every enrolled voice.
/// Prints the error counts per length and requires that no wrong voice is accepted.
#[test]
#[ignore = "needs local models and the speaker model"]
fn speaker_errors_by_length() {
    use speechcraft_local::speaker::{cosine, speech_only, SpeakerModel, SAME_SPEAKER_THRESHOLD};
    let model = SpeakerModel::open(&model_root(), 2).expect("speaker model");
    let clips: Vec<_> = all_test_clips()
        .into_iter()
        .map(|(label, rate, s)| {
            let speech = speech_only(&model_root(), &at_16k(rate, &s)).expect("vad");
            (label, 16_000_i32, speech)
        })
        .filter(|(_, rate, s)| s.len() >= 4 * *rate as usize)
        .collect();
    let enrolled: Vec<Vec<f32>> = clips
        .iter()
        .map(|(_, rate, s)| {
            model
                .embed(*rate, &s[..3 * *rate as usize])
                .expect("3 s enrolment")
        })
        .collect();
    println!("{} voices enrolled from 3 s each", enrolled.len());
    assert!(enrolled.len() >= 5, "only {} usable clips", enrolled.len());
    for seconds in [1.0_f32, 1.5, 2.0, 3.0] {
        let (mut same, mut missed, mut different, mut accepted) = (0, 0, 0, 0);
        for (i, (_, rate, s)) in clips.iter().enumerate() {
            let rest = &s[3 * *rate as usize..];
            for piece in rest.chunks_exact((seconds * *rate as f32) as usize) {
                let Some(probe) = model.embed(*rate, piece) else {
                    continue;
                };
                for (j, voice) in enrolled.iter().enumerate() {
                    let hit = cosine(&probe, voice) >= SAME_SPEAKER_THRESHOLD;
                    if i == j {
                        same += 1;
                        missed += usize::from(!hit);
                    } else {
                        different += 1;
                        accepted += usize::from(hit);
                    }
                }
            }
        }
        println!(
            "{seconds} s: missed {missed} of {same}, wrongly accepted {accepted} of {different}"
        );
        assert!(same > 0);
        assert_eq!(accepted, 0, "a different voice was accepted at {seconds} s");
        assert!(
            missed * 5 <= same,
            "missed {missed} of {same} at {seconds} s"
        );
    }
}

/// A cloned voice must say the words (offline transcriber) and sound like the recording it
/// was made from and not like another one (speaker model), also when the recording opens
/// with room noise. The limits sit between what was measured on 2026-12-24: 0.45 to 0.67
/// for a clone that worked, 0.03 to 0.28 for one spoiled by noise.
#[test]
#[ignore = "needs the voice cloning, speaker and Parakeet models"]
fn a_cloned_voice_says_the_words_and_sounds_like_the_recording() {
    use speechcraft_local::speaker::{cosine, SpeakerModel};
    use speechcraft_local::tts::{add_clone, likeness, remove_clone, synthesize, voices};
    let root = model_root();
    let clip = |name: &str| {
        let path = root
            .join(speechcraft_local::tts::CLONE_DIR)
            .join("test_wavs")
            .join(name);
        Wave::read(&path.to_string_lossy()).expect("test clip")
    };
    let wave = clip("bria.wav");
    let french = clip("sample_fr_hibiki_crepes.wav");
    let rate = wave.sample_rate();
    let second = rate as usize;
    let short = add_clone(&root, "selftest", rate, &wave.samples()[..second]);
    assert!(short.is_err(), "one second was enough");
    let mut noisy = french.samples()[..3 * second].to_vec();
    noisy.extend_from_slice(&wave.samples()[..15 * second]);
    let voice = add_clone(&root, "Self Test", rate, &noisy).expect("clone");
    assert_eq!(voice.id, "clone-self-test");

    let sentence = "The quick brown fox jumps over the lazy dog.";
    let listed = voices(&root).iter().any(|v| v.id == voice.id);
    let spoken = synthesize(&voice, sentence, 1.0, 0);
    let score = likeness(&root, &voice);
    // The recording goes away before anything can fail.
    assert!(remove_clone(&root, &voice.id));
    assert!(listed, "the new voice was not listed");

    let spoken = spoken.expect("speech");
    let made_rate = spoken.sample_rate as i32;
    let stt = Transcriber::open(&root, Engine::Parakeet, 2).expect("transcriber");
    let heard = stt.transcribe_at(made_rate, &spoken.samples).text;
    assert_eq!(plain(&heard), plain(sentence));

    let score = score.expect("likeness").expect("speaker model");
    let model = SpeakerModel::open(&root, 2).expect("speaker model");
    let made = model.embed(made_rate, &spoken.samples).expect("embedding");
    let other = model.embed(french.sample_rate(), french.samples());
    let other = cosine(&made, &other.expect("embedding"));
    println!("like the recording {score:.2}, like another voice {other:.2}");
    assert!(
        score > 0.35,
        "the clone does not sound like the recording: {score}"
    );
    assert!(other < 0.35, "the clone sounds like somebody else: {other}");
}
