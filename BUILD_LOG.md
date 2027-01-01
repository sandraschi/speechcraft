# Build log

One entry per release build: what was built, what was checked on the exact files, what went wrong.
Newest first. Started with 0.4.0; earlier builds were not logged here.

## 0.4.2 - manual from the user guide, 2026-12-31

- `docs/booklet/speechcraft-manual-v0.4.2.pdf` (26 pages A5) and `.epub`, built from `docs/guide/` with
  `uv run python scripts/build_booklet.py --repo . --version 0.4.2`. Replaces the build described below.
- Checked: every passage of the guide is in both files (one only runs over a page break), links,
  bookmarks, every page looked at. Not checked: a printed copy.

## 0.4.2 - manual, 2026-12-31

- 0.4.2 (`b9f6cfe`) is merged into local `master`. Its release files were built and tested by another
  session and wait for the start test in Windows Sandbox; this entry is only about the manual.
- `docs/booklet/speechcraft-manual-v0.4.2.pdf` (17 pages A5) and `.epub`, same sources and command as
  for 0.4.1 below. The 0.4.1 manual was never published.
- Checked: text against the three sources (differences are only page headers and printed link
  addresses), bookmarks, every page looked at. Workspace tests on the merged source: 159 passed,
  0 failed, 24 ignored.
- The screenshots are from 0.4.0. Not checked: a printed copy.

## 0.4.1 - manual, 2026-12-31

- The 0.4.1 release was published without a manual, although its notes say an EPUB is attached.
  Built afterwards: `docs/booklet/speechcraft-manual-v0.4.1.pdf` (17 pages A5) and `.epub`.
- Generator copy synced with the fleet version of 2026-12-30.
- Corrected in the sources: the installer name in the onboarding page, and Help and README, which
  still said that the true peak is not measured (it is, since 0.4.0).
- Checked: every sentence and table cell of the three sources is in both files (differences are only
  page headers and printed link addresses), bookmarks are on the right pages, every page looked at.
- The screenshots are from 0.4.0. Not checked: a printed copy.
- Command: `uv run python scripts/build_booklet.py --repo . --chapters docs/ONBOARDING.md HELP.md docs/gaps.md`

## 0.4.0 - 2026-12-24

- Commit `6530727`, tag `v0.4.0`, built on the maintainer's PC with `scripts\release.ps1`.
- Gates (fmt, clippy with all features, 158 tests passed, 24 ignored) ran on `415b61f`; after that
  only README, release notes and the manual changed, so the final build used `-SkipGates`.
- The 22 ignored tests that need the local models were run: all pass.

### Checked on the shipped files

- `SHA256SUMS.txt` against the files, and against the digests GitHub shows after the upload.
- `speechcraft-mcp.exe`: MCP handshake over stdio (initialize, tools/list with 24 tools, one
  tools/call), `--smoke`, `clone` with a real recording (likeness 0.57), `transcribe`.
- `speechcraft-0.4.0-setup.exe`: silent install into a test folder, installed exes identical to the
  release files, Start Menu entry, app window started from the installed exe and looked at (welcome
  screen), silent uninstall leaves no exe, Start Menu entry or registry key.

### Not checked

- A PC without developer tools, an upgrade over an installed 0.2.1, the `.mcpb` inside Claude
  Desktop, the launcher zip inside the launcher, any Gemini or Fish Audio call.
- The install buttons for the new models were seen, not clicked.

### Problems found and fixed before the build

- The new screens told people to run `scripts\fetch-models.ps1`, which the installer does not bring
  along: the app now installs all models itself, and a test compares its list with the script.
- The Local Listener form was cut off on the right and hid the microphone picker.
- The generated PDF manual was an outline with a cut-off sentence and named the replaced 16-value
  voiceprint: not shipped. The EPUB is built from the onboarding page, the help and the known gaps.

### Manual rebuilt on 2026-12-26

- `docs/booklet/speechcraft-manual-v0.4.0.pdf` now exists and is complete: 17 pages A5 with the full
  text of the onboarding page, the help and the known gaps. The generator was changed for it (it only
  ever set outlines). The EPUB was rebuilt with two more screenshots, so it differs from the file
  that was attached to the release on 2026-12-24.
- Checked: all 369 sentences and table cells of the three sources are in the PDF, no text is cut off,
  bookmarks and page numbers agree, every page was looked at. Not checked: a printed copy.
- Command: `uv run python scripts/build_booklet.py --repo . --chapters docs/ONBOARDING.md HELP.md docs/gaps.md`

### Note for the next release

- `release.ps1 -Publish` builds again before it uploads. To ship exactly the files that were tested,
  this release was tagged and uploaded with `git tag` and `gh release create` from `dist\`.
