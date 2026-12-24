# SpeechCraft fleet-standards compliance (2026-12-24)

Read-only audit by a subagent of the 2026-12-24 audit (claude, fable-5.2) against
`mcp-central-docs/standards`. Line numbers are as read at commit `dde569b`. The last column says
what the same audit session then did; "open" means nothing was changed.

## 1. Requirement table

| Requirement | Source | State at audit | Evidence | Now |
|---|---|---|---|---|
| README feature matrix Implemented / Partial / Planned | CRAFT_FLEET_RULES 5 | FAIL | README.md:43-65 used "Real state:" prose | fixed (matrix added, prose kept) |
| README section order (Status second, Download, Quick start, For agents, Documentation table, Build, License) | rust-artcraft/CRAFT_README_STACK_STANDARD 3 | FAIL | 286 lines; Status at :134; no Documentation or License section | open (a restructure needs Sandra's go per CONTENT_PRESERVATION_STANDARD) |
| Required doc stack: `llms.txt`, `docs/TOOLS.md`, `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`, `INSTALL.md` | CRAFT_README_STACK 2.1, 2.2 | PARTIAL | all five missing | open |
| `docs/gaps.md` | CRAFT_FLEET_RULES 5 | FAIL | absent | fixed (created) |
| `BUILD_LOG.md` | RELEASE_AND_PUBLISHING Class C | FAIL | absent | open (belongs to the next installer build) |
| `justfile`, `craft-gates.toml`, `just gates` | CRAFT_FLEET_RULES 7; CRAFT_QUALITY_GATES | FAIL | both absent | open |
| HELP.md seven `## ` headings | CRAFT_MENU_BAR 2.3 B.1 | PASS | HELP.md:3,15,26,46,54,61,69 | - |
| HELP Usage subsections `### In the window`, `### On the command line`, `### For agents (MCP)` | same | PARTIAL | other names used | open: renaming removes three headings, which the docs-removal hook blocks without Sandra's approval; the old names are kept |
| HELP content true | B.1; CRAFT_FLEET_RULES 5 | FAIL | listed bundled skills as planned; presented EBU R128 and voiceprint as working | fixed |
| Help menu: 10 items (11 with skills), fixed order | CRAFT_MENU_BAR 2.3 B | PARTIAL | help_center.rs adds "Functions...", "Other Crafts...", "Open Inline Help Center" | open (extra items kept, order unchanged) |
| Project Files & Docs embeds HELP, README, PRD, TIERED_PLAN, TOOLS, CHANGELOG | B.1 | PARTIAL | 3 files embedded | fixed except TOOLS.md, which does not exist |
| Smoke fails on a missing HELP heading | B.1, B.3 | FAIL | app `--smoke` only dispatched Status; `AppSmoke = @()` | fixed in the app smoke; `craft.config.psd1` open |
| Menu bar, bookends, switch_on_hover | CRAFT_MENU_BAR 2, 3.1 | PASS | app main.rs menu block | Edit/View/Window labels are still literals, not i18n |
| Ctrl + mouse wheel zoom | CRAFT_FLEET_RULES 6; EGUI_DESKTOP_UI 4.1 | FAIL (by code reading) | read `smooth_scroll_delta`, which egui 0.37 leaves at zero while Ctrl is held | fixed (`zoom_delta`) |
| High contrast in light mode | CRAFT_FLEET_RULES 6 | UNVERIFIED | `Color32::GRAY` literals in live_ui.rs, local_ui.rs, main.rs | fixed in main.rs; live_ui.rs and local_ui.rs open |
| Fonts and background | RUST_CRAFT_PITFALLS 9 | PASS | `install_fonts`, CentralPanel | - |
| MCP protocol negotiation | BUG-098 | PASS | speechcraft-mcp main.rs | - |
| Skills as resources plus `speechcraft_skill_read` | CRAFT_SKILLS_AND_CHAT 2.3 | PASS | main.rs, llm_tools.rs | - |
| `read_only` flag per tool | CRAFT_SKILLS_AND_CHAT 3.3 | FAIL | no flag | fixed (`annotations.readOnlyHint` on every tool, kept by a test) |
| mcpb manifest equals the tool catalog, kept by a test | CRAFT_START_AND_RELEASE | FAIL | manifest 12 tools, server 22 | fixed (manifest synced, test added) |
| Version in one place; tag `v<version>` | CRAFT_FLEET_RULES 7 | FAIL | Cargo.toml 0.3.0, `APP_VERSION` "0.2.1", no tag v0.3.0 | `APP_VERSION` fixed; the tag is a release decision, open |
| Changelog newest first | CRAFT_README_STACK 2.1 | FAIL | "Unreleased" sat below "0.3.0" | fixed |
| Flagship release freshness | RELEASE_AND_PUBLISHING | FAIL | release dated 2026-12-07; 28+ commits since | open (release is due) |
| Test floor (T1 20, T2 50) | CRAFT_FLEET_RULES 4 | PASS | see AUDIT for the measured count | - |
| No reachable `todo!()` / `unimplemented!()` | CRAFT_FLEET_RULES 4 | PASS | none | - |
| Zero-panic lints in every crate; `forbid(unsafe_code)` | STANDARDS_BAR 1; CRAFT_QUALITY_GATES | PARTIAL | speechcraft-local denies only `todo`; no crate forbids unsafe although docs/TIERED_PLAN.md ticks it | open |
| No sibling path deps | RUST_CRAFT_PITFALLS 1 | FAIL | `../databasecraft` (2 crates), `../craft-ai`; craft-biz-ui by tag, not rev | open |
| `.gitattributes` LF | CRAFT_FLEET_RULES 3 | PASS | `* text=auto eol=lf` | - |
| `.gitignore` build output | CRAFT_FLEET_RULES 3 | PARTIAL | missing `*.exe`, `*.zip`, `*.mcpb`, `*.pdb` | fixed |
| Vendored scaffold current | CRAFT_START_AND_RELEASE | FAIL | start.ps1, craft-common.ps1, release.ps1, craft-installer.nsi differ from `templates/craft-app`; `scripts/craft-floor.ps1` absent | open (run `sync-craft-scaffold.ps1 -Repo speechcraft`) |
| AGENTS.md crate map and commands | CRAFT_README_STACK 2.1 | PARTIAL | omitted speechcraft-local; "FastMCP server" | fixed |
| PRD disclaimer, dated ticks | CRAFT_README_STACK 2.1 | FAIL | docs/PRD.md, docs/TIERED_PLAN.md | open |
| Port registry row | operations/WEBAPP_PORTS.md:518 | PASS | 14132, `--serve`, 127.0.0.1 only | - |
| i18n catalog (`i18n/en.tsv`, en-XA, ar-XB) | CRAFT_I18N_STANDARD | FAIL | own `speechcraft-core/src/i18n.rs` | open (migrate on touch) |
| Seed data, Clear Demo Data, `assets/<domain>-mark.svg` | ONE_SHOT_SCAFFOLD Pillar 5 (greenfield) | FAIL | none | open; note the audit removed seeded fake voiceprints on purpose, so demo data here needs a decision |

## 2. Craft UI requirements (for the next implementer)

- **Menu** (CRAFT_MENU_BAR 2, 4): `File, Edit, View` left, domain menus, `Window, Help` right.
  Every tab and action reachable from menus; tab bar hideable (Ctrl+B). View has zoom in/out/reset,
  a Status Bar entry and Interface Theme. switch_on_hover. Actions go through `Command::dispatch`.
- **Help menu, in order** (2.3 B): Command Palette, Keyboard Shortcuts (F1), separator, Getting
  Started, Usage (GUI, CLI & MCP), Tips & Tricks, Common Pitfalls & Safety, Planned Extensions,
  Bundled Skills, Project Files & Docs, separator, Licenses & Notices, About.
- **Help Center** (B.1, B.2): tabs from the seven HELP.md headings, 150-600 words each. A missing
  section shows a warning, never filler. Rendered markdown, Copy button, Esc closes, Ctrl+wheel
  works inside.
- **Skins** (ONE_SHOT_SCAFFOLD Pillar 7.1): `craft_biz_ui::skins` only, persisted in
  `%LOCALAPPDATA%\<app>\skin.json`.
- **Chat dock** (CRAFT_SKILLS_AND_CHAT 3): Ctrl+J; provider/model pill, context meter, View
  prompt, Tools on/off, Clear. Read-only tools run directly, others show a confirm card. Errors
  show Retry / Settings, never fallback text. Transcripts in `%LOCALAPPDATA%\<app>\chat\`.
- **Settings** (Pillar 7.4-7.5): full-window page via Ctrl+, with Appearance and Skins, domain
  settings, LLM settings, the Agentic DE Coop (MCP) card showing the stdio command and
  `start.ps1 -Mcp` / `-Smoke`.
- **Dashboard and onboarding**: no dedicated standard exists. Closest rules: at least 2 computed
  views (Pillar 5); Getting Started opens the first-run tour (2.3 B); HELP Get Started has 5
  numbered steps.

## 3. Inconsistencies found

- **Version**: Cargo.toml 0.3.0 and CHANGELOG "0.3.0 - 2026-12-12", but tags stop at v0.2.1 and
  `APP_VERSION` said "0.2.1"; README.md:8 links the v0.2.1 manual.
- **Tool count**: server 22; manifest 12; README listed a different 12; HELP said 15; the app's
  coop card said 22.
- **Crates**: 5 workspace members; README said 4.
- **Tests**: README said 97; `operations/craft-scorecard.md:71` says 20 and release v0.1.0.
- **craft-biz pin**: CHANGELOG_LATEST.md said v0.3.0; Cargo.toml says v0.3.6.
- **Voiceprint**: docs/TIERED_PLAN.md says 16-D; the code is 32 values.
- **Stale text**: README `start.ps1 -Headless` (no such switch); "FastMCP" for a hand-rolled Rust
  server (README, AGENTS.md, mcp main.rs); TIERED_PLAN claims a `speechcraft-cli` with `--json`
  (neither exists); HELP planned Cohere Transcribe while README said wired.
- **Standards conflict** (for Sandra): RELEASE_AND_PUBLISHING Class C says no
  `mcpb/manifest.json` and `{binary}-{version}.exe` assets; CRAFT_START_AND_RELEASE says
  `Mcpb = $true` and stable exe names. v0.2.1 shipped unversioned exes plus a .mcpb.

## 4. BUGS_DEPOT entries that apply

- **BUG-098**: hardcoded `protocolVersion` in Rust MCP `initialize`; fixed in source, installed
  exes not rebuilt.
- **BUG-095**: vendored `craft-common.ps1` fails under PS 5.1; relevant because the vendored copy
  here is stale.
- **BUG-123**: a damaged SQLite file reads as "no records" with `ok: true`; not checked here
  (SpeechCraft opens its store in memory and writes nothing to it).
- The WASAPI slow-open fix (README "Resolved 2026-12-18") is not in the depot.

## Not read by the subagent

The Python, FastMCP, React and Tauri parts of STANDARDS_BAR, TOOL_DESIGN_STANDARDS and AGENTS.md;
README_STRUCTURE; CRAFT_I18N, CRAFT_BROCHURE, CRAFT_LLM_PROVIDER and CRAFT_COMMAND_BUS in full.
