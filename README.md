# SpeechCraft

![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)
![Rust 1.90+](https://img.shields.io/badge/rust-1.90%2B-orange?logo=rust)
![MCP stdio](https://img.shields.io/badge/MCP-stdio-purple)
![ArtCraft harness](https://img.shields.io/badge/ArtCraft-harness-green)

> Local-First Acoustic Studio, Real-Time Wake Word Coordinator & Neural Voice Command Bus.

SpeechCraft delivers low-latency, zero-panic, pure-Rust voice capabilities to the ArtCraft fleet, uniting wake word detection, ambient speech recognition, prosody shaping, and broadcast audio mastering on Port **14132**.

## Install

Tell Claude, Cursor, Antigravity, or OpenCode: **Install speechcraft from github sandraschi.**

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install-craft.ps1
```

Installs the Windows app and the CLI (Start Menu shortcut, CLI on the user PATH). `-RegisterClients` also registers the MCP exe with the IDEs that are installed. `-Clients cursor,claude-desktop` limits that list. `-Mcpb` installs the Claude Desktop extension bundle.

---

## Capabilities & Architecture

- **Acoustic Wake Word Engine**: Offline keyword detection (`wakeywakey`, `hey_jarvis`, `alexa`, `hey_mycroft`), VAD energy gating, spoken greetings, and sleep triggers.
- **Fleet Voice Command Bus**: Direct native routing to fleet-agent (`10996`) for entity execution (`fritz`, `codercraft`, `robotcraft`, `calibre`, `plexy`), with spoken feedback and audible timers.
- **Prosody & Phoneme Sculptor**: Interactive sliders for Pitch Semitones, Speech Rate, Chest Warmth, Breathiness, and Acoustic Gravity.
- **Spoken Literature Mastering**: Paragraph timeline with non-destructive regeneration and EBU R128 (-16 LUFS) broadcast loudness mastering.
- **7-Locale Multilingual Support**: English, German, French, Spanish, Japanese, Korean, and Chinese.

## Getting Started

```powershell
# Run all workspace tests and MCP smoke verification
.\start.ps1 -Smoke

# Start the native GPU Desktop Studio
.\start.ps1

# Start the FastMCP stdio server (Port 14132)
.\start.ps1 -Headless

# Synthesize speech directly via CLI
cargo run -p speechcraft-mcp -- --synthesize "Hello fleet"

# Enumerate physical microphone input devices
cargo run -p speechcraft-mcp -- --list-devices
```

## FastMCP Tools (Port 14132)

SpeechCraft exposes standard MCP 2026-07-28 JSON-RPC tools over stdio:

- `speechcraft_status`: Get studio status, active wake word, sensitivity, and control port.
- `speechcraft_list_audio_devices`: Enumerate physical input microphones and audio interfaces.
- `speechcraft_configure_wake`: Configure keyword (`wakeywakey`, `hey_jarvis`, `alexa`, `hey_mycroft`), sensitivity, and greeting.
- `speechcraft_route_intent`: Route natural voice commands to fleet agent bus (`10996`).
- `speechcraft_synthesize`: Synthesize vocal audio with prosody shaping and optional host speaker playback.
- `speechcraft_export_wav`: Generate broadcast-mastered EBU R128 (-16 LUFS) WAV byte buffer.
- `speechcraft_verify_voiceprint`: Authenticate 16kHz audio against enrolled biometric voiceprints.
- `speechcraft_list_voiceprints`: List registered voiceprints and 32-dim biometric embeddings.
- `speechcraft_timeline_manage`: Manage spoken literature multitrack timeline paragraphs.
- `speechcraft_speak`: Speak a text with Gemini 3.8 Flash TTS, a voice and a delivery style.
- `speechcraft_stop_speaking`: Stop what is being spoken.
- `speechcraft_voices`: The 30 Gemini voices with gender and character.

## Real speech: Gemini 3.8 Flash TTS (added 2026-12-03)

The built-in synthesizer makes tones, not words. Real speech comes from Google's
`gemini-3.8-flash-tts`, which takes a voice and a free-text delivery style ("deep, slow and
dignified bass voice of an elderly German cantor"). Audio plays through the default output
device (CPAL) and can be stopped at any time.

```powershell
# Store a Google AI Studio key in Windows Credential Manager (read from stdin, never echoed)
speechcraft-mcp --set-gemini-key
# Say something
speechcraft-mcp --say "Soli Deo Gloria" --voice Algenib --style "deep, slow and solemn"
# Local voice service for other craft apps (OrganCraft uses it)
speechcraft-mcp --serve
```

Key order: Credential Manager (`speechcraft`/`gemini`), then `GOOGLE_API_KEY`, then
`GEMINI_API_KEY`. `--serve` listens on 127.0.0.1:14132:

| Route | What it does |
|---|---|
| `GET /api/v1/health` | Up, model, where the key comes from (never the key) |
| `GET /api/v1/voices` | The voices |
| `POST /api/v1/speak` | `{text, voice?, style?, model?}`, answers when spoken; `?wait=false` answers at once |
| `POST /api/v1/tts` | Same body, returns `audio/wav` without playing |
| `POST /api/v1/stop` | Stop speaking |

## Status — does today / next week / non-goals

**Does today:** 4-crate Rust ArtCraft (dsp-first), port 14132; timeline
editor + visualizer momentum; 20 test fns.

**Next week:** PRD (native-vs-sidecar map, bus contract pin, latency
budget); DSP fixture tests (WAV → transcript, no mic); transcribe-sim
recipe.

**Non-goals:** single wake listener fleet-wide (bus doctrine); no mic in
CI, ever.

## Lineage — the Storytold craft-app pattern

Storytold ArtCraft ([storytold/artcraft](https://github.com/storytold/artcraft) — "the IDE for artists") was the starting point. The 16 craft apps in the Storytold stable each ship one binary that is both the human CLI and the agent MCP server (stdio), headless-first, with `run.json` + report artifacts. That modus operandi and harness is what this repo implements; the code here is independent, the pattern is shared.

## Live voice sessions: Gemini Live (added 2026-12-03)

Real-time, two-way voice with Gemini Live (model `gemini-4-live`, voice `Algenib`), for apps
that want a talking persona (OrganCraft uses it for a Johann Sebastian Bach conversation).
One session at a time; the Gemini key comes from the same place as speech (never logged or
returned). Microphone 16 kHz in, speaker 24 kHz out, default devices. `--serve` adds:

| Route | What it does |
|---|---|
| `POST /api/v1/live/start` | `LiveStart` JSON (app, system_instruction, tools, tool_port, allowed_tools, audio_mode ...). 200 `{success, session_id}`; 409 `{success, error, owner}` when a session runs; 400 bad body; 503 no key, no audio device or cannot connect |
| `POST /api/v1/live/stop` | Always 200. Signals the session and waits at most 1.5 s for it to end; `stopped` says whether it already did (a session stuck in a reconnect ends by itself a moment later, see `status`) |
| `POST /api/v1/live/update` | `{allowed_tools?, audio_mode?, note?}`; 409 when no session |
| `POST /api/v1/live/talk` | `{"down": bool}` hold-to-talk (also interrupts the model) |
| `POST /api/v1/live/gate` | `{"external_sound": bool}` the app's own sound is playing (speaker mode) |
| `GET /api/v1/live/events?since=N` | `{events, next, status}` transcripts, state, tool and error events |
| `GET /api/v1/live/status` | `{active, app, session_id, audio_mode, allowed_tools, seconds}` |

Manual check without any app: `speechcraft-mcp live-try --seconds 30` (add `--headphones` when
wearing them). It talks German with a test persona, no tools, and prints the transcripts.
In debug builds only, `SPEECHCRAFT_LIVE_ENDPOINT=ws://127.0.0.1:<port>` points sessions at a
fake server and uses a device-free audio (tests); release builds ignore it.

`live-try --no-audio` opens neither microphone nor speaker and only checks key, TLS and setup
against the real service. A microphone that does not open within 8 s is reported as an error
instead of hanging the caller.
