//! SpeechCraft Help Center powered by `craft_biz_ui::help` and embedded `HELP.md`.

use craft_biz_ui::help::{self, AppInfo, Dialog, Doc, HelpState, HelpTab, ShortcutRow};
use craft_biz_ui::skins::{skin_card, SkinPalette};
use eframe::egui::{self, RichText};
use speechcraft_core::APP_VERSION;
use std::path::PathBuf;

pub const HELP_MD: &str = include_str!("../../../HELP.md");
pub const WORKFLOW_SKILL_MD: &str = include_str!("../../../skills/speechcraft-workflow/SKILL.md");
const README_MD: &str = include_str!("../../../README.md");
const CHANGELOG_MD: &str = include_str!("../../../CHANGELOG_LATEST.md");

pub fn app_info() -> AppInfo {
    AppInfo {
        name: "SpeechCraft".to_string(),
        version: APP_VERSION.to_string(),
        description: "Sovereign Acoustic Studio: Gemini 4 Live, Gemini 3.8 Flash TTS, in-process sherpa-onnx wake/VAD/STT, prosody sculpting, and EBU R128 mastering."
            .to_string(),
        license: "MIT OR Apache-2.0".to_string(),
        repository: "https://github.com/sandraschi/speechcraft".to_string(),
        commit: option_env!("GIT_SHA").unwrap_or("master").to_string(),
        built: "2026-12-07".to_string(),
        safety: "Zero-panic lints (#![deny(clippy::unwrap_used, expect_used, panic)]) across all crates."
            .to_string(),
        third_party: vec![
            ("eframe / egui".into(), "0.37".into(), "MIT OR Apache-2.0".into()),
            ("craft-biz-ui".into(), "0.1".into(), "MIT OR Apache-2.0".into()),
            ("craft-ai-core".into(), "0.1".into(), "MIT OR Apache-2.0".into()),
            ("sherpa-onnx".into(), "2.0".into(), "Apache-2.0".into()),
            ("cpal".into(), "0.15".into(), "Apache-2.0".into()),
            ("tungstenite / rustls".into(), "0.30 / 0.23".into(), "MIT OR Apache-2.0".into()),
            ("ureq".into(), "3".into(), "MIT OR Apache-2.0".into()),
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
    vec![
        Doc::embedded("HELP.md", PathBuf::from("HELP.md"), HELP_MD),
        Doc::embedded("README.md", PathBuf::from("README.md"), README_MD),
        Doc::embedded(
            "CHANGELOG_LATEST.md",
            PathBuf::from("CHANGELOG_LATEST.md"),
            CHANGELOG_MD,
        ),
    ]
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

/// Inline Help Center screen (shown when the user selects the `Help` tab).
pub fn render_inline_page(ui: &mut egui::Ui, st: &mut HelpState, palette: &SkinPalette) {
    let sections = help::parse_help_md(HELP_MD);
    ui.horizontal(|ui| {
        ui.heading(RichText::new("SpeechCraft Help Center").color(palette.accent_a));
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
            if ui.button("Pop-out Docs").clicked() {
                st.open_tab(st.tab);
            }
        });
    });
    ui.add_space(6.0);

    ui.horizontal_wrapped(|ui| {
        for (tab, label) in [
            (HelpTab::GetStarted, "Get Started"),
            (HelpTab::Functions, "Functions"),
            (HelpTab::Usage, "Usage (GUI/CLI/MCP)"),
            (HelpTab::TipsTricks, "Tips & Tricks"),
            (HelpTab::PitfallsSafety, "Pitfalls & Safety"),
            (HelpTab::PlannedExtensions, "Planned"),
            (HelpTab::Skills, "Bundled Skills"),
            (HelpTab::OtherCrafts, "Other Crafts"),
            (HelpTab::Docs, "Full HELP.md"),
        ] {
            if ui.selectable_label(st.tab == tab, label).clicked() {
                st.tab = tab;
            }
        }
    });
    ui.add_space(6.0);

    let body = match st.tab {
        HelpTab::GetStarted => sections.get_started.as_str(),
        HelpTab::Functions => sections.functions.as_str(),
        HelpTab::Usage => sections.usage.as_str(),
        HelpTab::TipsTricks => sections.tips_tricks.as_str(),
        HelpTab::PitfallsSafety => sections.pitfalls_safety.as_str(),
        HelpTab::PlannedExtensions => sections.planned_extensions.as_str(),
        HelpTab::Skills => WORKFLOW_SKILL_MD,
        HelpTab::OtherCrafts => sections.other_crafts.as_str(),
        HelpTab::Docs => HELP_MD,
    };

    skin_card(ui, palette, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("inline_help_scroll")
            .show(ui, |ui| {
                for line in body.lines() {
                    if let Some(h) = line.strip_prefix("### ") {
                        ui.add_space(6.0);
                        ui.strong(RichText::new(h).color(palette.accent_b).size(16.0));
                    } else if let Some(h) = line.strip_prefix("## ") {
                        ui.add_space(8.0);
                        ui.heading(RichText::new(h).color(palette.accent_a));
                    } else if let Some(h) = line.strip_prefix("# ") {
                        ui.heading(RichText::new(h).color(palette.accent_a));
                    } else if line.trim().starts_with("```") {
                        continue;
                    } else {
                        ui.label(RichText::new(line).color(palette.text_primary));
                    }
                }
            });
    });
}
