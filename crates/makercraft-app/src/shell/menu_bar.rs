//! The menu bar: File, Edit, View, Insert, Modify, Commands, Window, Help.

use crate::*;

impl MakerCraftApp {
    pub(crate) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let tr = makercraft_core::i18n::tr;
        egui::Panel::top("desktop_menu_bar").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button(tr("menu.file"), |ui| {
                    if ui.button("New Program (Ctrl+N)").clicked() {
                        self.set_gcode("G90\nG21\nG0 Z25.0\nM2".to_string());
                        self.active_tab = BenchTab::Gcode;
                        ui.close();
                    }
                    if ui.button("Open G-code... (Ctrl+O)").clicked() {
                        self.file_modal_is_open = Some(true);
                        ui.close();
                    }
                    if ui.button("Save G-code... (Ctrl+S)").clicked() {
                        self.file_modal_is_open = Some(false);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Export Lint Report JSON").clicked() {
                        let cmd = Command::GcodeLint {
                            gcode: self.gcode_buffer.clone(),
                            profile: self.active_profile.cli_key().to_string(),
                        };
                        self.run_command("Export Lint JSON", cmd);
                        self.active_tab = BenchTab::Safety;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Quit (Ctrl+Q)").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });

                ui.menu_button(tr("menu.edit"), |ui| {
                    if ui.button("Undo G-code (Ctrl+Z)").clicked() {
                        self.undo_gcode();
                        ui.close();
                    }
                    if ui.button("Redo G-code (Ctrl+Y)").clicked() {
                        self.redo_gcode();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Copy G-code to Clipboard").clicked() {
                        ui.ctx().copy_text(self.gcode_buffer.clone());
                        self.status_msg = Self::status_text("copied", &[]);
                        ui.close();
                    }
                    if ui.button("LLM & Bench Preferences...").clicked() {
                        self.chat.open = true;
                        self.chat.show_settings = true;
                        ui.close();
                    }
                });

                ui.menu_button(tr("menu.view"), |ui| {
                    if ui.button("Zoom In (Ctrl+=)").clicked() {
                        self.preview_zoom = (self.preview_zoom * 1.25).clamp(0.25, 8.0);
                        ui.close();
                    }
                    if ui.button("Zoom Out (Ctrl+-)").clicked() {
                        self.preview_zoom = (self.preview_zoom / 1.25).clamp(0.25, 8.0);
                        ui.close();
                    }
                    if ui.button("Fit Bed to Window (Ctrl+0)").clicked() {
                        self.preview_zoom = 1.0;
                        self.preview_pan = egui::Vec2::ZERO;
                        ui.close();
                    }
                    ui.separator();
                    if ui.checkbox(&mut self.show_grid, "Show Bed Grid").clicked() {
                        ui.close();
                    }
                    if ui.checkbox(&mut self.show_rapids, "Show Rapid Moves (G0)").clicked() {
                        ui.close();
                    }
                    ui.separator();
                    ui.label(format!("UI Zoom: {:.0}%", self.ui_zoom * 100.0));
                    if ui.button(tr("ui.zoom_in")).clicked() {
                        self.ui_zoom = (self.ui_zoom * 1.1).clamp(0.8, 2.0);
                        ui.close();
                    }
                    if ui.button(tr("ui.zoom_out")).clicked() {
                        self.ui_zoom = (self.ui_zoom / 1.1).clamp(0.8, 2.0);
                        ui.close();
                    }
                    if ui.button(tr("ui.zoom_reset")).clicked() {
                        self.ui_zoom = 1.0;
                        ui.close();
                    }
                    ui.separator();
                    ui.label(tr("ui.skin_heading"));
                    for skin in craft_biz_ui::skins::SkinId::ALL {
                        if ui
                            .selectable_label(
                                self.pack_skin.is_none() && self.skin.skin == skin,
                                skin.label(),
                            )
                            .clicked()
                        {
                            self.skin.select(skin);
                            self.use_pack_skin(None);
                            ui.close();
                        }
                    }
                    if !self.pack_skins.is_empty() {
                        ui.label(tr("ui.pack_skins"));
                    }
                    let mut picked = None;
                    for (choice, name) in &self.pack_skins {
                        let active = self.pack_skin.as_ref().is_some_and(|s| s.choice == *choice);
                        if ui.selectable_label(active, name).clicked() {
                            picked = Some(choice.clone());
                            ui.close();
                        }
                    }
                    if picked.is_some() {
                        self.use_pack_skin(picked);
                    }
                    if ui.button(tr("ui.skin_settings")).clicked() {
                        self.show_skin_settings = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .checkbox(&mut self.bench_mode, tr("ui.bench_mode"))
                        .clicked()
                    {
                        self.ui_zoom = if self.bench_mode { 1.15 } else { 1.0 };
                        ui.close();
                    }
                });

                ui.menu_button(tr("menu.insert"), |ui| {
                    if ui.button("Sample 60x60 CNC Square").clicked() {
                        self.set_gcode("G90\nG21\nG0 Z25.0 F3000\nG1 X20 Y20 F1200\nG1 Z-1.0 F300\nG1 X80 Y20\nG1 X80 Y80\nG1 X20 Y80\nG1 X20 Y20\nG0 Z25\nM2".to_string());
                        self.active_tab = BenchTab::Preview;
                        ui.close();
                    }
                    if ui.button("Sample CNC Arc (G2 Circle)").clicked() {
                        self.active_profile = ActiveProfile::Cnc3018;
                        self.set_gcode("G90\nG21\nG0 Z25.0 F3000\nG0 X80 Y50\nG1 Z-1.0 F300\nG2 X80 Y50 I-30 J0 F900\nG0 Z25\nM2".to_string());
                        self.active_tab = BenchTab::Preview;
                        ui.close();
                    }
                    if ui.button("Sample Printer Calibration Frame").clicked() {
                        self.active_profile = ActiveProfile::Ender3Klipper;
                        self.set_gcode("G90\nG21\nM104 S205\nM140 S60\nG0 Z0.3 F3000\nG1 X20 Y20 F1500\nG1 X120 Y20 E4.0\nG1 X120 Y120 E8.0\nG1 X20 Y120 E12.0\nG1 X20 Y20 E16.0\nG0 Z20\nM104 S0\nM140 S0\nM2".to_string());
                        self.active_tab = BenchTab::Preview;
                        ui.close();
                    }
                    if ui.button("Safe Retract (G0 Z25)").clicked() {
                        let mut next = self.gcode_buffer.clone();
                        next.push_str("\nG0 Z25.0");
                        self.set_gcode(next);
                        ui.close();
                    }
                });

                ui.menu_button(tr("menu.modify"), |ui| {
                    for prof in ActiveProfile::ALL {
                        if ui.button(format!("Profile: {}", prof.short_label())).clicked() {
                            self.active_profile = *prof;
                            self.analyze();
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Prepend Work Zero (G92 X0 Y0 Z0)").clicked() {
                        let next = format!("G92 X0 Y0 Z0\n{}", self.gcode_buffer);
                        self.set_gcode(next);
                        self.status_msg = Self::status_text("g92", &[]);
                        ui.close();
                    }
                    if ui.button("Basic Auth / Operator Sign-In...").clicked() {
                        self.show_auth_modal = true;
                        ui.close();
                    }
                });

                ui.menu_button(tr("menu.commands"), |ui| {
                    if ui.button("Run Safety Lint (F5)").clicked() {
                        self.analyze();
                        self.active_tab = BenchTab::Safety;
                        ui.close();
                    }
                    if ui.button("Probe Klipper Printer (Moonraker)").clicked() {
                        self.run_command("printer_live", Command::PrinterLive { url: String::new() });
                        self.active_tab = BenchTab::Machines;
                        ui.close();
                    }
                    if ui.button("Probe GRBL CNC (Serial)").clicked() {
                        self.run_command("cnc_probe", Command::CncProbe { port: String::new() });
                        self.active_tab = BenchTab::Machines;
                        ui.close();
                    }
                    if ui.button("Probe Bus Pirate (Serial)").clicked() {
                        self.run_command("bus_probe", Command::BusProbe { port: String::new() });
                        self.active_tab = BenchTab::Machines;
                        ui.close();
                    }
                    if ui.button("Capture Oscilloscope (SCPI)").clicked() {
                        self.run_command("scope_idn", Command::ScopeIdn { addr: String::new() });
                        self.active_tab = BenchTab::Instruments;
                        ui.close();
                    }
                    if ui.button("Capture Logic Analyzer").clicked() {
                        self.run_command("logic_capture", Command::LogicCapture { port: String::new(), hz: 1000, samples: 32 });
                        self.active_tab = BenchTab::Instruments;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Emergency Stop (Esc)").clicked() {
                        self.estop = true;
                        self.status_msg = Self::status_text("estop_cut", &[]);
                        ui.close();
                    }
                    if ui.button("Reset E-Stop").clicked() {
                        self.estop = false;
                        self.status_msg = Self::status_text("estop_cleared", &[]);
                        ui.close();
                    }
                });

                ui.menu_button(tr("menu.window"), |ui| {
                    if ui.button("Reset Panel Layout").clicked() {
                        self.show_sidebar = true;
                        self.chat.open = false;
                        self.chat.maximized = false;
                        ui.close();
                    }
                    ui.separator();
                    if ui.checkbox(&mut self.show_sidebar, "Navigation Sidebar").clicked() {
                        ui.close();
                    }
                    if ui.button("AI Bench Chat (Ctrl+J)").clicked() {
                        self.chat.open = !self.chat.open;
                        ui.close();
                    }
                    ui.separator();
                    for (tab, label) in [
                        (BenchTab::Dashboard, "Dashboard & Kanban"),
                        (BenchTab::Workshop, "Workshop"),
                        (BenchTab::Project, "Project & BOM"),
                        (BenchTab::NewProject, "New Project"),
                        (BenchTab::DxfCalc, "DXF & Calc"),
                        (BenchTab::Mill, "Milling"),
                        (BenchTab::Embedded, "Bring-Up & Jobs"),
                        (BenchTab::Preview, "2D Preview"),
                        (BenchTab::Safety, "Safety Lint"),
                        (BenchTab::Machines, "Machines"),
                        (BenchTab::Instruments, "Instruments"),
                        (BenchTab::Telemetry, "Telemetry"),
                        (BenchTab::Gcode, "G-code Editor"),
                        (BenchTab::Makerspaces, "Makerspaces & Buying"),
                        (BenchTab::Catalog, "Catalog"),
                    ] {
                        if ui.button(label).clicked() {
                            self.active_tab = tab;
                            ui.close();
                        }
                    }
                });

                ui.menu_button(tr("menu.help"), |ui| {
                    if ui.button("Welcome Screen...").clicked() {
                        self.welcome.open = true;
                        ui.close();
                    }
                    if ui.button("User Guide...").clicked() {
                        let url = makercraft_user_guide_url();
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                        ui.close();
                    }
                    if ui.button("Command Palette... (Ctrl+K)").clicked() {
                        self.show_command_palette = true;
                        ui.close();
                    }
                    if ui.button("Keyboard Shortcuts... (F1)").clicked() {
                        self.show_shortcuts = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Getting Started...").clicked() {
                        self.help_doc_tab = HelpDocTab::GetStarted;
                        self.show_docs = true;
                        ui.close();
                    }
                    if ui.button("Usage (GUI, CLI & MCP)...").clicked() {
                        self.help_doc_tab = HelpDocTab::Usage;
                        self.show_docs = true;
                        ui.close();
                    }
                    if ui.button("Tips & Tricks...").clicked() {
                        self.help_doc_tab = HelpDocTab::Tips;
                        self.show_docs = true;
                        ui.close();
                    }
                    if ui.button("Common Pitfalls & Safety...").clicked() {
                        self.help_doc_tab = HelpDocTab::Pitfalls;
                        self.show_docs = true;
                        ui.close();
                    }
                    if ui.button("Planned Extensions...").clicked() {
                        self.help_doc_tab = HelpDocTab::PlannedExtensions;
                        self.show_docs = true;
                        ui.close();
                    }
                    if ui.button("Bundled Skills (8)...").clicked() {
                        self.help_doc_tab = HelpDocTab::Skills;
                        self.show_docs = true;
                        ui.close();
                    }
                    if ui.button("Project Files & Docs...").clicked() {
                        self.help_doc_tab = HelpDocTab::FullManual;
                        self.show_docs = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Licenses & Notices...").clicked() {
                        self.show_licenses = true;
                        ui.close();
                    }
                    if ui.button("About MakerCraft").clicked() {
                        self.show_about_dialog = true;
                        ui.close();
                    }
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let cur_loc = self.locale;
                    egui::ComboBox::from_id_salt("topbar_locale_selector")
                        .selected_text(cur_loc.display_name())
                        .show_ui(ui, |ui| {
                            for loc_item in makercraft_core::i18n::offered() {
                                let text = loc_item.display_name();
                                let _ = ui.selectable_value(&mut self.locale, *loc_item, text);
                            }
                        });

                    if ui
                        .small_button(if self.chat.open {
                            tr("ui.chat_on")
                        } else {
                            tr("ui.chat_open")
                        })
                        .clicked()
                    {
                        self.chat.open = !self.chat.open;
                    }
                    if self.estop {
                        ui.colored_label(skin_bridge::ink(ui.ctx()).danger,tr("ui.estop_active"));
                    }
                    craft_biz_ui::skins::skin_toolbar_controls(ui, &mut self.skin);
                });
            });
        });
    }
}

fn makercraft_user_guide_url() -> String {
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent();
        for _ in 0..4 {
            if let Some(d) = dir {
                let candidate = d.join("docs").join("guide").join("index.md");
                if candidate.is_file() {
                    let normalized = candidate.to_string_lossy().replace('\\', "/");
                    return format!("file:///{normalized}");
                }
                dir = d.parent();
            } else {
                break;
            }
        }
    }
    "https://github.com/sandraschi/makercraft/blob/master/docs/guide/index.md".to_string()
}
