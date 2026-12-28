//! Dashboard and safety check pages.

use crate::*;

impl MakerCraftApp {
    /// The dashboard and what its buttons do.
    pub(crate) fn page_dashboard(&mut self, ui: &mut egui::Ui) {
        let profile_name = self.profile().name;
        let estop = self.estop;
        let lint = self.lint_report.clone();
        match self.dashboard.ui(ui, &profile_name, estop, lint.as_ref()) {
            DashboardAction::LoadSafeCnc => {
                self.active_profile = ActiveProfile::Cnc3018;
                self.set_gcode("G90\nG21\nG0 Z25.0 F3000\nG1 X20 Y20 F1200\nG1 Z-1.0 F300\nG1 X80 Y20\nG1 X80 Y80\nG1 X20 Y80\nG1 X20 Y20\nG0 Z25\nM2".to_string());
                self.status_msg = Self::status_text("loaded_safe_square", &[]);
            }
            DashboardAction::LoadBadPlungeDemo => {
                self.active_profile = ActiveProfile::Cnc3018;
                self.set_gcode("G90\nG21\nG0 X20 Y20\nG0 Z-5.0\nG1 X80 Y20 F1200\nM2".to_string());
                self.active_tab = BenchTab::Safety;
            }
            DashboardAction::LoadPrinterCalibration => {
                self.active_profile = ActiveProfile::Ender3Klipper;
                self.set_gcode("G90\nG21\nM104 S205\nM140 S60\nG0 Z0.3 F3000\nG1 X20 Y20 F1500\nG1 X120 Y20 E4.0\nG1 X120 Y120 E8.0\nG1 X20 Y120 E12.0\nG1 X20 Y20 E16.0\nG0 Z20\nM104 S0\nM140 S0\nM2".to_string());
                self.status_msg = Self::status_text("loaded_klipper_frame", &[]);
            }
            DashboardAction::SelectCncProfile => {
                self.active_profile = ActiveProfile::Cnc3018;
                self.analyze();
            }
            DashboardAction::SelectPrinterProfile => {
                self.active_profile = ActiveProfile::Ender3Klipper;
                self.analyze();
            }
            DashboardAction::RunLint => {
                self.analyze();
                self.active_tab = BenchTab::Safety;
            }
            DashboardAction::OpenPreview => self.active_tab = BenchTab::Preview,
            DashboardAction::OpenWorkshop => self.active_tab = BenchTab::Workshop,
            DashboardAction::OpenInstruments => self.active_tab = BenchTab::Instruments,
            DashboardAction::OpenChat => self.chat.open = true,
            DashboardAction::OpenMakerspaces => self.active_tab = BenchTab::Makerspaces,
            DashboardAction::None => {}
        }
    }

    /// The result of the safety check.
    pub(crate) fn page_safety(&mut self, ui: &mut egui::Ui) {
        big_heading(ui, "Safety Lint");
        ui.horizontal(|ui| {
            body_text(ui, &format!("Profile: {}", self.profile().name));
            if ui.button("Re-analyze").clicked() {
                self.analyze();
            }
        });
        if let Some(r) = &self.lint_report {
            ui.add_space(4.0);
            if r.passes_safety {
                ui.group(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "PASS - {} lines, {} segs, {:.1}mm, ~{:.1}min",
                            r.total_lines,
                            r.segment_count,
                            r.travel_distance_mm,
                            r.estimated_minutes
                        ))
                        .size(19.0)
                        .strong()
                        .color(skin_bridge::ink(ui.ctx()).ok),
                    );
                });
            } else {
                ui.group(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "FAIL - {} errors (fix before running job)",
                            r.errors.len()
                        ))
                        .size(19.0)
                        .strong()
                        .color(skin_bridge::ink(ui.ctx()).danger),
                    );
                });
            }
            if !r.errors.is_empty() {
                ui.label(
                    egui::RichText::new("Errors")
                        .size(19.0)
                        .strong()
                        .color(skin_bridge::ink(ui.ctx()).danger),
                );
                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .show(ui, |ui| {
                        for e in &r.errors {
                            ui.label(
                                egui::RichText::new(format!("! {e}"))
                                    .size(17.0)
                                    .color(skin_bridge::ink(ui.ctx()).danger),
                            );
                        }
                    });
            }
            if !r.warnings.is_empty() {
                ui.label(
                    egui::RichText::new("Warnings")
                        .size(19.0)
                        .strong()
                        .color(skin_bridge::ink(ui.ctx()).warn),
                );
                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .show(ui, |ui| {
                        for w in &r.warnings {
                            ui.label(egui::RichText::new(format!("- {w}")).size(17.0));
                        }
                    });
            }
            ui.add_space(4.0);
            body_text(
                ui,
                &format!(
                    "Z range {:.1}..{:.1}mm | Reference rig: {}",
                    r.min_z_mm,
                    r.max_z_mm,
                    MakerEngine::reference_rig()
                ),
            );
        } else {
            body_text(ui, "No report yet - press Re-analyze.");
        }
    }
}
