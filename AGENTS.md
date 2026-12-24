# SpeechCraft - AGENTS.md

**Purpose**: Local-first acoustic studio, wake word coordinator, and neural voice command bus for the ArtCraft ecosystem.

## Fleet Context
- Local-first zero-panic Rust architecture (`crates/speechcraft-core`, `crates/speechcraft-dsp`, `crates/speechcraft-local` (sherpa-onnx wake word, VAD, offline STT), `crates/speechcraft-app`, `crates/speechcraft-mcp`).
- State on 2026-12-24: `docs/audit/AUDIT_2026-12-24.md` (what was fake and is fixed),
  `docs/gaps.md` (what is still missing), `docs/audit/IMPROVEMENT_PLAN_2026-12-24.md` (what next).
- Port **14132** (registered in `mcp-central-docs/operations/WEBAPP_PORTS.md`) is the HTTP voice
  service `speechcraft-mcp --serve`, the only listener. The app's and the stdio server's
  `--control` flag opens no port (checked 2026-12-07).
- Honesty: wake word templates, voiceprints and the LUFS meter are scaffolding (see README
  Capabilities). Do not describe them as working until a real model backs them.
  (2026-12-24: the LUFS meter is now ITU-R BS.1770 and no longer scaffolding. The legacy wake
  templates and the voiceprints still are; the working wake word is in `speechcraft-local`.)
  (2026-12-24, later: the legacy wake templates and `speechcraft_configure_wake` are removed.
  Speech has two engines, Gemini and an offline sherpa-onnx voice in `speechcraft-local/src/tts.rs`;
  the offline one is English only and needs `lexicon-en-us.txt` in the model root, because
  sherpa-onnx 2.x has no built-in phonemizer.)
  (2026-12-24, tier 2: voiceprints use a trained speaker model, `speechcraft-local/src/speaker.rs`.
  Raw recordings go through `speech_only` first: room noise gives a vector too.)
- Fleet voice command bus router ingress: `http://127.0.0.1:10996/api/voice/intent`.
- Wake words: `wakeywakey`, `hey_jarvis`, `alexa`, `hey_mycroft`.
- Fleet-standard 7-locale multilingual i18n (`En`, `De`, `Fr`, `Es`, `Ja`, `Ko`, `Zh`).
- Backed by DatabaseCraft store for voiceprints, audio clips, and intent telemetry.
  (2026-12-24: not true in the code. State is JSON files under `%LOCALAPPDATA%\speechcraft`,
  see `speechcraft-core/src/storage.rs`; the unused DatabaseCraft dependency was removed.)

## Commands
```powershell
# Run smoke tests
cargo test --workspace

# Start desktop studio GUI
cargo run -p speechcraft-app

# Start the MCP stdio server (hand-written Rust JSON-RPC, not FastMCP)
cargo run -p speechcraft-mcp

# Gates
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo run -p speechcraft-mcp -- --smoke
cargo run -p speechcraft-app -- --smoke
```


## Documentation preservation and hooks

On 2026-11-20 a README "standardization" sweep across the fleet deleted project descriptions,
status sections and user warnings in nine repos. Full rules:
`mcp-central-docs/standards/CONTENT_PRESERVATION_STANDARD.md`.

- Applying any standard or template restructures; it never deletes. Move content (within the file
  or to `docs/` with a link), do not drop it. Never remove what the project is, what it is based on,
  its status (what works, what does not, what is not built) or warnings to users.
- Remove content only when Sandra explicitly asks for that removal, in this repo.
- Never add claims you have not verified (release downloads, versions, test counts, features).
- Only standards with `status: active` may be applied across repos. A change across several repos is
  done on one repo first and approved by Sandra; its commits name the tool and carry a `Sweep-Id:` line.
- `.githooks/commit-msg` blocks a commit that deletes a Markdown file, removes 20% of its lines
  (15 or more) or removes 3 or more headings. A removal Sandra asked for passes with
  `Docs-Removal-Approved: <who and why>` in the message. Enable once per clone:
  `git config core.hooksPath .githooks`. Never use `--no-verify`; if a hook blocks you, stop and ask.

## Repo hygiene

- Line endings: LF only, in every file.
- One trunk (`master`). No leftover agent branches or WIP branches; merge or delete.
- Agent commits name the agent, its model and the IDE or surface it ran from.
