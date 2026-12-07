# SpeechCraft v0.2.0 (2026-12-07)

## Highlights
- **Gemini 4 Live (`gemini-4-live` & `gemini-4-live-translate`)**:
  - Real-time bidirectional voice sessions over `v1beta` `BidiGenerateContent` WebSockets with 16 kHz mic streaming, 24 kHz streaming playback, barge-in, session resumption, and tool-call relay.
  - Configurable `thinkingConfig.thinkingLevel` (`MINIMAL`..`HIGH`), live speech-to-speech `translationConfig`, `NON_BLOCKING` async tool declarations, `interactionStatus` events, mid-session `clientContent` context updates (`/api/v1/live/context`), and proactive video JPEG frames (`/api/v1/live/video`).
- **Gemini 3.8 Flash TTS**:
  - Local HTTP voice service (`speechcraft-mcp --serve` on port 14132) with `/api/v1/speak`, `/api/v1/tts`, `/api/v1/stop`, `/api/v1/voices`, 30 Gemini voices, and `speech_metadata.style`.
- **In-Process Local STT, VAD & Wake Listener (`speechcraft-local`)**:
  - Static `sherpa-onnx` 2.0 runtime (no Python): Parakeet TDT 0.6B v3 (DE/EN/EU), SenseVoice (JA/ZH/KO/EN), Silero VAD endpointing, and open-vocabulary KWS wake-word spotter routing to `fleet-agent` (`/api/voice/intent`).
- **Desktop Studio (`speechcraft.exe`)**:
  - New **Gemini 4 Live** tab with model/thinking/voice/mic pickers, Speaker/Headphones mode, hold-to-talk barge-in, silent `clientContent` context injection, 1-click primary screen JPEG snapshot + 3s auto-screen mode, and live transcript.
  - New **Local Listener** tab displaying sherpa-onnx model inventory, live listener start/stop, direct `/api/voice/intent` tester, and event feed.
