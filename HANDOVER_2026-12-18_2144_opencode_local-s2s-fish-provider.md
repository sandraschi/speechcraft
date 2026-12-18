---
created: 2026-12-18T21:44:00+01:00
agent: opencode
status: in-progress
tags: [speechcraft, local-s2s, fish-realtime, openai-realtime, handover]
pinned_head: 51525a8
pinned_dirty: 0
supersedes: HANDOVER_2026-12-18_1206_opencode_local-s2s-realtime1.md
---

# Handover: Fish Audio Realtime1-Mini live provider implemented

## What's happening right now

SpeechCraft now has a second live provider, `fish` (Fish Audio Realtime1-Mini over the
OpenAI Realtime GA WebSocket protocol), next to Gemini 4 Live. Code, CLI, HTTP and docs are
done and green; the remaining step is a real Fish key for a live end-to-end check.

## Last concrete action

- `451d7e6` core: `live/proto_openai.rs` (session.update with 16 kHz in / 24 kHz out PCM
  and `transcription` on, input_audio_buffer.append, conversation.item.create for text /
  context / function_call_output, parser for audio deltas, transcripts, speech_started,
  function_call_arguments.done, response.done, error). `LiveProvider { Gemini, Fish }` with
  serde lowercase default Gemini. `LiveStart.provider` (default gemini). Session picks the
  key (`speak::fish_api_key`: Credential Manager `speechcraft`/`fish`, else
  `FISH_API_KEY`), default model `realtime-1-mini`, endpoint
  `wss://api.fish.audio/v1/realtime?model=realtime-1-mini` (or `SPEECHCRAFT_FISH_URL`),
  voice only when it is a 32-hex Fish voice ID. Worker: Bearer auth header, Fish handshake
  (wait session.created -> send session.update -> wait session.updated), provider-specific
  message builders and parser, `ServerEvent::Error` logging, provider label in reconnect
  errors and `provider` in status + started event. Gemini proto and behaviour unchanged.
- `6536399` mcp/app: `speechcraft-mcp live-try --provider gemini|fish`; `--set-fish-key`
  (stdin -> Credential Manager); app Live tab passes `provider: Gemini` (still Gemini-only).
- `51525a8` docs: README section "Fish Audio Realtime1-Mini: the second live provider",
  HELP, docs/ONBOARDING, CHANGELOG Unreleased.
- Tests: `tests/live_fish_tests.rs` (6 tests: builders, parser, voice validation, fake ws
  session with audio append / tool relay / transcripts / started provider, handshake error);
  new `live::session` JSON provider default test. Workspace tests, fmt and clippy
  (`--all-targets -- -D warnings`, pre-existing manifest warnings only) green.
- CLI check without a key: `live-try --provider fish --no-audio` reports the German
  "Kein Fish-Audio-Schlüssel ..." error cleanly.

## Next step

Store a Fish key (`speechcraft-mcp --set-fish-key`) or set `FISH_API_KEY`, then run
`speechcraft-mcp live-try --provider fish --seconds 30` (add `--headphones` if wearing
them) and check transcripts, tool relay and barge-in against the real hosted service.

## Blockers

- No `FISH_API_KEY` on Goliath, so the real Fish endpoint (TLS, auth, live audio) has not
  been exercised yet; only the fake ws server tests ran.
- Open weights are not run locally: Realtime1-Mini-Thinker is 36B plus the ATD model and a
  streaming TTS, which does not fit the 24 GB RTX 4090. The provider works against the
  hosted API, and `SPEECHCRAFT_FISH_URL` points at any OpenAI-Realtime-compatible server
  once one exists. Fish Audio Community License v1.1: free under $500k revenue, "Built
  with Fish Audio" attribution, hosted-service use needs a separate license.

## Open items from earlier handovers

- `HANDOVER_2026-12-18_1206_opencode_local-s2s-realtime1.md`: provider split implemented
  in `451d7e6`; weights/licence blockers remain as above.
- `HANDOVER_2026-12-18_1314_opencode_mic-wasapi-open-fix.md` (mic timeout/cooldown fix):
  closed in `27a0488`; still green after this work.
- `HANDOVER_2026-12-03_0025_claude_gemini-speak.md`: invalid `GEMINI_API_KEY` still open
  (Gemini Live and Gemini TTS need a valid key).

## Context the next agent needs

- Fish ignores (protocol has no equivalent): video frames (worker logs an error and drops
  them), translate config, thinking levels, `turn_complete` on context updates, and
  `audioStreamEnd` (speaker mode just pauses microphone appends; `fish.clock` defaults to
  `wall`, which supports this). Reconnect starts a new conversation: Fish issues no
  resumption handle.
- Tool results are sent as `conversation.item.create` `function_call_output` with `output`
  as a JSON string (`{"result": ...}` / `{"error": ...}` from the relay); Fish continues
  the turn by itself, no `response.create`. Tool arguments arrive whole in
  `response.function_call_arguments.done`.
- `response.done` with status `failed` logs an `error` event and ends the turn; `error`
  events log `"code: message"` and keep the session open unless the server closes.
- Fish voices: `voice` field takes a 32-lowercase-hex Fish voice ID; Gemini names such as
  `Algenib` are omitted so the server keeps its default Reese voice.
- Tests use `fake_fish` (tungstenite accept on 127.0.0.1) and `endpoint: Some(...)`
  (`ws://`) so no key, TLS or hardware is needed.
- Docs/CLI surfaces: HTTP `POST /api/v1/live/start` body field `"provider": "fish"`;
  `live-try --provider fish`; `SPEECHCRAFT_FISH_URL` for a self-hosted endpoint;
  `SPEECHCRAFT_LIVE_ENDPOINT` (debug builds) still overrides the endpoint for tests.
- Not done: desktop app Live tab provider picker / Fish voice picker; an HTTP route test
  for `provider: "fish"` through `serve_on` (core and live-try cover it).
