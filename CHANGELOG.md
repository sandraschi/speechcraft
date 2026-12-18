# Changelog

## 0.3.0 - 2026-12-12

Changes since v0.2.1 (commit subjects, newest first):

- fix(text): repair PowerShell escape and mojibake damage
- docs: track Cohere Transcribe 2 / 2 Nano local STT in README and HELP
- feat(app): complete Tier 4 (Command Palette Ctrl+K, Edit menu, switch_on_hover, bundled SKILL.md, Tofu Glyph Guard)

## Unreleased

### Added
- Live voice sessions (Gemini Live): `/api/v1/live/{start,stop,update,talk,gate,events,status}`
  on `speechcraft-mcp --serve`, `serve_on(port)` for tests, and the `speechcraft-mcp live-try`
  smoke command.
- Fish Audio Realtime1-Mini live provider (`LiveStart.provider = "fish"`, default stays
  `gemini`): `live/proto_openai.rs` (OpenAI Realtime GA protocol: `session.update`,
  `input_audio_buffer.append`, `function_call_output`, audio/transcript/tool parsing), Bearer
  auth, Fish voice ID validation, 16 kHz in / 24 kHz out, tool relay, transcripts, error
  events. Endpoint `wss://api.fish.audio/v1/realtime?model=realtime-1-mini` or
  `SPEECHCRAFT_FISH_URL` for a self-hosted server. Key: `speechcraft-mcp --set-fish-key`
  (Credential Manager `speechcraft`/`fish`) or `FISH_API_KEY`. `live-try --provider fish`;
  `/api/v1/live/status` and the `session started` event now carry `provider`.

### Changed
- The rustls `ring` crypto provider is installed explicitly before the first wss connect.
- A live session drops microphone audio buffered while connecting or reconnecting, so stale
  audio (possibly the model's own voice from the speakers) is never sent.
- `live/stop` returns within 1.5 s even when the session is in a reconnect.
- `live-try --no-audio` (connection check without devices); opening the microphone gives up
  after 8 s with an error instead of blocking forever.
- Microphone open: the default timeout is 15 s (was 4 s) and a microphone that times out is
  skipped for 2 minutes instead of for the life of the process; a late open that succeeds
  clears the mark at once. The first WASAPI open after boot can take about 8 s.

### Fixed
- Live microphone on Windows: a slow first WASAPI `IAudioClient::Initialize` (about 8 s after
  boot on Windows 11 Insider Dev build 29716) exceeded the old 4 s timeout and left the device
  permanently marked hung, so every later live session in that process failed.
