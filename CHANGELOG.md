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

### Changed
- The rustls `ring` crypto provider is installed explicitly before the first wss connect.
- A live session drops microphone audio buffered while connecting or reconnecting, so stale
  audio (possibly the model's own voice from the speakers) is never sent.
- `live/stop` returns within 1.5 s even when the session is in a reconnect.
- `live-try --no-audio` (connection check without devices); opening the microphone gives up
  after 8 s with an error instead of blocking forever.
