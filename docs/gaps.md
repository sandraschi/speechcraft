# Known gaps

What SpeechCraft does not do, or does only partly, as of 2026-12-24 (version 0.3.0).
This file is shown inside the app (Dashboard > Documents and help > Known gaps).
The audit that produced it is `docs/audit/AUDIT_2026-12-24.md`.

## Not built

| Gap | What happens today |
|---|---|
| Offline text-to-speech | None. Speaking text needs Google Gemini 3.8 Flash TTS and a key. The offline "test tone" is a tone, not a voice. |
| Speaker verification | The Voiceprint Vault compares 32 loudness and zero-crossing values. It is not a trained speaker model and must not gate anything. A real one needs a speaker-embedding model (sherpa-onnx ships several). |
| Choosing the playback device | Sound plays on the Windows default output. The speaker picker is saved but not applied. |
| Per-paragraph prosody in the timeline | One style line applies to the whole timeline. Each paragraph keeps its own voice only. |
| Audio import, trimming, crossfades | The timeline is text in, one WAV out. It is not an audio editor. |
| MP3, FLAC or Opus export | WAV only (16-bit PCM). |
| True-peak limiting | The export holds the sample peak under -1 dBFS. Inter-sample (true) peaks are not measured. |
| Translated interface | Menus and main headings exist in seven languages. Panel text is English. |
| Tests that open a microphone or call Gemini | Thirteen tests need the local models, a key or a device and are skipped by default. Nothing in the test suite calls a cloud API or opens an audio device. |

## Partly built

| Area | State |
|---|---|
| Fish Realtime in the Live tab | The provider picker is there and sends the right request. It has not been run against Fish Audio: no Fish key was available when it was written. |
| Timers ("set timer 5 minutes") | Ring in the desktop app while it is open. A timer set through the MCP server is stored but rings nowhere. |
| Live "activity ribbon" in the Gemini Live tab | Shows the session state (idle, listening, speaking). It is not a level meter. |
| Legacy wake detector (`speechcraft_configure_wake`) | Still in the code and the MCP catalog, marked LEGACY. It cannot recognise words. The working wake word is the Local Listener (sherpa-onnx). |
| `SttProvider` / `TtsProvider` in `settings.json` | Kept so old files still load. They select nothing. |
| Source file sizes | `speechcraft-app/src/main.rs` and `speechcraft-mcp/src/main.rs` are above the fleet's 600 to 800 line guide. |

## Needs a person at the computer

- Microphone permission (Windows Settings > Privacy > Microphone).
- A Gemini API key (and, optionally, a Fish Audio key), pasted in Settings.
- The fleet voice bus (fleet-agent on 127.0.0.1:10996) has to be running for voice commands to be answered. When it is not, the call fails and says so.
