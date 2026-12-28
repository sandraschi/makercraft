//! The machines page.

use crate::*;

impl MakerCraftApp {
    /// Machines, their probes and live commands.
    pub(crate) fn page_machines(&mut self, ui: &mut egui::Ui) {
        self.makerspaces.follow(&self.bench_cfg.home_city);
        let mut places: Vec<(String, bool)> = ["Apartment", "Home Den"]
            .map(|p| (p.to_string(), false))
            .to_vec();
        places.extend(
            self.makerspaces
                .open_spaces()
                .into_iter()
                .take(8)
                .map(|s| (s, true)),
        );
        egui::ScrollArea::vertical()
            .id_salt("machines_scroll")
            .show(ui, |ui| {
                big_heading(ui, "Machines & Safety Interlock");
                body_text(ui, MakerEngine::reference_rig());
                ui.add_space(6.0);
                ui.group(|ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong("Bench Profile:");
                        for (preset, is_space) in &places {
                            if ui
                                .selectable_label(self.bench_cfg.active_location == *preset, preset)
                                .clicked()
                            {
                                if *is_space {
                                    self.bench_cfg.apply_space(preset);
                                } else {
                                    self.bench_cfg.apply_location_preset(preset);
                                }
                                self.status_msg = Self::status_text(
                                    "bench_location",
                                    &[
                                        ("location", &self.bench_cfg.active_location.to_string()),
                                        ("tier", self.bench_cfg.gear_tier.label()),
                                    ],
                                );
                            }
                        }
                        ui.separator();
                        for tier in GearTier::all() {
                            ui.selectable_value(&mut self.bench_cfg.gear_tier, *tier, tier.label());
                        }
                        if ui.small_button("Scan COM Ports").clicked() {
                            let v = dispatch(Command::ListPorts);
                            self.detected_ports = v
                                .get("ports")
                                .and_then(|a| a.as_array())
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|p| {
                                            p.get("port_name")
                                                .and_then(|s| s.as_str())
                                                .map(String::from)
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            self.last_probe_json =
                                serde_json::to_string_pretty(&v).unwrap_or_default();
                            self.status_msg = Self::status_text(
                                "ports",
                                &[("count", &self.detected_ports.len().to_string())],
                            );
                        }
                        if ui.small_button("Save Bench").clicked() {
                            // The command line or an assistant may have changed it meanwhile.
                            self.bench_cfg.home_city = makercraft_core::home_city::saved();
                            match self.bench_cfg.save(&BenchConfig::default_path()) {
                                Ok(()) => {
                                    self.status_msg = Self::status_text("bench_saved", &[]);
                                }
                                Err(e) => {
                                    self.status_msg = Self::status_text(
                                        "save_failed",
                                        &[("error", &e.to_string())],
                                    );
                                }
                            }
                        }
                    });
                    ui.small(self.bench_cfg.gear_tier.summary());
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Printer URL:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.bench_cfg.printer_url)
                                .desired_width(170.0)
                                .hint_text("http://192.168.1.40:7125"),
                        );
                        ui.label("GRBL Port:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.bench_cfg.grbl_port)
                                .desired_width(85.0)
                                .hint_text("COM4"),
                        );
                        ui.label("Bus Port:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.bench_cfg.bus_pirate_port)
                                .desired_width(85.0)
                                .hint_text("COM5"),
                        );
                        if !self.detected_ports.is_empty() {
                            ui.label("Found:");
                            for p in self.detected_ports.clone() {
                                if ui.small_button(&p).clicked() {
                                    self.bench_cfg.grbl_port = p;
                                }
                            }
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if self.estop {
                        if ui.button("Reset ESTOP").clicked() {
                            self.estop = false;
                            self.status_msg = Self::status_text("estop_cleared", &[]);
                        }
                        ui.colored_label(
                            skin_bridge::ink(ui.ctx()).danger,
                            "ESTOP ACTIVE - all motion cut",
                        );
                    } else if ui.button("Emergency Kill All Spindles").clicked() {
                        self.estop = true;
                        self.status_msg = Self::status_text("estop_cut", &[]);
                    }
                    if ui.button("Probe Klipper (Moonraker)").clicked() {
                        self.run_command(
                            "printer_live",
                            Command::PrinterLive {
                                url: self.bench_cfg.printer_url.clone(),
                            },
                        );
                    }
                    if ui.button("Probe GRBL (Serial)").clicked() {
                        self.run_command(
                            "cnc_probe",
                            Command::CncProbe {
                                port: self.bench_cfg.grbl_port.clone(),
                            },
                        );
                    }
                    if ui.button("Probe Bus Pirate").clicked() {
                        self.run_command(
                            "bus_probe",
                            Command::BusProbe {
                                port: self.bench_cfg.bus_pirate_port.clone(),
                            },
                        );
                    }
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.group(|ui| {
                        ui.strong("Printer Firmware Probe");
                        ui.horizontal(|ui| {
                            for (idx, label) in [
                                (0usize, "Moonraker"),
                                (1, "OctoPrint"),
                                (2, "PrusaLink"),
                                (3, "Marlin"),
                            ] {
                                ui.selectable_value(&mut self.printer_firmware_idx, idx, label);
                            }
                            if ui.button("Probe Printer").clicked() {
                                match self.printer_firmware_idx {
                                    0 => self.run_command(
                                        "printer_live",
                                        Command::PrinterLive {
                                            url: self.bench_cfg.printer_url.clone(),
                                        },
                                    ),
                                    1 => self.run_command(
                                        "printer_octoprint",
                                        Command::PrinterOctoprint {
                                            url: self.bench_cfg.printer_url.clone(),
                                            api_key: self.bench_cfg.printer_api_key.clone(),
                                        },
                                    ),
                                    2 => self.run_command(
                                        "printer_prusalink",
                                        Command::PrinterPrusalink {
                                            url: self.bench_cfg.printer_url.clone(),
                                            api_key: self.bench_cfg.printer_api_key.clone(),
                                        },
                                    ),
                                    _ => self.run_command(
                                        "printer_marlin",
                                        Command::PrinterMarlin {
                                            port: self.bench_cfg.printer_port.clone(),
                                        },
                                    ),
                                }
                            }
                        });
                    });
                    ui.group(|ui| {
                        ui.strong("GRBL Jog & Work Zero");
                        if self.estop {
                            self.jog_armed = false;
                        }
                        ui.horizontal(|ui| {
                            for step in [0.1_f64, 1.0, 5.0, 10.0] {
                                ui.selectable_value(
                                    &mut self.jog_step_mm,
                                    step,
                                    format!("{step} mm"),
                                );
                            }
                            ui.add_enabled(
                                !self.estop,
                                egui::Checkbox::new(&mut self.jog_armed, "Arm live jog"),
                            );
                        });
                        ui.add_enabled_ui(!self.estop, |ui| {
                            ui.horizontal(|ui| {
                                let confirm = self.jog_armed && !self.estop;
                                let step = self.jog_step_mm;
                                let port = self.bench_cfg.grbl_port.clone();
                                for (lbl, axis, sign) in [
                                    ("X-", "X", -1.0_f64),
                                    ("X+", "X", 1.0),
                                    ("Y-", "Y", -1.0),
                                    ("Y+", "Y", 1.0),
                                    ("Z-", "Z", -1.0),
                                    ("Z+", "Z", 1.0),
                                ] {
                                    if ui.small_button(lbl).clicked() {
                                        self.run_command(
                                            &format!("grbl_jog({lbl})"),
                                            Command::GrblJog {
                                                port: port.clone(),
                                                axis: axis.to_string(),
                                                step_mm: step * sign,
                                                feed_mm_min: 600.0,
                                                confirm,
                                            },
                                        );
                                    }
                                }
                                if ui.small_button("Work Zero (G92)").clicked() {
                                    self.run_command(
                                        "grbl_jog(ZERO)",
                                        Command::GrblJog {
                                            port,
                                            axis: "ZERO".to_string(),
                                            step_mm: 0.0,
                                            feed_mm_min: 600.0,
                                            confirm,
                                        },
                                    );
                                }
                            });
                        });
                    });
                });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for kind in [
                        HardwareKind::Printer3d,
                        HardwareKind::CncRouter,
                        HardwareKind::BusPirate,
                    ] {
                        ui.group(|ui| {
                            ui.set_width(290.0);
                            ui.strong(kind.title());
                            ui.small(kind.subtitle());
                            draw_hardware_diagram(
                                ui,
                                kind,
                                egui::vec2(274.0, 150.0),
                                self.estop,
                                skin_bridge::palette(ui.ctx()).accent_ok,
                            );
                        });
                    }
                });
                if !self.last_probe_json.is_empty() {
                    ui.add_space(8.0);
                    ui.strong("Last Probe / Command Output");
                    egui::ScrollArea::vertical()
                        .id_salt("machine_probe_json")
                        .max_height(160.0)
                        .show(ui, |ui| {
                            ui.monospace(&self.last_probe_json);
                        });
                }
            });
    }
}
