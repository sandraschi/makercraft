//! Telemetry page (`BenchTab::Telemetry`): live/demo readings of the active hardware.
//! Reached from the navigation sidebar; it used to be a fixed left panel.

use eframe::egui;
use makercraft_core::MakerEngine;

pub fn telemetry_page_ui(ui: &mut egui::Ui, estop: bool) {
    let pal = crate::skin_bridge::palette(ui.ctx());
    egui::ScrollArea::vertical()
        .id_salt("telemetry_page_scroll")
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new("Active Hardware")
                    .size(19.0)
                    .strong()
                    .color(crate::skin_bridge::ink(ui.ctx()).heading),
            );
            let printer = MakerEngine::get_printer_status();
            ui.group(|ui| {
                ui.label(
                    egui::RichText::new("3D Printer (Klipper)")
                        .size(17.0)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "State: {}",
                        if estop { "ESTOP" } else { &printer.state }
                    ))
                    .size(16.0),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Toolhead: ({:.1}, {:.1}, {:.1}) mm",
                        printer.toolhead_x_mm, printer.toolhead_y_mm, printer.toolhead_z_mm
                    ))
                    .size(16.0),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Extruder: {:.1} C",
                        printer.extruder_or_spindle_temp
                    ))
                    .size(16.0),
                );
                draw_mini_sparkline(
                    ui,
                    &[
                        205.0,
                        207.2,
                        209.5,
                        210.1,
                        209.8,
                        210.0,
                        printer.extruder_or_spindle_temp as f32,
                    ],
                    pal.accent_ok,
                );
            });

            let cnc = MakerEngine::get_cnc_status();
            ui.group(|ui| {
                ui.label(egui::RichText::new("CNC Router (GRBL)").size(17.0).strong());
                ui.label(
                    egui::RichText::new(format!(
                        "State: {}",
                        if estop { "ESTOP" } else { &cnc.state }
                    ))
                    .size(16.0),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Spindle: {:.0} RPM",
                        cnc.extruder_or_spindle_temp
                    ))
                    .size(16.0),
                );
                draw_mini_sparkline(
                    ui,
                    &[
                        8500.0,
                        9200.0,
                        9800.0,
                        10000.0,
                        9950.0,
                        10020.0,
                        cnc.extruder_or_spindle_temp as f32,
                    ],
                    pal.accent_warn,
                );
            });

            ui.group(|ui| {
                ui.label(
                    egui::RichText::new("Bus Pirate / Logic")
                        .size(17.0)
                        .strong(),
                );
                for pin in MakerEngine::get_bus_pins() {
                    ui.label(
                        egui::RichText::new(format!(
                            "{}: {:.1}V ({})",
                            pin.pin_name,
                            pin.voltage_v,
                            if pin.is_high { "HIGH" } else { "LOW" }
                        ))
                        .size(16.0),
                    );
                }
            });
        });
}

fn draw_mini_sparkline(ui: &mut egui::Ui, samples: &[f32], color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(250.0, 22.0), egui::Sense::hover());
    let bg = crate::skin_bridge::palette(ui.ctx()).canvas;
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, bg);
    if samples.len() < 2 {
        return;
    }
    let min_v = samples.iter().copied().fold(f32::INFINITY, f32::min);
    let max_v = samples.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = (max_v - min_v).max(1.0);
    let pts: Vec<egui::Pos2> = samples
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let x =
                rect.left() + 4.0 + (i as f32 / (samples.len() - 1) as f32) * (rect.width() - 8.0);
            let y = rect.bottom() - 3.0 - ((*v - min_v) / span) * (rect.height() - 6.0);
            egui::pos2(x, y)
        })
        .collect();
    p.add(egui::Shape::line(pts, egui::Stroke::new(1.5, color)));
}
