# SpeechCraft v0.4.2 (2026-12-31)

- Fixed: Copy and paste work with other programs, and web links open in the browser. Before, neither did. Languages such as Japanese and Chinese show up properly.

## New in 0.4.1

- The programs start on a Windows without the Visual C++ runtime. Before, they needed `VCRUNTIME140.dll` and did not start on a fresh Windows.
- The voice service (`speechcraft-mcp --serve`) no longer crashes on a computer without a sound device.
- No black console window beside the app, and none flashes up while a model is downloaded.
- A saved zoom is applied once the window has its size.

# New in v0.4.0 (2026-12-24)

The first release after 0.2.1 (0.3.0 was never published). Most of it happens on your own computer,
without a cloud service or a key.

## New

- **Offline speech.** An English voice (Piper) speaks when there is no Gemini key, or whenever you
  choose it in Settings.
- **An offline voice from a recording.** Give it a WAV file with 3 to 30 seconds of clear English
  speech and it becomes a voice for speaking and for the timeline. SpeechCraft tells you how much
  it sounds like the recording. For your own voice or one whose owner agreed.
- **Who is speaking.** The Voiceprint Vault uses a trained speaker model, and the listener puts the
  name of an enrolled voice on the commands it sends. This is not a lock: a recording matches too.
- **Text while you speak**, in English or German, on the Local Listener screen.
- **Health report**: `speechcraft-mcp --health` and `GET /api/v1/health` say what works and what is
  missing. The footer shows whether the listener is alive.
- Welcome screen, "Get started" checklist, and README, help and known gaps readable in the app.
- All models can be installed from inside the app.
- MCP server with 24 tools, among them `speechcraft_transcribe`, `speechcraft_models` and
  `speechcraft_clone_voice`.

## Fixed

- The voice bus sends real requests. Before, replies were made up.
- Loudness is measured per ITU-R BS.1770, and the timeline export is normalised to -16 LUFS with
  the true peak under -1 dBTP. Before, it was RMS with a loudness label.
- The spectrum is a real FFT and stays flat when the microphone is off. No seeded demo data.
- Settings, timeline and voiceprints are saved.
- The chosen speaker is used for all playback.

## When you come from 0.2.1

- Enroll the voices in the Voiceprint Vault again.
- The MCP tool `speechcraft_configure_wake` is gone. The wake word belongs to the Local Listener.

## Known limits

- Offline and recorded voices speak English only. A recording of a French speaker gave a voice that
  does not sound like them; German speakers are not tested.
- Speaker names and live text were measured on recorded clips, not yet through a microphone or in
  a noisy room.
- Fish Audio Realtime has not been run against the real service.
- The rest is in `docs/gaps.md`, also readable in the app.

## Install

Download the per-user `speechcraft-0.4.2-setup.exe` (no admin rights, adds a Start Menu entry and
an uninstaller) or the plain `.exe` files below. `SHA256SUMS.txt` lists the checksums. The exes are
unsigned: Windows SmartScreen may ask, choose "More info" then "Run anyway". The portable zip holds
the same exes and is there for the craft launcher. The owner's manual is attached as PDF (print,
A5) and EPUB (phone, tablet, e-reader).

---

_Notes of 0.3.0, which was not published; its changes are part of 0.4.0:_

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
