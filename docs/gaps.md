# Known gaps

What SpeechCraft does not do, or does only partly, as of 2026-12-24 (version 0.4.0).
Version 0.4.1 (2026-12-31) fixed four faults and closed none of the gaps below.
This file is shown inside the app (Dashboard > Documents and help > Known gaps).
The audit that produced it is `docs/audit/AUDIT_2026-12-24.md`.

## Not built

| Gap | What happens today |
|---|---|
| Offline text-to-speech | Built 2026-12-24 (Piper or Kokoro through sherpa-onnx, `engine: local`), see "Partly built". Before that: none, speaking text needed Google Gemini 3.8 Flash TTS and a key. The offline "test tone" is a tone, not a voice. |
| Speaker verification | Closed 2026-12-24: the Voiceprint Vault, the MCP tool and the listener use a trained speaker model instead of 32 loudness and zero-crossing values. Measured on 9 to 13 clean test voices only; enrolling through the microphone and noisy rooms are not measured. It must not gate anything: a recording of the person matches too. The listener reads enrolled voices when it starts, and commands under 1 s name nobody. |
| Choosing the playback device | Closed 2026-12-24: the picked speaker is used for all playback. Not yet checked by ear with two outputs. |
| Per-paragraph prosody in the timeline | One style line applies to the whole timeline. Each paragraph keeps its own voice only. |
| Audio import, trimming, crossfades | The timeline is text in, one WAV out. It is not an audio editor. |
| MP3, FLAC or Opus export | WAV only (16-bit PCM). |
| True-peak limiting | Since 2026-12-24 the export measures the true peak (4x oversampled) and holds the gain so it stays under -1 dBTP. There is still no look-ahead limiter: a loud peak lowers the whole file instead of being limited. |
| Translated interface | Menus and main headings exist in seven languages. Panel text is English. |
| Tests that open a microphone or call Gemini | Twenty-four tests need the local models, a key or a device and are skipped by default. Nothing in the test suite calls a cloud API or opens an audio device. Since 2026-12-24 two of the skipped tests are a loopback (offline voice to offline transcriber, in memory and through a WAV file); they pass on a computer with the models and are not in CI. |
| Tray icon for the always-on listener | None. The listener's state is in `GET /api/v1/health`, `speechcraft-mcp --health` and the app's footer. |
| Voice cloning | Built 2026-12-24 with Pocket TTS, offline and English only. Open: a French speaker gave a voice that does not sound like them (likeness about 0.2, clear English recordings 0.45 to 0.67) and German speakers are untested; no recording inside the app (the microphone buffer is 16 kHz, and bringing a 24 kHz recording down to 16 kHz lost the likeness); the speaking rate has no effect. Fish Audio as a second route is not checked. |

## Partly built

| Area | State |
|---|---|
| Fish Realtime in the Live tab | The provider picker is there and sends the right request. It has not been run against Fish Audio: no Fish key was available when it was written. |
| Timers ("set timer 5 minutes") | Ring in the desktop app while it is open. Since 2026-12-24 a timer set through the MCP server rings on the speakers while that server process runs. Timers are not saved: a restart loses them. |
| Offline voice (`engine: local`) | English only. sherpa-onnx 2.x has no built-in phonemizer, a voice needs a pronunciation lexicon, and upstream publishes an English (US) one only: no German offline voice. Run for real on 2026-12-24 from the CLI and by test; the app's Speak buttons and the offline timeline export were not clicked. The prosody sliders do not shape it, only the rate does. |
| Live "activity ribbon" in the Gemini Live tab | Replaced 2026-12-24 by a plain state line (not connected, connecting, listening, the model is speaking). There is no level meter in the Live tab. |
| Legacy wake detector (`speechcraft_configure_wake`) | Removed 2026-12-24, code and tool. The working wake word is the Local Listener (sherpa-onnx). |
| `SttProvider` / `TtsProvider` in `settings.json` | Removed 2026-12-24. Old files still load (a test covers it); the fields are ignored and not written back. |
| Source file sizes | Split 2026-12-24: both `main.rs` files are under 600 lines. `live_ui.rs` (about 870 lines) is still above the guide. |

## Needs a person at the computer

- Microphone permission (Windows Settings > Privacy > Microphone).
- A Gemini API key (and, optionally, a Fish Audio key), pasted in Settings.
- The fleet voice bus (fleet-agent on 127.0.0.1:10996) has to be running for voice commands to be answered. When it is not, the call fails and says so.
