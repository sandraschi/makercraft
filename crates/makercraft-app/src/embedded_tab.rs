//! Tier 11 UI tab: Embedded Bring-Up (Serial Console, RP2040/MCU Flasher)
//! and Safety-Gated Live Job Delivery (Moonraker/OctoPrint/PrusaLink upload & GRBL stream).

use eframe::egui;
use makercraft_core::bench::BenchConfig;
use makercraft_core::{dispatch, Command};

pub struct EmbeddedTabState {
    pub serial_port: String,
    pub serial_baud: u32,
    pub serial_send: String,
    pub serial_log: Vec<String>,
    pub mcu_probe_json: String,
    pub uf2_path: String,
    pub uf2_drive: String,
    pub uf2_armed: bool,
    pub job_filename: String,
    pub job_start_print: bool,
    pub job_armed: bool,
    pub last_job_json: String,
}

impl Default for EmbeddedTabState {
    fn default() -> Self {
        Self {
            serial_port: String::new(),
            serial_baud: 115_200,
            serial_send: String::new(),
            serial_log: Vec::new(),
            mcu_probe_json: String::new(),
            uf2_path: String::new(),
            uf2_drive: String::new(),
            uf2_armed: false,
            job_filename: "makercraft_job.gcode".to_string(),
            job_start_print: false,
            job_armed: false,
            last_job_json: String::new(),
        }
    }
}

impl EmbeddedTabState {
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        bench: &BenchConfig,
        gcode_buffer: &str,
        machine: &str,
        estop: bool,
    ) {
        if estop {
            self.job_armed = false;
        }
        egui::ScrollArea::vertical()
            .id_salt("embedded_tab_scroll")
            .show(ui, |ui| {
                ui.heading("Embedded Bring-Up & Live Job Delivery");
                ui.small("USB-UART serial monitor, RP2040/MCU flasher probe, and safety-linted confirm-gated job delivery.");
                ui.add_space(6.0);

                // 1. Serial Console
                ui.group(|ui| {
                    ui.strong("USB-UART Serial Console");
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Port:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.serial_port)
                                .desired_width(90.0)
                                .hint_text("COM5"),
                        );
                        for b in [9_600u32, 57_600, 115_200, 230_400] {
                            ui.selectable_value(&mut self.serial_baud, b, format!("{b}"));
                        }
                        ui.label("Send:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.serial_send)
                                .desired_width(180.0)
                                .hint_text("? or M105 or help"),
                        );
                        if ui.button("Send / Poll").clicked() {
                            let v = dispatch(Command::SerialExchange {
                                port: self.serial_port.clone(),
                                baud: self.serial_baud,
                                send_line: self.serial_send.clone(),
                                read_ms: 350,
                            });
                            if !self.serial_send.trim().is_empty() {
                                self.serial_log
                                    .push(format!("> {}", self.serial_send.trim()));
                                self.serial_send.clear();
                            }
                            if let Some(lines) = v.get("lines").and_then(|a| a.as_array()) {
                                for l in lines {
                                    if let Some(s) = l.as_str() {
                                        self.serial_log.push(s.to_string());
                                    }
                                }
                            }
                            if let Some(err) = v.get("error").and_then(|s| s.as_str()) {
                                self.serial_log.push(format!("[err] {err}"));
                            }
                        }
                        if ui.small_button("Clear").clicked() {
                            self.serial_log.clear();
                        }
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("serial_console_log")
                        .max_height(110.0)
                        .show(ui, |ui| {
                            if self.serial_log.is_empty() {
                                ui.small("No serial output yet.");
                            } else {
                                for line in &self.serial_log {
                                    ui.monospace(line);
                                }
                            }
                        });
                });

                ui.add_space(8.0);

                // 2. RP2040 / MCU Flasher
                ui.group(|ui| {
                    ui.strong("RP2040 / MCU Flasher (UF2 / probe-rs / esptool)");
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Scan Flashers & RPI-RP2 Drives").clicked() {
                            let v = dispatch(Command::McuProbe);
                            self.mcu_probe_json =
                                serde_json::to_string_pretty(&v).unwrap_or_default();
                        }
                        ui.label("UF2:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.uf2_path)
                                .desired_width(240.0)
                                .hint_text("firmware.uf2"),
                        );
                        ui.label("Drive:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.uf2_drive)
                                .desired_width(60.0)
                                .hint_text("auto"),
                        );
                        ui.checkbox(&mut self.uf2_armed, "Arm UF2 Flash");
                        if ui.button("Flash UF2").clicked() {
                            let v = dispatch(Command::McuFlashUf2 {
                                uf2_path: self.uf2_path.clone(),
                                drive: self.uf2_drive.clone(),
                                confirm: self.uf2_armed,
                            });
                            self.mcu_probe_json =
                                serde_json::to_string_pretty(&v).unwrap_or_default();
                        }
                    });
                    if !self.mcu_probe_json.is_empty() {
                        egui::ScrollArea::vertical()
                            .id_salt("mcu_probe_out")
                            .max_height(130.0)
                            .show(ui, |ui| {
                                ui.monospace(&self.mcu_probe_json);
                            });
                    }
                });

                ui.add_space(8.0);

                // 3. Safety-Gated Live Job Delivery
                ui.group(|ui| {
                    ui.strong("Live Job Delivery (Active G-code Buffer)");
                    ui.small(format!(
                        "Buffer: {} lines ({} bytes) | Printer URL: {} | GRBL Port: {}",
                        gcode_buffer.lines().count(),
                        gcode_buffer.len(),
                        if bench.printer_url.is_empty() { "<unset>" } else { &bench.printer_url },
                        if bench.grbl_port.is_empty() { "<unset>" } else { &bench.grbl_port },
                    ));
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Remote filename:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.job_filename).desired_width(170.0),
                        );
                        ui.checkbox(&mut self.job_start_print, "Start after upload");
                        ui.add_enabled(
                            !estop,
                            egui::Checkbox::new(&mut self.job_armed, "Arm live send (confirm=true)"),
                        );
                    });
                    ui.add_enabled_ui(!estop, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let confirm = self.job_armed && !estop;
                            if ui.button("Upload to Printer (Safety-Linted)").clicked() {
                                let v = dispatch(Command::PrinterUploadGcode {
                                    firmware: bench.printer_firmware.clone(),
                                    url: bench.printer_url.clone(),
                                    api_key: bench.printer_api_key.clone(),
                                    filename: self.job_filename.clone(),
                                    gcode: gcode_buffer.to_string(),
                                    profile: machine.to_string(),
                                    start_print: self.job_start_print,
                                    confirm,
                                });
                                self.last_job_json =
                                    serde_json::to_string_pretty(&v).unwrap_or_default();
                            }
                            if ui.button("Stream to GRBL CNC (Safety-Linted)").clicked() {
                                let v = dispatch(Command::GrblStreamGcode {
                                    port: bench.grbl_port.clone(),
                                    gcode: gcode_buffer.to_string(),
                                    confirm,
                                });
                                self.last_job_json =
                                    serde_json::to_string_pretty(&v).unwrap_or_default();
                            }
                        });
                    });
                    if estop {
                        ui.colored_label(
                            crate::skin_bridge::ink(ui.ctx()).danger,
                            "ESTOP ACTIVE: Live job delivery is locked.",
                        );
                    }
                    if !self.last_job_json.is_empty() {
                        egui::ScrollArea::vertical()
                            .id_salt("job_delivery_out")
                            .max_height(140.0)
                            .show(ui, |ui| {
                                ui.monospace(&self.last_job_json);
                            });
                    }
                });
            });
    }
}
