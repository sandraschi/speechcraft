# Handover: tier 2, first block (health report, listener heartbeat, loopback tests)

- Date: 2026-12-24 13:09 (Vienna clock)
- Agent: claude (fable-5.2, desktop app)
- Asked by Sandra in chat: "start tier 2. why no voice cloning ? this has legitimate uses."

## What was being worked on

Tier 2 of `docs/audit/IMPROVEMENT_PLAN_2026-12-24.md`. This block took the two small items:
tests that exercise audio, and the health endpoint. Voice cloning moved from "Not planned" into
the plan.

## What changed

- `crates/speechcraft-core/src/health.rs` (new): `report(deep)`, `problems(&Facts)`, `audio()`,
  `ListenerBeat`, `BeatGuard`, `listener_state()`. Heartbeat file: `listener.json` in the data
  folder, written every 5 s, `stale` after 15 s without a write.
- `crates/speechcraft-core/src/listen.rs`: `run_with_callback` holds a `BeatGuard`.
- `crates/speechcraft-mcp/src/serve.rs`: `/api/v1/health` returns the report; `model`, `key`,
  `endpoints` kept at the top level. `?deep=true` probes the bus router (TCP connect).
- `crates/speechcraft-mcp/src/main.rs`: `--health [--deep]`, exit 1 when `ok` is false.
- `crates/speechcraft-app`: footer shows "Listener: on (...)", "off" or "stopped answering"
  (`app_state.rs` `listener_label`, re-read every 3 s with the offline voices).
- `crates/speechcraft-local/tests/model_tests.rs`: `offline_voice_is_understood_by_the_transcriber`
  and `offline_voice_survives_a_wav_file`, both `#[ignore]`.
- Docs: CHANGELOG, README route table, `docs/gaps.md`, the plan (tier 2 state, voice cloning).

## Checked

- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo test --workspace`: 153 passed, 0 failed, 16 ignored. Both smoke checks OK (23 MCP tools).
- Real runs: `speechcraft-mcp --health --deep` on this computer (ok, router reachable); a real
  `speechcraft-mcp listen` seen as `listening` with a 3 s old heartbeat, then killed with
  taskkill and seen as `stale` after 23 s with exit code 1; both loopback tests pass with the
  Lessac voice and Parakeet; the footer label seen in a screenshot ("Listener: off").

## Not checked

- `/api/v1/health` over HTTP against a running `--serve` by hand (the route test passes; the
  report itself was run through `--health`).
- The footer label in the states "on" and "stopped answering" in the real window (unit test only).
- An orderly listener stop writing `listening: false` in a real run (unit test and `Drop` only).
- No second reviewer.

## Not done on purpose

- Tray icon: needs a new dependency and an event loop hook; left for its own block.
- Loopback tests in CI: the models (about 700 MB) are not in CI.

## Next step

Speaker identification and streaming transcription. Both need a model download, which needs
Sandra's yes with file name, source and size. Then voice cloning: check Fish Audio's current
API for reference recordings first.
