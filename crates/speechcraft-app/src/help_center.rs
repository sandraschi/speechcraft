//! SpeechCraft Help Center powered by `craft_biz_ui::help` and embedded `HELP.md`.

use craft_biz_ui::help::{self, AppInfo, Dialog, Doc, HelpState, HelpTab, ShortcutRow};
use craft_biz_ui::markdown::{self, MarkdownCache};
use craft_biz_ui::skins::{skin_card, SkinPalette};
use eframe::egui::{self, RichText};
use speechcraft_core::APP_VERSION;
use std::cell::RefCell;
use std::path::PathBuf;

pub const HELP_MD: &str = include_str!("../../../HELP.md");
pub const WORKFLOW_SKILL_MD: &str = include_str!("../../../skills/speechcraft-workflow/SKILL.md");
const README_MD: &str = include_str!("../../../README.md");
const ONBOARDING_MD: &str = include_str!("../../../docs/ONBOARDING.md");
const CHANGELOG_LATEST_MD: &str = include_str!("../../../CHANGELOG_LATEST.md");
const CHANGELOG_MD: &str = include_str!("../../../CHANGELOG.md");
const GAPS_MD: &str = include_str!("../../../docs/gaps.md");
const PRD_MD: &str = include_str!("../../../docs/PRD.md");
const TIERED_PLAN_MD: &str = include_str!("../../../docs/TIERED_PLAN.md");
const AUDIT_MD: &str = include_str!("../../../docs/audit/AUDIT_2026-12-24.md");
const PLAN_MD: &str = include_str!("../../../docs/audit/IMPROVEMENT_PLAN_2026-12-24.md");
const COMPETITION_MD: &str = include_str!("../../../docs/audit/COMPETITION_2026-12-24.md");
const STALENESS_MD: &str = include_str!("../../../docs/audit/STALENESS_2026-12-24.md");
const STANDARDS_MD: &str = include_str!("../../../docs/audit/STANDARDS_COMPLIANCE_2026-12-24.md");

/// One document of the stack the Dashboard and the Help Center offer.
pub struct StackDoc {
    pub title: &'static str,
    /// Repository path, shown next to the title.
    pub path: &'static str,
    /// One line on what the reader finds in it.
    pub blurb: &'static str,
    pub body: &'static str,
    /// "Start here", "Reference" or "Project".
    pub group: &'static str,
}

/// Every document compiled into the app, in reading order.
pub fn doc_stack() -> Vec<StackDoc> {
    let d = |group, title, path, blurb, body| StackDoc {
        title,
        path,
        blurb,
        body,
        group,
    };
    vec![
        d(
            "Start here",
            "First steps",
            "docs/ONBOARDING.md",
            "From a fresh install to the first spoken sentence.",
            ONBOARDING_MD,
        ),
        d(
            "Start here",
            "Help",
            "HELP.md",
            "What every tab does, in the window, on the command line and for agents.",
            HELP_MD,
        ),
        d(
            "Start here",
            "README",
            "README.md",
            "What SpeechCraft is, how to install it, what works today.",
            README_MD,
        ),
        d(
            "Reference",
            "What is new",
            "CHANGELOG_LATEST.md",
            "The newest changes only.",
            CHANGELOG_LATEST_MD,
        ),
        d(
            "Reference",
            "Changelog",
            "CHANGELOG.md",
            "Every release, newest first.",
            CHANGELOG_MD,
        ),
        d(
            "Reference",
            "Known gaps",
            "docs/gaps.md",
            "What does not work or is not built, said plainly.",
            GAPS_MD,
        ),
        d(
            "Reference",
            "Agent skill",
            "skills/speechcraft-workflow/SKILL.md",
            "How an AI agent drives SpeechCraft over MCP.",
            WORKFLOW_SKILL_MD,
        ),
        d(
            "Project",
            "Product requirements",
            "docs/PRD.md",
            "What the product is meant to become.",
            PRD_MD,
        ),
        d(
            "Project",
            "Tiered plan",
            "docs/TIERED_PLAN.md",
            "The roadmap in tiers.",
            TIERED_PLAN_MD,
        ),
        d(
            "Project",
            "Audit, December 2026",
            "docs/audit/AUDIT_2026-12-24.md",
            "Bugs, stubs and false claims found, and what was done about each.",
            AUDIT_MD,
        ),
        d(
            "Project",
            "Improvement plan",
            "docs/audit/IMPROVEMENT_PLAN_2026-12-24.md",
            "What to build next, in order, with reasons.",
            PLAN_MD,
        ),
        d(
            "Project",
            "Competition",
            "docs/audit/COMPETITION_2026-12-24.md",
            "How comparable tools do speech, and where SpeechCraft stands.",
            COMPETITION_MD,
        ),
        d(
            "Project",
            "Dependencies and staleness",
            "docs/audit/STALENESS_2026-12-24.md",
            "The libraries and models in use and how current they are.",
            STALENESS_MD,
        ),
        d(
            "Project",
            "Standards compliance",
            "docs/audit/STANDARDS_COMPLIANCE_2026-12-24.md",
            "The fleet standards checked against this repository.",
            STANDARDS_MD,
        ),
    ]
}

/// The HELP.md headings the Help Center needs and does not find. Empty when all are there.
pub fn missing_help_sections() -> Vec<&'static str> {
    help::missing_sections(HELP_MD)
}

pub fn app_info() -> AppInfo {
    AppInfo {
        name: "SpeechCraft".to_string(),
        version: APP_VERSION.to_string(),
        description: "Speech studio for the craft fleet: Gemini 4 Live conversation, Gemini 3.8 Flash speech output, offline sherpa-onnx wake word and transcription, and narration export at -16 LUFS."
            .to_string(),
        license: "MIT OR Apache-2.0".to_string(),
        repository: "https://github.com/sandraschi/speechcraft".to_string(),
        // Both come from build.rs: the commit from git, the date from the build clock.
        commit: env!("SPEECHCRAFT_GIT_SHA").to_string(),
        built: env!("SPEECHCRAFT_BUILD_DATE").to_string(),
        safety: "Lints deny unwrap, expect and panic in every crate. API keys live in the Windows Credential Manager, never in files."
            .to_string(),
        // Versions as locked in Cargo.lock on 2026-12-24.
        third_party: vec![
            ("eframe / egui".into(), "0.37.0".into(), "MIT OR Apache-2.0".into()),
            ("craft-biz-ui".into(), "0.3.6".into(), "MIT OR Apache-2.0".into()),
            ("craft-ai-core".into(), "0.1.0".into(), "MIT OR Apache-2.0".into()),
            ("sherpa-onnx".into(), "2.0.3".into(), "Apache-2.0".into()),
            ("cpal".into(), "0.15.3".into(), "Apache-2.0".into()),
            ("tungstenite / rustls".into(), "0.30.0 / 0.23.49".into(), "MIT OR Apache-2.0".into()),
            ("ureq".into(), "3.6.0".into(), "MIT OR Apache-2.0".into()),
        ],
    }
}

pub fn shortcuts() -> Vec<ShortcutRow> {
    vec![
        (
            "Commands".into(),
            "Ctrl+K / Ctrl+Shift+P".into(),
            "Open Command Palette".into(),
        ),
        (
            "Preferences".into(),
            "Ctrl+,".into(),
            "Open Settings & Skins".into(),
        ),
        (
            "Layout".into(),
            "Ctrl+B".into(),
            "Toggle Top Buttonbar".into(),
        ),
        (
            "Layout".into(),
            "Ctrl+Shift+B".into(),
            "Toggle Left Navigation Sidebar".into(),
        ),
        (
            "Layout".into(),
            "Ctrl+J".into(),
            "Toggle Right Enhanced Chat Dock".into(),
        ),
        (
            "View".into(),
            "Ctrl+MouseWheel".into(),
            "Zoom entire studio interface".into(),
        ),
        (
            "View".into(),
            "Hover+MouseWheel".into(),
            "Scale Cockpit acoustic visualizer".into(),
        ),
        (
            "Chat".into(),
            "Ctrl+Enter".into(),
            "Send message in Right Chat Dock".into(),
        ),
        ("Help".into(), "F1".into(), "Open Keyboard Shortcuts".into()),
        (
            "Help".into(),
            "Esc".into(),
            "Close active Help dialog".into(),
        ),
    ]
}

pub fn docs() -> Vec<Doc> {
    // The agent skill has its own tab (see `skills`).
    doc_stack()
        .into_iter()
        .filter(|d| !d.path.starts_with("skills/"))
        .map(|d| Doc::embedded(d.path, PathBuf::from(d.path), d.body))
        .collect()
}

pub fn skills() -> Vec<Doc> {
    vec![Doc::embedded(
        "speechcraft-workflow/SKILL.md",
        PathBuf::from("skills/speechcraft-workflow/SKILL.md"),
        WORKFLOW_SKILL_MD,
    )]
}

/// Render the full 10-item Craft Help menu.
pub fn render_help_menu(
    ui: &mut egui::Ui,
    help: &mut HelpState,
    on_open_help_page: &mut bool,
    on_open_palette: &mut bool,
) {
    if ui.button("Command Palette... (Ctrl+K)").clicked() {
        *on_open_palette = true;
        ui.close();
    }
    if ui.button("Keyboard Shortcuts... (F1)").clicked() {
        help.open(Dialog::Shortcuts);
        ui.close();
    }
    if ui.button("User Guide...").clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(user_guide_url()));
        ui.close();
    }
    ui.separator();
    for (label, tab) in [
        ("Getting Started...", HelpTab::GetStarted),
        ("Functions...", HelpTab::Functions),
        ("Usage (GUI, CLI & MCP)...", HelpTab::Usage),
        ("Tips & Tricks...", HelpTab::TipsTricks),
        ("Common Pitfalls & Safety...", HelpTab::PitfallsSafety),
        ("Planned Extensions...", HelpTab::PlannedExtensions),
        ("Bundled Skills...", HelpTab::Skills),
        ("Other Crafts...", HelpTab::OtherCrafts),
        ("Project Files & Docs...", HelpTab::Docs),
    ] {
        if ui.button(label).clicked() {
            help.open_tab(tab);
            ui.close();
        }
    }
    ui.separator();
    if ui.button("Open Inline Help Center").clicked() {
        *on_open_help_page = true;
        ui.close();
    }
    if ui.button("Licenses & Notices...").clicked() {
        help.open(Dialog::Licenses);
        ui.close();
    }
    if ui.button("About SpeechCraft").clicked() {
        help.open(Dialog::About);
        ui.close();
    }
}

/// The user guide: `docs/guide/index.md` beside the program or up to four folders above it
/// (a source checkout), else the same page on GitHub.
fn user_guide_url() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|exe| local_user_guide(&exe))
        .unwrap_or_else(|| {
            "https://github.com/sandraschi/speechcraft/blob/master/docs/guide/index.md".to_string()
        })
}

fn local_user_guide(exe: &std::path::Path) -> Option<String> {
    exe.ancestors()
        .skip(1)
        .take(5)
        .map(|dir| dir.join("docs").join("guide").join("index.md"))
        .find(|p| p.is_file())
        .map(|p| {
            let path = p.to_string_lossy().replace('\\', "/").replace(' ', "%20");
            format!("file:///{path}")
        })
}

/// Show any open modal Craft Help dialog (Esc closes).
pub fn show_dialogs(ctx: &egui::Context, st: &mut HelpState, lang_de: bool, dark: bool, zoom: f32) {
    let info = app_info();
    let sc = shortcuts();
    let d = docs();
    let sk = skills();
    let _ = help::show_center(
        ctx,
        st,
        &info,
        &sc,
        &d,
        &sk,
        Some(HELP_MD),
        lang_de,
        dark,
        zoom,
    );
}

/// What the inline Help page shows: a HELP.md section, or one document of the stack.
#[derive(Default)]
struct InlineState {
    cache: MarkdownCache,
    /// Index into `doc_stack()` when a whole document is open, else the HELP tab is shown.
    doc: Option<usize>,
}

thread_local! {
    static INLINE: RefCell<InlineState> = RefCell::new(InlineState::default());
}

/// Opens one document of the stack on the inline Help page (by its repository path).
pub fn show_inline_doc(path: &str) {
    let idx = doc_stack().iter().position(|d| d.path == path);
    INLINE.with(|s| s.borrow_mut().doc = idx);
}

/// Inline Help Center screen (shown when the user selects the `Help` tab).
pub fn render_inline_page(ui: &mut egui::Ui, st: &mut HelpState, palette: &SkinPalette) {
    let sections = help::parse_help_md(HELP_MD);
    let stack = doc_stack();
    let mut open_doc = INLINE.with(|s| s.borrow().doc);
    // The whole HELP.md and the agent skill are documents of the stack, not tabs here.
    if open_doc.is_none() && matches!(st.tab, HelpTab::Docs | HelpTab::Skills) {
        let want = if st.tab == HelpTab::Skills {
            "skills/speechcraft-workflow/SKILL.md"
        } else {
            "HELP.md"
        };
        open_doc = stack.iter().position(|d| d.path == want);
    }

    ui.horizontal(|ui| {
        ui.heading(RichText::new("Help and documents").color(palette.accent_a));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("About").clicked() {
                st.open(Dialog::About);
            }
            if ui.button("Licenses").clicked() {
                st.open(Dialog::Licenses);
            }
            if ui.button("Shortcuts (F1)").clicked() {
                st.open(Dialog::Shortcuts);
            }
            if ui
                .button("Open in a window")
                .on_hover_text("The same text in a separate, searchable help window")
                .clicked()
            {
                match open_doc.and_then(|i| stack.get(i)) {
                    Some(d) => st.open_doc(d.title.to_string(), d.body.to_string()),
                    None => st.open_tab(st.tab),
                }
            }
        });
    });
    ui.add_space(6.0);

    skin_card(ui, palette, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Help:").color(palette.accent_b).strong());
            for (tab, label) in [
                (HelpTab::GetStarted, "Get started"),
                (HelpTab::Functions, "What it does"),
                (HelpTab::Usage, "How to use it"),
                (HelpTab::TipsTricks, "Tips"),
                (HelpTab::PitfallsSafety, "Pitfalls and safety"),
                (HelpTab::PlannedExtensions, "Planned"),
                (HelpTab::OtherCrafts, "Other crafts"),
            ] {
                if ui
                    .selectable_label(open_doc.is_none() && st.tab == tab, label)
                    .clicked()
                {
                    st.tab = tab;
                    open_doc = None;
                }
            }
        });
        for group in ["Start here", "Reference", "Project"] {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!("{group}:"))
                        .color(palette.accent_b)
                        .strong(),
                );
                for (i, d) in stack.iter().enumerate().filter(|(_, d)| d.group == group) {
                    if ui
                        .selectable_label(open_doc == Some(i), d.title)
                        .on_hover_text(format!("{}\n{}", d.blurb, d.path))
                        .clicked()
                    {
                        open_doc = Some(i);
                    }
                }
            });
        }
    });
    ui.add_space(6.0);

    let body: &str = match open_doc.and_then(|i| stack.get(i)) {
        Some(d) => d.body,
        None => match st.tab {
            HelpTab::GetStarted => sections.get_started.as_str(),
            HelpTab::Functions => sections.functions.as_str(),
            HelpTab::Usage => sections.usage.as_str(),
            HelpTab::TipsTricks => sections.tips_tricks.as_str(),
            HelpTab::PitfallsSafety => sections.pitfalls_safety.as_str(),
            HelpTab::PlannedExtensions => sections.planned_extensions.as_str(),
            HelpTab::Skills => WORKFLOW_SKILL_MD,
            HelpTab::OtherCrafts => sections.other_crafts.as_str(),
            HelpTab::Docs => HELP_MD,
        },
    };

    skin_card(ui, palette, |ui| {
        egui::ScrollArea::vertical()
            .id_salt(("inline_help_scroll", open_doc, st.tab as u8))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if body.trim().is_empty() {
                    ui.label(
                        RichText::new("HELP.md has no text under this heading.")
                            .color(palette.accent_warn),
                    );
                } else {
                    INLINE.with(|s| {
                        markdown::show(ui, &mut s.borrow_mut().cache, body, 760.0);
                    });
                }
            });
    });
    INLINE.with(|s| s.borrow_mut().doc = open_doc);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_has_every_section_the_help_center_shows() {
        assert!(
            missing_help_sections().is_empty(),
            "HELP.md lacks: {:?}",
            missing_help_sections()
        );
    }

    #[test]
    fn the_user_guide_is_found_in_a_checkout_and_not_elsewhere() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let exe = root.join("target").join("release").join("speechcraft.exe");
        let url = local_user_guide(&exe).unwrap_or_default();
        assert!(url.starts_with("file:///") && url.ends_with("/docs/guide/index.md"));
        assert!(!url.contains('\\'));
        let installed = std::env::temp_dir().join("speechcraft-no-guide");
        assert_eq!(local_user_guide(&installed.join("speechcraft.exe")), None);
    }

    #[test]
    fn every_stack_document_has_text_and_a_unique_path() {
        let stack = doc_stack();
        for d in &stack {
            assert!(d.body.trim().len() > 200, "{} is nearly empty", d.path);
            assert!(["Start here", "Reference", "Project"].contains(&d.group));
        }
        let mut paths: Vec<_> = stack.iter().map(|d| d.path).collect();
        paths.sort_unstable();
        paths.dedup();
        assert_eq!(paths.len(), stack.len());
    }
}
