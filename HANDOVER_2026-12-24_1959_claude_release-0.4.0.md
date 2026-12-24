# Handover: release 0.4.0

- Date: 2026-12-24 19:59 (Vienna clock)
- Agent: claude (opus-5.6, desktop app)
- Asked by Sandra in chat: "yes. update docs. make a release" (the yes: push both repos)
- Follows: `HANDOVER_2026-12-24_1941_claude_tier2-speaker-live-text-cloning.md`

## Done

- Pushed speechcraft `master` and mcp-central-docs `main`.
- Released https://github.com/sandraschi/speechcraft/releases/tag/v0.4.0 from `6530727`: installer,
  two exes, `.mcpb`, launcher zip, EPUB manual, checksums. First release after 0.2.1; 0.3.0 was
  never published, so its changes are in the notes.
- Before the build: install buttons for all models in the app (`install_button` and `DOWNLOADS` in
  `local_ui.rs`), and the Local Listener form is no longer cut off.
- Docs: README (download section, status), ONBOARDING, PRD state, TIERED_PLAN, gaps, CHANGELOG.
- `BUILD_LOG.md` is new: what was checked on the shipped files and what was not.

## Not checked

- See `BUILD_LOG.md`. Still open from tier 2: anything through a microphone, a cloned voice by ear,
  German speakers, a second review by another agent.

## Next

- Sandra tries the release with a microphone and a recording of their own voice.
- Tray icon for the listener; recording at full rate inside the app for cloning.
- The PDF manual generator only reads `docs/*.md` and makes an outline. If a PDF is wanted again,
  that is work on the canonical script, not on the copy in this repo.
