# Handover: manual for 0.4.1

- Date: 2026-12-31 (file name time rounded from the computer clock)
- Agent: claude (opus-5.6, desktop app)
- Asked by Sandra in chat: "this is stale" (about the report on the 0.4.0 manual)
- Follows: `HANDOVER_2026-12-26_1135_claude_complete-pdf-manual.md`. Its commits are pushed since.

## Found

- 0.4.1 is public since 2026-12-31, without a manual. Its notes say an EPUB is attached: not true yet.
- The onboarding page named the 0.4.0 installer. Help and README said the true peak is not measured;
  the code measures it and tests it.

## Done

- `docs/booklet/speechcraft-manual-v0.4.1.pdf` (17 pages) and `.epub`, built with the generator of
  2026-12-30 (copy synced). Text, bookmarks and every page checked, see `BUILD_LOG.md`.
- The wrong sentences are corrected. The published 0.4.1 exes still show the old Help text.

## Not done

- Not pushed, not uploaded. After an upload: `SHA256SUMS.txt` on the release, the manual lines in the
  release notes and `CHANGELOG_LATEST.md` (PDF and EPUB), and both manual links in `README.md` line 16
  (EPUB of 0.4.0, PDF of 0.2.1).
- `Cargo.lock` had an uncommitted change before this work (databasecraft-store 0.9.0 to 0.9.1). Left.
- The screenshots are from 0.4.0. No second review, no printed copy.

## Read first: 0.4.2 is waiting (added the same afternoon)

- Another Claude session built and tested 0.4.2 (`b9f6cfe`, copy in
  `D:\Dev\backups\craft-release-2026-12-31\speechcraft`). It waits for the start test in Windows Sandbox.
- Do not push this repo before 0.4.2 is published: its publish script stops when GitHub is ahead.
- Do not upload the 0.4.1 manual. Rebuild it as 0.4.2 and attach that. A test merge of `b9f6cfe` with
  `571ec24` has no conflicts.
- 0.4.2 has the old Help text inside the app, and its README still names the 0.4.1 `.mcpb`.