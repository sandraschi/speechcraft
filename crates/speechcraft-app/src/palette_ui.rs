//! Fuzzy-searchable Command Palette (`Ctrl+K` / `Ctrl+Shift+P`) for SpeechCraft
//! (Tier 4 / `CRAFT_MENU_BAR_STANDARD` section 2.3).

use crate::StudioScreen;
use craft_biz_ui::help::{Dialog as HelpDialog, HelpTab};
use craft_biz_ui::skins::{SkinId, SkinPalette};
use eframe::egui::{self, RichText};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteCommand {
    Goto(StudioScreen),
    ToggleButtonbar,
    ToggleSidebar,
    ToggleChatDock,
    ToggleStatusBar,
    ResetLayout,
    ResetZoom,
    SelectSkin(SkinId),
    ToggleDaylight,
    OpenHelpDialog(HelpDialog),
    OpenHelpTab(HelpTab),
    SaveSettings,
}

pub struct PaletteEntry {
    pub group: &'static str,
    pub label: &'static str,
    pub shortcut: &'static str,
    pub cmd: PaletteCommand,
}

pub fn all_entries() -> Vec<PaletteEntry> {
    let mut out = vec![
        PaletteEntry {
            group: "Navigate",
            label: "Dashboard",
            shortcut: "",
            cmd: PaletteCommand::Goto(StudioScreen::Dashboard),
        },
        PaletteEntry {
            group: "Navigate",
            label: "Gemini 4 Live Studio",
            shortcut: "",
            cmd: PaletteCommand::Goto(StudioScreen::GeminiLive),
        },
        PaletteEntry {
            group: "Navigate",
            label: "Local Listener (sherpa-onnx)",
            shortcut: "",
            cmd: PaletteCommand::Goto(StudioScreen::LocalListener),
        },
        PaletteEntry {
            group: "Navigate",
            label: "Audio Cockpit (Visualizer & Mic)",
            shortcut: "",
            cmd: PaletteCommand::Goto(StudioScreen::Cockpit),
        },
        PaletteEntry {
            group: "Navigate",
            label: "Prosody Sculptor",
            shortcut: "",
            cmd: PaletteCommand::Goto(StudioScreen::ProsodySculptor),
        },
        PaletteEntry {
            group: "Navigate",
            label: "Spoken Timeline & Mastering",
            shortcut: "",
            cmd: PaletteCommand::Goto(StudioScreen::SpokenTimeline),
        },
        PaletteEntry {
            group: "Navigate",
            label: "Voiceprint Vault",
            shortcut: "",
            cmd: PaletteCommand::Goto(StudioScreen::VoiceBusVault),
        },
        PaletteEntry {
            group: "Navigate",
            label: "LLM & AI Settings",
            shortcut: "",
            cmd: PaletteCommand::Goto(StudioScreen::LlmAi),
        },
        PaletteEntry {
            group: "Navigate",
            label: "Settings & Skins",
            shortcut: "Ctrl+,",
            cmd: PaletteCommand::Goto(StudioScreen::Settings),
        },
        PaletteEntry {
            group: "Navigate",
            label: "Inline Help Center",
            shortcut: "",
            cmd: PaletteCommand::Goto(StudioScreen::Help),
        },
        PaletteEntry {
            group: "Layout",
            label: "Toggle Top Buttonbar",
            shortcut: "Ctrl+B",
            cmd: PaletteCommand::ToggleButtonbar,
        },
        PaletteEntry {
            group: "Layout",
            label: "Toggle Left Sidebar",
            shortcut: "Ctrl+Shift+B",
            cmd: PaletteCommand::ToggleSidebar,
        },
        PaletteEntry {
            group: "Layout",
            label: "Toggle Right Chat Dock",
            shortcut: "Ctrl+J",
            cmd: PaletteCommand::ToggleChatDock,
        },
        PaletteEntry {
            group: "Layout",
            label: "Toggle Status Bar",
            shortcut: "",
            cmd: PaletteCommand::ToggleStatusBar,
        },
        PaletteEntry {
            group: "Layout",
            label: "Reset Panel Layout",
            shortcut: "",
            cmd: PaletteCommand::ResetLayout,
        },
        PaletteEntry {
            group: "View",
            label: "Reset UI Zoom (100%)",
            shortcut: "",
            cmd: PaletteCommand::ResetZoom,
        },
        PaletteEntry {
            group: "Skin",
            label: "Toggle Dark / Light Skin",
            shortcut: "",
            cmd: PaletteCommand::ToggleDaylight,
        },
        PaletteEntry {
            group: "Help",
            label: "Keyboard Shortcuts",
            shortcut: "F1",
            cmd: PaletteCommand::OpenHelpDialog(HelpDialog::Shortcuts),
        },
        PaletteEntry {
            group: "Help",
            label: "Getting Started Guide",
            shortcut: "",
            cmd: PaletteCommand::OpenHelpTab(HelpTab::GetStarted),
        },
        PaletteEntry {
            group: "Help",
            label: "Bundled Skills",
            shortcut: "",
            cmd: PaletteCommand::OpenHelpTab(HelpTab::Skills),
        },
        PaletteEntry {
            group: "Help",
            label: "Licenses & Notices",
            shortcut: "",
            cmd: PaletteCommand::OpenHelpDialog(HelpDialog::Licenses),
        },
        PaletteEntry {
            group: "Help",
            label: "About SpeechCraft",
            shortcut: "",
            cmd: PaletteCommand::OpenHelpDialog(HelpDialog::About),
        },
        PaletteEntry {
            group: "File",
            label: "Save Settings",
            shortcut: "",
            cmd: PaletteCommand::SaveSettings,
        },
    ];
    for id in SkinId::ALL {
        out.push(PaletteEntry {
            group: "Skin",
            label: id.label(),
            shortcut: "",
            cmd: PaletteCommand::SelectSkin(id),
        });
    }
    out
}

#[derive(Default)]
pub struct CommandPalette {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    focus_input: bool,
}

impl CommandPalette {
    pub fn show_open(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.focus_input = true;
    }

    pub fn render(&mut self, ctx: &egui::Context, palette: &SkinPalette) -> Option<PaletteCommand> {
        if !self.open {
            return None;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.open = false;
            return None;
        }

        let q = self.query.trim().to_ascii_lowercase();
        let entries = all_entries();
        let matches: Vec<&PaletteEntry> = entries
            .iter()
            .filter(|e| {
                q.is_empty()
                    || e.label.to_ascii_lowercase().contains(&q)
                    || e.group.to_ascii_lowercase().contains(&q)
            })
            .collect();

        if self.selected >= matches.len() {
            self.selected = 0;
        }

        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown))
            && !matches.is_empty()
        {
            self.selected = (self.selected + 1) % matches.len();
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp))
            && !matches.is_empty()
        {
            self.selected = if self.selected == 0 {
                matches.len() - 1
            } else {
                self.selected - 1
            };
        }

        let mut chosen: Option<PaletteCommand> = None;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
            if let Some(entry) = matches.get(self.selected) {
                chosen = Some(entry.cmd);
                self.open = false;
                return chosen;
            }
        }

        let mut keep_open = self.open;
        egui::Window::new(
            RichText::new("Command Palette")
                .color(palette.accent_a)
                .strong(),
        )
        .id(egui::Id::unique("speechcraft_command_palette"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 72.0))
        .default_width(520.0)
        .open(&mut keep_open)
        .show(ctx, |ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .desired_width(f32::INFINITY)
                    .hint_text("Type a screen, skin, layout toggle, or help topic..."),
            );
            if self.focus_input {
                resp.request_focus();
                self.focus_input = false;
            }
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .id_salt("cmd_palette_list")
                .max_height(320.0)
                .show(ui, |ui| {
                    if matches.is_empty() {
                        ui.label(
                            RichText::new("No matching commands.").color(palette.text_secondary),
                        );
                    }
                    for (idx, e) in matches.iter().enumerate() {
                        let is_sel = idx == self.selected;
                        let row = ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("[{}]", e.group))
                                    .color(palette.accent_b)
                                    .monospace()
                                    .size(11.5),
                            );
                            let clicked = ui
                                .selectable_label(
                                    is_sel,
                                    RichText::new(e.label).color(palette.text_primary),
                                )
                                .clicked();
                            if !e.shortcut.is_empty() {
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(e.shortcut)
                                                .color(palette.text_secondary)
                                                .monospace()
                                                .size(11.0),
                                        );
                                    },
                                );
                            }
                            clicked
                        });
                        if row.inner {
                            chosen = Some(e.cmd);
                        }
                    }
                });
        });

        self.open = keep_open && chosen.is_none();
        chosen
    }
}
