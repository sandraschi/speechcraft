# Handover: offline voice run for real, welcome screen

Written 2026-12-24 about 05:40 by claude (fable-5.2, desktop app). Follows
`HANDOVER_2026-12-24_0434_claude_tier1-offline-tts.md`.

## What was asked

Sandra approved downloading the English voice and its lexicon to run the offline voice, then
asked for a welcome screen like devcraft's and said it should become part of the craft app
standard.

## What was done

Commits on `master`, not pushed: `90a3c91`, `1e38a5c`, plus the welcome screen commit that
carries this file.

1. Offline voice, real run. sherpa-onnx 2.x has no built-in phonemizer, so a Piper or Kokoro
   voice needs a lexicon. `speechcraft-local/src/tts.rs` passes `lexicon-en-us.txt` (model
   root) or a `lexicon*.txt` in the voice folder; voices without one are not listed. Both
   downloaders fetch the lexicon with `voice-en` and call Windows' own tar. German voice
   option removed: upstream publishes an English lexicon only.
2. Welcome screen: `crates/speechcraft-app/src/welcome.rs` (3-3-1 pattern: identity line with
   a vector emblem, three starter cards, three readiness pills from real state, remembered
   "show on startup" in `welcome_hide.flag` in the data folder). Help menu entry
   "Welcome Screen...", `--screen welcome`; any other `--screen` and `--smoke` skip it.
3. Standard: `mcp-central-docs/standards/rust-artcraft/CRAFT_WELCOME_SCREEN_STANDARD.md`
   (status active), row 14 in `RUST_ARTCRAFT_STANDARD.md`, one bullet in
   `CRAFT_FLEET_RULES.md` section 6.

## Checked, and how

- Real-voice test `an_installed_voice_speaks_a_sentence` passes;
  `speechcraft-mcp --say ... --engine local` played 3.6 s.
- fmt, clippy `-D warnings`, 146 tests passed, 0 failed, 14 ignored; both smokes OK.
- Welcome screen looked at by screenshot in the dark Battle skin.

## Not checked

- The welcome screen in light mode and other skins; its buttons, checkbox and Escape were
  not clicked.
- The app's Speak buttons and the offline timeline export with the offline voice.
- Output device and timer ring by ear; cloud calls; installer builds.
- No second reviewer.

## Next step

Click through the welcome screen once in light mode. Then tier 2 of
`docs/audit/IMPROVEMENT_PLAN_2026-12-24.md`.

## Open items

- The copies of the craft rules in `C:\Users\sandr\.claude\CLAUDE.md`, the agy file and the
  Cursor rule were not synced with the new bullet in `CRAFT_FLEET_RULES.md`.
- devcraft's welcome screen uses fixed colours and a constant "Fleet Gate: Ready" pill; the
  new standard names both as to be fixed when devcraft is next worked on.
- The sherpa-onnx lexicon finding and the tar finding are not in `BUGS_DEPOT.md`.
- A German offline voice needs a German lexicon or an external phonemizer.

## Deliberately not done

- No push. No change to devcraft. No fleet sweep for welcome screens.
