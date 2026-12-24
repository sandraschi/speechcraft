# SpeechCraft staleness check (2026-12-24)

Run read-only by a subagent of the 2026-12-24 audit (claude, fable-5.2). Versions, URLs and
identifiers were checked against the network on that day unless marked UNVERIFIED.

**Headline:** nothing hardcoded is broken or shut down. The real gaps are four pins behind
(craft-biz, egui/eframe, cpal, keyring), a dead `rusqlite` workspace entry, a missing
`rust-version`, and a newer recommended Gemini Live model than the default.

## 1. Direct crates.io dependencies

| Crate | Declared | Locked | Latest stable | Gap | Used by |
|---|---|---|---|---|---|
| serde | 1.0 | 1.0.229 | 1.0.230 | patch | workspace |
| serde_json | 1.0 | 1.0.154 | 1.0.157 | patch | workspace |
| thiserror | 2.0 | 2.0.21 | 2.0.24 | patch | workspace |
| tokio | 1.43 | 1.54.1 | 1.55.0 | minor (in range) | workspace |
| rusqlite | 0.40 | none for this requirement | 0.44.0 | unused | no member crate |
| eframe / egui | 0.37 | 0.37.0 | 0.38.1 | major (0.x) | app |
| clap | 4.5 | 4.6.7 | 4.6.10 | patch | app, mcp |
| chrono | 0.4 | 0.4.45 | 0.4.46 | patch | workspace |
| ureq | 3 | 3.6.0 | 3.6.0 | current | app, core |
| base64 | 0.22 | 0.22.1 | 0.23.1 | major (0.x) | core |
| keyring | 3 | 3.6.3 | 4.2.0 | major | core |
| rustls | 0.23 | 0.23.49 | 0.23.49 | current | core |
| tungstenite | 0.30 | 0.30.0 | 0.30.0 | current | core, mcp (dev) |
| cpal | 0.15 | 0.15.3 | 0.18.2 | major (0.x), 3 lines behind | dsp |
| sherpa-onnx | 2.0 | 2.0.3 | 2.0.4 | patch | local |
| sentencepiece-rs | 0.2 | 0.2.2 | 0.2.2 | current | local |
| tiny_http | 0.12 | 0.12.0 | 0.12.0 | current, last published 2022-10-06 | mcp |

- `rusqlite = "0.40"` in `[workspace.dependencies]` is referenced by no member crate; the 0.43
  in the lock comes through `../databasecraft`. Cargo warns about it on every build.
- Transitive duplicates in the lock: `thiserror 1.0.69`, `ureq 2.12.1`, `base64 0.23.1`.
- `tiny_http` is on its latest version but has had no release in four years.

## 2. Path and git dependencies

| Dep | Pin | State |
|---|---|---|
| databasecraft-store, databasecraft-core | path `../databasecraft` | Unpinned. Builds are not reproducible outside this machine's layout. |
| craft-ai-core | path `../craft-ai` | Unpinned, same caveat. |
| craft-biz-ui | git tag `v0.3.6` (locked at 1cf72aca) | STALE: v0.3.7 to v0.3.10 exist; v0.3.10 is dated 2026-12-23. Four tags behind. |

## 3. Hardcoded identifiers

| Identifier | Where | Verdict | Evidence |
|---|---|---|---|
| `gemini-4-live` | `speechcraft-core/src/live/session.rs:27`, `live/proto.rs:52` | CURRENT, but superseded as the recommended model: docs keep it for existing `BidiGenerateContent` integrations and recommend `gemini-live-1` for new work | https://ai.google.dev/gemini-api/docs/live |
| `gemini-4-live-translate` | `live/session.rs:28` | CURRENT, no shutdown date | same |
| `gemini-3.8-flash-tts` | `speak.rs:17` | CURRENT, no shutdown date | https://ai.google.dev/gemini-api/docs/models |
| `generativelanguage.googleapis.com/v1beta/models` + `generateContent` for TTS | `speak.rs:19` | UNVERIFIED as the preferred path: the speech-generation page now shows `POST /v1beta/interactions` in every example; no deprecation notice found | https://ai.google.dev/gemini-api/docs/speech-generation |
| Voices `Kore`, `Puck` | `speak.rs` | CURRENT (the rest of the voice table was not checked) | same |
| `BidiGenerateContent` WebSocket URL | `live/proto.rs:86` | CURRENT for the three live models; the exact path was not re-read | https://ai.google.dev/gemini-api/docs/live |
| `realtime-1-mini`, `wss://api.fish.audio/v1/realtime` | `live/proto_openai.rs:13-14` | CURRENT | https://docs.fish.audio/api-reference/endpoint/websocket/realtime.md |
| MCP `2026-07-28` and fallbacks `2025-11-25`, `2025-06-18`, `2025-03-26`, `2024-11-05` | `speechcraft-mcp/src/main.rs` | CURRENT: the complete set of published revisions | https://modelcontextprotocol.io/specification/latest |
| `sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01` | `speechcraft-local/src/models.rs:10` | CURRENT (asset HTTP 200); newer KWS model UNVERIFIED | sherpa-onnx `kws-models` release |
| `sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17` | `models.rs:12` | CURRENT (HTTP 200) | sherpa-onnx `asr-models` release |
| `sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8` | `models.rs:14` | CURRENT (HTTP 200) | same |
| `sherpa-onnx-cohere-transcribe-14-lang-int8-2026-04-01` | `models.rs:16` | CURRENT (HTTP 200, about 1.7 GB), but neither `fetch-models.ps1` nor the in-app downloader fetches it | same |
| `silero_vad.onnx` | `models.rs:18` | CURRENT (HTTP 200); Silero version UNVERIFIED | same |
| `anthropic-version: 2023-06-01` | `speechcraft-app/src/chat_dock.rs:564` | UNVERIFIED | n/a |
| Build date `2026-12-07` | `speechcraft-app/src/help_center.rs:23` | STALE: hardcoded, drifts with every commit (fixed in this audit) | n/a |

## 4. Model download URLs (HEAD with redirects)

Base `https://github.com/k2-fsa/sherpa-onnx/releases/download`

| URL (relative) | Status | Size | Referenced in |
|---|---|---|---|
| `asr-models/silero_vad.onnx` | 200 | 0.6 MB | script and app |
| `kws-models/sherpa-onnx-kws-zipformer-gigaspeech-3.3M-2024-01-01.tar.bz2` | 200 | 17.6 MB | script and app |
| `asr-models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2024-07-17.tar.bz2` | 200 | 163 MB | script and app |
| `asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2` | 200 | 488 MB | script and app |
| `asr-models/sherpa-onnx-cohere-transcribe-14-lang-int8-2026-04-01.tar.bz2` | 200 | 1,700 MB | neither (URL inferred from `COHERE_DIR`) |

- The four scripted downloads total about 670 MB; the script header and the Dashboard say 900 MB.
- The download list is duplicated in `scripts/fetch-models.ps1` and `local_ui.rs`. They match today.
- Neither path verifies a checksum.

## 5. Toolchain

- README badge says Rust 1.90+. No `rust-version` in any manifest and no `rust-toolchain` file,
  so the badge is unenforced. Current stable and installed: 1.100.1 (2026-11-25).
- egui 0.38.1 declares MSRV 1.95, so that upgrade makes the 1.90 badge false.

## 6. Recommended updates, ranked

1. Bump craft-biz-ui v0.3.6 to v0.3.10 (medium risk; check which egui it expects, may force item 3).
2. Remove the dead `rusqlite = "0.40"` workspace entry (no risk; done in this audit).
3. Move egui/eframe 0.37 to 0.38.1 together with craft-biz-ui (medium to high risk; MSRV 1.95).
4. Add `rust-version` to `[workspace.package]` and align the badge (after item 3 is decided).
5. Evaluate `gemini-live-1` as the default live model (medium risk; needs a live test with a valid key).
6. Add the Cohere model to the downloaders as an opt-in, or label it manual-install; fix the 900 MB figure.
7. Move cpal 0.15 to 0.18 (high risk; audio capture and playback path, needs device testing).
8. Move keyring 3 to 4 (medium risk; confirm stored keys still read back).
9. Patch sweep via `cargo update` (low risk).
10. Move base64 0.22 to 0.23 (low risk; removes a duplicate).
11. Check whether Gemini TTS should move to the Interactions API (after the UNVERIFIED row is settled).
12. Watch tiny_http (unmaintained upstream).
