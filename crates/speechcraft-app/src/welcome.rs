//! The welcome screen, on the craft "3-3-1" pattern first built in devcraft: one line that
//! says what the app is, three starter cards that each do one thing with one click, three
//! readiness pills that report real state, and a remembered "show on startup" choice.
//!
//! It is drawn over the app in the colours of the active skin, closes with Escape, and can
//! be reopened from the Help menu. Nothing on it is decorative state: a pill that says
//! "ready" was checked.

use craft_biz_ui::skins::SkinPalette;
use eframe::egui::{self, Color32, Pos2, Stroke, Vec2};
use std::path::PathBuf;

/// What the user picked on the welcome screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeAction {
    None,
    /// Open the Dashboard, where Quick Speak is.
    SpeakSentence,
    /// Open the Gemini Live tab.
    TalkLive,
    /// Open the Local Listener tab.
    ListenOffline,
    /// Open the help page.
    OpenHelp,
    /// Close the welcome screen and stay where the app is.
    EnterWorkspace,
}

/// What the three pills report. Filled by the app from real state on every frame.
pub struct Readiness {
    pub mic_count: usize,
    /// What speaks right now ("Gemini 3.8 Flash TTS", "offline voice ..."), or `None` when
    /// neither a Gemini key nor an offline voice is there.
    pub voice: Option<String>,
    /// Wake word, voice detection and transcription models are installed.
    pub local_models: bool,
}

pub struct WelcomeState {
    pub open: bool,
    pub show_on_startup: bool,
}

impl WelcomeState {
    /// Open on start unless the user turned that off.
    pub fn load() -> Self {
        let show = !pref_path().exists();
        Self {
            open: show,
            show_on_startup: show,
        }
    }

    /// Closed, whatever was saved: for `--screen` and `--smoke` runs.
    pub fn closed() -> Self {
        Self {
            open: false,
            show_on_startup: !pref_path().exists(),
        }
    }

    fn set_show_on_startup(&mut self, show: bool) {
        self.show_on_startup = show;
        let path = pref_path();
        if show {
            let _ = std::fs::remove_file(path);
        } else {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(path, b"hide");
        }
    }

    /// Draws the screen when open. The action is `None` while the user has picked nothing.
    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        palette: &SkinPalette,
        version: &str,
        ready: &Readiness,
    ) -> WelcomeAction {
        if !self.open {
            return WelcomeAction::None;
        }
        let mut action = WelcomeAction::None;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            action = WelcomeAction::EnterWorkspace;
        }

        // Dim the app behind; a click outside the window closes the welcome screen.
        let screen = ctx.content_rect();
        egui::Area::new(egui::Id::unique("speechcraft_welcome_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                let dim = if palette.is_light { 110 } else { 170 };
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(dim));
                if resp.clicked() {
                    action = WelcomeAction::EnterWorkspace;
                }
            });

        egui::Window::new("Welcome to SpeechCraft")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(780.0, 480.0))
            .frame(
                egui::Frame::new()
                    .corner_radius(10.0)
                    .fill(palette.canvas)
                    .stroke(Stroke::new(1.2, palette.card_border))
                    .inner_margin(egui::Margin::same(28)),
            )
            .show(ctx, |ui| {
                // 1. One line of identity, with the emblem.
                ui.horizontal(|ui| {
                    draw_emblem(ui, palette, Vec2::new(64.0, 64.0));
                    ui.add_space(14.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(format!("SpeechCraft  v{version}"))
                                .size(24.0)
                                .strong()
                                .color(palette.text_primary),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Speak text, talk live, listen offline and export narration, \
                                 on this computer.",
                            )
                            .size(14.5)
                            .color(palette.text_secondary),
                        );
                    });
                });

                ui.add_space(18.0);
                ui.separator();
                ui.add_space(14.0);

                // 2. Three starter cards, one click each.
                ui.columns(3, |cols| {
                    let cards = [
                        (
                            "1. Speak a sentence",
                            "Type a line and hear it: with Gemini, or with the offline voice \
                             when no key is stored.",
                            "Open Quick Speak",
                            palette.accent_a,
                            WelcomeAction::SpeakSentence,
                        ),
                        (
                            "2. Talk live",
                            "A spoken conversation with Gemini 4 Live, or a live interpreter \
                             between two languages. Needs a Gemini key.",
                            "Open Gemini Live",
                            palette.accent_b,
                            WelcomeAction::TalkLive,
                        ),
                        (
                            "3. Listen offline",
                            "Wake word and transcription on this computer, no cloud. Say \
                             the wake word, then a command.",
                            "Open Local Listener",
                            palette.accent_ok,
                            WelcomeAction::ListenOffline,
                        ),
                    ];
                    for (col, (title, desc, button, accent, on_click)) in cols.iter_mut().zip(cards)
                    {
                        if starter_card(col, palette, title, desc, button, accent) {
                            action = on_click;
                        }
                    }
                });

                ui.add_space(18.0);

                // 3. Three readiness pills. Each reports what was found, not a hope.
                ui.horizontal_wrapped(|ui| {
                    if ready.mic_count > 0 {
                        pill(
                            ui,
                            palette,
                            &format!("Microphone: {} found", ready.mic_count),
                            true,
                        );
                    } else {
                        pill(ui, palette, "Microphone: none found", false);
                    }
                    match &ready.voice {
                        Some(v) => pill(ui, palette, &format!("Voice: {v}"), true),
                        None => pill(ui, palette, "Voice: add a key or install one", false),
                    }
                    if ready.local_models {
                        pill(ui, palette, "Local models: installed", true);
                    } else {
                        pill(ui, palette, "Local models: not installed", false);
                    }
                });
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Anything missing is set up from the Dashboard's Get started list.  \
                         Ctrl+K palette  |  F1 shortcuts  |  Ctrl+J chat",
                    )
                    .size(11.5)
                    .color(palette.text_secondary),
                );

                ui.add_space(14.0);
                ui.separator();
                ui.add_space(10.0);

                // 4. Footer: the remembered choice, help, and the way in.
                ui.horizontal(|ui| {
                    let mut show = self.show_on_startup;
                    if ui
                        .checkbox(&mut show, "Show this welcome screen on startup")
                        .changed()
                    {
                        self.set_show_on_startup(show);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(egui::RichText::new("Enter the studio").size(14.5).strong())
                            .clicked()
                        {
                            action = WelcomeAction::EnterWorkspace;
                        }
                        if ui.button("Help").clicked() {
                            action = WelcomeAction::OpenHelp;
                        }
                    });
                });
            });

        if action != WelcomeAction::None {
            self.open = false;
        }
        action
    }
}

/// One starter card. True when its button was clicked.
fn starter_card(
    ui: &mut egui::Ui,
    palette: &SkinPalette,
    title: &str,
    desc: &str,
    button: &str,
    accent: Color32,
) -> bool {
    let mut clicked = false;
    egui::Frame::group(ui.style())
        .fill(palette.card_fill)
        .stroke(Stroke::new(1.0, palette.card_border))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            // Columns justify their content; a card reads better left-aligned.
            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height(170.0);
                ui.label(egui::RichText::new(title).size(15.5).strong().color(accent));
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(desc)
                        .size(13.0)
                        .color(palette.text_primary),
                );
                ui.add_space(12.0);
                if ui.button(button).clicked() {
                    clicked = true;
                }
            });
        });
    clicked
}

/// A readiness pill: green when the thing is there, the warning colour when it is not.
fn pill(ui: &mut egui::Ui, palette: &SkinPalette, text: &str, ok: bool) {
    let color = if ok {
        palette.accent_ok
    } else {
        palette.accent_warn
    };
    egui::Frame::new()
        .fill(palette.card_fill)
        .stroke(Stroke::new(1.0, color))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(12.0).color(color));
        });
}

/// The emblem: a speech waveform in a rounded square, drawn as vectors (no image file).
fn draw_emblem(ui: &mut egui::Ui, palette: &SkinPalette, size: Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 10.0, palette.card_fill);
    p.rect_stroke(
        rect,
        10.0,
        Stroke::new(1.5, palette.accent_a),
        egui::StrokeKind::Inside,
    );
    // Nine bars, tallest in the middle, like one spoken syllable.
    let heights = [0.18f32, 0.34, 0.58, 0.82, 1.0, 0.78, 0.52, 0.30, 0.16];
    let inner = rect.shrink(11.0);
    let step = inner.width() / heights.len() as f32;
    for (i, h) in heights.iter().enumerate() {
        let x = inner.min.x + step * (i as f32 + 0.5);
        let half = inner.height() * 0.5 * h;
        let color = match i {
            4 => palette.accent_b,
            3 | 5 => palette.accent_a,
            _ => palette.accent_ok,
        };
        p.line_segment(
            [
                Pos2::new(x, rect.center().y - half),
                Pos2::new(x, rect.center().y + half),
            ],
            Stroke::new((step * 0.55).max(2.0), color),
        );
    }
}

/// The flag file that says "do not show on startup", in the app's data folder.
fn pref_path() -> PathBuf {
    speechcraft_core::storage::data_dir().join("welcome_hide.flag")
}
