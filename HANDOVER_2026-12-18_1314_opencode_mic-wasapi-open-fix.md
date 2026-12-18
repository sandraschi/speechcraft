---
created: 2026-12-18T13:14:00+01:00
agent: opencode
status: done
tags: [speechcraft, wasapi, audio, microphone, handover]
pinned_head: 27a0488
pinned_dirty: 0
---

# Handover: WASAPI microphone open fixed

## What's happening right now

Nothing outstanding on the microphone. Live sessions (Gemini Live, the listener, the app)
open the microphone on Goliath again.

## Last concrete action

Commit `27a0488` (`crates/speechcraft-core/src/live/audio.rs`, `README.md`, `HELP.md`,
`docs/ONBOARDING.md`):

- Measured with `cargo run -p speechcraft-dsp --example mic_probe` on Windows 11 Insider
  Dev build 29716: the first open after boot spends about 8.1 s in `build_input_stream`
  (WASAPI `IAudioClient::Initialize`); later opens take 30-70 ms and audio streams
  (96000 samples in 1 s at 48 kHz stereo).
- The old code timed out after 4 s and inserted the device into `MicBook.hung` for the
  life of the process, so every later session in the same process failed with
  `MicError::Hung`.
- Now: default `MIC_OPEN_TIMEOUT` is 15 s (`SPEECHCRAFT_MIC_OPEN_TIMEOUT_S` overrides,
  1..=60), `hung` is a timestamp map with a 120 s `MIC_HUNG_COOLDOWN` (`hung_recently`
  helper), and a late open that succeeds clears the mark at once.

## Next step

Resume the local S2S provider plan in
`HANDOVER_2026-12-18_1206_opencode_local-s2s-realtime1.md`; its microphone blocker is
closed.

## Blockers

None for the microphone.

## Open items from earlier handovers

- `HANDOVER_2026-12-18_1206_opencode_local-s2s-realtime1.md`: microphone blocker closed
  by `27a0488`. The other blockers there (36B weights vs 24 GB VRAM, Fish Audio license)
  stay open.
- `HANDOVER_2026-12-03_0025_claude_gemini-speak.md`: invalid `GEMINI_API_KEY` is still
  open; not touched.

## Context the next agent needs

- Verified: `cargo test -p speechcraft-core` green (new `live::audio::tests` included);
  `cargo fmt --all --check` clean; `cargo clippy -p speechcraft-core --all-targets -- -D
  warnings` clean apart from the pre-existing unused-dependency manifest warning.
- End-to-end check: `speechcraft-mcp.exe listen --router
  http://127.0.0.1:1/api/voice/intent --no-replies --mic C922` printed
  `{"listen":{...,"event":"started","mic":"Microphone (C922 Pro Stream Webcam)",...}}`
  within 8 s.
- On build 29704 (2026-12-07) the open reportedly never returned; that was not reproduced
  on build 29716. If a device times out again it is skipped for 2 minutes, then retried;
  raise `SPEECHCRAFT_MIC_OPEN_TIMEOUT_S` (max 60) for a slow device. `mic_probe` still
  prints each step (`host`, `device`, `config`, `build_input_stream`, `play`).
