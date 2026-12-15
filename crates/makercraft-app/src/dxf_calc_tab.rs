//! 2D DXF Viewer, Makerspace USB-Stick Pack Builder, and Maker Engineering Calculators
//! (`BenchTab::DxfCalc`) plus live visual HUD helpers for bench instruments.

use crate::workbench_panels::LaserWorkbenchState;
use eframe::egui;
use makercraft_core::calc::{cnc_feeds_speeds, electronics_calc, hall_magnet_field_mt};
use makercraft_core::dxf::{export_makerspace_pack, parse_dxf, DxfDrawing, DxfEntity, PackReport};
use makercraft_core::FilamentMaterial;
use std::path::Path;

pub struct DxfCalcState {
    pub dxf_path: String,
    pub dxf_profile: String,
    pub dxf_drawing: Option<DxfDrawing>,
    pub dxf_error: Option<String>,
    pub pack_project_dir: String,
    pub pack_out_dir: String,
    pub pack_report: Option<PackReport>,
    pub pack_error: Option<String>,
    // Calculator inputs
    pub cnc_material: String,
    pub cnc_tool_dia: f64,
    pub cnc_flutes: u32,
    pub cnc_rpm: f64,
    pub mag_dia: f64,
    pub mag_thick: f64,
    pub mag_br: f64,
    pub mag_gap: f64,
    pub led_vsup: f64,
    pub led_vf: f64,
    pub led_ima: f64,
    pub laser: LaserWorkbenchState,
}

impl Default for DxfCalcState {
    fn default() -> Self {
        let default_dxf = if Path::new(
            r"d:\Dev\repos\organcraft\hardware\pedalboard\drawings\base_layout_30.dxf",
        )
        .is_file()
        {
            r"d:\Dev\repos\organcraft\hardware\pedalboard\drawings\base_layout_30.dxf".to_string()
        } else {
            String::new()
        };
        let default_proj = if Path::new(r"d:\Dev\repos\organcraft\hardware\pedalboard").is_dir() {
            r"d:\Dev\repos\organcraft\hardware\pedalboard".to_string()
        } else {
            String::new()
        };
        Self {
            dxf_path: default_dxf,
            dxf_profile: "happylab-cnc".to_string(),
            dxf_drawing: None,
            dxf_error: None,
            pack_project_dir: default_proj,
            pack_out_dir: std::env::temp_dir()
                .join("makercraft-usb-pack")
                .to_string_lossy()
                .to_string(),
            pack_report: None,
            pack_error: None,
            cnc_material: "plywood".to_string(),
            cnc_tool_dia: 6.0,
            cnc_flutes: 2,
            cnc_rpm: 18000.0,
            mag_dia: 4.0,
            mag_thick: 2.0,
            mag_br: 1300.0,
            mag_gap: 17.2,
            led_vsup: 3.3,
            led_vf: 2.0,
            led_ima: 5.0,
            laser: LaserWorkbenchState::default(),
        }
    }
}

impl DxfCalcState {
    pub fn load_dxf(&mut self) {
        let trimmed = self.dxf_path.trim();
        if trimmed.is_empty() {
            self.dxf_error = Some("Enter a .dxf file path first.".to_string());
            return;
        }
        match std::fs::read_to_string(trimmed) {
            Ok(text) => {
                let name = Path::new(trimmed)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("drawing.dxf");
                match parse_dxf(name, &text, &self.dxf_profile) {
                    Ok(d) => {
                        self.dxf_drawing = Some(d);
                        self.dxf_error = None;
                    }
                    Err(e) => {
                        self.dxf_drawing = None;
                        self.dxf_error = Some(e.to_string());
                    }
                }
            }
            Err(e) => {
                self.dxf_drawing = None;
                self.dxf_error = Some(format!("Read DXF failed: {e}"));
            }
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("dxf_calc_scroll")
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.heading("2D DXF Preflight, Laser Workbench & Calculators");
                    ui.separator();
                    ui.selectable_value(&mut self.laser.show_laser_mode, false, "DXF & Calculators");
                    ui.selectable_value(
                        &mut self.laser.show_laser_mode,
                        true,
                        "CO2 Laser Workbench (E12)",
                    );
                });
                ui.add_space(6.0);
                if self.laser.show_laser_mode {
                    let fallback = self.dxf_path.clone();
                    self.laser.ui(ui, &fallback);
                    return;
                }

                // 1. 2D DXF Inspector
                ui.group(|ui| {
                    ui.strong("2D DXF Viewer & Hole Audit");
                    ui.horizontal_wrapped(|ui| {
                        ui.label("DXF file:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.dxf_path)
                                .desired_width(360.0)
                                .hint_text("path/to/base_layout_30.dxf"),
                        );
                        if ui.button("Load DXF").clicked() {
                            self.load_dxf();
                        }
                        for (id, lbl) in [
                            ("happylab-cnc", "Happylab CNC (1300x2500)"),
                            ("happylab-laser", "Happylab Laser (1600x1000)"),
                            ("cnc", "3018 CNC (300x180)"),
                        ] {
                            if ui.selectable_label(self.dxf_profile == id, lbl).clicked() {
                                self.dxf_profile = id.to_string();
                                if self.dxf_drawing.is_some() {
                                    self.load_dxf();
                                }
                            }
                        }
                    });
                    if let Some(err) = &self.dxf_error {
                        ui.colored_label(egui::Color32::from_rgb(220, 70, 70), err);
                    }
                    if let Some(d) = &self.dxf_drawing {
                        ui.small(format!(
                            "{} | {:.1} x {:.1} mm | {} entities | {}",
                            d.name, d.width_mm, d.height_mm, d.entity_count, d.fit_note
                        ));
                        if !d.hole_diameters.is_empty() {
                            let holes_txt = d
                                .hole_diameters
                                .iter()
                                .map(|h| format!("{}x Ø{:.1}mm", h.count, h.diameter_mm))
                                .collect::<Vec<_>>()
                                .join(" | ");
                            ui.small(format!("Holes: {holes_txt}"));
                        }
                        draw_dxf_canvas(ui, d, egui::vec2(ui.available_width().min(760.0), 220.0));
                    }
                });

                ui.add_space(8.0);

                // 2. Makerspace USB-Stick Export Pack
                ui.group(|ui| {
                    ui.strong("Makerspace USB-Stick Pack Builder");
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Project:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.pack_project_dir)
                                .desired_width(260.0),
                        );
                        ui.label("Output:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.pack_out_dir).desired_width(220.0),
                        );
                        if ui.button("Build Pack").clicked() {
                            match export_makerspace_pack(
                                Path::new(self.pack_project_dir.trim()),
                                Path::new(self.pack_out_dir.trim()),
                                "printer",
                                &self.dxf_profile,
                                FilamentMaterial::Petg,
                            ) {
                                Ok(rep) => {
                                    self.pack_report = Some(rep);
                                    self.pack_error = None;
                                }
                                Err(e) => {
                                    self.pack_report = None;
                                    self.pack_error = Some(e.to_string());
                                }
                            }
                        }
                    });
                    if let Some(err) = &self.pack_error {
                        ui.colored_label(egui::Color32::from_rgb(220, 70, 70), err);
                    }
                    if let Some(rep) = &self.pack_report {
                        ui.small(format!(
                            "Pack built at {} | {} STLs ({} parts, {:.1} g) | {} drawings | checklist: {}",
                            rep.output_dir,
                            rep.copied_stls,
                            rep.total_printed_parts,
                            rep.total_est_mass_g,
                            rep.copied_drawings,
                            rep.checklist_path
                        ));
                    }
                });

                ui.add_space(8.0);

                // 3. Maker Engineering Calculators
                ui.horizontal_wrapped(|ui| {
                    ui.group(|ui| {
                        ui.set_width(340.0);
                        ui.strong("CNC Feeds & Speeds");
                        ui.horizontal(|ui| {
                            for m in ["plywood", "hardwood", "acrylic", "aluminum"] {
                                ui.selectable_value(&mut self.cnc_material, m.to_string(), m);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Dia mm:");
                            ui.add(egui::DragValue::new(&mut self.cnc_tool_dia).speed(0.25).range(1.0..=20.0));
                            ui.label("Flutes:");
                            ui.add(egui::DragValue::new(&mut self.cnc_flutes).range(1..=4));
                            ui.label("RPM:");
                            ui.add(egui::DragValue::new(&mut self.cnc_rpm).speed(500.0).range(4000.0..=24000.0));
                        });
                        let res = cnc_feeds_speeds(
                            &self.cnc_material,
                            self.cnc_tool_dia,
                            self.cnc_flutes,
                            self.cnc_rpm,
                        );
                        ui.monospace(format!(
                            "Feed: {} mm/min | Plunge: {} | DOC: {} mm",
                            res["feedrate_mm_min"], res["plunge_mm_min"], res["max_doc_mm"]
                        ));
                        ui.small(res["notes"].as_str().unwrap_or(""));
                    });

                    ui.group(|ui| {
                        ui.set_width(360.0);
                        ui.strong("Hall Sensor Disc Magnet Field B(z)");
                        ui.horizontal(|ui| {
                            ui.label("Ø mm:");
                            ui.add(egui::DragValue::new(&mut self.mag_dia).speed(0.5).range(1.0..=20.0));
                            ui.label("Thick:");
                            ui.add(egui::DragValue::new(&mut self.mag_thick).speed(0.2).range(0.5..=10.0));
                            ui.label("Gap mm:");
                            ui.add(egui::DragValue::new(&mut self.mag_gap).speed(0.2).range(0.5..=30.0));
                        });
                        let mag = hall_magnet_field_mt(
                            self.mag_dia,
                            self.mag_thick,
                            self.mag_br,
                            self.mag_gap,
                        );
                        ui.monospace(format!("B(z) = {} mT (N42 Br=1300 mT)", mag["field_mt"]));
                        ui.small(mag["drv5023aj_verdict"].as_str().unwrap_or(""));
                    });

                    ui.group(|ui| {
                        ui.set_width(280.0);
                        ui.strong("LED Resistor Helper");
                        ui.horizontal(|ui| {
                            ui.label("Vs:");
                            ui.add(egui::DragValue::new(&mut self.led_vsup).speed(0.1).range(1.5..=24.0));
                            ui.label("Vf:");
                            ui.add(egui::DragValue::new(&mut self.led_vf).speed(0.1).range(1.0..=5.0));
                            ui.label("mA:");
                            ui.add(egui::DragValue::new(&mut self.led_ima).speed(1.0).range(1.0..=30.0));
                        });
                        let elec = electronics_calc(self.led_vsup, self.led_vf, self.led_ima, 10_000.0, 10_000.0);
                        ui.monospace(format!(
                            "R = {} ohm ({} mW)",
                            elec["led"]["resistor_ohm"], elec["led"]["power_mw"]
                        ));
                    });
                });
            });
    }
}

fn draw_dxf_canvas(ui: &mut egui::Ui, d: &DxfDrawing, size: egui::Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(14, 20, 32));
    painter.rect_stroke(
        rect,
        4.0,
        egui::Stroke::new(1.0, egui::Color32::from_rgb(55, 72, 98)),
        egui::StrokeKind::Inside,
    );

    let pad = 14.0_f32;
    let span_x = (d.max_x - d.min_x).max(1.0);
    let span_y = (d.max_y - d.min_y).max(1.0);
    let avail_w = f64::from((rect.width() - 2.0 * pad).max(10.0));
    let avail_h = f64::from((rect.height() - 2.0 * pad).max(10.0));
    let scale = (avail_w / span_x).min(avail_h / span_y);

    let to_screen = |x: f64, y: f64| -> egui::Pos2 {
        let sx = rect.left() + pad + ((x - d.min_x) * scale) as f32;
        let sy = rect.bottom() - pad - ((y - d.min_y) * scale) as f32;
        egui::pos2(sx, sy)
    };

    let stroke_line = egui::Stroke::new(1.4, egui::Color32::from_rgb(88, 205, 190));
    let stroke_hole = egui::Stroke::new(1.2, egui::Color32::from_rgb(255, 205, 105));

    for ent in &d.entities {
        match ent {
            DxfEntity::Line { x1, y1, x2, y2, .. } => {
                painter.line_segment([to_screen(*x1, *y1), to_screen(*x2, *y2)], stroke_line);
            }
            DxfEntity::Circle { cx, cy, r, .. } => {
                let rad = ((*r) * scale).max(1.5) as f32;
                painter.circle_stroke(to_screen(*cx, *cy), rad, stroke_hole);
            }
            DxfEntity::Arc { cx, cy, r, .. } => {
                let rad = ((*r) * scale).max(1.5) as f32;
                painter.circle_stroke(to_screen(*cx, *cy), rad, stroke_line);
            }
            DxfEntity::Polyline { points, closed, .. } => {
                let pts: Vec<egui::Pos2> = points.iter().map(|p| to_screen(p[0], p[1])).collect();
                for pair in pts.windows(2) {
                    painter.line_segment([pair[0], pair[1]], stroke_line);
                }
                if *closed && pts.len() >= 2 {
                    if let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
                        painter.line_segment([last, first], stroke_line);
                    }
                }
            }
        }
    }
}

/// Visual HUD for live/demo bench instrument output (replaces raw-JSON-only display).
pub fn draw_instrument_hud(ui: &mut egui::Ui, raw_json: &str) {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(raw_json) else {
        return;
    };
    let live = val.get("live").and_then(|v| v.as_bool()).unwrap_or(false);
    let badge_col = if live {
        egui::Color32::from_rgb(65, 210, 140)
    } else {
        egui::Color32::from_rgb(245, 185, 70)
    };

    if let Some(v) = val.get("dc_volts").and_then(|x| x.as_f64()) {
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.colored_label(badge_col, if live { "LIVE DMM" } else { "DEMO DMM" });
                ui.heading(format!("{v:.3} VDC"));
                if let Some(idn) = val.get("idn").and_then(|x| x.as_str()) {
                    ui.small(idn);
                }
            });
        });
        return;
    }

    if let Some(freq) = val.get("freq_hz").and_then(|x| x.as_f64()) {
        let vpp = val
            .get("amplitude_vpp")
            .and_then(|x| x.as_f64())
            .unwrap_or(0.0);
        ui.group(|ui| {
            ui.horizontal(|ui| {
                ui.colored_label(badge_col, if live { "LIVE FGEN" } else { "DEMO FGEN" });
                ui.heading(format!("{freq:.1} Hz  |  {vpp:.2} Vpp"));
            });
        });
        return;
    }

    if let Some(ch_obj) = val.get("channels").and_then(|x| x.as_object()) {
        ui.group(|ui| {
            ui.colored_label(
                badge_col,
                if live {
                    "LIVE LOGIC"
                } else {
                    "DEMO LOGIC TIMING"
                },
            );
            let height = (ch_obj.len() as f32 * 22.0 + 16.0).max(60.0);
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width().min(620.0), height),
                egui::Sense::hover(),
            );
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(14, 20, 32));
            let stroke = egui::Stroke::new(1.5, egui::Color32::from_rgb(90, 220, 170));
            for (row, (name, arr_val)) in ch_obj.iter().enumerate() {
                let y_base = rect.top() + 18.0 + row as f32 * 22.0;
                painter.text(
                    egui::pos2(rect.left() + 6.0, y_base - 4.0),
                    egui::Align2::LEFT_CENTER,
                    name,
                    egui::FontId::monospace(11.0),
                    egui::Color32::from_rgb(210, 220, 235),
                );
                if let Some(bits) = arr_val.as_array() {
                    let n = bits.len().max(1);
                    let step = ((rect.width() - 60.0) / n as f32).max(2.0);
                    let mut prev_y: Option<f32> = None;
                    for (i, b) in bits.iter().enumerate() {
                        let high = b.as_bool().unwrap_or(false);
                        let x0 = rect.left() + 52.0 + i as f32 * step;
                        let x1 = x0 + step;
                        let y = if high { y_base - 9.0 } else { y_base + 3.0 };
                        if let Some(py) = prev_y {
                            if (py - y).abs() > 0.5 {
                                painter
                                    .line_segment([egui::pos2(x0, py), egui::pos2(x0, y)], stroke);
                            }
                        }
                        painter.line_segment([egui::pos2(x0, y), egui::pos2(x1, y)], stroke);
                        prev_y = Some(y);
                    }
                }
            }
        });
    }
}
