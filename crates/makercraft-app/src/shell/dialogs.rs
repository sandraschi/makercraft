//! Windows over the pages: help suite, command palette, files, sign-in, skin, welcome, about.

use crate::*;

impl MakerCraftApp {
    pub(crate) fn dialogs(&mut self, ui: &mut egui::Ui) {
        let tr = makercraft_core::i18n::tr;
        // Help Suite Windows
        render_shortcuts_window(ui.ctx(), &mut self.show_shortcuts);
        render_help_docs_window(
            ui.ctx(),
            &mut self.show_docs,
            &mut self.help_doc_tab,
            &mut self.selected_skill_idx,
        );
        render_licenses_window(ui.ctx(), &mut self.show_licenses);

        // Command Palette (Ctrl+K)
        if self.show_command_palette {
            let mut open = true;
            let mut close_palette = false;
            egui::Window::new("Command Palette (Ctrl+K)")
                .open(&mut open)
                .collapsible(false)
                .default_size([460.0, 320.0])
                .show(ui.ctx(), |ui| {
                    ui.text_edit_singleline(&mut self.palette_query)
                        .request_focus();
                    ui.separator();
                    let q = self.palette_query.to_lowercase();
                    let actions: &[(&str, &str)] = &[
                        ("dashboard", "Switch to Bench Dashboard & Project Kanban"),
                        ("workshop", "Switch to Workshop & ESD Workbench Panorama"),
                        ("lint", "Run G-code Safety Lint (F5)"),
                        ("preview", "Switch to 2D Preview"),
                        ("gcode", "Open the G-code page"),
                        ("machines", "Switch to Machines & Pictorials"),
                        ("instruments", "Switch to Electronics Instruments"),
                        ("telemetry", "Switch to Hardware Telemetry"),
                        ("mill", "Switch to Milling (drawing to G-code)"),
                        ("catalog", "Switch to Catalog"),
                        (
                            "new_project",
                            "New Project (board, power, display, sensors, case)",
                        ),
                        ("sidebar", "Toggle Navigation Sidebar"),
                        ("makerspaces", "Switch to Makerspaces & Buying"),
                        ("find_city", "Find the makerspaces of my city"),
                        ("chat", "Toggle AI Bench Assistant Chat (Ctrl+J)"),
                        ("probe_printer", "Probe Klipper Printer (Moonraker)"),
                        ("probe_cnc", "Probe GRBL CNC (Serial)"),
                        ("probe_bus", "Probe Bus Pirate (Serial)"),
                        ("probe_scope", "Capture Oscilloscope (SCPI *IDN?)"),
                        ("probe_logic", "Capture Logic Analyzer (4-Pin)"),
                        ("docs", "Open Project Files, Docs & Skills"),
                        ("estop", "Latch Emergency Stop (Esc)"),
                    ];
                    let mut first_match: Option<&str> = None;
                    let mut run_id: Option<&str> = None;
                    for (id, label) in actions {
                        if q.is_empty() || label.to_lowercase().contains(&q) || id.contains(&q) {
                            if first_match.is_none() {
                                first_match = Some(*id);
                            }
                            if ui.button(*label).clicked() {
                                run_id = Some(*id);
                            }
                        }
                    }
                    if run_id.is_none() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        run_id = first_match;
                    }
                    if let Some(id) = run_id {
                        self.execute_palette_cmd(id);
                        self.palette_query.clear();
                        close_palette = true;
                    }
                });
            if !open || close_palette {
                self.show_command_palette = false;
            }
        }

        // Open / Save G-code File Modal
        if let Some(is_open) = self.file_modal_is_open {
            let title = if is_open {
                "Open G-code File"
            } else {
                "Save G-code File"
            };
            let mut keep_open = true;
            egui::Window::new(title)
                .open(&mut keep_open)
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label("File path:");
                    ui.text_edit_singleline(&mut self.file_path_input);
                    ui.horizontal(|ui| {
                        let btn = if is_open { "Load" } else { "Save" };
                        if ui.button(btn).clicked() {
                            if is_open {
                                match super::page_gcode::read_gcode(self.file_path_input.as_ref()) {
                                    Ok(contents) => {
                                        self.set_gcode(contents);
                                        self.active_tab = BenchTab::Preview;
                                        self.status_msg = Self::status_text(
                                            "loaded_file",
                                            &[("path", &self.file_path_input)],
                                        );
                                        self.file_modal_is_open = None;
                                    }
                                    Err(e) => {
                                        self.status_msg = Self::status_text(
                                            "open_failed",
                                            &[("error", &e.to_string())],
                                        );
                                    }
                                }
                            } else {
                                match std::fs::write(&self.file_path_input, &self.gcode_buffer) {
                                    Ok(()) => {
                                        self.status_msg = Self::status_text(
                                            "saved_file",
                                            &[("path", &self.file_path_input)],
                                        );
                                        self.file_modal_is_open = None;
                                    }
                                    Err(e) => {
                                        self.status_msg = Self::status_text(
                                            "save_failed",
                                            &[("error", &e.to_string())],
                                        );
                                    }
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.file_modal_is_open = None;
                        }
                    });
                });
            if !keep_open {
                self.file_modal_is_open = None;
            }
        }

        // Modal: Basic Auth Login
        if self.show_auth_modal {
            egui::Window::new("Machine Operator Auth")
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label("Authenticate for Live CNC / Laser Toolhead Fire:");
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("User:");
                        ui.text_edit_singleline(&mut self.auth_username);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Pass:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.auth_password_input)
                                .password(true),
                        );
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Confirm").clicked() && !self.auth_username.is_empty() {
                            self.is_authenticated = true;
                            self.show_auth_modal = false;
                            self.status_msg =
                                Self::status_text("signed_in", &[("name", &self.auth_username)]);
                            self.auth_password_input.clear();
                        }
                        if ui.button("Cancel").clicked() {
                            self.show_auth_modal = false;
                        }
                    });
                });
        }

        // Window: skin, card decoration and backdrop settings (shared craft-biz-ui card)
        if self.show_skin_settings {
            let mut open = true;
            egui::Window::new(tr("ui.skin_settings"))
                .open(&mut open)
                .resizable(true)
                .default_width(520.0)
                .show(ui.ctx(), |ui| {
                    craft_biz_ui::skins::skin_settings_card(ui, &mut self.skin);
                });
            self.show_skin_settings = open;
        }

        // Modal: Welcome Screen (First-Time User Studio Onboarding)
        if self.welcome.open {
            self.makerspaces.follow(&self.bench_cfg.home_city);
        }
        let action = self.welcome.draw(
            ui.ctx(),
            &mut self.skin,
            &mut self.locale,
            &mut self.bench_cfg.gear_tier,
            &self.makerspaces,
            &self.bench_cfg.home_city,
        );
        if let Some(id) = self.welcome.city_picked.take() {
            self.use_city(&id);
        }
        match action {
            WelcomeAction::FindMyCity => self.execute_palette_cmd("find_city"),
            WelcomeAction::OpenProjectBuild => {
                self.active_tab = BenchTab::Project;
                if !self.project_tab.dir_input.trim().is_empty() {
                    self.project_tab.scan();
                }
                self.status_msg = Self::status_text("welcome_project", &[]);
            }
            WelcomeAction::OpenLaserWorkbench => {
                self.dxf_calc.laser.show_laser_mode = true;
                self.active_tab = BenchTab::DxfCalc;
                self.status_msg = Self::status_text("welcome_laser", &[]);
            }
            WelcomeAction::LaunchDemo3d => {
                self.active_profile = ActiveProfile::Cnc3018;
                self.set_gcode("G90\nG21\nG0 Z25.0 F3000\nG0 X80 Y50\nG1 Z-1.0 F300\nG2 X80 Y50 I-30 J0 F900\nG0 Z25\nM2".to_string());
                self.stl_mesh = Some(sample_calibration_part_stl());
                self.preview_3d = true;
                self.active_tab = BenchTab::Preview;
                self.status_msg = Self::status_text("welcome_demo", &[]);
            }
            WelcomeAction::EnterWorkspace | WelcomeAction::None => {}
        }

        // Modal: About Dialog
        if self.show_about_dialog {
            egui::Window::new("About MakerCraft")
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.heading("MakerCraft Studio");
                    ui.label("Sovereign digital fabrication, CNC, and 3D printing studio.");
                    ui.label(concat!("Version: v", env!("CARGO_PKG_VERSION")));
                    ui.label("Control Port: 14130");
                    ui.separator();
                    ui.label("Real G-code parser: modal G0/G1, G90/G91, G20/G21, arcs noted, envelope + plunge + feed + temp gates.");
                    ui.label(format!("Reference rig: {}", MakerEngine::reference_rig()));
                    ui.add_space(8.0);
                    if ui.button("Close").clicked() {
                        self.show_about_dialog = false;
                    }
                });
        }
    }
}
