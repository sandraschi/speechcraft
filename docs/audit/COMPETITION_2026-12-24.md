# SpeechCraft competition analysis (2026-12-24)

Researched on the web by a subagent of the 2026-12-24 audit (claude, fable-5.2). Verified via
GitHub repo pages and vendor docs unless marked UNVERIFIED. Prices marked (3p) come from
third-party blogs only. The "SpeechCraft has" column was written from a feature description,
then corrected against the code where the audit found a difference (see the notes under the table).

## 1. Competitors and adjacent tools

| Name | What it is | Licence / price | Platform | Better than SpeechCraft | SpeechCraft has, it lacks |
|---|---|---|---|---|---|
| [VoiceMode](https://github.com/mbailey/voicemode) | Voice conversation MCP for Claude Code (converse tool) | MIT, free | Win (native or WSL), macOS, Linux | Local TTS (Kokoro) and local Whisper.cpp, one-line uvx install, auto silence stop | GUI studio, realtime speech-to-speech providers, wake word, narration timeline |
| [ElevenLabs MCP](https://github.com/elevenlabs/elevenlabs-mcp) | Official MCP; the local repo is DEPRECATED in favour of a hosted OAuth MCP | MIT code; credits, 10k free per month | Any MCP client | Voice cloning and design, STT with speaker identification, sound effects, voice conversion | Offline STT, wake word, desktop GUI, no vendor lock-in |
| [Kokoro TTS MCPs](https://github.com/mberg/kokoro-tts-mcp) | Local TTS-only MCP servers | Apache-2.0 (directory listing, UNVERIFIED at repo) | Cross-platform | Fully offline TTS, zero cost | Everything except TTS |
| [Handy](https://github.com/cjpais/Handy) | Offline dictation app (Tauri + Rust) | MIT, free | Win, macOS, Linux | Push-to-talk or toggle hotkey that pastes into any app, history, LLM post-processing, CLI flags | TTS, realtime voice sessions, MCP, wake word |
| [Whispering](https://github.com/EpicenterHQ/epicenter) | Local-first dictation app | AGPL-3.0 per README snippet (older repo said MIT; UNVERIFIED) | Win, macOS, Linux | Shortcut dictation with auto-paste, local Parakeet plus cloud, LLM cleanup | TTS, MCP, live sessions, wake word |
| [Wispr Flow](https://wisprflow.ai/pricing) | Cloud dictation in any app | Free tier; Pro about 12-15 USD per month (3p) | Win, macOS, iOS | Polished onboarding, command-mode editing, 100+ languages | Offline, open source, TTS, MCP |
| [superwhisper](https://superwhisper.com) | Dictation with modes | Free; Pro about 8.49 USD per month or 249.99 lifetime (3p) | macOS, Win, iOS | Per-mode AI formatting, mobile | Open source, MCP, realtime speech-to-speech, narration |
| [VoiceInk](https://github.com/Beingpax/VoiceInk) | macOS offline dictation | GPL-3.0; paid builds about 25-39 USD (3p) | macOS 15+ | Per-app modes, personal dictionary and replacements, screen-context awareness | Windows, TTS, MCP, live sessions |
| [Pipecat](https://github.com/pipecat-ai/pipecat) | Python voice-agent framework | BSD-2-Clause | Server | Dozens of STT/LLM/TTS plugins incl. Kokoro, Piper, Whisper; WebRTC transports; Gemini Live, OpenAI Realtime | End-user desktop app, MCP server, no-code GUI |
| [LiveKit Agents](https://github.com/livekit/agents) | Realtime agent framework | Apache-2.0 (per LiveKit docs) | Server | Audio end-of-turn model, SIP telephony, WebRTC scale | Desktop GUI, wake word, narration studio |
| [TEN framework](https://github.com/TEN-framework/ten-framework) | Voice-agent framework; TEN VAD and Turn Detection are separate repos | Apache-2.0 "with additional restrictions" | Docker, ESP32 | Visual graph design (UNVERIFIED), embedded targets | Single-exe Windows app, MCP |
| [Kyutai Unmute](https://github.com/kyutai-labs/unmute) | Local STT + any LLM + TTS cascade | MIT | Linux or WSL only, 16 GB VRAM CUDA | Fully local low-latency conversation, no cloud keys | Native Windows without a GPU, tool relay, GUI |
| [Kyutai Moshi](https://github.com/kyutai-labs/moshi) | Full-duplex local speech-to-speech model | Apache-2.0/MIT code, CC-BY 4.0 weights (3p) | PyTorch, MLX, Rust; Windows UNVERIFIED | True full duplex, offline | Tool-call relay, voice choice, GUI |
| [openWakeWord](https://github.com/dscripka/openWakeWord) | Wake word library | Apache-2.0 code; pretrained models CC BY-NC-SA 4.0 | Python | Colab custom-word training, per-speaker verifier models, noise suppression; English only | A whole app around it; sherpa-onnx KWS is open-vocabulary with no training |
| [abogen](https://github.com/denizsafak/abogen) | Kokoro audiobook generator | MIT | Win, macOS, Linux | EPUB/PDF/markdown import, synced SRT/ASS subtitles, offline and free | Paragraph timeline editing, loudness metering, delivery-style prompts, MCP |
| [ElevenLabs Studio](https://elevenlabs.io/pricing) | Hosted long-form narration editor | Paid tiers (3p sources disagree on amounts) | Web | Voice cloning, multi-voice casting | Local, open source, MCP |

Not verified in this run (no usable sources returned): Porcupine's current free tier, Sesame CSM,
the Ultravox licence, MacWhisper diarization and SRT export.

Corrections from the code audit:

- The research ranked an "in-GUI model download manager" as missing. SpeechCraft already has
  one (Dashboard banner and Local Listener tab, `local_ui.rs` `start_model_download`). It does
  not fetch the Cohere Transcribe model and verifies no checksum.
- "Loudness metering" was an RMS figure labelled LUFS until this audit; it is BS.1770 now
  (`speechcraft-dsp/src/loudness.rs`).

## 2. Table stakes SpeechCraft lacks (ranked)

| # | Feature | Who has it | Effort |
|---|---|---|---|
| 1 | Global hotkey dictation that pastes into the focused app (hold and toggle) | Handy, Whispering (toggle), Wispr Flow, superwhisper, VoiceInk | M |
| 2 | Local offline TTS (Kokoro or Piper) | VoiceMode, abogen, Kokoro MCPs, Pipecat | S-M (sherpa-onnx already ships TTS) |
| 3 | Transcript history with re-copy | Handy | S |
| 4 | LLM cleanup / post-processing of transcripts | Handy, Whispering, Wispr Flow, superwhisper | S-M |
| 5 | Personal dictionary and text replacements | VoiceInk, Whispering | S |
| 6 | Subtitle export (SRT/ASS/VTT) synced to narration | abogen | S-M |
| 7 | EPUB/PDF/markdown import for narration | abogen | M |
| 8 | Speaker diarization on transcribe | ElevenLabs MCP; sherpa-onnx has diarization | M |
| 9 | Semantic end-of-turn detection beyond VAD | LiveKit Agents, TEN Turn Detection | M-L |
| 10 | Voice cloning / custom voices | ElevenLabs; Fish Audio (UNVERIFIED this run) | M via Fish API |
| 11 | Per-app modes / profiles | VoiceInk, superwhisper | M |

UNVERIFIED as commonly present: first-run wizard, on-screen latency readout, streaming partial
transcripts. No source confirmed them per product; treat as UX nice-to-haves.

## 3. Where SpeechCraft is differentiated

- No verified competitor combines an MCP server, a desktop studio GUI, realtime speech-to-speech
  and local wake word + STT in one native Windows binary. Each rival covers one or two of these.
- Tool-call relay from a realtime session (Gemini Live, Fish realtime) back to the calling app:
  frameworks can do it in code; no end-user MCP tool was found that does.
- Native Windows and CPU-friendly local stack. Unmute needs WSL plus 16 GB VRAM; VoiceInk is
  macOS only.
- Always-on wake word listener feeding a local agent bus: dictation apps are hotkey-driven and
  none verified has a wake word.
- Narration studio (paragraph timeline, loudness) with free-text delivery style: abogen is
  batch-only, ElevenLabs Studio is hosted and paid.

Strategic note: ElevenLabs moving to a hosted OAuth MCP leaves the local voice-MCP niche to
VoiceMode, the nearest direct competitor. Its edge is local TTS and install simplicity, which is
why local TTS ranks second above.

## 4. Sources

- https://github.com/mbailey/voicemode
- https://github.com/elevenlabs/elevenlabs-mcp
- https://mcpservers.org/servers/giannisanni/kokoro-tts-mcp
- https://github.com/cjpais/Handy
- https://github.com/EpicenterHQ/epicenter/tree/main/apps/whispering
- https://wisprflow.ai/pricing and https://www.eesel.ai/blog/wispr-flow-pricing
- https://www.getvoibe.com/resources/superwhisper-pricing/
- https://github.com/Beingpax/VoiceInk
- https://github.com/pipecat-ai/pipecat
- https://docs.livekit.io/agents/build/turns/turn-detector/
- https://github.com/TEN-framework/ten-framework
- https://github.com/kyutai-labs/unmute
- https://www.scaleway.com/moshi
- https://github.com/dscripka/openWakeWord
- https://k2-fsa.github.io/sherpa/onnx/kws/index.html
- https://pypi.org/project/abogen/
- https://elevenlabs.io/pricing
