# SpeechCraft improvement plan

Date: 2026-12-24. Follows `AUDIT_2026-12-24.md`, `COMPETITION_2026-12-24.md` and
`STALENESS_2026-12-24.md`. Order is by what removes the most doubt for the least work.

## Where SpeechCraft stands

It is the fleet's speech service and a small studio around it. Its real strengths, none
of which a general tool gives the fleet:

- One place that owns the microphone, the Gemini key and the speaker for every craft app
  (the Live relay and the HTTP voice service on 14132).
- A wake word and transcription that run without a network, in German and English.
- A voice bus that turns a spoken sentence into a command to another app.

Its weak side is the studio half: narration is text in and one WAV out, there is no
offline voice, and the "voiceprint" is a toy. Competitors in that half (ElevenLabs
Studio, Descript, Audacity with plug-ins, Piper and Kokoro for offline voices) are far
ahead, and catching them is not the point. The plan below keeps the studio honest and
small and spends effort on the service half.

## Step 0: verify this session (before anything else)

1. Second reader goes through the audit's "Fixed" rows against the code.
2. With a valid Gemini key at the computer: Quick Speak on the Dashboard, a paragraph in
   the Timeline, an export, and read the reported LUFS against another meter
   (ffmpeg `ebur128` or Youlean). Expected: within 0.2 LU of -16.
3. Start the microphone in the Cockpit and look at the three displays.
4. With fleet-agent running: send "fritz gpu status" from the Cockpit.
5. With a Fish key: one Fish session from the Live tab.

## Tier 1: small, closes open audit items (hours each)

State on 2026-12-24 (later the same day): all seven items are built. Output device: by unit
test and build, not by ear with two outputs. Level ribbon: replaced by a plain state label.
Timers over MCP: the server rings. Not verified by a second reviewer.

| Item | Why | Done when |
|---|---|---|
| Apply the chosen output device | The picker is a promise the app does not keep. | Playback (Gemini speech and tones) goes to the selected device; test with two outputs. |
| Timers over MCP | A timer that never rings is a false success. | Either the MCP server rings through the speaker, or the tool refuses timers and says so. |
| Delete the legacy wake detector | Dead weight that still has a tool. | `wake.rs` energy template and `speechcraft_configure_wake` are gone; the manifest test still passes. |
| Drop `SttProvider` / `TtsProvider` | They select nothing. | Removed with a settings migration test. |
| Level ribbon in the Live tab | It looks like a meter and is not. | Driven by the session's real input and output level, or replaced by a plain state label. |
| Split the two long `main.rs` files | Fleet guide: under 600 to 800 lines. | App shell and MCP dispatch each in modules under the limit. |
| True-peak measurement on export | -1 dBFS sample peak can still clip after resampling. | 4x oversampled peak per BS.1770 Annex 2, reported in the status line. |

## Tier 2: makes the service better (days each)

State on 2026-12-24: offline text-to-speech is built (`engine: local`, Dashboard and timeline
work without a key once a voice is installed) and has spoken from the CLI with a real voice.
English only (no German lexicon upstream); the app's buttons were not clicked; see
`docs/gaps.md`.

State later on 2026-12-24 (first tier 2 block): the health endpoint and the loopback tests are
built and were run for real. Health: `GET /api/v1/health` and `speechcraft-mcp --health` report
speech, models, audio devices, bus and the listener's heartbeat; the app's footer shows the
listener state. Still open in that row: the tray icon. Loopback: two tests (in memory, through a
WAV file) pass with the installed voice and Parakeet; they are skipped by default and are not in
CI, because the models are not there. Open: speaker identification, streaming transcription
(both need a model download).

State on the evening of 2026-12-24: speaker identification, streaming transcription and local
voice cloning are built and were measured on recorded clips. Open in tier 2: the tray icon,
tests with audio in CI, and everything that needs a person at the microphone.

| Item | Why | Done when |
|---|---|---|
| Offline text-to-speech | Today nothing speaks without Google. Piper or Kokoro through sherpa-onnx (already a dependency) gives a voice with no key and no network. | `speechcraft_speak` has `engine: local`, the Dashboard works with no key, and the timeline can export offline. |
| Real speaker identification | The vault is labelled a toy because it is one. sherpa-onnx has speaker-embedding models. | Embeddings from a trained model; a measured false-accept rate on a small set; the warning box can go. DONE 2026-12-24: 0 false accepts in 768 one-second comparisons across 9 voices; not measured on microphone audio. |
| Streaming transcription | The listener transcribes after the utterance ends. | Partial text appears while speaking (sherpa-onnx online model). DONE 2026-12-24 for English and German, in steps of about 1.3 s; tested on clips, not through a microphone. |
| Health endpoint and tray state for the always-on listener | A service that listens should show that it does. | `/health` reports models, microphone and bus; the tray icon shows listening or stopped. |
| Tests that exercise audio | Nothing opens a device or checks an end-to-end path. | A loopback test (WAV in, transcript out; text in, WAV out through the local voice) in CI. |

## Tier 3: studio, only if it earns its place

| Item | Note |
|---|---|
| Per-paragraph style and pauses | Cheap once offline TTS exists. |
| SSML-like markup or pronunciation overrides | The data model already has `phonetic_override`; nothing reads it. |
| FLAC and Opus export | Small. |
| Multi-speaker Gemini TTS | Gemini supports two speakers in one request; useful for dialogue. |
| Waveform view of the exported file | Only if narration becomes a real use. |

## Voice cloning (planned; moved here from "Not planned" on 2026-12-24)

Sandra, in chat on 2026-12-24: voice cloning "has legitimate uses". The earlier line here
("Legal and consent questions outweigh the use here") was the agent's own call and is withdrawn.

| Item | Note |
|---|---|
| Clone a voice from a reference recording | For the user's own voice or a voice whose owner agreed: narration in one's own voice, a fixed character voice, voice banking. |
| Route to check first | Fish Audio, which SpeechCraft already talks to, takes a reference recording. Not yet checked against its current API. |
| Local route | A zero-shot voice through sherpa-onnx, if a model it supports does this. BUILT 2026-12-24 with Pocket TTS (English). |
| Done when | A recording of at least a few seconds gives a named voice that `speechcraft_speak` and the timeline can use, and the loopback test understands it. DONE 2026-12-24 for clear English recordings; not for a French speaker; German untested. |

## Not planned

- A full audio editor. Audacity and Reaper exist.
- Using the voiceprint for access control, in any form.

## Dependencies and currency

See `STALENESS_2026-12-24.md`. Nothing in it blocks this plan. The one thing to watch is
the Gemini model names (`gemini-3.8-flash-tts`, `gemini-4-live`): they are constants in
`speak.rs` and `live/`, and a retired model name fails at run time, not at build time.
A startup check that lists the models the key can use would catch that.
