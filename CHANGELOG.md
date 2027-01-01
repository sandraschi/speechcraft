# Changelog

## Unreleased (0.4.3)

- Added: a user guide in `docs/guide/`, and **Help > User Guide...** to open it.
- Fixed: the help said that the true peak of an export is not measured (it is) and that `speechcraft-mcp` has no `--mcp` option (it has). The LLM & AI screen named 22 tools instead of 24.

## 0.4.2 - 2026-12-31

- Fixed: Copy and paste work with other programs, and web links open in the browser. Before, neither did. Languages such as Japanese and Chinese show up properly.

## 0.4.1 - 2026-12-31

### Fixed
- The programs start on a Windows without the Visual C++ runtime. Before, they needed `VCRUNTIME140.dll` and did not start on a fresh Windows.
- No black console window beside the app, and none flashes up while a model is downloaded.
- The voice service (`speechcraft-mcp --serve`) crashed at the second request for `/health` on a computer without a sound device.
- With a saved zoom other than 100% the first frame was laid out for a window of up to 13333 points instead of the real one. The saved zoom is applied once the window has its size.

## 0.4.0 - 2026-12-24

Everything in the five "2026-12-24" sections below, which were written while the work was going on
and keep their headings, plus the 0.3.0 changes: 0.3.0 was built but never published, so this is
the first release after 0.2.1.

### Added
- The app installs every model itself: buttons for the speaker model and the cloning model in the
  Voiceprint Vault, and for live text on the Local Listener screen. Before, these screens named a
  PowerShell script that the installer does not bring along. The buttons were looked at, not
  clicked; a test keeps the app and `scripts\fetch-models.ps1` on the same files.

### Fixed
- The Local Listener form was cut off on the right with the chat panel open, which hid the
  microphone picker. Its fields are now one below the other.

### When you come from 0.2.1
- Voices enrolled in the Voiceprint Vault must be enrolled again.
- The MCP tool `speechcraft_configure_wake` is gone; the wake word belongs to the Local Listener.

## Unreleased - tier 2, voice cloning (2026-12-24)

Released in 0.4.0.

### Added
- **An offline voice from a recording.** A WAV file with 3 to 30 s of clear speech becomes an
  English voice named `clone-<name>` (Pocket TTS on this computer, no cloud): the MCP tool
  `speechcraft_clone_voice`, `speechcraft-mcp clone --name anna file.wav` (`--remove` deletes), or
  "Speak in a recorded voice" in the Voiceprint Vault. `speechcraft_speak`, Settings and the
  timeline use it like any offline voice. It is never the default unless chosen.
- **A measured likeness.** Each new voice says a sentence and the speaker model compares it with
  the recording, so a voice that does not sound like the person is reported as such.
- Models: `scripts\fetch-models.ps1 -Only vad,speaker,voice-clone` (weights CC-BY-4.0, Kyutai).

### Checked
- Clones of clear English recordings score 0.45 to 0.67 and the offline transcriber understands
  every word; about 0.6 s of work per second of speech.
- Found while measuring and handled: room noise before the voice took a good clone from about 0.55
  to about 0.15, so the recording is cut to where speech starts (now 0.52 on the same clip);
  bringing a 24 kHz recording down to 16 kHz did the same, so it keeps its rate.
- Does not work well: a French speaker gave about 0.2 with every part of the recording tried.
  German speakers are not tested. The speaking rate has no effect on a cloned voice.
- Not done: listening to a cloned voice by ear; clicking the card in the app; recording in the app.

## Unreleased - tier 2, live text (2026-12-24)

Released in 0.4.0.

### Added
- **Text while you speak.** After the wake phrase the listener shows the command as it is
  understood so far: a "Hearing:" line on the Local Listener screen and `partial` events in
  `speechcraft-mcp listen`. English or German (`--partial en|de|""`, "Live text" in the app), with
  the streaming models `scripts\fetch-models.ps1 -Only stream-en,stream-de`. The final text still
  comes from the offline model. Without a streaming model the listener works as before.
- The health report lists the languages with a streaming model.

### Checked
- On real clips: the listener gives partial text before the final text and without the wake
  phrase; both models use about 4 percent of real time with 2 threads.
- The model works in blocks of about 1.3 s of speech, so the text grows in steps, not per word.
- Not done: a spoken command through the microphone with the "Hearing:" line on screen.
- Licence: upstream puts its community models under CC-BY-SA; that these files are the community
  ones is taken from the sherpa-onnx release, not confirmed. They are downloaded, not shipped.

## Unreleased - tier 2, speaker identification (2026-12-24)

Released in 0.4.0.

### Changed
- **The Voiceprint Vault uses a trained speaker model** (WeSpeaker CAM++ through sherpa-onnx)
  instead of 32 loudness and zero-crossing values, which are removed. Voices enrolled before must
  be enrolled again; the app and the MCP tool say so. `speechcraft_verify_voiceprint` needs 1 s of
  speech (was 0.5 s of anything) and `speechcraft_list_voiceprints` no longer returns the vectors.
- Only speech is enrolled and compared. While measuring, a clip whose first 3 s are room noise
  passed the old silence check and would have been enrolled as a person.

### Added
- The listener names the speaker: a command from an enrolled voice goes to the bus with that name
  in `speaker`; for anybody else the configured name stays.
- `scripts\fetch-models.ps1 -Only speaker` (29 MB), also `stream-en`, `stream-de`, `voice-clone`.
- The health report lists the speaker model.

### Checked
- Measured on the installed models' own clean test clips: halves of 13 clips, same voice 0.579 or
  more, different voices 0.474 or less, threshold 0.52. After enrolling 3 s from each of 9 voices:
  2 of 96 one-second pieces missed, none at 1.5, 2 and 3 s; no wrong voice accepted.
- The listener against a real clip: the enrolled voice is named, another voice is not.
- Not done: enrolling through a microphone, noisy rooms.

## Unreleased - tier 2, first block (2026-12-24)

Released in 0.4.0.

### Added
- **Health report.** `GET /api/v1/health` now says what works: whether anything can speak and
  with which engine, the installed models, the microphones and the speaker, the voice bus
  router, the always-on listener and whether a live session runs. `ok` is true only when
  `problems` is empty, and each problem is a sentence ("no microphone found"). `?deep=true` also
  tries a TCP connect to the router; without it no connection is opened. `model`, `key` and
  `endpoints` stay where they were. The same report: `speechcraft-mcp --health [--deep]`
  (exit code 1 when something is missing).
- **Listener heartbeat.** The always-on listener writes `listener.json` in the data folder every
  5 s and marks it stopped when it ends. A heartbeat older than 15 s is reported as `stale`: the
  listener died without saying so. The app's footer shows "Listener: on (hey jarvis)", "off" or
  "stopped answering", also for a listener run as `speechcraft-mcp listen`.
- **Loopback tests.** Two tests send a sentence through the offline voice and back through the
  offline transcriber, once in memory and once through a WAV file, and compare the words. They
  need the local models and are skipped by default:
  `cargo test -p speechcraft-local --test model_tests -- --ignored offline_voice`.

### Checked
- Run for real on 2026-12-24: the health report on this computer (all present, router
  reachable), a listener started and seen as `listening`, then killed and seen as `stale` after
  23 s with exit code 1; both loopback tests pass with the Lessac voice and Parakeet.
- Not done: a tray icon for the listener; the loopback tests in CI (the models are not there).

## Unreleased - audit fixes of 2026-12-24

Released in 0.4.0. Based on `docs/audit/AUDIT_2026-12-24.md`. Not run: any Gemini or Fish call, the
installer build.

### Fixed
- The voice bus really posts to fleet-agent and reports an unreachable router as unreachable.
  Before, `route_intent` sent nothing and invented replies.
- Loudness is measured per ITU-R BS.1770 (K-weighting, gating). Before, it was RMS with an offset
  and labelled EBU R128. The timeline export is normalised to -16 LUFS under a -1 dBFS sample peak.
- The Cockpit spectrum is a real FFT of the microphone and stays flat when the microphone is off.
  Before, it animated without input.
- No seeded demo data: the timeline and the voiceprint list start empty.
- Settings, timeline and voiceprints are saved under `%LOCALAPPDATA%\speechcraft` and loaded on
  start (app and MCP server).
- The MCP catalog describes what each tool does; tone and template tools are marked LEGACY;
  `mcpb/manifest.json` is checked against the catalog by a test.
- The Cockpit speech threshold no longer starts at a value no microphone reaches; the default
  microphone is the Windows default instead of the first in the list.
- Panels taller than the window scroll instead of being cut off.

### Tier 1 and offline voice (2026-12-24, later)
- Offline text-to-speech through sherpa-onnx (Piper or Kokoro voices): `engine: local` and `speed`
  in `speechcraft_speak`, `--say --engine local`, a speech engine choice and voice installer in
  Settings, and the Dashboard, Prosody and Timeline speak with it when no Gemini key is stored.
  Run with a real voice: the CLI speaks, the real-voice test passes. English only: sherpa-onnx
  2.x needs a pronunciation lexicon next to the voice and upstream publishes an English one only.
- Both model downloaders call Windows' own tar (a GNU tar first on PATH failed on `C:` paths).
- The chosen speaker is used for all playback (speech, tones, timer rings, Gemini Live).
- A timer set over MCP rings while the server runs.
- Export measures the true peak (4x oversampled) and keeps it under -1 dBTP.
- Removed: the legacy energy-template wake detector, the MCP tool `speechcraft_configure_wake`
  (23 tools now) and the `SttProvider` / `TtsProvider` settings. Old settings files still load.
- The Live tab's animated bar row, which measured nothing, is a plain state line.
- `main.rs` of the app and of the MCP server are split into modules under 600 lines.
- Welcome screen on the craft 3-3-1 pattern (as in devcraft): one line of identity, three starter
  cards, three readiness pills from real state, remembered "show on startup", Help menu entry.

### Added
- MCP tools `speechcraft_transcribe` and `speechcraft_models` (24 tools in total).
- Dashboard: "Get started" checklist (microphone, Gemini key, local models) and a "Documents and
  help" card; README, HELP, first steps, changelog, known gaps and the audit reports are readable
  inside the app.
- Live tab: provider picker (Gemini Live or Fish Realtime). Not yet run against Fish Audio.
- Timeline: add, edit, reorder and delete paragraphs, per-paragraph voice, export with measured
  loudness to `Documents\SpeechCraft`.
- Prosody sliders build the Gemini style line that "Speak" uses.
- Voiceprint Vault: enrol from the microphone, compare, delete, with a warning that it is not
  authentication.
- Settings: Fish Audio key, "Open data folder", a plain statement of which engines are in use.
- `speechcraft.exe --screen <name>` opens the app on one screen. Help > About shows the git commit
  and build date.
- `docs/gaps.md` and the reports under `docs/audit/`.

### Changed
- Screen names: Audio Cockpit, Prosody Sculptor, Spoken Timeline, Voiceprint Vault (were Ambient
  Voice Cockpit, Prosody & Phoneme Sculptor, Spoken Literature Timeline, Voiceprint Biometric
  Vault). Emoji removed from button labels.
- The app's panels moved out of `main.rs` into one file per screen.

### Removed
- Unused dependencies: `rusqlite`, `databasecraft-core`, and `serde_json`, `tokio`, `chrono` in
  `speechcraft-dsp`.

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
- Fish Audio Realtime1-Mini live provider (`LiveStart.provider = "fish"`, default stays
  `gemini`): `live/proto_openai.rs` (OpenAI Realtime GA protocol: `session.update`,
  `input_audio_buffer.append`, `function_call_output`, audio/transcript/tool parsing), Bearer
  auth, Fish voice ID validation, 16 kHz in / 24 kHz out, tool relay, transcripts, error
  events. Endpoint `wss://api.fish.audio/v1/realtime?model=realtime-1-mini` or
  `SPEECHCRAFT_FISH_URL` for a self-hosted server. Key: `speechcraft-mcp --set-fish-key`
  (Credential Manager `speechcraft`/`fish`) or `FISH_API_KEY`. `live-try --provider fish`;
  `/api/v1/live/status` and the `session started` event now carry `provider`.

### Changed
- The rustls `ring` crypto provider is installed explicitly before the first wss connect.
- A live session drops microphone audio buffered while connecting or reconnecting, so stale
  audio (possibly the model's own voice from the speakers) is never sent.
- `live/stop` returns within 1.5 s even when the session is in a reconnect.
- `live-try --no-audio` (connection check without devices); opening the microphone gives up
  after 8 s with an error instead of blocking forever.
- Microphone open: the default timeout is 15 s (was 4 s) and a microphone that times out is
  skipped for 2 minutes instead of for the life of the process; a late open that succeeds
  clears the mark at once. The first WASAPI open after boot can take about 8 s.

### Fixed
- Live microphone on Windows: a slow first WASAPI `IAudioClient::Initialize` (about 8 s after
  boot on Windows 11 Insider Dev build 29716) exceeded the old 4 s timeout and left the device
  permanently marked hung, so every later live session in that process failed.
