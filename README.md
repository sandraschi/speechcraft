# SpeechCraft

**Speech to text, wake word and spoken output for Windows.** Listening runs offline on your PC. Speaking works offline in English, or with Google's Gemini voices if you add a key.

**[Download for Windows](https://github.com/sandraschi/speechcraft/releases/latest)** (free, open source, no account; the `setup.exe` needs no admin rights)

![SpeechCraft dashboard: status cards on top, a quick speak box, and cards for live talk, the offline listener and narration export](docs/screenshots/01_main.png)

*Dashboard, v0.4.0. Gemini voices and live talk need your own API key.*

![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)
![Rust 1.90+](https://img.shields.io/badge/rust-1.90%2B-orange?logo=rust)
![MCP stdio](https://img.shields.io/badge/MCP-stdio-purple)
![ArtCraft harness](https://img.shields.io/badge/ArtCraft-harness-green)

> **Owner's Manual (Read on iPhone / Tablet / Desktop)**: Download the [**EPUB 3 e-book**](https://github.com/sandraschi/speechcraft/releases/download/v0.4.0/speechcraft-manual-v0.4.0.epub) (Apple Books, Kindle, Kobo, Calibre) or the [**Print-Ready A5 PDF**](https://github.com/sandraschi/speechcraft/releases/download/v0.2.1/speechcraft-manual-v0.2.1.pdf) of version 0.2.1 ([source files](docs/booklet/)).

SpeechCraft is the fleet's Rust voice craft: speaking, listening and live voice sessions on Windows.
What works today (2026-12-24, version 0.4.0): spoken output with Gemini 3.8 Flash TTS (voice plus free-text delivery style) or with an offline English
voice, also one made from a recording, two-way live voice sessions with
Gemini 4 Live (thinking level, live translate, tool relay to the calling app, video frames, text
context) or Fish Audio Realtime1-Mini (`provider: "fish"`, OpenAI Realtime protocol, tool relay,
also pointable at a self-hosted endpoint), and offline in-process wake word + Silero VAD + Parakeet TDT v3 / SenseVoice STT
(`speechcraft-local`, static `sherpa-onnx` 2.0, zero Python) that shows the text while you speak
and names enrolled speakers, served to other craft apps by
`speechcraft-mcp --serve` on 127.0.0.1:14132 alongside the pure-Rust `egui` desktop studio
(Dashboard, Gemini 4 Live, Local Listener, `craft-biz-ui` skins including Baroque Velvet & Gold,
LLM & AI settings, right-sidebar Chat Dock, Command Palette, and Help Center). See
[Status](#status---does-today--next-week--non-goals) for what is real and what is still
scaffolding, and [Roadmap](#roadmap-absorbing-speech-mcp) for the plan to absorb speech-mcp.

Original pitch (2026-11, not all of it built yet):

> Local-First Acoustic Studio, Real-Time Wake Word Coordinator & Neural Voice Command Bus.

SpeechCraft delivers low-latency, zero-panic, pure-Rust voice capabilities to the ArtCraft fleet, uniting wake word detection, ambient speech recognition, prosody shaping, and broadcast audio mastering on Port **14132**.

## Install

**Download** ([latest release](https://github.com/sandraschi/speechcraft/releases/latest), Windows x64):
`speechcraft-0.4.2-setup.exe` installs per user, without admin rights, with a Start Menu entry and
an uninstaller. The plain `speechcraft.exe` (app) and `speechcraft-mcp.exe` (command line and MCP
server) run without installing, and `speechcraft-v0.4.2.mcpb` is the Claude Desktop extension.
`SHA256SUMS.txt` lists the checksums. The exes are unsigned: if Windows SmartScreen asks, choose
"More info", then "Run anyway". The app installs its speech models itself.

**With an agent or from source:** Tell Claude, Cursor, Antigravity, or OpenCode: **Install speechcraft from github sandraschi.**

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install-craft.ps1
```

First run, step by step (models, Gemini key, **microphone permission**, listener service):
[docs/ONBOARDING.md](docs/ONBOARDING.md).

How to use every screen: the [user guide](docs/guide/index.md).

Installs the Windows app and the CLI (Start Menu shortcut, CLI on the user PATH). `-RegisterClients` also registers the MCP exe with the IDEs that are installed. `-Clients cursor,claude-desktop` limits that list. `-Mcpb` installs the Claude Desktop extension bundle.

---

## Feature matrix (2026-12-24)

Checked against the code on 2026-12-24. Details and evidence: [docs/audit/AUDIT_2026-12-24.md](docs/audit/AUDIT_2026-12-24.md);
what is missing: [docs/gaps.md](docs/gaps.md).

| Feature | State | Notes |
|---|---|---|
| Speak text (Gemini 3.8 Flash TTS, 30 voices, delivery style) | Implemented | Needs a Gemini key. App, CLI, HTTP and MCP. |
| Gemini 4 Live sessions (voice, translate, screen snapshots) | Implemented | App Live tab and `/api/v1/live/*`. |
| Fish Audio Realtime as second live provider | Partial | Engine tested against a fake server; the app picker was added 2026-12-24 and has not been run against Fish Audio (no key). |
| Local wake word, VAD and transcription (sherpa-onnx) | Implemented | Local Listener tab, `speechcraft-mcp listen`, MCP `speechcraft_transcribe`. Models are downloaded once. |
| Fleet voice bus client | Implemented | Real HTTP POST to fleet-agent on 10996. An unreachable bus is reported as unreachable, nothing is made up. |
| Timers by voice or typed command | Implemented | Ring in the desktop app while it is open. A timer set over MCP rings on the speakers while that MCP server process is still running; the result says so (`rings`). Timers do not survive a restart. |
| Spoken timeline with WAV export at -16 LUFS | Implemented | ITU-R BS.1770 K-weighting and gating, gain held so the true peak (4x oversampled) stays under -1 dBTP; the status line reports true peak and sample peak. Measured, not a look-ahead limiter. |
| Live spectrum, waveform and level of the microphone | Implemented | Real FFT; flat when the microphone is off. |
| Prosody sliders | Partial | They build a Gemini style line. They are not phoneme or pitch control of the speech. |
| Voice cloning (offline, English) | Partial | A WAV recording with 3 to 30 s of clear speech becomes an offline voice (`speechcraft_clone_voice`, `speechcraft-mcp clone --name anna file.wav`, or the Voiceprint Vault) that `speechcraft_speak`, the Speak buttons and the timeline use. Pocket TTS on this computer, `scripts\fetch-models.ps1 -Only vad,speaker,voice-clone`. Each new voice is measured against its recording: clear English recordings gave 0.45 to 0.67, a French speaker about 0.2, which does not sound like the person. German speakers are not tested. No recording from the microphone, speaking rate has no effect. For your own voice or one whose owner agreed. |
| Live text while a command is spoken | Implemented | English or German, `scripts\fetch-models.ps1 -Only stream-en,stream-de`; grows in steps of about 1.3 s. Tested on recorded clips, not yet through a microphone. The final text comes from the offline model. |
| Speaker identification (Voiceprint Vault, `speechcraft_verify_voiceprint`) | Implemented | A trained speaker model (WeSpeaker CAM++, 29 MB, `scripts\fetch-models.ps1 -Only vad,speaker`) compares voices on this computer; the listener puts the name of an enrolled voice on the commands it sends. Measured on 2026-12-24 on 9 to 13 clean test voices: no wrong voice accepted, 2 of 96 one-second pieces missed, none from 1.5 s up. Not measured on noisy or microphone audio. A recording of the person matches too: not authentication. |
| Saved state (settings, timeline, voiceprints) | Implemented | JSON under `%LOCALAPPDATA%\speechcraft`. |
| MCP server (stdio, 24 tools) | Implemented | Tone tools are marked TEST TONE in their descriptions. The legacy wake tool was removed on 2026-12-24. |
| Welcome screen (craft 3-3-1 pattern) | Implemented | Opens on start until turned off; three starter cards, three readiness pills from real state; Help > Welcome Screen... reopens it; `--screen welcome` for screenshots. Checked by screenshot in the dark Battle skin only. |
| In-app help, onboarding checklist, document stack | Implemented | README, HELP, changelog, gaps and the audit reports are readable inside the app. |
| Offline text-to-speech (Piper or Kokoro through sherpa-onnx) | Implemented, English only | `engine: local` in `speechcraft_speak`, `--say --engine local`, the app's Speak buttons and the timeline export use the installed voice when chosen or when no Gemini key is stored. Install from Settings or with `scripts\fetch-models.ps1 -Only voice-en` (voice 65 MB plus `lexicon-en-us.txt` 6 MB). Run for real on 2026-12-24: the CLI spoke a sentence (3.6 s) and the real-voice test passes; the app's buttons and the offline timeline export were not clicked. English only: sherpa-onnx 2.x has no built-in phonemizer and upstream publishes an English lexicon only, so there is no German offline voice. |
| Trained speaker verification | Implemented | See "Speaker identification" above. It replaced the 32 hand-made features on 2026-12-24. |
| Choosing the playback device | Implemented | The speaker picked in Settings or the Audio Cockpit is used for speech, tones, timer rings and Gemini Live, in the app, the CLI and the MCP server. A saved device that is gone falls back to the Windows default. Checked by unit test and by build, not by ear with two outputs. |
| MP3, FLAC or Opus export, audio editing | Planned | WAV only. |

## Capabilities & Architecture

The list below is the original capability set. Each item carries its real state as checked in the
code on 2026-12-07. Where the audit of 2026-12-24 changed that state, a line "2026-12-24:" says so;
the older lines are kept as history.

- **Acoustic Wake Word Engine**: Offline keyword detection (`wakeywakey`, `hey_jarvis`, `alexa`, `hey_mycroft`), VAD energy gating, spoken greetings, and sleep triggers.
  *Real state: scaffolding.* The keyword templates in `speechcraft-dsp/src/keyword.rs` are
  synthetic envelopes computed from four numbers per word, not recorded or trained models, so they
  cannot recognise the spoken words. A real wake word (sherpa-onnx keyword spotter) is on the roadmap.
  *2026-12-24: the working wake word is the sherpa-onnx keyword spotter in the Local Listener. The
  template detector is still in the code as a LEGACY tool and still cannot recognise words.*
- **Fleet Voice Command Bus**: Direct native routing to fleet-agent (`10996`) for entity execution (`fritz`, `codercraft`, `robotcraft`, `calibre`, `plexy`), with spoken feedback and audible timers.
  *Real state (corrected 2026-12-07): `VoiceBusManager::route_intent` is simulated; it sends
  nothing and makes up replies. The real bus client is the new listener below (`listen::post_intent`).*
  *2026-12-24: fixed. `route_intent` posts to the router and returns its answer; when the router is
  down the result says `unreachable`. Only timers are handled locally.*
- **Prosody & Phoneme Sculptor**: Interactive sliders for Pitch Semitones, Speech Rate, Chest Warmth, Breathiness, and Acoustic Gravity.
  *Real state: the sliders shape the built-in tone synthesizer, which makes tones, not words. Real
  speech style comes from the Gemini delivery-style text instead.*
  *2026-12-24: the sliders now build that Gemini style text and "Speak" uses it. There is no
  phoneme control; the screen is called Prosody Sculptor.*
- **Spoken Literature Mastering**: Paragraph timeline with non-destructive regeneration and EBU R128 (-16 LUFS) broadcast loudness mastering.
  *Real state: the timeline exists; the loudness meter is plain RMS with the LUFS offset (no
  K-weighting, no gating), so it is not EBU R128 yet.*
  *2026-12-24: fixed. Loudness is measured per ITU-R BS.1770 (K-weighting, 400 ms blocks, absolute
  and relative gate) and the export is normalised to -16 LUFS with the true peak
  (4x oversampled) under -1 dBTP. There is no look-ahead limiter, so it is not a full EBU R128 chain.*
- **7-Locale Multilingual Support**: English, German, French, Spanish, Japanese, Korean, and Chinese.
  *Real state: UI strings in 7 locales.*
- **Voiceprints** (`speechcraft_verify_voiceprint`): *real state: since 2026-12-24 a trained speaker
  model (was 32 hand-made values); it tells voices apart; do not use it for authentication.*
- **Gemini speech and Gemini 4 Live**: *real state: working and tested, see the sections below.*

## Getting Started

```powershell
# Run all workspace tests and MCP smoke verification
.\start.ps1 -Smoke

# Start the native GPU Desktop Studio
.\start.ps1

# Start the MCP stdio server
# (correction 2026-12-07: stdio has no port; the HTTP voice service is --serve on 14132)
# (correction 2026-12-24: the switch is -Mcp; start.ps1 has no -Headless. The server is
#  hand-written Rust JSON-RPC, not FastMCP.)
.\start.ps1 -Mcp

# Open the app on one screen (dashboard, live, listener, cockpit, prosody, timeline, vault, llm, settings, help)
cargo run -p speechcraft-app -- --screen timeline

# Synthesize speech directly via CLI
cargo run -p speechcraft-mcp -- --synthesize "Hello fleet"

# Enumerate physical microphone input devices
cargo run -p speechcraft-mcp -- --list-devices
```

## MCP tools (stdio, 24 tools)

(This section was headed "FastMCP Tools (Port 14132)" until 2026-12-24. The server is hand-written
Rust, and stdio has no port.)

SpeechCraft exposes standard MCP 2026-07-28 JSON-RPC tools over stdio (stdio has no port; the
old heading's 14132 is the `--serve` HTTP port). `speechcraft_configure_wake`,
`speechcraft_synthesize` and `speechcraft_export_wav` work on the
scaffolding described above; `speechcraft_speak` is real speech.

- `speechcraft_status`: Get studio status, active wake word, sensitivity, and control port.
- `speechcraft_list_audio_devices`: Enumerate physical input microphones and audio interfaces.
- `speechcraft_configure_wake` (removed on 2026-12-24): Configure keyword (`wakeywakey`, `hey_jarvis`, `alexa`, `hey_mycroft`), sensitivity, and greeting.
- `speechcraft_route_intent`: Route natural voice commands to fleet agent bus (`10996`).
- `speechcraft_synthesize`: Synthesize vocal audio with prosody shaping and optional host speaker playback.
- `speechcraft_export_wav`: Generate broadcast-mastered EBU R128 (-16 LUFS) WAV byte buffer.
- `speechcraft_verify_voiceprint`: Tell whether 16 kHz audio sounds like an enrolled voice (trained speaker model). Not authentication.
- `speechcraft_list_voiceprints`: List enrolled voices, without the voice vectors.
- `speechcraft_timeline_manage`: Manage spoken literature multitrack timeline paragraphs.
- `speechcraft_speak`: Speak a text with Gemini 3.8 Flash TTS, a voice and a delivery style.
- `speechcraft_stop_speaking`: Stop what is being spoken.
- `speechcraft_voices`: The 30 Gemini voices with gender and character.

Added since that list was written (24 tools in total since 2026-12-24, same list as `mcpb/manifest.json`):

- `speechcraft_clone_voice`: Make an English offline voice from a WAV recording, or delete one.
- `speechcraft_transcribe`: Transcribe a WAV file offline with the local sherpa-onnx models.
- `speechcraft_models`: Which local speech models are installed.
- `speechcraft_list_output_devices`: Enumerate speakers and other outputs.
- `speechcraft_probe_router`: Check whether the fleet voice bus answers.
- `speechcraft_get_settings`: The saved settings.
- `speechcraft_skill_read`: Read the bundled agent skill.
- `speechcraft_llm_status`, `speechcraft_llm_list_models`, `speechcraft_llm_select`,
  `speechcraft_llm_set_key`, `speechcraft_llm_evict`, `speechcraft_llm_test`: the shared craft LLM
  configuration behind the chat dock.

State on 2026-12-24: `speechcraft_export_wav` now uses the BS.1770 loudness code;
`speechcraft_synthesize` and `speechcraft_configure_wake` are marked LEGACY (tones and synthetic
templates); `speechcraft_verify_voiceprint` uses a trained speaker model and is not authentication;
`speechcraft_route_intent` really posts to the router.

Changed later on 2026-12-24: `speechcraft_configure_wake` and the energy-template detector behind
it are removed (the working wake word is `speechcraft-mcp listen`). `speechcraft_speak` takes
`engine` (`gemini` or `local`) and `speed`; `speechcraft_voices` also lists the installed offline
voices; `speechcraft_export_wav` reports `true_peak_db`; a timer set with `speechcraft_route_intent`
rings while the server runs.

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
| `GET /api/v1/health` | Up, model, where the key comes from (never the key); since 2026-12-24 also `ok` and `problems`, the speech engine, installed models, microphones and speaker, the always-on listener (`listening`, `stopped`, `stale`) and, with `?deep=true`, whether the voice bus router answers. Same report: `speechcraft-mcp --health` |
| `GET /api/v1/voices` | The voices |
| `POST /api/v1/speak` | `{text, voice?, style?, model?}`, answers when spoken; `?wait=false` answers at once |
| `POST /api/v1/tts` | Same body, returns `audio/wav` without playing |
| `POST /api/v1/stop` | Stop speaking |

## Status - does today / next week / non-goals

**Does today (2026-12-24, 0.4.0):** everything marked Implemented in the feature matrix above. 5 crates
(`speechcraft-core`, `-dsp`, `-local`, `-mcp`, `-app`). `cargo test --workspace`: 158 passed, 0
failed, 24 ignored (the ignored ones need the local models, a key or an audio device). The app Live
tab can start Gemini or Fish sessions; the Fish path in the app is untested against the real
service. The voice bus, loudness and saved state are real now. The paragraphs below are the earlier
status notes, kept as written.

**Does today (2026-12-07):** Gemini 3.8 Flash TTS speak service and Gemini 4 Live session engine
(`--serve`, 127.0.0.1:14132), Gemini Live studio tab in the app, 4 crates, about 11k lines of Rust,
97 test functions. Added 2026-12-18: Fish Audio Realtime1-Mini as the `fish` live provider
(OpenAI Realtime protocol) next to Gemini; the app Live tab still starts Gemini only. Wake word,
voiceprint and loudness mastering were scaffolding then (see Capabilities for today); local STT is in
`speechcraft-local`.

*As of 2026-11:* 4-crate Rust ArtCraft (dsp-first), port 14132; timeline
editor + visualizer momentum; 20 test fns.

**Next week:** PRD (native-vs-sidecar map, bus contract pin, latency
budget); DSP fixture tests (WAV → transcript, no mic); transcribe-sim
recipe.

**Non-goals:** single wake listener fleet-wide (bus doctrine); no mic in
CI, ever.

## Lineage - the Storytold craft-app pattern

Storytold ArtCraft ([storytold/artcraft](https://github.com/storytold/artcraft), "the IDE for artists") was the starting point. The 16 craft apps in the Storytold stable each ship one binary that is both the human CLI and the agent MCP server (stdio), headless-first, with `run.json` + report artifacts. That modus operandi and harness is what this repo implements; the code here is independent, the pattern is shared.

## Live voice sessions: Gemini Live (added 2026-12-03)

Real-time, two-way voice with Gemini Live (model `gemini-4-live`, voice `Algenib`), for apps
that want a talking persona (OrganCraft uses it for a Johann Sebastian Bach conversation).
One session at a time; the Gemini key comes from the same place as speech (never logged or
returned). Microphone 16 kHz in, speaker 24 kHz out, default devices. `--serve` adds:

| Route | What it does |
|---|---|
| `POST /api/v1/live/start` | `LiveStart` JSON (app, system_instruction, tools, tool_port, allowed_tools, audio_mode, provider? ...). 200 `{success, session_id}`; 409 `{success, error, owner}` when a session runs; 400 bad body; 503 no key, no audio device or cannot connect |
| `POST /api/v1/live/stop` | Always 200. Signals the session and waits at most 1.5 s for it to end; `stopped` says whether it already did (a session stuck in a reconnect ends by itself a moment later, see `status`) |
| `POST /api/v1/live/update` | `{allowed_tools?, audio_mode?, note?}`; 409 when no session |
| `POST /api/v1/live/context` | `{text, role?, turn_complete?}` adds text context to the session; 200, 400, or 409 when no session |
| `POST /api/v1/live/video` | raw `image/jpeg` body or `{"jpeg_base64": "..."}` (up to 2 MB) sends a video frame; 200, 400, or 409 |
| `POST /api/v1/live/talk` | `{"down": bool}` hold-to-talk (also interrupts the model) |
| `POST /api/v1/live/gate` | `{"external_sound": bool}` the app's own sound is playing (speaker mode) |
| `GET /api/v1/live/events?since=N` | `{events, next, status}` transcripts, state, tool and error events |
| `GET /api/v1/live/status` | `{active, app, session_id, audio_mode, provider, allowed_tools, seconds}` |

Manual check without any app: `speechcraft-mcp live-try --seconds 30` (add `--headphones` when
wearing them). It talks German with a test persona, no tools, and prints the transcripts.
In debug builds only, `SPEECHCRAFT_LIVE_ENDPOINT=ws://127.0.0.1:<port>` points sessions at a
fake server and uses a device-free audio (tests); release builds ignore it.

`live-try --no-audio` opens neither microphone nor speaker and only checks key, TLS and setup
against the real service. A microphone that does not open within 8 s is reported as an error
instead of hanging the caller.

## Fish Audio Realtime1-Mini: the second live provider (added 2026-12-18)

`live/start` accepts `"provider": "gemini"` (default, unchanged) or `"provider": "fish"`.
`fish` speaks Fish Audio's Realtime endpoint for Realtime1-Mini over the OpenAI Realtime GA
event protocol; the transport defaults to `wss://api.fish.audio/v1/realtime?model=realtime-1-mini`.
`speechcraft-core` has `live/proto_openai.rs` (session.update, input_audio_buffer.append,
function_call_output, parser) and the worker picks the wire by provider; the Gemini proto is
untouched. Audio format matches the existing pipeline: 16 kHz mono PCM in, 24 kHz out.

```powershell
speechcraft-mcp --set-fish-key          # or set FISH_API_KEY
speechcraft-mcp live-try --provider fish --seconds 30   # add --headphones if wearing them
```

- Key: Windows Credential Manager (`speechcraft`/`fish`), else `FISH_API_KEY`. Never logged or
  returned. Errors carry the Fish code/message, not the key.
- Voice: `voice` takes a Fish Audio voice ID (32 lowercase hex characters); anything else
  (including the Gemini voice names) is omitted and the server's default Reese voice is used.
- Tools: `tools` are sent as OpenAI `function` declarations; model calls are relayed to
  `tool_port` exactly as for Gemini and answered as `conversation.item.create` /
  `function_call_output`. The server continues the reply by itself after the result.
- Transcripts: caller turns (`input_audio_buffer_transcription`) and model sentence deltas are
  logged as `transcript` events, like Gemini.
- Not in the protocol, so ignored for `fish`: video frames, `gemini-4-live-translate`, thinking
  levels, `turn_complete` on context updates, and the speaker-mode `audioStreamEnd` (headphones
  mode is the natural match; speaker mode simply pauses microphone appends while the model speaks,
  which `fish.clock: "wall"` supports). A reconnect starts a new conversation (no resumption
  handle).
- Self-hosted endpoint: set `SPEECHCRAFT_FISH_URL` to an OpenAI-Realtime-compatible WebSocket
  (for example `ws://127.0.0.1:PORT/v1/realtime`); `?model=realtime-1-mini` is appended unless
  the URL already names a model. The open weights are not bundled here: the 36B Thinker plus ATD
  and a streaming TTS do not fit a 24 GB GPU, so this machine uses the hosted API. The desktop
  app's Live tab still starts Gemini sessions only; the HTTP routes and `live-try` take both
  providers.

## Local speech and the always-on listener (added 2026-12-07)

In process through k2-fsa's `sherpa-onnx` crate (crate `speechcraft-local`), no Python:

| Piece | Model | Languages |
|---|---|---|
| Speech to text | Parakeet TDT 0.6B v3 int8 | German, English, 23 more European |
| Speech to text | SenseVoice int8 2024-07-17 | Japanese, Chinese, Korean, Cantonese, English |
| Wake word | zipformer keyword spotter 3.3M, plain-text phrases | English phrases |
| Voice activity | Silero VAD | any |

```powershell
powershell -File scripts\fetch-models.ps1            # about 900 MB, once, to %LOCALAPPDATA%\speechcraft\models
speechcraft-mcp models                               # which models are present
speechcraft-mcp transcribe clip.wav --engine parakeet  # or sense_voice
speechcraft-mcp listen --wake "hey jarvis" --emergency "stop all robots"
speechcraft-mcp listen --print-config                # all settings; --config file.json to load them
```

`listen` is the Rust successor of speech-mcp's wake loop: wake phrase, greeting, the command cut
at your pause (not a fixed 6 s), local speech to text, `POST` to fleet-agent
(`http://127.0.0.1:10996/api/voice/intent`, VOICE_COMMAND_BUS.md section 3), spoken reply.
Emergency phrases need no wake phrase and are heard in every state. Saying "sleep sleep" in a
command pauses it until a resume phrase (default "wakey wakey"). JSON log lines on stdout.
`scripts\install-listener-service.ps1` installs it under nssm (`-User` to run as your account).

Measured on Goliath (CPU, int8): German 2.8 s clip in 187 ms, English 16.7 s in 963 ms, Japanese
7.2 s in 182 ms. Model tests use the models' own clips: `cargo test -p speechcraft-local -p
speechcraft-core -- --ignored`.

**Resolved (2026-12-18, Windows Insider Dev build 29716):** the first microphone open after
boot can spend about 8 s in WASAPI `IAudioClient::Initialize` while the audio stack starts
(measured with `cargo run -p speechcraft-dsp --example mic_probe`; later opens take under
100 ms). The old 4 s open timeout treated that as a hung device and kept it marked hung for
the life of the process, so every live session failed. On build 29704 (2026-12-07) the same
open never returned for Rust binaries while PortAudio from Python opened the same mic; the
PortAudio step was not involved in the 2026-12-18 measurement. The default open timeout is
now 15 s (`SPEECHCRAFT_MIC_OPEN_TIMEOUT_S` sets it, 1..=60), a timed-out microphone is
skipped for 2 minutes instead of forever, and a late open that succeeds clears the mark at
once.

## Ports

- **14132** is the HTTP voice service, `speechcraft-mcp --serve` (127.0.0.1 only). It is the only
  SpeechCraft process that listens on a port.
- The desktop app and the stdio MCP server accept `--control <port>` (default 14132), but neither
  opens a listener; the value is only shown in status and smoke output. Running the app and
  `--serve` at the same time is therefore fine. (The 2026-12-03 handover worried about a clash;
  checked 2026-12-07, there is none.)
- Live tool calls are relayed to the *calling* app's own control port (for example OrganCraft on
  14134), given as `tool_port` in `LiveStart`.

## Roadmap: absorbing speech-mcp

The plan since 2026-11 has been that SpeechCraft replaces the Python `speech-mcp` server. That has
not happened yet. The intended route is a rebuild, not a line-by-line port:

- **Local STT, VAD, wake word, diarization and Kokoro TTS in process** through k2-fsa's official
  `sherpa-onnx` Rust crate (SenseVoice and Parakeet offline, streaming zipformer, Silero VAD,
  keyword spotter, speaker embeddings). This replaces the FunASR sidecar and the scaffolding above.
- **Cohere Transcribe (`cohere_transcribe`)**: `Engine::CohereTranscribe` is now wired in `speechcraft-local`, `speechcraft-mcp` (`--engine cohere_transcribe`), and `speechcraft-app` via `sherpa-onnx 2.0.3` `OfflineCohereTranscribeModelConfig` (reads `encoder.int8.onnx`/`encoder.onnx`, `decoder.int8.onnx`/`decoder.onnx`, and `tokens.txt` under `%LOCALAPPDATA%\speechcraft\models\sherpa-onnx-cohere-transcribe-14-lang-int8-2026-04-01`). Tracking upstream v2 Nano export at [k2-fsa/sherpa-onnx#4418](https://github.com/k2-fsa/sherpa-onnx/issues/4418).
- **Cloud providers** over HTTP: Gemini (already here), MAI-Transcribe 2.5 for STT.
- **Batch jobs**: transcribe a file, subtitles, audiobook.
- **Left behind** unless asked for: speech-mcp's older or weaker engines and its side features that
  are not speech (assistant orchestration, memory, docs Q&A, macros).

speech-mcp stays in service until SpeechCraft covers what its clients use.
