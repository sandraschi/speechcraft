# Handover: speechcraft audit and fixes

- Date: 2026-12-24, 03:10 (machine clock)
- Agent: claude (fable-5.2, desktop app)
- Branch: `master`, not pushed. Commits `dde569b` to `389454f` plus the commit that adds this file.

## What was asked

Sandra: "speechcraft needs work. bugs, gaps, mocks, stubs, gaslights. improv plans, competition
analysis, the tools used, staleness checks, esthetics, good ux, onboarding, dashboard with give
readme and help stacks. be thorough. make reports, fix and implement".

## What was done

Reports, all under `docs/` and readable inside the app (Dashboard > Documents and help):

- `docs/audit/AUDIT_2026-12-24.md`: 41 findings, 33 fixed, 8 open; verification results; screen review.
- `docs/audit/IMPROVEMENT_PLAN_2026-12-24.md`: what to do next, in tiers.
- `docs/audit/COMPETITION_2026-12-24.md`, `STALENESS_2026-12-24.md`, `STANDARDS_COMPLIANCE_2026-12-24.md`.
- `docs/gaps.md`: what is not built, partly built, or needs a person.

Code:

- Voice bus really posts to fleet-agent; an unreachable router is reported as unreachable.
- Loudness per ITU-R BS.1770; timeline export normalised to -16 LUFS.
- Real FFT spectrum; flat displays when the microphone is off.
- No seeded demo data; settings, timeline and voiceprints saved under `%LOCALAPPDATA%\speechcraft`.
- MCP: 24 tools, honest descriptions, `speechcraft_transcribe` and `speechcraft_models`, manifest
  checked against the catalog by a test.
- App: one file per screen (`cockpit_ui.rs`, `timeline_ui.rs`, `prosody_ui.rs`, `vault_ui.rs`,
  `settings_ui.rs`), onboarding checklist, document stack, Fish provider picker in the Live tab,
  `--screen <name>`, scrolling panels, shorter and truthful screen names.
- Unused dependencies removed (`rusqlite`, `databasecraft-core`, three in `speechcraft-dsp`).

## Checks run (2026-12-24, after the last code change)

- `cargo fmt --all -- --check`: exit 0
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0
- `cargo test --workspace --no-fail-fast`: 141 passed, 0 failed, 13 ignored
- `speechcraft-mcp --smoke`: OK, 24 tools
- `speechcraft --smoke`: OK
- Screens looked at by screenshot: dashboard, live, cockpit, timeline, vault, settings, help.
  Nothing was clicked.

## Not checked

- Any Gemini call (speak, Live, timeline export through Gemini). The handover of 2026-12-18 says the
  `GEMINI_API_KEY` on this machine is invalid; the app reports a key in the credential store, which
  was not tried.
- Fish Realtime from the app (no key).
- Microphone capture, enrolment, the level meter with real input.
- The fleet voice bus with fleet-agent running.
- NSIS installer and `.mcpb` build. No release was made.
- Light mode and skins other than Battle Console.
- The same agent wrote and checked this work. A second review is owed.

## Next step

Step 0 of the improvement plan: a person runs the app once with a valid Gemini key and a
microphone: Quick Speak, a timeline export with two paragraphs, a Live session, a typed bus
command with fleet-agent up. Then Tier 1 of `docs/audit/IMPROVEMENT_PLAN_2026-12-24.md`.

## Open items and decisions for Sandra

- HELP.md still uses the Usage subsection names `### Desktop GUI`, `### CLI & HTTP Voice Service`,
  `### MCP Server`. The readme-stack standard wants `### In the window`, `### On the command line`,
  `### For agents (MCP)`. Renaming removes three headings, which the repo's commit-msg hook blocks
  without a `Docs-Removal-Approved:` line. Left as is.
- Release: v0.3.0 has no tag and the last release is from 2026-12-07. Not done; a release needs the
  checks above first.
- Non-English labels still use the old long screen names.
- `speechcraft-app/src/main.rs` (about 1200 lines) and `speechcraft-mcp/src/main.rs` are above the
  600 to 800 line guide.
- Dead fields `is_authenticated` and `auth_username` remain in the app struct.

## Deliberately not done

- No push, no tag, no release, no installer build.
- No change to `_upstream`, to other repos' code, or to the user's saved skin.
- No offline TTS, no trained speaker model, no playback-device selection (listed in `docs/gaps.md`).
