//! Local speech subcommands:
//!
//! - `speechcraft-mcp listen`      always-on wake word listener (the speech-mcp wake loop in Rust;
//!   meant to run as a Windows service under nssm, logs JSON lines to stdout)
//! - `speechcraft-mcp transcribe`  transcribe a WAV file with a local model
//! - `speechcraft-mcp models`      which local models are present

use clap::Parser;
use serde_json::json;
use speechcraft_core::listen::{self, ListenConfig};
use speechcraft_local::models::{inventory, model_root};
use speechcraft_local::stt::{Engine, Transcriber};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Parser, Debug)]
#[command(
    name = "speechcraft-mcp listen",
    about = "Always-on wake word listener for the fleet voice bus"
)]
pub struct ListenArgs {
    /// JSON file with a ListenConfig; flags below override it.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Wake phrase (repeatable), plain text: --wake "hey jarvis".
    #[arg(long)]
    wake: Vec<String>,
    /// Phrase sent to the bus without a wake phrase (repeatable): --emergency "stop all robots".
    #[arg(long)]
    emergency: Vec<String>,
    /// Phrase that ends sleep (repeatable).
    #[arg(long)]
    resume: Vec<String>,
    /// Voice bus URL (fleet-agent).
    #[arg(long)]
    router: Option<String>,
    /// Who is speaking, passed to the bus.
    #[arg(long)]
    speaker: Option<String>,
    /// Said after the wake phrase; "" for silence.
    #[arg(long)]
    greeting: Option<String>,
    /// parakeet (DE/EN/EU), sense_voice (JA/ZH/KO/EN), or cohere_transcribe (14-lang).
    #[arg(long)]
    engine: Option<String>,
    /// Language of the text logged while you speak: en, de, or "" for none.
    #[arg(long)]
    partial: Option<String>,
    /// Microphone, part of its name.
    #[arg(long)]
    mic: Option<String>,
    /// Do not speak bus replies (emergency replies are always spoken).
    #[arg(long)]
    no_replies: bool,
    /// Print the effective configuration and exit.
    #[arg(long)]
    print_config: bool,
}

pub(crate) fn engine(name: &str) -> Result<Engine, String> {
    match name.to_lowercase().replace('-', "_").as_str() {
        "parakeet" => Ok(Engine::Parakeet),
        "sense_voice" | "sensevoice" => Ok(Engine::SenseVoice),
        "cohere" | "cohere_transcribe" | "coheretranscribe" => Ok(Engine::CohereTranscribe),
        other => Err(format!(
            "unknown engine {other:?}: use parakeet, sense_voice, or cohere_transcribe"
        )),
    }
}

fn effective(a: &ListenArgs) -> Result<ListenConfig, String> {
    let mut c = match &a.config {
        Some(p) => {
            let text = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?;
            serde_json::from_str::<ListenConfig>(&text)
                .map_err(|e| format!("{}: {e}", p.display()))?
        }
        None => ListenConfig::default(),
    };
    if !a.wake.is_empty() {
        c.wake.clone_from(&a.wake);
    }
    if !a.emergency.is_empty() {
        c.emergency.clone_from(&a.emergency);
    }
    if !a.resume.is_empty() {
        c.resume.clone_from(&a.resume);
    }
    if let Some(v) = &a.router {
        c.router_url.clone_from(v);
    }
    if let Some(v) = &a.speaker {
        c.speaker.clone_from(v);
    }
    if let Some(v) = &a.greeting {
        c.greeting.clone_from(v);
    }
    if let Some(v) = &a.engine {
        c.engine = engine(v)?;
    }
    if let Some(v) = &a.partial {
        if !["", "en", "de"].contains(&v.as_str()) {
            return Err(format!(
                "unknown partial language {v:?}: use en, de or \"\""
            ));
        }
        c.partial.clone_from(v);
    }
    if a.mic.is_some() {
        c.mic.clone_from(&a.mic);
    }
    if a.no_replies {
        c.speak_replies = false;
    }
    Ok(c)
}

pub async fn listen(a: ListenArgs) -> Result<(), Box<dyn std::error::Error>> {
    let cfg = effective(&a)?;
    if a.print_config {
        println!("{}", serde_json::to_string_pretty(&cfg)?);
        return Ok(());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let on_signal = Arc::clone(&stop);
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            on_signal.store(true, Ordering::SeqCst);
        }
    });
    let worker = Arc::clone(&stop);
    tokio::task::spawn_blocking(move || listen::run(cfg, &worker)).await??;
    Ok(())
}

#[derive(Parser, Debug)]
#[command(
    name = "speechcraft-mcp transcribe",
    about = "Transcribe a WAV file with a local model"
)]
pub struct TranscribeArgs {
    /// WAV file (any sample rate, mono).
    file: PathBuf,
    /// parakeet (DE/EN/EU), sense_voice (JA/ZH/KO/EN), or cohere_transcribe (14-lang).
    #[arg(long, default_value = "parakeet")]
    engine: String,
    #[arg(long, default_value_t = 4)]
    threads: i32,
}

pub fn transcribe(a: &TranscribeArgs) -> Result<(), Box<dyn std::error::Error>> {
    let t = Transcriber::open(&model_root(), engine(&a.engine)?, a.threads)?;
    let started = std::time::Instant::now();
    let r = t.transcribe_file(&a.file)?;
    println!(
        "{}",
        json!({"file": a.file, "text": r.text, "lang": r.lang, "engine": r.engine,
               "seconds": r.seconds, "stt_ms": started.elapsed().as_millis() as u64})
    );
    Ok(())
}

#[derive(Parser, Debug)]
#[command(
    name = "speechcraft-mcp clone",
    about = "Make an English offline voice from a WAV recording"
)]
pub struct CloneArgs {
    /// Name of the voice; its id becomes clone-<name>.
    #[arg(long)]
    name: String,
    /// WAV recording with 3 to 30 s of clear speech.
    #[arg(required_unless_present = "remove")]
    file: Option<PathBuf>,
    /// Delete this voice and its recording instead.
    #[arg(long)]
    remove: bool,
}

pub fn clone_voice(a: &CloneArgs) -> Result<(), Box<dyn std::error::Error>> {
    let args = json!({"name": a.name, "path": a.file, "remove": a.remove});
    let res = crate::tools::clone_tool(&args);
    println!("{res}");
    if res["success"] == true {
        Ok(())
    } else {
        Err("no change made".into())
    }
}

pub fn models() -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "{}",
        serde_json::to_string_pretty(&inventory(&model_root()))?
    );
    Ok(())
}
