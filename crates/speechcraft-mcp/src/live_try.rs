//! `speechcraft-mcp live-try`: a short manual live conversation. Split out of `main.rs`.

use clap::Parser;

/// `speechcraft-mcp live-try`: a short manual live conversation (Gemini Live
/// or Fish Audio Realtime1-Mini) on this computer's default microphone and
/// speaker. German test persona, no tools.
#[derive(Parser, Debug)]
#[command(name = "speechcraft-mcp live-try")]
pub struct LiveTryArgs {
    /// How long to run, in seconds.
    #[arg(long, default_value_t = 30)]
    seconds: u64,

    /// Service: gemini (Gemini 4 Live, default) or fish (Fish Audio
    /// Realtime1-Mini via the OpenAI Realtime protocol).
    #[arg(long, default_value = "gemini")]
    provider: String,

    /// Headphones: the microphone stays open while the model speaks. Without
    /// it (speaker mode) the microphone is gated while he speaks.
    #[arg(long)]
    headphones: bool,

    /// No microphone and no speaker: only checks that the connection and
    /// setup work (TLS, key, model), nothing is heard.
    #[arg(long)]
    no_audio: bool,

    /// Microphone (part of its name, case ignored); default SPEECHCRAFT_LIVE_MIC,
    /// then the automatic choice (default input, then a "Broadcast" input).
    #[arg(long)]
    mic: Option<String>,
}

pub fn live_try(a: &LiveTryArgs) -> Result<(), Box<dyn std::error::Error>> {
    use speechcraft_core::live::audio::{AudioIo, CpalAudio, NullAudio};
    use speechcraft_core::live::mic;
    use speechcraft_core::live::proto::{AudioMode, LiveProvider};
    use speechcraft_core::live::session::{manager, LiveStart};
    use std::time::{Duration, Instant};

    let provider = match a.provider.to_ascii_lowercase().as_str() {
        "gemini" => LiveProvider::Gemini,
        "fish" | "realtime-1-mini" => LiveProvider::Fish,
        other => return Err(format!("unknown provider {other}: use gemini or fish").into()),
    };

    let audio: Box<dyn AudioIo> = if a.no_audio {
        Box::new(NullAudio)
    } else {
        let env_mic = std::env::var(mic::MIC_ENV).ok();
        let wanted = mic::wanted(a.mic.as_deref(), env_mic.as_deref(), None);
        let audio = CpalAudio::open_with(wanted.as_deref()).map_err(|f| f.message)?;
        eprintln!("[live-try] microphone: {}", audio.input_device());
        Box::new(audio)
    };
    let start = LiveStart {
        app: "live-try".into(),
        system_instruction: "Du bist ein freundlicher Gespraechspartner fuer einen kurzen \
            Test. Sprich Deutsch, mit tiefer, ruhiger Stimme, in ein oder zwei kurzen Saetzen."
            .into(),
        voice: None,
        model: None,
        tools: Vec::new(),
        tool_port: 0,
        allowed_tools: Vec::new(),
        audio_mode: if a.headphones {
            AudioMode::Headphones
        } else {
            AudioMode::Speaker
        },
        provider,
        input_device: None,
        thinking_level: None,
        translation: None,
        endpoint: None,
        lease: None,
    };
    let m = manager();
    let id = m.start(start, audio).map_err(|e| e.to_string())?;
    eprintln!(
        "[live-try] session {id} on {} for {} s ({} mode); speak now",
        provider.label(),
        a.seconds,
        if a.headphones {
            "headphones"
        } else {
            "speaker"
        }
    );
    let end = Instant::now() + Duration::from_secs(a.seconds);
    let mut since = 0;
    let show = |since: &mut u64| {
        let (events, next) = m.events(*since);
        *since = next;
        for e in events {
            if e.kind == "transcript" && e.data["final"] != true {
                continue;
            }
            println!("[{}] {}", e.kind, e.data);
        }
    };
    while Instant::now() < end && m.status()["active"] == true {
        show(&mut since);
        std::thread::sleep(Duration::from_millis(100));
    }
    m.stop();
    show(&mut since);
    Ok(())
}
