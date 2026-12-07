//! Wake word: sherpa-onnx's streaming keyword spotter with plain-text wake phrases.
//!
//! The spotter wants each phrase as SentencePiece pieces (`"▁HE Y ▁JA R VI S"`). We encode the
//! plain phrase with the model's own `bpe.model` in pure Rust, so users type "hey jarvis" and
//! nothing needs Python.

use crate::models::{file, KWS_DIR};
use crate::{Error, Result, SAMPLE_RATE};
use sentencepiece_rs::SentencePieceProcessor;
use sherpa_onnx::{
    KeywordSpotter, KeywordSpotterConfig, OnlineStream, OnlineTransducerModelConfig,
};
use std::path::Path;

/// A wake phrase and how eager the spotter is about it.
#[derive(Debug, Clone)]
pub struct WakePhrase {
    /// Plain text, any case: "hey jarvis".
    pub text: String,
    /// Boost for this phrase (sherpa default 1.0; higher finds it more easily).
    pub boost: f32,
    /// Trigger threshold 0..1 (sherpa default 0.25; higher means fewer false wakes).
    pub threshold: f32,
}

impl WakePhrase {
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_string(),
            boost: 1.5,
            threshold: 0.3,
        }
    }

    /// The label reported when the phrase is heard: upper case, words joined by `_`.
    #[must_use]
    pub fn label(&self) -> String {
        self.text
            .split_whitespace()
            .map(str::to_uppercase)
            .collect::<Vec<_>>()
            .join("_")
    }
}

/// Encodes wake phrases into the keyword lines the spotter reads.
pub struct PhraseEncoder {
    sp: SentencePieceProcessor,
}

impl PhraseEncoder {
    pub fn open(kws_dir: &Path) -> Result<Self> {
        let path = kws_dir.join("bpe.model");
        if !path.is_file() {
            return Err(Error::MissingModel(path));
        }
        let sp =
            SentencePieceProcessor::open(&path).map_err(|e| Error::Tokenizer(e.to_string()))?;
        Ok(Self { sp })
    }

    /// The pieces for one phrase, for example "▁HE Y ▁JA R VI S".
    pub fn pieces(&self, text: &str) -> Result<String> {
        let upper = text
            .split_whitespace()
            .map(str::to_uppercase)
            .collect::<Vec<_>>()
            .join(" ");
        let pieces = self
            .sp
            .encode(&upper)
            .map_err(|e| Error::Tokenizer(e.to_string()))?;
        Ok(pieces.join(" "))
    }

    /// One keywords line: `pieces :boost #threshold @LABEL`.
    pub fn line(&self, phrase: &WakePhrase) -> Result<String> {
        Ok(format!(
            "{} :{} #{} @{}",
            self.pieces(&phrase.text)?,
            phrase.boost,
            phrase.threshold,
            phrase.label()
        ))
    }
}

/// Listens to a 16 kHz stream and reports wake phrases.
pub struct WakeSpotter {
    spotter: KeywordSpotter,
    stream: OnlineStream,
}

impl WakeSpotter {
    /// Loads the keyword spotter from `root/KWS_DIR` with the given phrases.
    pub fn open(root: &Path, phrases: &[WakePhrase], threads: i32) -> Result<Self> {
        if phrases.is_empty() {
            return Err(Error::NoKeywords);
        }
        let dir = root.join(KWS_DIR);
        let enc = PhraseEncoder::open(&dir)?;
        let mut lines = Vec::with_capacity(phrases.len());
        for p in phrases {
            lines.push(enc.line(p)?);
        }
        let mut cfg = KeywordSpotterConfig::default();
        cfg.model_config.transducer = OnlineTransducerModelConfig {
            encoder: Some(file(
                &dir,
                "encoder-epoch-12-avg-2-chunk-16-left-64.int8.onnx",
            )?),
            decoder: Some(file(
                &dir,
                "decoder-epoch-12-avg-2-chunk-16-left-64.int8.onnx",
            )?),
            joiner: Some(file(
                &dir,
                "joiner-epoch-12-avg-2-chunk-16-left-64.int8.onnx",
            )?),
        };
        cfg.model_config.tokens = Some(file(&dir, "tokens.txt")?);
        cfg.model_config.num_threads = threads.max(1);
        cfg.keywords_buf = Some(lines.join("\n"));
        let spotter = KeywordSpotter::create(&cfg).ok_or(Error::Create("keyword spotter"))?;
        let stream = spotter.create_stream();
        Ok(Self { spotter, stream })
    }

    /// Feeds 16 kHz mono samples; returns the label of a phrase heard in them, if any.
    pub fn feed(&self, samples: &[f32]) -> Option<String> {
        self.stream.accept_waveform(SAMPLE_RATE, samples);
        let mut heard = None;
        while self.spotter.is_ready(&self.stream) {
            self.spotter.decode(&self.stream);
            if let Some(r) = self.spotter.get_result(&self.stream) {
                if !r.keyword.is_empty() {
                    heard = Some(r.keyword);
                    self.spotter.reset(&self.stream);
                }
            }
        }
        heard
    }

    /// Feeds a short tail of silence so the end of a clip is decoded (files and tests).
    pub fn finish(&self) -> Option<String> {
        self.feed(&vec![0.0; (SAMPLE_RATE as usize) / 2])
    }
}
