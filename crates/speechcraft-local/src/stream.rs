//! Text while somebody is still speaking: a streaming zipformer (Kroko, 2025-08-06) that
//! gives a growing partial transcript, in steps of about 1.3 s of speech. It is less accurate than the offline models in
//! [`crate::stt`], which still write the final text.
//!
//! Model licence: upstream (huggingface.co/Banafo/Kroko-ASR) puts its community models
//! under CC-BY-SA. SpeechCraft downloads them and does not ship them.

use crate::models::file;
use crate::{Error, Result, SAMPLE_RATE};
use sherpa_onnx::{
    OnlineModelConfig, OnlineRecognizer, OnlineRecognizerConfig, OnlineStream,
    OnlineTransducerModelConfig,
};
use std::path::Path;

/// Languages with a streaming model, and the folder of each under the model root.
pub const STREAM_DIRS: [(&str, &str); 2] = [
    ("en", "sherpa-onnx-streaming-zipformer-en-kroko-2025-08-06"),
    ("de", "sherpa-onnx-streaming-zipformer-de-kroko-2025-08-06"),
];

/// The languages whose streaming model is under `root`.
#[must_use]
pub fn installed(root: &Path) -> Vec<String> {
    STREAM_DIRS
        .iter()
        .filter(|(_, dir)| root.join(dir).join("tokens.txt").is_file())
        .map(|(lang, _)| (*lang).to_string())
        .collect()
}

pub struct PartialTranscriber {
    rec: OnlineRecognizer,
    stream: OnlineStream,
    last: String,
}

impl PartialTranscriber {
    pub fn open(root: &Path, lang: &str, threads: i32) -> Result<Self> {
        let dir = STREAM_DIRS
            .iter()
            .find(|(l, _)| *l == lang)
            .map(|(_, dir)| root.join(dir))
            .ok_or(Error::Create(
                "streaming transcriber: only en and de have a model",
            ))?;
        let cfg = OnlineRecognizerConfig {
            model_config: OnlineModelConfig {
                transducer: OnlineTransducerModelConfig {
                    encoder: Some(file(&dir, "encoder.onnx")?),
                    decoder: Some(file(&dir, "decoder.onnx")?),
                    joiner: Some(file(&dir, "joiner.onnx")?),
                },
                tokens: Some(file(&dir, "tokens.txt")?),
                num_threads: threads.max(1),
                provider: Some("cpu".into()),
                ..Default::default()
            },
            ..Default::default()
        };
        let rec = OnlineRecognizer::create(&cfg).ok_or(Error::Create("streaming transcriber"))?;
        let stream = rec.create_stream();
        Ok(Self {
            rec,
            stream,
            last: String::new(),
        })
    }

    /// Starts a new utterance.
    pub fn reset(&mut self) {
        self.stream = self.rec.create_stream();
        self.last.clear();
    }

    /// Feeds 16 kHz mono samples. The text so far, when it changed.
    pub fn feed(&mut self, samples: &[f32]) -> Option<String> {
        self.stream.accept_waveform(SAMPLE_RATE, samples);
        self.decode()
    }

    /// Ends the input (with silence longer than one block, or the last word is lost) and returns the last change, if any (files and tests).
    pub fn finish(&mut self) -> Option<String> {
        self.stream
            .accept_waveform(SAMPLE_RATE, &vec![0.0; SAMPLE_RATE as usize * 3 / 2]);
        self.stream.input_finished();
        self.decode()
    }

    fn decode(&mut self) -> Option<String> {
        while self.rec.is_ready(&self.stream) {
            self.rec.decode(&self.stream);
        }
        let text = self.rec.get_result(&self.stream)?.text.trim().to_string();
        if text.is_empty() || text == self.last {
            return None;
        }
        self.last.clone_from(&text);
        Some(text)
    }
}
