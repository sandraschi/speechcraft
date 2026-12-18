---
created: 2026-12-18T12:06:00+01:00
agent: opencode
status: in-progress
tags: [speechcraft, local-s2s, realtime1-mini, voice, handover]
pinned_head: a1db22c
pinned_dirty: 0
---

# Handover: local speech-to-speech (Fish Audio Realtime1-Mini) beside Gemini 4 Live

## What's happening right now

The plan is to add a local speech-to-speech provider to SpeechCraft, complementing the
existing cloud Gemini 4 Live path (`gemini-4-live`), following the Fish Audio
Realtime1-Mini release. No code has been written for it yet. The first task in this
thread is fixing the open WASAPI microphone hang that blocks every live session on
Goliath.

## Last concrete action

- Surveyed the repo at `a1db22c` (clean tree): `speechcraft-core/src/live/` is the
  Gemini Live stack (`proto.rs`, `worker.rs`, `session.rs`, `relay.rs`, `gate.rs`,
  `audio.rs`, `mic.rs`, `events.rs`); `speechcraft-local` has local STT/VAD/wake via
  sherpa-onnx; no local S2S exists anywhere.
- Checked the Realtime1-Mini sources: Fish Audio page and the HF collection
  `fishaudio/fish-audio-realtime1-mini` (`realtime1-mini-thinker` 36B,
  `realtime1-mini-atd` 5B). No repo files changed.

## Next step

Fix the microphone blocker: `cargo run -p speechcraft-dsp --example mic_probe` hangs in
WASAPI `IAudioClient::Initialize` on Goliath (Windows Insider Dev build 29704), while
PortAudio from Python opens the same mic. Reproduce with `mic_probe`, find the step, and
change the capture open path so live sessions open the microphone.

## Blockers

- **Mic hang:** documented 2026-12-07 in README (Open section). Affects Gemini Live and
  any cpal/`wasapi`-crate capture from this repo on this machine. Being worked now.
- **Weights do not fit a 4090:** thinker is 36B (plus 5B `atd`), ~72 GB bf16 / ~36 GB
  fp8 vs 24 GB VRAM. A local run needs a quantised build and vLLM/SGLang (WSL2 on this
  Windows host). The Fish cloud API ($1.20/hr, OpenAI-Realtime-compatible) is the cheap
  way to build and test the provider first.
- **License:** Fish Audio Community License v1.1 - free under $500k revenue, needs
  "Built with Fish Audio" attribution; hosted-service use needs a separate license.

## Open items from earlier handovers

From `HANDOVER_2026-12-03_0025_claude_gemini-speak.md`:
- Invalid `GEMINI_API_KEY`; store a valid key with `speechcraft-mcp --set-gemini-key`.
  Still open (Gemini Live needs it).
- Port 14132 shared with app control port concern: resolved per README (checked
  2026-12-07, the app and stdio MCP open no listener; only `--serve` listens).
- Nov 13 WIP in `crates/speechcraft-app/src/main.rs`: not present at `a1db22c`; tree
  is clean.

## Context the next agent needs

- Gemini wire format lives in `crates/speechcraft-core/src/live/proto.rs`
  (`setup_message`, `realtimeInput.audio`, `serverContent`). `session.rs:300` already
  honours a per-session `endpoint` override, but the message shapes are Gemini-only.
- Planned provider split: `live/proto_openai.rs` (`session.update`,
  `input_audio_buffer.append`, `response.audio.delta`, `conversation.item.*`),
  a `LiveProvider { Gemini, OpenAiRealtime }` on `LiveStart`/`LiveConfig`, and a small
  trait so `worker.rs` stops hard-wiring one wire format. Surrounding machinery
  (tungstenite transport, reconnect/backoff, `AudioIo`, `gate.rs` barge-in,
  `relay.rs` tool calls, `events.rs`, HTTP routes) is reusable untouched.
- Audio matches: 16 kHz mono PCM in, 24 kHz out; Realtime1-Mini accepts 16-bit PCM
  (G.711 not needed for a local mic).
- Realtime1-Mini has no equivalent of Gemini's video frames, live translate, thinking
  levels or context update - keep Gemini 4 Live as the cloud/provider of record for
  those; local S2S is the offline/no-key path.
- Defaults stay Gemini; no behaviour change for existing callers.
- Fish hosted API: `base_url="https://api.fish.audio/v1"` (OpenAI SDK / Realtime API
  wire protocol), model `realtime-1-mini`, key env `FISH_API_KEY`. Treat the vendor
  benchmark numbers as vendor-selected claims until reproduced.
- Files to read before changing anything:
  `crates/speechcraft-core/src/live/{proto,worker,session,audio}.rs`,
  `crates/speechcraft-dsp/src/capture.rs`,
  `crates/speechcraft-dsp/examples/mic_probe.rs`.
