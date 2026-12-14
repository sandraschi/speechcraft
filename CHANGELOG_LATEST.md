# SpeechCraft v0.3.0

Changes since v0.2.1:

- feat(local): wire `Engine::CohereTranscribe` (14-language offline ASR) via `sherpa-onnx 2.0.3` across `speechcraft-local`, `speechcraft-mcp`, and `speechcraft-app`
- Pin `craft-biz` to tag `v0.3.0` (eliminates sibling path dependency for reproducible builds)
- fix(text): repair PowerShell escape and mojibake damage
- docs: track Cohere Transcribe 2 / 2 Nano local STT in README and HELP
- docs(release): v0.2.1 screenshots and owner's manual (PDF + EPUB)
- feat(app): complete Tier 4 (Command Palette Ctrl+K, Edit menu, switch_on_hover, bundled SKILL.md, Tofu Glyph Guard)

## Install

Download the per-user `speechcraft-0.3.0-setup.exe` (no admin rights, adds a
Start Menu entry and an uninstaller) or the plain `.exe` files below.
`SHA256SUMS.txt` lists the checksums. The owner's manual is attached as PDF
(print, A5) and EPUB (phone, tablet, e-reader). The exes are unsigned:
Windows SmartScreen may ask, choose "More info" then "Run anyway".

---

_Previous release notes, kept for reference (full history in CHANGELOG.md):_

# SpeechCraft v0.2.1 (2026-12-07)

## Highlights
- **Clean Dashboard Landing Screen**:
  - Replaces the dense DSP screen as the default entry view with 4 clickable luminous Hero KPIs (`Gemini 4 Live`, `Local Speech`, `Audio Inputs`, `Studio LLM`), a 1-click **Quick Speak** bar (Gemini 3.8 Flash TTS with 30 voices + delivery style), and 2x2 plain-English workflow launch cards.
  - **Zero-terminal First-Run Onboarding**: 1-click GUI downloader on both the Dashboard and Local Listener tab installs Silero VAD, KWS wake-word, Parakeet TDT v3, and SenseVoice directly into `%LOCALAPPDATA%\speechcraft\models`.
- **Standard Craft App Shell & Full Skinning (`craft-biz-ui`)**:
  - 11 official Craft skins including **Baroque Velvet & Gold**, **Daylight Studio**, **Archive Paper**, **Battle Console**, and **Synthwave Outrun**, with 5 card decorations (**Baroque Double Frame**, **Neon Outer Glow**, etc.) and 7 animated backdrops (**Baroque Gold Damask**, **Sparkle Club**, **Starfield Warp**, etc.).
  - Independently switchable **Top Buttonbar** (`Ctrl+B`), **Left Sidebar** (`Ctrl+Shift+B`), **Right Enhanced Chat Dock** (`Ctrl+J`), and **Status Bar**.
- **Enhanced Right-Sidebar Chat Dock & Shared LLM Settings (`craft-ai-core`)**:
  - Full **LLM & AI** settings page backed by `~/.craft/ai_config.json` (all 8 canonical providers, live model discovery, Ollama VRAM switching + GPU telemetry, masked keys, live connection test).
  - Multi-turn right-sidebar chat with context token meter, prompt inspector, cloud privacy gate, per-message Gemini 3.8 TTS **Speak** + **Auto-Speak**, and daily JSONL transcript logs.
- **Real Craft Help Center & Embedded `HELP.md`**:
  - Full 10-item `Help` menu (`F1` shortcuts, Getting Started, Functions, Usage GUI/CLI/MCP, Tips & Tricks, Common Pitfalls & Safety, Planned Extensions, Other Crafts, Project Files & Docs, Licenses, About) plus tabbed inline Help Center.
- **Gemini 4 Live Wire Ordering Fix**:
  - `clientContent` context updates and `realtimeInput.video` frames now flush before `realtimeInput.text` notes in the same worker tick (verified live against Google's `models/gemini-4-live` endpoint with `thinkingLevel: LOW`).
