---
name: speechcraft-workflow
description: Use when driving SpeechCraft for Gemini 4 Live voice sessions, Gemini 3.8 Flash TTS speech output, or offline sherpa-onnx wake-word and STT listening.
---

# SpeechCraft Workflow Skill

SpeechCraft is the pure-Rust ArtCraft voice studio (`speechcraft.exe` desktop app + `speechcraft-mcp.exe` CLI/HTTP/MCP server on `127.0.0.1:14132`).

## Core Capabilities

1. **Gemini 3.8 Flash TTS (`--serve` / MCP)**:
   - `speechcraft_speak`: Speak text aloud on host speakers with any of 30 voices and free-text delivery style (`speech_metadata.style`).
   - `speechcraft_stop_speaking`: Stop active speech playback immediately.
   - `speechcraft_voices`: List all 30 Gemini voices with gender and character.
   - HTTP routes on `127.0.0.1:14132`: `POST /api/v1/speak`, `POST /api/v1/tts` (`audio/wav`), `POST /api/v1/stop`, `GET /api/v1/voices`, `GET /api/v1/health`.

2. **Gemini 4 Live (`gemini-4-live` & `gemini-4-live-translate`)**:
   - Real-time bidirectional voice over `v1beta` `BidiGenerateContent` WebSockets (16 kHz PCM mic -> 24 kHz PCM speaker).
   - Supports `thinking_level` (`MINIMAL`, `LOW`, `MEDIUM`, `HIGH`), `translation` (`target_language_code`, `echo_target_language`), `NON_BLOCKING` async tool calls, `clientContent` silent context injection (`POST /api/v1/live/context`), and proactive JPEG video frames (`POST /api/v1/live/video`).
   - Speaker mode automatically gates the microphone during model playback and sends `audioStreamEnd` when the gate closes.

3. **Offline Local Listener (`speechcraft-local`, `sherpa-onnx` 2.0)**:
   - Zero-cloud wake-word spotting (KWS Zipformer), Silero VAD endpointing, Parakeet TDT 0.6B v3 (DE/EN/EU) and SenseVoice (JA/ZH/KO/EN) STT.
   - Routes transcripts to `fleet-agent` (`POST http://127.0.0.1:10996/api/voice/intent`).
   - Emergency phrase (`stop all robots`) bypasses wake-word and sleep gating.
   - Models live in `%LOCALAPPDATA%\speechcraft\models` and install with one click from the SpeechCraft Dashboard.

## Keys & Safety

- Gemini API key resolution order: Windows Credential Manager (`speechcraft-mcp --set-gemini-key`) -> `GOOGLE_API_KEY` -> `GEMINI_API_KEY`. Keys are never logged or returned in JSON.
- Never pick loopback audio devices (`Stereo Mix`, `CABLE Output`, `VoiceMeeter`) as the live microphone.
