//! Top button bar and left sidebar.

use crate::*;

impl MakerCraftApp {
    /// Sidebar switch and status. With the sidebar off, the pages move up here as buttons so
    /// navigation never disappears.
    pub(crate) fn top_bar(&mut self, ui: &mut egui::Ui) {
        let tr = makercraft_core::i18n::tr;
        egui::Panel::top("bench_tabs").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(self.show_sidebar, tr("ui.sidebar_toggle"))
                    .clicked()
                {
                    self.show_sidebar = !self.show_sidebar;
                }
                ui.separator();
                ui.heading(tr("ui.bench_heading"));
                ui.separator();
                if !self.show_sidebar {
                    for (tab, key) in NAV_PAGES {
                        if ui
                            .selectable_label(self.active_tab == *tab, tr(key))
                            .clicked()
                        {
                            self.active_tab = *tab;
                        }
                    }
                    ui.separator();
                }
                let status = if self.status_msg.is_empty() {
                    tr("ui.status_ready")
                } else {
                    self.status_msg.clone()
                };
                ui.label(egui::RichText::new(status).size(15.0));
            });
        });
    }

    /// Page navigation and machine profile.
    pub(crate) fn sidebar(&mut self, ui: &mut egui::Ui) {
        let tr = makercraft_core::i18n::tr;
        if self.show_sidebar && !(self.chat.open && self.chat.maximized) {
            egui::Panel::left("nav_sidebar").show(ui, |ui| {
                ui.set_width(240.0);
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                    for (tab, key) in NAV_PAGES {
                        if ui
                            .selectable_label(
                                self.active_tab == *tab,
                                egui::RichText::new(tr(key)).size(16.0),
                            )
                            .clicked()
                        {
                            self.active_tab = *tab;
                        }
                    }
                });
                ui.separator();
                ui.label(
                    egui::RichText::new(tr("ui.machine_profile"))
                        .size(19.0)
                        .strong()
                        .color(skin_bridge::ink(ui.ctx()).heading),
                );
                ui.horizontal_wrapped(|ui| {
                    for prof in ActiveProfile::ALL {
                        if ui
                            .selectable_label(self.active_profile == *prof, prof.short_label())
                            .clicked()
                        {
                            self.active_profile = *prof;
                            self.analyze();
                        }
                    }
                });
                let p = self.profile();
                ui.label(
                    egui::RichText::new(format!(
                        "{:.0}x{:.0}x{:.0}mm | max {:.0}mm/min",
                        p.bed_x_mm, p.bed_y_mm, p.max_z_mm, p.max_feedrate_mm_min
                    ))
                    .size(14.5)
                    .color(skin_bridge::ink(ui.ctx()).muted),
                );
                if p.kind == makercraft_core::ProfileKind::Printer {
                    egui::ComboBox::from_id_salt("filament_material_combo")
                        .selected_text(self.filament_material.label())
                        .show_ui(ui, |ui| {
                            for m in FilamentMaterial::ALL {
                                if ui
                                    .selectable_value(&mut self.filament_material, *m, m.label())
                                    .clicked()
                                {
                                    self.status_msg =
                                        Self::status_text("material", &[("name", m.label())]);
                                }
                            }
                        });
                    let est = self
                        .path_cache
                        .filament(&self.gcode_buffer, self.filament_material);
                    if est.length_mm > 0.0 {
                        ui.small(format!(
                            "Filament: {:.1} mm ({:.2} g | ~{:.2} EUR)",
                            est.length_mm, est.weight_g, est.est_cost_eur
                        ));
                    }
                }
            });
        }
    }
}
