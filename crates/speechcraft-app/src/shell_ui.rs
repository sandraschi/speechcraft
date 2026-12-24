//! The window shell: menu bar, button bar, status footer, sidebar and the central canvas
//! that shows the chosen screen. Split out of `main.rs`; called from `SpeechCraftApp::ui`.

use super::*;

/// The screens in sidebar order, with their labels.
fn nav_items(loc: AppLocale) -> [(StudioScreen, &'static str); 10] {
    [
        (StudioScreen::Dashboard, "Dashboard"),
        (StudioScreen::GeminiLive, "Gemini 4 Live"),
        (StudioScreen::LocalListener, "Local Listener"),
        (StudioScreen::Cockpit, "Audio Cockpit"),
        (
            StudioScreen::ProsodySculptor,
            i18n::t(I18nKey::ProsodySculptor, loc),
        ),
        (
            StudioScreen::SpokenTimeline,
            i18n::t(I18nKey::SpokenTimeline, loc),
        ),
        (
            StudioScreen::VoiceBusVault,
            i18n::t(I18nKey::VoiceprintVault, loc),
        ),
        (StudioScreen::LlmAi, "LLM & AI"),
        (StudioScreen::Settings, "Settings"),
        (StudioScreen::Help, "Help"),
    ]
}

impl SpeechCraftApp {
    /// The top menu bar.
    pub(crate) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let loc = self.locale;
        let nav_items = nav_items(loc);
        // 1. TOP MENU BAR (Craft Menu Bar Standard with switch_on_hover)
        egui::Panel::top("desktop_menu_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                let mut menu_titles: Vec<egui::Response> = Vec::with_capacity(7);
                let r = ui.menu_button(i18n::t(I18nKey::File, loc), |ui| {
                    if ui
                        .button(i18n::t(I18nKey::ExportBroadcastMaster, loc))
                        .clicked()
                    {
                        self.current_screen = StudioScreen::SpokenTimeline;
                        self.start_timeline_export();
                        ui.close();
                    }
                    if ui.button("Save Settings").clicked() {
                        self.save_settings();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                menu_titles.push(r.response);

                let r = ui.menu_button("Edit", |ui| {
                    if ui.button("Command Palette... (Ctrl+K)").clicked() {
                        self.palette.show_open();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Preferences & Skins... (Ctrl+,)").clicked() {
                        self.current_screen = StudioScreen::Settings;
                        ui.close();
                    }
                    if ui.button("LLM & AI Settings...").clicked() {
                        self.current_screen = StudioScreen::LlmAi;
                        ui.close();
                    }
                });
                menu_titles.push(r.response);

                let r = ui.menu_button("View", |ui| {
                    if ui
                        .checkbox(&mut self.show_buttonbar, "Show Buttonbar (Ctrl+B)")
                        .clicked()
                    {
                        ui.close();
                    }
                    if ui
                        .checkbox(
                            &mut self.show_left_sidebar,
                            "Show Left Sidebar (Ctrl+Shift+B)",
                        )
                        .clicked()
                    {
                        ui.close();
                    }
                    if ui
                        .checkbox(&mut self.show_chat_dock, "Show Right Chat Dock (Ctrl+J)")
                        .clicked()
                    {
                        ui.close();
                    }
                    if ui
                        .checkbox(&mut self.show_status_bar, "Show Status Bar")
                        .clicked()
                    {
                        ui.close();
                    }
                    ui.separator();
                    ui.menu_button("Interface Skin", |ui| {
                        for id in SkinId::ALL {
                            if ui
                                .selectable_label(self.skin.skin == id, id.label())
                                .clicked()
                            {
                                self.skin.select(id);
                                self.status_msg = format!("Skin switched to {}", id.label());
                                ui.close();
                            }
                        }
                    });
                    ui.separator();
                    if ui.button("Zoom In").clicked() {
                        self.ui_zoom = (self.ui_zoom + 0.1).clamp(0.75, 2.25);
                        ui.ctx().set_zoom_factor(self.ui_zoom);
                        ui.close();
                    }
                    if ui.button("Zoom Out").clicked() {
                        self.ui_zoom = (self.ui_zoom - 0.1).clamp(0.75, 2.25);
                        ui.ctx().set_zoom_factor(self.ui_zoom);
                        ui.close();
                    }
                    if ui.button("Reset Zoom (100%)").clicked() {
                        self.ui_zoom = 1.0;
                        ui.ctx().set_zoom_factor(1.0);
                        ui.close();
                    }
                });
                menu_titles.push(r.response);

                let r = ui.menu_button(i18n::t(I18nKey::Studio, loc), |ui| {
                    for (screen, label) in nav_items {
                        if ui
                            .selectable_label(self.current_screen == screen, label)
                            .clicked()
                        {
                            self.current_screen = screen;
                            ui.close();
                        }
                    }
                });
                menu_titles.push(r.response);

                let r = ui.menu_button(i18n::t(I18nKey::VoiceBus, loc), |ui| {
                    let listening = self.local_listener.is_listening();
                    if ui
                        .add_enabled(
                            !listening,
                            egui::Button::new(i18n::t(I18nKey::StartListening, loc)),
                        )
                        .clicked()
                    {
                        self.current_screen = StudioScreen::LocalListener;
                        self.local_listener
                            .start_from_menu(&self.input_devices, &mut self.status_msg);
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            listening,
                            egui::Button::new(i18n::t(I18nKey::StopListening, loc)),
                        )
                        .clicked()
                    {
                        self.local_listener.stop_from_menu(&mut self.status_msg);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Send a typed command...").clicked() {
                        self.current_screen = StudioScreen::Cockpit;
                        ui.close();
                    }
                });
                menu_titles.push(r.response);

                let r = ui.menu_button("Window", |ui| {
                    if ui.button("Reset Panel Layout").clicked() {
                        self.show_buttonbar = true;
                        self.show_left_sidebar = true;
                        self.show_chat_dock = true;
                        self.show_status_bar = true;
                        ui.close();
                    }
                    ui.separator();
                    let _ = ui.checkbox(&mut self.show_buttonbar, "Buttonbar");
                    let _ = ui.checkbox(&mut self.show_left_sidebar, "Left Sidebar");
                    let _ = ui.checkbox(&mut self.show_chat_dock, "Right Chat Dock");
                });
                menu_titles.push(r.response);

                let r = ui.menu_button(i18n::t(I18nKey::Help, loc), |ui| {
                    let mut open_inline = false;
                    let mut open_pal = false;
                    help_center::render_help_menu(
                        ui,
                        &mut self.help_state,
                        &mut open_inline,
                        &mut open_pal,
                    );
                    ui.separator();
                    if ui.button("Welcome Screen...").clicked() {
                        self.welcome.open = true;
                        ui.close();
                    }
                    if open_inline {
                        self.current_screen = StudioScreen::Help;
                    }
                    if open_pal {
                        self.palette.show_open();
                    }
                });
                menu_titles.push(r.response);

                // Craft Menu Bar Standard sec.3.1: switch_on_hover across top menus
                let ctx = ui.ctx();
                let is_open = |t: &egui::Response| {
                    egui::Popup::is_id_open(ctx, egui::Popup::default_response_id(t))
                };
                if menu_titles.iter().any(is_open) {
                    if let Some(hovered) = menu_titles
                        .iter()
                        .find(|t| t.hovered() && !t.clicked() && !is_open(t))
                    {
                        egui::Popup::open_id(ctx, egui::Popup::default_response_id(hovered));
                    }
                }

                // Right quick toggles: Locale, Standard Craft Skin Controls (with Baroque Gold + Sun/Moon), Bars, Port
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let cur_loc = self.locale;
                    let loc_label = format!("{} {}", cur_loc.flag(), cur_loc.code().to_uppercase());
                    egui::ComboBox::from_id_salt("topbar_locale_selector")
                        .selected_text(loc_label)
                        .show_ui(ui, |ui| {
                            for loc_item in AppLocale::all() {
                                let text =
                                    format!("{} {}", loc_item.flag(), loc_item.display_name());
                                let _ = ui.selectable_value(&mut self.locale, *loc_item, text);
                            }
                        });

                    skins::skin_toolbar_controls(ui, &mut self.skin);

                    if ui
                        .selectable_label(self.show_chat_dock, "Chat")
                        .on_hover_text("Toggle Right Chat Dock (Ctrl+J)")
                        .clicked()
                    {
                        self.show_chat_dock = !self.show_chat_dock;
                    }
                    if ui
                        .selectable_label(self.show_left_sidebar, "Sidebar")
                        .on_hover_text("Toggle Left Sidebar (Ctrl+Shift+B)")
                        .clicked()
                    {
                        self.show_left_sidebar = !self.show_left_sidebar;
                    }
                    if ui
                        .selectable_label(self.show_buttonbar, "Bar")
                        .on_hover_text("Toggle Buttonbar (Ctrl+B)")
                        .clicked()
                    {
                        self.show_buttonbar = !self.show_buttonbar;
                    }
                });
            });
        });
    }

    /// The button bar, the status footer and the left sidebar.
    pub(crate) fn bars(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        let cyan = palette.accent_a;
        let gold = palette.accent_b;
        let loc = self.locale;
        let nav_items = nav_items(loc);
        // 2. SWITCHABLE BUTTONBAR (Ctrl+B)
        if self.show_buttonbar {
            egui::Panel::top("sub_bar").show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(egui::RichText::new("SPEECHCRAFT").color(cyan).size(15.5));
                    ui.separator();

                    for (screen, label) in nav_items {
                        if ui
                            .selectable_label(self.current_screen == screen, label)
                            .clicked()
                        {
                            self.current_screen = screen;
                        }
                    }

                    ui.separator();
                    let zoom_pct = (self.ui_zoom * 100.0).round() as i32;
                    if ui.small_button("-").on_hover_text("Zoom Out").clicked() {
                        self.ui_zoom = (self.ui_zoom - 0.1).clamp(0.75, 2.25);
                        ui.ctx().set_zoom_factor(self.ui_zoom);
                    }
                    if ui
                        .small_button(format!("{zoom_pct}%"))
                        .on_hover_text("Reset Zoom to 100%")
                        .clicked()
                    {
                        self.ui_zoom = 1.0;
                        ui.ctx().set_zoom_factor(1.0);
                    }
                    if ui.small_button("+").on_hover_text("Zoom In").clicked() {
                        self.ui_zoom = (self.ui_zoom + 0.1).clamp(0.75, 2.25);
                        ui.ctx().set_zoom_factor(self.ui_zoom);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (wake_lbl, wake_col) = if self.local_listener.is_listening() {
                            ("LISTENING", palette.accent_ok)
                        } else if self.is_capturing_mic {
                            ("MIC ON", palette.accent_b)
                        } else {
                            ("MIC OFF", palette.text_secondary)
                        };
                        ui.strong(egui::RichText::new(wake_lbl).color(wake_col).size(12.0));
                        skins::status_led(ui, wake_col);
                    });
                });
            });
        }

        // 3. STATUS FOOTER
        if self.show_status_bar {
            egui::Panel::bottom("status_footer").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&self.status_msg)
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "v{APP_VERSION}  |  Skin: {}",
                                self.skin.skin.label()
                            ))
                            .monospace()
                            .size(11.0)
                            .color(palette.text_secondary),
                        );
                        ui.separator();
                        let (text, fault) = &self.listener_label;
                        ui.label(egui::RichText::new(text).size(11.0).color(if *fault {
                            palette.accent_warn
                        } else {
                            palette.text_secondary
                        }))
                        .on_hover_text(
                            "The always-on listener, from its heartbeat file. It may run in \
                             this window (Local page) or as speechcraft-mcp listen.",
                        );
                    });
                });
            });
        }

        // 4. SWITCHABLE LEFT SIDEBAR (Ctrl+Shift+B)
        if self.show_left_sidebar {
            egui::Panel::left("left_sidebar")
                .default_size(196.0)
                .min_size(150.0)
                .max_size(280.0)
                .resizable(true)
                .show(ui, |ui| {
                    ui.add_space(6.0);
                    ui.strong(egui::RichText::new("NAVIGATION").color(cyan).size(12.0));
                    ui.separator();
                    for (screen, label) in nav_items {
                        let active = self.current_screen == screen;
                        let btn = egui::Button::new(
                            egui::RichText::new(label)
                                .color(if active {
                                    palette.text_primary
                                } else {
                                    palette.text_secondary
                                })
                                .strong(),
                        )
                        .min_size(Vec2::new(ui.available_width(), 28.0))
                        .selected(active);
                        if ui.add(btn).clicked() {
                            self.current_screen = screen;
                        }
                    }

                    ui.add_space(12.0);
                    ui.separator();
                    ui.strong(
                        egui::RichText::new("STUDIO TELEMETRY")
                            .color(gold)
                            .size(11.5),
                    );
                    ui.label(
                        egui::RichText::new(format!("Mic inputs: {}", self.input_devices.len()))
                            .size(12.0)
                            .color(palette.text_secondary),
                    );
                    ui.label(
                        egui::RichText::new(format!("Gemini Key: {}", self.gemini_live.key_source))
                            .size(12.0)
                            .color(if self.gemini_live.key_source == "missing" {
                                palette.accent_warn
                            } else {
                                palette.accent_ok
                            }),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "LLM: {} / {}",
                            self.llm.config.provider,
                            if self.llm.config.model.is_empty() {
                                "<unset>"
                            } else {
                                &self.llm.config.model
                            }
                        ))
                        .size(11.5)
                        .color(palette.text_secondary),
                    );
                });
        }
    }

    /// The central canvas: backdrop and the chosen screen.
    pub(crate) fn central(&mut self, ui: &mut egui::Ui) {
        let palette = self.skin.palette();
        // 6. CENTRAL STUDIO CANVAS (with standard craft-biz-ui backdrop: Baroque Damask, Sparkle, Starfield, etc.)
        egui::CentralPanel::default().show(ui, |ui| {
            let time_sec = ui.input(|i| i.time) as f32;
            skins::paint_backdrop(
                ui,
                &palette,
                self.skin.backdrop,
                time_sec,
                self.live_rms,
                self.skin.backdrop_intensity,
            );
            if self.skin.animate_backdrop && self.skin.backdrop.animated() {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(50));
            }
            match self.current_screen {
                StudioScreen::Dashboard => {
                    let default_mic = self
                        .input_devices
                        .iter()
                        .find(|d| d.is_default)
                        .or_else(|| self.input_devices.first())
                        .map(|d| d.name.as_str())
                        .unwrap_or("No microphone");
                    let snap = dashboard_ui::DashboardSnapshot {
                        gemini_key_source: self.gemini_live.key_source,
                        speech_label: self.speech_engine_label(),
                        can_speak: self.can_speak(),
                        gemini_live_state: &self.gemini_live.live_state,
                        local_models: &self.local_listener.inventory,
                        models_downloading: self.local_listener.is_downloading(),
                        mic_count: self.input_devices.len(),
                        default_mic,
                        llm_provider: &self.llm.config.provider,
                        llm_model: &self.llm.config.model,
                        timeline_count: self.engine.timeline.len(),
                        router_reachable: self.router_reachable,
                    };
                    match self.dashboard.render(ui, &palette, &snap) {
                        Some(dashboard_ui::DashboardAction::Navigate(target)) => {
                            self.current_screen = target;
                        }
                        Some(dashboard_ui::DashboardAction::InstallLocalModels {
                            include_sense_voice,
                        }) => {
                            self.local_listener
                                .start_model_download(include_sense_voice, &mut self.status_msg);
                        }
                        Some(dashboard_ui::DashboardAction::RefreshGeminiKey) => {
                            self.gemini_live.key_source = speechcraft_core::speak::key_source();
                            self.status_msg =
                                format!("Gemini API key source: {}", self.gemini_live.key_source);
                        }
                        Some(dashboard_ui::DashboardAction::ProbeRouter) => self.probe_router(),
                        Some(dashboard_ui::DashboardAction::OpenDoc(path)) => {
                            help_center::show_inline_doc(path);
                            self.current_screen = StudioScreen::Help;
                        }
                        None => {}
                    }
                }
                StudioScreen::Cockpit => {
                    egui::ScrollArea::vertical()
                        .id_salt("cockpit_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.render_cockpit(ui));
                }
                StudioScreen::GeminiLive => {
                    self.gemini_live
                        .render(ui, &palette, &self.input_devices, &mut self.status_msg)
                }
                StudioScreen::LocalListener => self.local_listener.render(
                    ui,
                    &palette,
                    &self.input_devices,
                    &mut self.status_msg,
                ),
                StudioScreen::ProsodySculptor => {
                    egui::ScrollArea::vertical()
                        .id_salt("prosody_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.render_prosody_sculptor(ui));
                }
                StudioScreen::SpokenTimeline => self.render_spoken_timeline(ui),
                StudioScreen::VoiceBusVault => {
                    egui::ScrollArea::vertical()
                        .id_salt("vault_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.render_voice_bus_vault(ui));
                }
                StudioScreen::LlmAi => self.llm.render(ui, &palette, &mut self.status_msg),
                StudioScreen::Settings => {
                    egui::ScrollArea::vertical()
                        .id_salt("settings_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.render_settings(ui));
                }
                StudioScreen::Help => {
                    help_center::render_inline_page(ui, &mut self.help_state, &palette);
                }
            }
        });
    }
}
