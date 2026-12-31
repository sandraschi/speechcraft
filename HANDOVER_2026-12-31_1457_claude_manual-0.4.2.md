# Handover: 0.4.2 merged locally, manual for 0.4.2

- Date: 2026-12-31 14:57 (computer clock)
- Agent: claude (opus-5.6, desktop app)
- Asked by Sandra in chat: merge 0.4.2 into local master and rebuild its PDF and EPUB, push nothing
- Follows: `HANDOVER_2026-12-31_1500_claude_manual-0.4.1.md` (its file name time was rounded up)

## Done

- `b9f6cfe` (0.4.2, built by an earlier Claude session) merged into local `master` as `86ab998`,
  without conflicts, from the bundle in `D:\Dev\backups\craft-release-2026-12-31\speechcraft`.
- `docs/booklet/speechcraft-manual-v0.4.2.pdf` (17 pages) and `.epub`. Checks: see `BUILD_LOG.md`.
- Version text: installer name in the onboarding page, `.mcpb` name in the README, known gaps.

## Next, in this order

1. The release session publishes 0.4.2 from its own copy, after the start test in Windows Sandbox.
   Do not push this repo before that: `pub.sh` stops when GitHub is ahead.
2. Push this `master`. It contains `b9f6cfe`, so it goes on top without a force.
3. Attach PDF and EPUB to the 0.4.2 release, add both to its `SHA256SUMS.txt`, correct the manual
   lines in the release notes and `CHANGELOG_LATEST.md`, and both manual links in the README.

## Open

- The built 0.4.2 programs still have the old Help sentence on the true peak and the old onboarding
  page. Building them again would mean testing them again.
- `Cargo.lock`: the uncommitted change (databasecraft-store 0.9.0 to 0.9.1) is still there, not mine.
- The screenshots are from 0.4.0. No second review, no printed copy.
