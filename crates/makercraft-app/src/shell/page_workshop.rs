//! Workshop picture and bench instruments pages.

use crate::*;

impl MakerCraftApp {
    /// The workshop picture with clickable machines.
    pub(crate) fn page_workshop(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("workshop_scroll").show(ui, |ui| {
                    big_heading(ui, "Maker's Workshop & ESD Workbench");
                    body_text(
                        ui,
                        "Click any machine, bench instrument, or the E-Stop mushroom button to inspect or probe.",
                    );
                    ui.add_space(6.0);
                    let avail_w = ui.available_width().max(680.0);
                    match draw_workshop_panorama(ui, avail_w, self.estop, self.selected_station) {
                        WorkshopAction::SelectHardware(kind) => {
                            self.selected_station = Some(kind);
                            self.status_msg = Self::status_text("selected", &[("name", kind.title())]);
                        }
                        WorkshopAction::ToggleEstop => {
                            self.estop = !self.estop;
                            self.status_msg = if self.estop {
                                Self::status_text("estop_latched", &[])
                            } else {
                                Self::status_text("estop_cleared", &[])
                            };
                        }
                        WorkshopAction::None => {}
                    }
                    ui.add_space(10.0);
                    if let Some(kind) = self.selected_station {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                draw_hardware_diagram(
                                    ui,
                                    kind,
                                    egui::vec2(260.0, 145.0),
                                    self.estop,
                                    skin_bridge::palette(ui.ctx()).accent_ok,
                                );
                                ui.vertical(|ui| {
                                    ui.strong(kind.title());
                                    ui.label(kind.subtitle());
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        match kind {
                                            HardwareKind::Printer3d => {
                                                if ui.button("Probe Klipper (Moonraker)").clicked() {
                                                    self.run_command(
                                                        "printer_live",
                                                        Command::PrinterLive { url: String::new() },
                                                    );
                                                }
                                            }
                                            HardwareKind::CncRouter => {
                                                if ui.button("Probe GRBL (Serial)").clicked() {
                                                    self.run_command(
                                                        "cnc_probe",
                                                        Command::CncProbe { port: String::new() },
                                                    );
                                                }
                                            }
                                            HardwareKind::Oscilloscope => {
                                                if ui.button("Live SCPI *IDN?").clicked() {
                                                    self.run_command(
                                                        "scope_idn",
                                                        Command::ScopeIdn { addr: String::new() },
                                                    );
                                                }
                                            }
                                            HardwareKind::LogicAnalyzer => {
                                                if ui.button("Sample 4-Pin").clicked() {
                                                    self.run_command(
                                                        "logic_capture",
                                                        Command::LogicCapture {
                                                            port: String::new(),
                                                            hz: 1000,
                                                            samples: 32,
                                                        },
                                                    );
                                                }
                                            }
                                            HardwareKind::BusPirate if ui.button("Probe Bus Pirate").clicked() => {
                                                self.run_command(
                                                    "bus_probe",
                                                    Command::BusProbe { port: String::new() },
                                                );
                                            }
                                            _ => {}
                                        }
                                        let src_id = match kind {
                                            HardwareKind::Oscilloscope => Some("oscilloscope"),
                                            HardwareKind::LogicAnalyzer => Some("logic-analyzer"),
                                            HardwareKind::BusPirate => Some("bus-pirate"),
                                            HardwareKind::Multimeter => Some("multimeter"),
                                            HardwareKind::FunctionGenerator => Some("function-generator"),
                                            HardwareKind::SpectrumAnalyzer => Some("spectrum-analyzer"),
                                            HardwareKind::JtagSwd => Some("jtag-swd"),
                                            HardwareKind::Printer3d | HardwareKind::CncRouter => None,
                                        };
                                        if let Some(id) = src_id {
                                            if ui.button("Capture Demo JSON").clicked() {
                                                let dir = std::env::temp_dir()
                                                    .join("makercraft-captures")
                                                    .to_string_lossy()
                                                    .to_string();
                                                self.run_command(
                                                    &format!("instrument_capture({id})"),
                                                    Command::InstrumentCapture {
                                                        source: id.to_string(),
                                                        dir,
                                                    },
                                                );
                                            }
                                        }
                                    });
                                });
                            });
                        });
                    }
                    if !self.last_probe_json.is_empty() {
                        ui.add_space(6.0);
                        ui.strong("Last Probe / Capture Output");
                        egui::ScrollArea::vertical()
                            .id_salt("workshop_probe_json")
                            .max_height(140.0)
                            .show(ui, |ui| {
                                ui.monospace(&self.last_probe_json);
                            });
                    }
                });
    }

    /// The bench instruments.
    pub(crate) fn page_instruments(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("instruments_scroll").show(ui, |ui| {
                    big_heading(ui, "Electronics Bench & Test Instruments");
                    body_text(
                        ui,
                        "Pictorial bench studio for all 7 folded instruments. Capture writes a labelled DEMO JSON; live probes talk to SCPI/sigrok/Bus Pirate when attached.",
                    );
                    ui.add_space(8.0);
                    let pairs = [
                        ("oscilloscope", HardwareKind::Oscilloscope),
                        ("logic-analyzer", HardwareKind::LogicAnalyzer),
                        ("bus-pirate", HardwareKind::BusPirate),
                        ("multimeter", HardwareKind::Multimeter),
                        ("function-generator", HardwareKind::FunctionGenerator),
                        ("spectrum-analyzer", HardwareKind::SpectrumAnalyzer),
                        ("jtag-swd", HardwareKind::JtagSwd),
                    ];
                    ui.horizontal_wrapped(|ui| {
                        for (src_id, kind) in pairs {
                            let info = INSTRUMENT_SOURCES.iter().find(|s| s.id == src_id);
                            ui.group(|ui| {
                                ui.set_width(280.0);
                                ui.strong(kind.title());
                                ui.small(kind.subtitle());
                                draw_hardware_diagram(
                                    ui,
                                    kind,
                                    egui::vec2(264.0, 140.0),
                                    self.estop,
                                    skin_bridge::palette(ui.ctx()).accent_warn,
                                );
                                if let Some(s) = info {
                                    ui.small(format!("{} ({})", s.role, s.former_repo));
                                }
                                ui.horizontal(|ui| {
                                    if ui.small_button("Capture Demo JSON").clicked() {
                                        let dir = std::env::temp_dir()
                                            .join("makercraft-captures")
                                            .to_string_lossy()
                                            .to_string();
                                        self.run_command(
                                            &format!("instrument_capture({src_id})"),
                                            Command::InstrumentCapture {
                                                source: src_id.to_string(),
                                                dir,
                                            },
                                        );
                                    }
                                    match src_id {
                                        "oscilloscope" if ui.small_button("Live SCPI *IDN?").clicked() => {
                                            self.run_command("scope_idn", Command::ScopeIdn { addr: String::new() });
                                        }
                                        "logic-analyzer" if ui.small_button("Sample 4-Pin").clicked() => {
                                            self.run_command(
                                                "logic_capture",
                                                Command::LogicCapture { port: String::new(), hz: 1000, samples: 32 },
                                            );
                                        }
                                        "bus-pirate" if ui.small_button("Probe Bus").clicked() => {
                                            self.run_command("bus_probe", Command::BusProbe { port: String::new() });
                                        }
                                        "multimeter" if ui.small_button("Live DMM SCPI").clicked() => {
                                            self.run_command("dmm_scpi", Command::DmmScpi { addr: String::new() });
                                        }
                                        "function-generator" if ui.small_button("Live Fgen SCPI").clicked() => {
                                            self.run_command("fgen_scpi", Command::FgenScpi { addr: String::new() });
                                        }
                                        _ => {}
                                    }
                                });
                            });
                        }
                    });
                    if !self.last_probe_json.is_empty() {
                        ui.add_space(8.0);
                        draw_instrument_hud(ui, &self.last_probe_json);
                        ui.strong("Last Instrument / Capture Output");
                        egui::ScrollArea::vertical()
                            .id_salt("instrument_probe_json")
                            .max_height(180.0)
                            .show(ui, |ui| {
                                ui.monospace(&self.last_probe_json);
                            });
                    }
                });
    }
}
