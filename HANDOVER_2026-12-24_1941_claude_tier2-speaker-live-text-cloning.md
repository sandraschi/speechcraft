# Handover: tier 2, speaker identification, live text, voice cloning

- Date: 2026-12-24 19:41 (Vienna clock)
- Agent: claude (opus-5.6, desktop app; the session began on fable-5.2)
- Asked by Sandra in chat: "next slices", after "voice cloning has legitimate uses"
- Follows: `HANDOVER_2026-12-24_1309_claude_tier2-health-loopback.md`

## What changed

1. **Speaker identification** (`dcbae37`, `c8dee79`, `ddc2225`).
   `speechcraft-local/src/speaker.rs` (WeSpeaker CAM++, threshold 0.52), `speechcraft-core/src/speaker_id.rs`.
   The 32-value comparison in `speechcraft-dsp/src/voiceprint.rs` is deleted. The listener puts the
   name of an enrolled voice into `BusIntent.speaker`; it reads the enrolled voices when it starts.
2. **Live text** (`856ff28`, `8471817`). `speechcraft-local/src/stream.rs` (Kroko streaming zipformer,
   English and German). Listener event `partial`, `ListenConfig.partial`, `--partial`, a "Hearing:" line.
3. **Voice cloning** (`cc2ece9`, `ef169d0`). `speechcraft-local/src/tts.rs`: `add_clone`, `likeness`,
   `remove_clone`; recordings live in `<model root>/cloned-voices/clone-<name>.wav`. MCP tool
   `speechcraft_clone_voice` (24 tools now), `speechcraft-mcp clone`, `clone_ui.rs` in the vault screen.

Four model downloads that Sandra approved are in `%LOCALAPPDATA%\speechcraft\models`; their ids are in
`scripts/fetch-models.ps1` (`speaker`, `stream-en`, `stream-de`, `voice-clone`).

## Measured

- Speaker model, 13 clean clips: same voice 0.579 or more, different voices 0.474 or less. After
  enrolling 3 s from each of 9 voices: 2 of 96 one-second pieces missed, none from 1.5 s up, no wrong
  voice accepted.
- Live text: about 4 percent of real time, steps of about 1.3 s.
- Cloning, likeness to the recording: clear English 0.45 to 0.67, a French speaker about 0.2.

## Things that cost time, so nobody repeats them

- Room noise gives a speaker vector and passes a plain level check. Raw recordings go through
  `speech_only` before they are enrolled.
- A clone copies what comes first in the recording: leading noise ruins it. So does bringing a 24 kHz
  recording down to 16 kHz, which is why the app's 16 kHz microphone buffer is not used for cloning.
- The streaming model needs more than one block (1.5 s) of silence at the end or it loses the last word.

## Checked

- fmt, clippy with `-D warnings`, 157 tests passed, 24 ignored, both smoke checks (24 MCP tools).
- The ignored tests written for these slices, against the real models. `speechcraft-mcp clone` for real:
  made, listed in the app, removed; a recording without enough speech is refused.
- Screenshots of the vault and listener screens in the dark Battle skin.

## Not checked

- Anything that needs a person at the microphone: enrolling, the "Hearing:" line, the named speaker.
- A cloned voice by ear. German speakers. Noisy rooms. Light skins of the changed screens.
- Clicks on the new card. The Kroko files being the CC-BY-SA community models (taken from upstream's
  README, not confirmed for these files).
- No second review: one is owed for all of tier 2.

## Next

- Sandra tries a recording of their own voice (WAV, 24 kHz or more, English).
- Tray icon for the listener; recording at full rate inside the app for cloning.
- At the 1942 px window of the screenshot the Local Listener card is cut off on the right (the
  microphone and greeting fields). Seen, not changed.

## State

Seven commits plus this handover on `master`, and the two from the 13:09 block, are not pushed.
