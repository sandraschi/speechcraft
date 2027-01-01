# Handover: user guide, 0.4.2 manual built from it, Help > User Guide

- Date: 2027-01-01 04:47 (computer clock)
- Agent: claude (opus-5.6, desktop app)
- Asked by Sandra in chat: write the guide, rebuild the 0.4.2 manual from it, add the menu entry for
  0.4.3; local commits, no push
- Follows: `HANDOVER_2026-12-31_1457_claude_manual-0.4.2.md`

## Done (local `master`, not pushed)

- `50f104d`, `b84e63e`: `docs/guide/`, 11 pages, linked in the README.
- `bf0f8af`: `docs/booklet/speechcraft-manual-v0.4.2.pdf` (26 pages) and `.epub` from the guide. They
  replace the build of `ed94b23`.
- `bab24f1`: Help > User Guide... for 0.4.3; also the `--mcp` note in HELP and the tool count on the
  LLM & AI screen.
- Checks: clippy clean, 160 tests passed, 24 ignored. Commands compared with `--help` and `tools/list`
  of the built program. All manual pages looked at.

## State

- 0.4.2 is public since 2026-12-31, without a manual. `master` is 11 commits ahead of GitHub and goes
  on top without a force.

## Next, only after Sandra's go

1. Push `master`. Until then the GitHub address behind the menu entry does not exist.
2. Attach PDF and EPUB to the 0.4.2 release, add both to `SHA256SUMS.txt`, correct the manual lines in
   the release notes and `CHANGELOG_LATEST.md`, and both manual links in the README.

## Open

- The menu entry was not clicked in the running app; a test covers the address it opens.
- The installer does not bring the guide along, so installed copies open the page on GitHub.
- Screenshots are from 0.4.0. `Cargo.lock` has a change (databasecraft-store 0.9.1) that is not from
  this work and is not committed. A second review by someone else is still owed.
- Sandra pointed to Qwen-Audio-4 Live as a possible live provider. Nothing built or decided.
