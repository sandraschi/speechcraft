# Handover: complete PDF manual for 0.4.0

- Date: 2026-12-26 11:35 (computer clock)
- Agent: claude (opus-5.6, desktop app)
- Asked by Sandra in chat: "make the complete pdf. if this fails fix the generator and retry. report result"
- Follows: `HANDOVER_2026-12-24_1959_claude_release-0.4.0.md`

## Done

- The generator only made outlines, so it was changed (canonical script in the fleet docs repo, copy
  synced to `scripts/build_booklet.py`): full chapter text over as many pages as needed, readable
  tables, contents and bookmarks from the headings, `--chapters` to choose the files, and a refusal
  when text does not fit.
- `docs/booklet/speechcraft-manual-v0.4.0.pdf`: 17 pages. All 369 sentences and table cells of
  ONBOARDING, HELP and gaps found in it; every page looked at.
- EPUB and cover rebuilt; two new screenshots (Voiceprint Vault, Local Listener) from the 0.4.0 app.
- Trial builds of devcraft, synthcraft, giscraft and tethercraft (outside their repos) pass.

## Not done

- The PDF is not on the GitHub release and nothing is pushed. After an upload: replace the EPUB there
  too, update `SHA256SUMS.txt`, and point the PDF link in `README.md` line 8 to 0.4.0 (it still names
  the 0.2.1 outline) and the manual lines in `CHANGELOG_LATEST.md`.
- The other craft repos still have the old generator copy and outline PDFs. No sweep without Sandra.
- No second review by another agent, no printed copy.

## Next

- Upload and push when Sandra says so. Then as before: tray icon, full-rate recording for cloning.
