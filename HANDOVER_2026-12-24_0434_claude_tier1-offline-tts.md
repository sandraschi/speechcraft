# Handover: tier 1 and offline text-to-speech

Written 2026-12-24 04:34 by claude (fable-5.2, desktop app). Follows
`HANDOVER_2026-12-24_0310_claude_audit-fixes.md`.

## What was asked

Sandra: "do tier 1 and offline tts" (the seven tier 1 items of
`docs/audit/IMPROVEMENT_PLAN_2026-12-24.md` plus the first tier 2 item).

## What was done

Commits on `master`, not pushed: `a8dd8dd`, `b32ca18`, `60897b6`, `1b4b56c`, plus the docs
commit that carries this file. The four code commits only build together (10-file commit rule).

1. Output device: `speechcraft-dsp/src/output.rs` holds a process-wide preferred output; the
   three playback sites (player, stream player, synth) use it. Applied from saved settings in
   the app, the MCP server, `--say` and `--serve`. Picker in Settings and the Audio Cockpit.
2. Timers over MCP: `speechcraft_route_intent` returns `timer_seconds` and the server rings
   (`voice_bus::ring_after`, three beeps) while the process runs.
3. Legacy wake detector removed: `speechcraft-core/src/wake.rs`,
   `speechcraft-dsp/src/keyword.rs`, the tool `speechcraft_configure_wake` (23 tools now).
4. `SttProvider` / `TtsProvider` removed; a storage test loads a 0.3.0 settings file.
5. Live tab: the animated bar row is a plain state line.
6. `main.rs` split: app into `app_state.rs` and `shell_ui.rs` (526 lines left), MCP into
   `tools.rs` and `live_try.rs` (478 lines left).
7. True peak: `loudness::true_peak_db` (4x oversampled); `normalize` holds the gain under the
   ceiling by true peak; the export status line and `speechcraft_export_wav` report it.
8. Offline text-to-speech: `speechcraft-local/src/tts.rs` (Piper or Kokoro through sherpa-onnx),
   `speak.rs` chooses the engine (named, else saved default, else whatever can speak),
   `SpeechEngine` and `local_voice` in settings, `engine` and `speed` on `speechcraft_speak` and
   `--say --engine`, engine choice and voice install buttons in Settings, voices in
   `scripts/fetch-models.ps1` (`-Only voice-en,voice-de`).

## Checked, and how

- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test --workspace --no-fail-fast`: 146 passed, 0 failed, 14 ignored.
- `speechcraft-mcp --smoke`: OK, 23 tools. `speechcraft --smoke`: OK.
- `speechcraft-mcp --say test --engine local` with no voice installed: a clear error, no crash.
- Screenshots of Dashboard, Gemini Live and Settings looked at.

## Not checked

- The offline voice has never spoken: no voice model was downloaded (a download needs
  Sandra's go). The ignored test `an_installed_voice_speaks_a_sentence` in
  `speechcraft-local/src/tts.rs` and `--say --engine local` are the first things to run once
  `vits-piper-en_US-lessac-medium` (about 67 MB) is installed.
- Output device by ear with two outputs. Timer ring by ear.
- Any Gemini or Fish call, microphone capture, the bus with fleet-agent up, NSIS and mcpb builds.
- Cockpit, Prosody and Timeline screens were not screenshot again after the change.
- No second reviewer has looked at this ("never verify your own work").

## Next step

Download one voice, run the ignored test and `--say --engine local`, then set the README row
"Offline text-to-speech" from Partial to Implemented or fix what breaks. After that: tier 2
of the improvement plan (speaker identification, streaming transcription).

## Open items

- `live_ui.rs` is about 870 lines, above the 600 to 800 guide.
- The offline voice ignores the prosody sliders except rate.
- Timers are not saved; a restart loses them.
- Unused i18n keys (WakeWord, Greeting, SleepWord and similar) are still in `i18n.rs`.

## Deliberately not done

- No push.
- No level meter in the Live tab (the plan allowed a state label instead).
- No look-ahead limiter; the true peak only holds the gain back.
