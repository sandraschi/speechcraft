# SpeechCraft Sovereign Acoustic Studio - Help

## Get Started

1. **Launch SpeechCraft**: Run `speechcraft.exe` (or `start.bat`) to open the desktop studio. Pick your preferred skin from the top-bar skin picker (including **Baroque Velvet & Gold**, **Battle Console**, **Synthwave Outrun**, **Daylight Studio**, and **Archive Paper**).
2. **Store a Gemini API Key (for Gemini 4 Live & Gemini 3.8 TTS)**:
   ```powershell
   speechcraft-mcp --set-gemini-key
   ```
   Paste your Google AI Studio key on stdin. It is stored in Windows Credential Manager (`speechcraft/gemini`), never in plaintext config files. Optional: `speechcraft-mcp --set-fish-key` (or `FISH_API_KEY`) stores a Fish Audio key for the Fish Realtime1-Mini live provider.
3. **Start a Gemini 4 Live Session**: Open the **Gemini 4 Live** tab, pick a model (`gemini-4-live` or `gemini-4-live-translate`), choose a voice (30 voices), select **Speaker (gated)** or **Headphones (full duplex)**, and click **Start Gemini 4 Live**.
4. **Enable Local Offline Wake/STT (Optional)**: Run `scripts\fetch-models.ps1` once (~900 MB) to download Silero VAD, KWS wake-word, Parakeet TDT v3 (DE/EN/EU), and SenseVoice (JA/ZH/KO/EN). Then open the **Local Listener** tab or run `speechcraft-mcp listen`.
5. **Configure Studio Chat (Ctrl+J)**: Open **LLM & AI**, choose Ollama (local) or a cloud provider, click **List Models**, pick a model, and click **Save & Switch Ollama VRAM**. Toggle the right-sidebar **Chat Dock** with `Ctrl+J`.

## Functions

- **Gemini 4 Live Studio**: Real-time bidirectional voice sessions over `v1beta` `BidiGenerateContent` WebSockets (16 kHz PCM mic -> 24 kHz streaming speaker), configurable `thinkingLevel` (`MINIMAL`..`HIGH`), live speech-to-speech translation (`gemini-4-live-translate`), silent mid-session `clientContent` context updates, 1-click primary screen JPEG snapshots + 3s auto-screen proactive video, and hold-to-talk barge-in.
- **Fish Audio Realtime1-Mini provider (`provider: "fish"`)**: Second live provider over the OpenAI Realtime GA WebSocket protocol (`wss://api.fish.audio/v1/realtime?model=realtime-1-mini`, or `SPEECHCRAFT_FISH_URL` for a self-hosted endpoint). Same 16 kHz in / 24 kHz out audio, tool relay to the calling app, caller + model transcripts, barge-in. No video frames, live translate, thinking levels or resumption handle; the desktop Live tab still starts Gemini sessions only.
- **Gemini 3.8 Flash TTS Service**: Local HTTP voice service (`speechcraft-mcp --serve` on `127.0.0.1:14132`) with `/api/v1/speak`, `/api/v1/tts`, `/api/v1/stop`, `/api/v1/voices`, and expressive delivery styles (`speech_metadata.style`).
- **Local Listener (`speechcraft-local`)**: Static `sherpa-onnx` 2.0 in-process wake-word spotter + Silero VAD endpointing + Parakeet TDT v3 / SenseVoice STT routing commands to `fleet-agent` (`http://127.0.0.1:10996/api/voice/intent`).
- **Cockpit & Acoustic Visualizer**: Multi-mode live spectrum, oscilloscope, and VU meter with `Ctrl+Wheel` UI zoom and hover-wheel visualizer scaling.
- **Prosody Sculptor & Spoken Timeline**: Parametric vocal prosody presets, multitrack paragraph editor, and EBU R128 `-16.0 LUFS` broadcast WAV mastering.
- **Voiceprint Enclave**: Local 32-dim biometric voiceprint verification.
- **Craft LLM & Right-Sidebar Chat Dock (`Ctrl+J`)**: Shared `~/.craft/ai_config.json` provider/VRAM management and multi-turn studio chat with per-message Gemini 3.8 TTS **Speak** and **Auto-Speak**.

## Usage (GUI, CLI & MCP)

### Desktop GUI (`speechcraft.exe`)
- `Ctrl+B` toggles the top Buttonbar; `Ctrl+Shift+B` toggles the Left Sidebar; `Ctrl+J` toggles the Right Chat Dock.
- `Ctrl+MouseWheel` zooms the entire UI; `F1` opens Keyboard Shortcuts; `Esc` closes help dialogs.
- `Settings` contains the full Craft Skinning card (11 palettes, 5 card decorations, 7 backdrops including Baroque Gold Damask).

### CLI & HTTP Voice Service (`speechcraft-mcp.exe`)
- `speechcraft-mcp --serve` starts the HTTP TTS + Gemini 4 Live service on `127.0.0.1:14132`:
  - `POST /api/v1/speak` (`{text, voice?, style?, wait?}`)
  - `POST /api/v1/tts` (returns `audio/wav`)
  - `POST /api/v1/live/start`, `/stop`, `/update`, `/context`, `/video`, `/talk`, `/gate`, `GET /events`, `GET /status`
- `speechcraft-mcp --say "Hello" --voice Algenib --style "warm, calm"` speaks immediately.
- `speechcraft-mcp live-try --seconds 15` runs a terminal Gemini 4 Live voice test; add `--provider fish` for Fish Audio Realtime1-Mini (needs `FISH_API_KEY` or `--set-fish-key`).
- `speechcraft-mcp listen` / `transcribe <wav>` / `models` drives the local `sherpa-onnx` engine.

### MCP Server (`speechcraft-mcp --mcp`)
- Speaks MCP JSON-RPC over stdio with 15 tools (`speechcraft_speak`, `speechcraft_stop_speaking`, `speechcraft_voices`, wake/prosody/timeline/voiceprint tools).
- Register with Claude Desktop, Cursor, or Antigravity via `scripts\install-craft.ps1 -RegisterClients`.

## Tips & Tricks

- **Use Speaker Mode with Hold-to-Talk** when you do not wear headphones: SpeechCraft automatically gates the microphone while Gemini speaks and sends `audioStreamEnd` when you release Talk so Gemini answers immediately without echo loops.
- **Keep `Thinking Level` on Default** for conversational speed (~0.4s time-to-first-audio), and switch to `Low` or `Medium` when you want deeper multi-step reasoning.
- **Use `Context (silent)` in Gemini 4 Live** to inject facts or instructions via `clientContent` (`turn_complete: false`) without interrupting the model's current speech.
- **Never pick loopback inputs** (`Stereo Mix`, `CABLE Output`, `VoiceMeeter`) as your Live microphone: SpeechCraft auto-skips them by default and marks them `[loopback]` in the picker.
- **Switch Ollama VRAM cleanly**: saving a model on the **LLM & AI** page evicts other loaded Ollama models first so VRAM stays free for local STT/audio work.

## Common Pitfalls & Safety

- **Windows Microphone Privacy / WASAPI slow open**: On Windows 11, if *Settings -> Privacy & security -> Microphone -> Let desktop apps access your microphone* is off (or if a webcam mic is held exclusively by another process), `cpal` can block on open; the first open after boot can also take several seconds while the audio stack starts. SpeechCraft enforces a 15-second open timeout, skips a device that timed out for 2 minutes, and clears the mark at once if a late open succeeds. Diagnose with `cargo run -p speechcraft-dsp --example mic_probe`.
- **Port 14132**: `speechcraft-mcp --serve` binds `127.0.0.1:14132` only (never `0.0.0.0`). Do not run two `--serve` instances on the same port.
- **API Keys**: Keys are never logged, printed, or returned in JSON responses. If `GEMINI_API_KEY` in your shell environment is stale, store a valid key in Credential Manager (`speechcraft-mcp --set-gemini-key`), which takes priority over environment variables.
- **Emergency Wake Phrase**: In the Local Listener, `stop all robots` bypasses wake-word gating and sleep mode so safety stops always reach the fleet voice bus immediately.

## Planned Extensions

- **Cohere Transcribe 2 / 2 Nano local STT (RSN)**: Add `CohereLabs/cohere-transcribe-2.0-nano` (450M, Apache 2.0, 14 languages across EU + CJK + Arabic, auto language detection, 10 ms word timestamps, forced alignment, verbatim vs. clean dictation) to `speechcraft-local` once `sherpa-onnx` lands v2 support (tracking [k2-fsa/sherpa-onnx#4418](https://github.com/k2-fsa/sherpa-onnx/issues/4418)), unifying the current Parakeet + SenseVoice split.
- Live webcam/window selector for Gemini 4 Live proactive video (currently captures primary display or local JPEG file).
- Bundled `skills/speechcraft-workflow/SKILL.md` MCP resources (`skill://`) per `CRAFT_SKILLS_AND_CHAT_STANDARD`.
- Persisting `show_buttonbar` / `show_left_sidebar` / `show_chat_dock` layout flags into `speechcraft-settings.json`.
- Replacing the Cockpit's older simulated `VoiceBusManager` dispatch card with direct `speechcraft-core::listen` bus routing.

## Other Crafts

| Craft | How it connects to SpeechCraft |
| :--- | :--- |
| **OrganCraft** | First client of SpeechCraft's `/api/v1/speak` (Bach/persona voice) and `/api/v1/live/*` (real-time Gemini 4 Live dialogue + organ console tool relay). |
| **DevCraft** | Shares the `craft-biz-ui` skin engine (Baroque Velvet & Gold, 11 palettes, backdrops, cards) and Help Center. |
| **DJCraft** | Original inspiration for the luminous studio skin engine and acoustic metering; receives mastered audio stems. |
| **CoderCraft / RobotCraft** | Receive routed voice commands from `fleet-agent` (`/api/voice/intent`) triggered by SpeechCraft's Local Listener. |
