//! Offline speech to text. Parakeet TDT v3 for German, English and other European languages;
//! SenseVoice for Japanese, Chinese and Korean; Cohere Transcribe for 14-language unified ASR.

use crate::models::{file, file_any, COHERE_DIR, PARAKEET_DIR, SENSE_VOICE_DIR};
use crate::{Error, Result, SAMPLE_RATE};
use sherpa_onnx::{
    OfflineCohereTranscribeModelConfig, OfflineModelConfig, OfflineRecognizer,
    OfflineRecognizerConfig, OfflineSenseVoiceModelConfig, OfflineTransducerModelConfig, Wave,
};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    Parakeet,
    SenseVoice,
    CohereTranscribe,
}

impl Engine {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Engine::Parakeet => "parakeet-tdt-0.6b-v3",
            Engine::SenseVoice => "sense-voice-2024-07-17",
            Engine::CohereTranscribe => "cohere-transcribe-14-lang",
        }
    }

    /// The engine for a language code ("de", "en", "ja" ...): SenseVoice for CJK, else Parakeet.
    #[must_use]
    pub fn for_language(lang: &str) -> Self {
        match lang {
            "ja" | "zh" | "ko" | "yue" => Engine::SenseVoice,
            _ => Engine::Parakeet,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Transcript {
    pub text: String,
    /// Language the model reported, when it reports one (SenseVoice does).
    pub lang: String,
    pub engine: &'static str,
    pub seconds: f32,
}

pub struct Transcriber {
    rec: OfflineRecognizer,
    engine: Engine,
}

impl Transcriber {
    pub fn open(root: &Path, engine: Engine, threads: i32) -> Result<Self> {
        let mut mc = OfflineModelConfig {
            num_threads: threads.max(1),
            provider: Some("cpu".into()),
            ..Default::default()
        };
        match engine {
            Engine::Parakeet => {
                let dir = root.join(PARAKEET_DIR);
                mc.transducer = OfflineTransducerModelConfig {
                    encoder: Some(file(&dir, "encoder.int8.onnx")?),
                    decoder: Some(file(&dir, "decoder.int8.onnx")?),
                    joiner: Some(file(&dir, "joiner.int8.onnx")?),
                };
                mc.model_type = Some("nemo_transducer".into());
                mc.tokens = Some(file(&dir, "tokens.txt")?);
            }
            Engine::SenseVoice => {
                let dir = root.join(SENSE_VOICE_DIR);
                mc.sense_voice = OfflineSenseVoiceModelConfig {
                    model: Some(file(&dir, "model.int8.onnx")?),
                    language: Some("auto".into()),
                    use_itn: true,
                };
                mc.tokens = Some(file(&dir, "tokens.txt")?);
            }
            Engine::CohereTranscribe => {
                let dir = root.join(COHERE_DIR);
                mc.cohere_transcribe = OfflineCohereTranscribeModelConfig {
                    encoder: Some(file_any(&dir, &["encoder.int8.onnx", "encoder.onnx"])?),
                    decoder: Some(file_any(&dir, &["decoder.int8.onnx", "decoder.onnx"])?),
                    language: Some("en".into()),
                    use_punct: true,
                    use_itn: true,
                };
                mc.tokens = Some(file(&dir, "tokens.txt")?);
            }
        }
        let cfg = OfflineRecognizerConfig {
            model_config: mc,
            ..Default::default()
        };
        let rec = OfflineRecognizer::create(&cfg).ok_or(Error::Create(engine.name()))?;
        Ok(Self { rec, engine })
    }

    #[must_use]
    pub fn engine(&self) -> Engine {
        self.engine
    }

    /// Transcribes 16 kHz mono samples.
    #[must_use]
    pub fn transcribe(&self, samples: &[f32]) -> Transcript {
        self.transcribe_at(SAMPLE_RATE, samples)
    }

    /// Transcribes mono samples at any rate (sherpa resamples).
    #[must_use]
    pub fn transcribe_at(&self, sample_rate: i32, samples: &[f32]) -> Transcript {
        let stream = self.rec.create_stream();
        stream.accept_waveform(sample_rate, samples);
        self.rec.decode(&stream);
        let (text, lang) = stream
            .get_result()
            .map(|r| (r.text.trim().to_string(), clean_lang(&r.lang)))
            .unwrap_or_default();
        Transcript {
            text,
            lang,
            engine: self.engine.name(),
            seconds: samples.len() as f32 / sample_rate as f32,
        }
    }

    /// Transcribes a WAV file.
    pub fn transcribe_file(&self, path: &Path) -> Result<Transcript> {
        let wave =
            Wave::read(&path.to_string_lossy()).ok_or_else(|| Error::Audio(path.to_path_buf()))?;
        Ok(self.transcribe_at(wave.sample_rate(), wave.samples()))
    }
}

/// SenseVoice reports "<|ja|>"; keep "ja".
fn clean_lang(raw: &str) -> String {
    raw.trim_matches(|c| c == '<' || c == '>' || c == '|')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cjk_goes_to_sense_voice_and_the_rest_to_parakeet() {
        assert_eq!(Engine::for_language("ja"), Engine::SenseVoice);
        assert_eq!(Engine::for_language("de"), Engine::Parakeet);
        assert_eq!(Engine::for_language("en"), Engine::Parakeet);
    }

    #[test]
    fn lang_tags_are_cleaned() {
        assert_eq!(clean_lang("<|ja|>"), "ja");
        assert_eq!(clean_lang(""), "");
    }

    #[test]
    fn cohere_transcribe_engine_metadata_and_serde() {
        assert_eq!(Engine::CohereTranscribe.name(), "cohere-transcribe-14-lang");
        let json = serde_json::to_string(&Engine::CohereTranscribe).expect("serialize");
        assert_eq!(json, "\"cohere_transcribe\"");
        let parsed: Engine = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed, Engine::CohereTranscribe);
    }
}
