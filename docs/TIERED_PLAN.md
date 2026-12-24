# SpeechCraft - Tiered Execution Plan

**Parent Standard:** [`RUST_ARTCRAFT_STANDARD.md`](../../mcp-central-docs/standards/RUST_ARTCRAFT_STANDARD.md)  
**Menu Bar Standard:** [`CRAFT_MENU_BAR_STANDARD.md`](../../mcp-central-docs/standards/rust-artcraft/CRAFT_MENU_BAR_STANDARD.md)  
**Architecture Model:** 4-Tier ArtCraft Incremental Delivery  
**Status:** Active  

---

## Architecture Flow

```
Tier 1: Core Engine ──> Tier 2: MCP / CLI ──> Tier 3: Desktop UI ──> Tier 4: Menu Bar, Help & Packaging
(speechcraft-dsp/core) (speechcraft-mcp)     (speechcraft-app)     (Hardened Workstation)
```

---

## Tier Specifications

### Tier 1 - Core Acoustic DSP & Intent Engine (`speechcraft-dsp`, `speechcraft-core`)
- [x] L1 `Command::dispatch` universal voice execution bus.
- [x] Live `cpal` microphone audio capture with linear resampling.
- [x] Spectral band analyzer and keyword pattern detector.
- [x] 16-D speaker voiceprint embedding and Cosine similarity matcher.
- [x] Local voice-intent HTTP broadcaster (`POST /api/voice/intent`).
- [x] `#![forbid(unsafe_code)]` and zero-panic clippy lints.

### Tier 2 - Headless Driver & FastMCP (`speechcraft-mcp`)
- [x] Unified CLI `speechcraft-cli` with `--json` output.
- [x] FastMCP stdio server communicating over JSON-RPC 2.0.
- [x] Deterministic DSP analysis on fixture audio files.
- [x] Headless `--smoke` verification without window initialization.

### Tier 3 - Desktop Workstation UI (`speechcraft-app`)
- [x] Immediate-mode `egui` 0.37 / `wgpu` workstation.
- [x] Live input VU meter, spectral waterfall, and microphone controls.
- [x] Speaker voiceprint enrollment matrix and intent log monitor.

### Tier 4 - Craft Menu Bar Standard, Help Suite & Hardened Verification
- [x] Universal menu bar (`File`, `Edit`, `View`, `Studio`, `Voice Bus`, `Window`, `Help`) with `switch_on_hover`.
- [x] Mandatory 5-dialog Help suite (`Command Palette...` `Ctrl+K`, `Keyboard Shortcuts...` `F1`, `Project Files & Docs...` with embedded `HELP.md` + bundled `SKILL.md`, `Licenses & Notices...`, `About SpeechCraft`).
- [x] Fleet UI/UX Pattern 2 adherence: Dashboard landing screen, switchable top Buttonbar (`Ctrl+B`), Left Sidebar (`Ctrl+Shift+B`), Right Chat Dock (`Ctrl+J`), panel visibility managed via `View` / `Window`, full `craft-biz-ui` skinning (`BaroqueGold` + 11 skins).
- [x] Tofu Guard verification (`tofu_glyph_guard` unit test across all Tier 4 Craft UI modules).
- [x] Headless `--smoke` parity validation (`speechcraft --smoke` and `speechcraft-mcp --smoke`).
- [x] Standalone release binary packaging and NSIS installer (`v0.2.1` published with plain exes, NSIS setup, `.mcpb`, portable zip, `SHA256SUMS.txt`).
- [x] 2026-12-24: `v0.4.0` with offline speech, voices from a recording, trained speaker identification, live text, health report and in-app model installs. The items above that name a keyword pattern detector and a 16-D voiceprint are replaced by trained models. Next steps: `docs/audit/IMPROVEMENT_PLAN_2026-12-24.md`.
