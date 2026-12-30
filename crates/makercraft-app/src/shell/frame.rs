//! What happens once per frame before anything is drawn: look, dropped files, shortcuts.

use crate::*;

impl MakerCraftApp {
    /// Apply skin, zoom and spacing. Returns the colours of this frame.
    pub(crate) fn apply_look(&mut self, ui: &mut egui::Ui) -> craft_biz_ui::skins::SkinPalette {
        makercraft_core::i18n::set_active(self.locale);
        if self.skin.skin != self.builtin_skin {
            // A built-in skin was picked somewhere (menu, toolbar, settings, welcome).
            self.builtin_skin = self.skin.skin;
            self.use_pack_skin(None);
        }
        let skin_palette = match &self.pack_skin {
            Some(own) => {
                let palette = own.palette(self.skin.decor);
                skin_pack::apply(ui.ctx(), &palette);
                palette
            }
            None => {
                self.skin.apply_to_ctx(ui.ctx());
                self.skin.palette()
            }
        };
        skin_bridge::publish(ui.ctx(), skin_palette);
        skin_bridge::publish_ink(ui.ctx(), self.pack_skin.as_ref().map(|s| s.ink.clone()));
        let compact = self
            .pack_skin
            .as_ref()
            .is_some_and(|s| s.skin.density == "compact");
        ui.ctx().set_zoom_factor(self.ui_zoom.clamp(0.8, 2.0));
        ui.ctx().all_styles_mut(|style| {
            style.spacing.interact_size.y = if self.bench_mode { 36.0 } else { 24.0 };
            if self.bench_mode {
                style.spacing.button_padding = egui::vec2(14.0, 9.0);
                style.spacing.item_spacing = egui::vec2(10.0, 8.0);
            } else if compact {
                style.spacing.button_padding = egui::vec2(6.0, 2.0);
                style.spacing.item_spacing = egui::vec2(6.0, 4.0);
            } else {
                style.spacing.button_padding = egui::vec2(8.0, 4.0);
                style.spacing.item_spacing = egui::vec2(8.0, 6.0);
            }
        });
        skin_palette
    }

    pub(crate) fn load_dropped_files(&mut self, ui: &mut egui::Ui) {
        // Drag-and-drop G-code or STL file loading
        let dropped = ui.ctx().input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            let path = file.path();
            if !path.as_os_str().is_empty() {
                let is_stl = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("stl"))
                    .unwrap_or(false);
                if is_stl {
                    match std::fs::read(path) {
                        Ok(bytes) => {
                            let name = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("part.stl");
                            match parse_stl(name, &bytes) {
                                Ok(mesh) => {
                                    self.status_msg = Self::status_text(
                                        "stl_loaded",
                                        &[
                                            ("name", &mesh.name),
                                            ("count", &mesh.triangles.len().to_string()),
                                        ],
                                    );
                                    self.stl_mesh = Some(mesh);
                                    self.preview_3d = true;
                                    self.active_tab = BenchTab::Preview;
                                }
                                Err(e) => {
                                    self.status_msg = Self::status_text(
                                        "stl_parse_failed",
                                        &[("error", &e.to_string())],
                                    )
                                }
                            }
                        }
                        Err(e) => {
                            self.status_msg =
                                Self::status_text("stl_drop_failed", &[("error", &e.to_string())])
                        }
                    }
                } else {
                    match super::page_gcode::read_gcode(path) {
                        Ok(contents) => {
                            self.file_path_input = path.to_string_lossy().to_string();
                            self.set_gcode(contents);
                            self.active_tab = BenchTab::Preview;
                            self.status_msg = Self::status_text(
                                "dropped",
                                &[("path", &path.display().to_string())],
                            );
                        }
                        Err(e) => {
                            self.status_msg = Self::status_text("drop_failed", &[("error", &e)]);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn handle_shortcuts(&mut self, ui: &mut egui::Ui) {
        ui.ctx().input(|i| {
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::K) {
                self.show_command_palette = !self.show_command_palette;
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::J) {
                self.chat.open = !self.chat.open;
            }
            if i.key_pressed(egui::Key::F1)
                || ((i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::Slash))
            {
                self.show_shortcuts = !self.show_shortcuts;
            }
            if i.key_pressed(egui::Key::F5) {
                self.analyze();
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::N) {
                self.set_gcode("G90\nG21\nG0 Z25.0\nM2".to_string());
                self.active_tab = BenchTab::Gcode;
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::O) {
                self.file_modal_is_open = Some(true);
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::S) {
                self.file_modal_is_open = Some(false);
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd)
                && (i.key_pressed(egui::Key::Equals) || i.key_pressed(egui::Key::Plus))
            {
                if self.active_tab == BenchTab::Preview && !i.modifiers.shift {
                    self.preview_zoom = (self.preview_zoom * 1.25).clamp(0.25, 8.0);
                } else {
                    self.ui_zoom = (self.ui_zoom * 1.1).clamp(0.8, 2.0);
                }
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::Minus) {
                if self.active_tab == BenchTab::Preview && !i.modifiers.shift {
                    self.preview_zoom = (self.preview_zoom / 1.25).clamp(0.25, 8.0);
                } else {
                    self.ui_zoom = (self.ui_zoom / 1.1).clamp(0.8, 2.0);
                }
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::Num0) {
                self.preview_zoom = 1.0;
                self.preview_pan = egui::Vec2::ZERO;
                self.ui_zoom = 1.0;
            }
            // Global Ctrl + mouse wheel UI zoom (E18)
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.smooth_scroll_delta.y.abs() > 0.0 {
                let step = if i.smooth_scroll_delta.y > 0.0 {
                    1.08
                } else {
                    1.0 / 1.08
                };
                self.ui_zoom = (self.ui_zoom * step).clamp(0.8, 2.0);
            }
            if i.key_pressed(egui::Key::Escape) && !self.show_command_palette && !self.welcome.open
            {
                self.estop = true;
                self.status_msg = Self::status_text("estop_latched_esc", &[]);
            }
        });
    }
}
