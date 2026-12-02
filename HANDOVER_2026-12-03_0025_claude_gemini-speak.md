---
created: 2026-12-03T00:25+01:00
agent: claude (Opus 5.5, Claude Code session 018dTunmqR6Bwdcf6BfsPP8i)
status: done, CI pending on the last push
tags: [speechcraft, gemini-tts, cpal, http, mcp]
pinned_head: b535895
pinned_dirty: true (speechcraft-app WIP from Nov 13 and scripts/install-craft.ps1, not mine, untouched)
---

# Handover: real speech in SpeechCraft (2026-12-03)

Context: OrganCraft needed a voice service with delivery style for its chat personas; speech-mcp
takes a voice but no style. SpeechCraft's own synth produces tones (sine harmonics), not speech.

## What exists now (commit b535895)

- `speechcraft-core::speak`: Gemini 3.8 Flash TTS (`gemini-3.8-flash-tts`), voice plus
  `speech_metadata.style`, 30 voices with gender and character, RIFF and raw L16 decoding.
  Key order: Credential Manager (`speechcraft`/`gemini`), GOOGLE_API_KEY, GEMINI_API_KEY.
  Errors carry Google's message and the key source, never the key.
- `speechcraft-dsp::player`: CPAL default output, stop flag, linear resampling, drains 120 ms.
- `speechcraft-mcp`: `--serve` (tiny_http, 127.0.0.1:14132), `--say/--voice/--style`,
  `--set-gemini-key` (stdin). MCP tools `speechcraft_speak`, `speechcraft_stop_speaking`,
  `speechcraft_voices`. README section added.
- `/api/v1/speak` answers after playback by default (an inverted `wait` flag was fixed before
  the commit); `?wait=false` answers at once.

## Verified

- Live: OrganCraft's Bach line spoken through `/api/v1/speak`, Algenib, 19.9 s, played to end.
- 23 tests green; clippy has only the pre-existing unused workspace dependency warnings.

## Open

- Sandra's GEMINI_API_KEY is invalid; store a valid key with `--set-gemini-key`.
- Port 14132 is shared with CONTROL_PORT in the docs; `--serve` and the app's control server
  should not run at the same time. Worth a decision.
- The Nov 13 WIP in `crates/speechcraft-app/src/main.rs` is still uncommitted; owner unknown.
