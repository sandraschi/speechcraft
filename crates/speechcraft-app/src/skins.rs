//! Full skinning system for SpeechCraft Desktop Studio.
//!
//! Provides 5 high-contrast skins (3 dark, 2 light) with bumped Craft
//! typography, 1 px hairlines, and vector-painted Sun/Moon toggle icons
//! (zero tofu Unicode glyphs).

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Stroke, StrokeKind, TextStyle, Visuals,
};

#[derive(Clone, Copy, Debug)]
pub struct Skin {
    pub id: &'static str,
    pub name: &'static str,
    pub dark: bool,
    pub canvas: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_stroke: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub secondary: Color32,
    pub ok: Color32,
    pub error: Color32,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const SKINS: [Skin; 5] = [
    Skin {
        id: "obsidian_neon",
        name: "Obsidian Neon",
        dark: true,
        canvas: rgb(8, 12, 24),
        panel: rgb(12, 18, 34),
        card: rgb(16, 25, 46),
        card_stroke: rgb(42, 59, 92),
        text: rgb(245, 248, 252),
        muted: rgb(168, 182, 204),
        accent: rgb(56, 189, 248),
        secondary: rgb(245, 158, 11),
        ok: rgb(34, 197, 94),
        error: rgb(248, 113, 113),
    },
    Skin {
        id: "broadcast_console",
        name: "Broadcast Console",
        dark: true,
        canvas: rgb(24, 20, 17),
        panel: rgb(32, 27, 23),
        card: rgb(42, 35, 29),
        card_stroke: rgb(88, 74, 58),
        text: rgb(246, 238, 222),
        muted: rgb(196, 178, 148),
        accent: rgb(234, 179, 8),
        secondary: rgb(251, 146, 60),
        ok: rgb(74, 222, 128),
        error: rgb(255, 128, 112),
    },
    Skin {
        id: "midnight_violet",
        name: "Midnight Violet",
        dark: true,
        canvas: rgb(13, 10, 28),
        panel: rgb(20, 15, 42),
        card: rgb(29, 22, 58),
        card_stroke: rgb(76, 59, 122),
        text: rgb(243, 240, 255),
        muted: rgb(186, 175, 218),
        accent: rgb(167, 139, 250),
        secondary: rgb(244, 114, 182),
        ok: rgb(52, 211, 153),
        error: rgb(251, 113, 133),
    },
    Skin {
        id: "daylight_studio",
        name: "Daylight Studio",
        dark: false,
        canvas: rgb(248, 250, 252),
        panel: rgb(238, 242, 248),
        card: rgb(255, 255, 255),
        card_stroke: rgb(186, 198, 214),
        text: rgb(15, 23, 42),
        muted: rgb(51, 65, 85),
        accent: rgb(3, 105, 161),
        secondary: rgb(180, 83, 9),
        ok: rgb(21, 128, 61),
        error: rgb(185, 28, 28),
    },
    Skin {
        id: "paper_ink",
        name: "Paper & Ink",
        dark: false,
        canvas: rgb(246, 243, 236),
        panel: rgb(233, 229, 219),
        card: rgb(253, 251, 246),
        card_stroke: rgb(180, 172, 156),
        text: rgb(18, 18, 18),
        muted: rgb(62, 58, 50),
        accent: rgb(150, 84, 0),
        secondary: rgb(30, 64, 175),
        ok: rgb(22, 101, 52),
        error: rgb(170, 24, 24),
    },
];

pub fn by_index(idx: usize) -> &'static Skin {
    SKINS.get(idx).unwrap_or(&SKINS[0])
}

#[cfg(test)]
pub fn index_by_id(id: &str) -> usize {
    SKINS.iter().position(|s| s.id == id).unwrap_or(0)
}

pub fn first_light_index() -> usize {
    SKINS.iter().position(|s| !s.dark).unwrap_or(3)
}

/// Apply larger, readable Craft desktop typography once at startup.
pub fn bump_type(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(22.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(14.5, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(13.5, FontFamily::Monospace),
            ),
            (
                TextStyle::Small,
                FontId::new(12.0, FontFamily::Proportional),
            ),
        ]
        .into();
    });
}

/// Build high-contrast `egui::Visuals` from a `Skin`.
pub fn visuals(s: &Skin) -> Visuals {
    let mut v = if s.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = s.panel;
    v.window_fill = s.panel;
    v.extreme_bg_color = s.canvas;
    v.faint_bg_color = s.card;
    v.override_text_color = Some(s.text);
    v.weak_text_color = Some(s.muted);
    v.hyperlink_color = s.accent;

    v.widgets.noninteractive.bg_fill = s.card;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, s.card_stroke);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, s.text);

    v.widgets.inactive.bg_fill = if s.dark { s.card } else { rgb(255, 255, 255) };
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, s.card_stroke);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, s.text);

    v.widgets.hovered.bg_fill = s.accent.gamma_multiply(if s.dark { 0.22 } else { 0.16 });
    v.widgets.hovered.bg_stroke = Stroke::new(1.5, s.accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, s.text);

    v.widgets.active.bg_fill = s.accent.gamma_multiply(if s.dark { 0.36 } else { 0.28 });
    v.widgets.active.bg_stroke = Stroke::new(1.5, s.secondary);
    v.widgets.active.fg_stroke = Stroke::new(1.0, s.text);

    v.selection.bg_fill = s.accent.gamma_multiply(if s.dark { 0.30 } else { 0.22 });
    v.selection.stroke = Stroke::new(1.2, s.accent);
    v
}

/// Vector-painted Sun/Moon quick toggle button (no Unicode tofu glyphs).
pub fn theme_toggle_button(ui: &mut egui::Ui, skin_idx: &mut usize) -> bool {
    let dark = by_index(*skin_idx).dark;
    let size = egui::vec2(26.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let vis = ui.style().interact(&resp);
        ui.painter().rect(
            rect,
            CornerRadius::same(5),
            vis.bg_fill,
            vis.bg_stroke,
            StrokeKind::Inside,
        );
        let c = rect.center();
        let p = ui.painter();
        if dark {
            let sun = rgb(251, 191, 36);
            p.circle_filled(c, 4.0, sun);
            for i in 0..8 {
                let a = (i as f32) * std::f32::consts::TAU / 8.0;
                let dir = egui::vec2(a.cos(), a.sin());
                p.line_segment([c + dir * 5.8, c + dir * 8.2], Stroke::new(1.4, sun));
            }
        } else {
            let moon = rgb(30, 41, 59);
            p.circle_filled(c, 5.8, moon);
            p.circle_filled(c + egui::vec2(2.6, -2.0), 4.8, vis.bg_fill);
        }
    }
    let tip = if dark {
        "Switch to Light Skin"
    } else {
        "Switch to Dark Skin"
    };
    if resp.on_hover_text(tip).clicked() {
        *skin_idx = if dark { first_light_index() } else { 0 };
        return true;
    }
    false
}
