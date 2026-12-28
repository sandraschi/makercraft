//! The toolpath and 3D preview page.

use crate::*;

impl MakerCraftApp {
    /// Toolpath in 2D, or the part and toolpath in 3D.
    pub(crate) fn page_preview(&mut self, ui: &mut egui::Ui) {
        big_heading(
            ui,
            if self.preview_3d {
                "3D Part & Toolpath Viewer"
            } else {
                "2D Toolpath Preview"
            },
        );
        body_text(
            ui,
            if self.preview_3d {
                "Drag to orbit, wheel to zoom. Drop any .gcode or .stl file onto the window to load."
            } else {
                "Top-down XY. Teal = feed cut, red = rapid travel. Wheel zooms, drag pans."
            },
        );
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(self.preview_3d, "3D Orbit").clicked() {
                self.preview_3d = true;
            }
            if ui.selectable_label(!self.preview_3d, "2D XY").clicked() {
                self.preview_3d = false;
            }
            ui.separator();
            if ui.button("Fit / Reset").clicked() {
                self.preview_zoom = 1.0;
                self.preview_pan = egui::Vec2::ZERO;
                self.viewer_3d.reset();
            }
            if !self.preview_3d {
                if ui.button("Zoom -").clicked() {
                    self.preview_zoom = (self.preview_zoom / 1.25).clamp(0.25, 8.0);
                }
                if ui.button("Zoom +").clicked() {
                    self.preview_zoom = (self.preview_zoom * 1.25).clamp(0.25, 8.0);
                }
            }
            if ui.button("Sample 3D STL").clicked() {
                self.stl_mesh = Some(sample_calibration_part_stl());
                self.preview_3d = true;
            }
            if self.stl_mesh.is_some() && ui.button("Clear STL").clicked() {
                self.stl_mesh = None;
            }
            if let Some(r) = &self.lint_report {
                ui.label(
                    egui::RichText::new(format!(
                        "{} segs | {:.0}mm | ~{:.1}min",
                        r.segment_count, r.travel_distance_mm, r.estimated_minutes
                    ))
                    .size(15.0)
                    .color(skin_bridge::ink(ui.ctx()).heading),
                );
            }
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.show_grid, "Bed Grid");
            ui.checkbox(&mut self.show_rapids, "Rapids (G0)");
            ui.checkbox(&mut self.z_filter_enabled, "Z-Layer Filter");
            if self.z_filter_enabled {
                ui.add(egui::Slider::new(&mut self.z_filter_max, -10.0..=250.0).text("Max Z mm"));
            }
            if let Some(m) = &self.stl_mesh {
                ui.small(format!("STL: {} ({} tris)", m.name, m.triangles.len()));
            }
        });
        let drawn = self.path_cache.path(&self.gcode_buffer);
        if drawn.nth > 1 {
            ui.label(makercraft_core::i18n::fmt(
                &makercraft_core::i18n::tr("gc.nth"),
                &[("n", &drawn.nth.to_string())],
            ));
        }
        ui.add_space(4.0);
        if self.preview_3d {
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 440.0),
                egui::Sense::hover(),
            );
            let prof = self.profile();
            self.viewer_3d.draw(
                ui,
                rect,
                &prof,
                drawn.path.as_ref(),
                self.stl_mesh.as_ref(),
                Viewer3dOpts {
                    show_grid: self.show_grid,
                    show_rapids: self.show_rapids,
                    z_filter_enabled: self.z_filter_enabled,
                    z_filter_max: self.z_filter_max,
                },
            );
        } else {
            let (rect, response) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 420.0),
                egui::Sense::click_and_drag(),
            );
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if response.hovered() && wheel != 0.0 {
                let factor = (1.0_f32 + wheel * 0.0015).clamp(0.8, 1.25);
                self.preview_zoom = (self.preview_zoom * factor).clamp(0.25, 8.0);
            }
            if response.dragged() {
                self.preview_pan += response.drag_delta();
            }
            let pal = skin_bridge::palette(ui.ctx());
            let ink = skin_bridge::ink(ui.ctx());
            let painter = ui.painter();
            painter.rect_filled(rect, 6.0, pal.canvas);
            painter.rect_stroke(
                rect,
                6.0,
                egui::Stroke::new(1.5, pal.card_border),
                egui::StrokeKind::Inside,
            );
            match &drawn.path {
                Some(path) if !path.segments.is_empty() => {
                    let span_x = (path.max_x_mm - path.min_x_mm).max(1.0);
                    let span_y = (path.max_y_mm - path.min_y_mm).max(1.0);
                    let base =
                        (rect.width() as f64 / span_x).min(rect.height() as f64 / span_y) * 0.85;
                    let scale = (base * self.preview_zoom as f64) as f32;
                    let cx = (path.min_x_mm + path.max_x_mm) / 2.0;
                    let cy = (path.min_y_mm + path.max_y_mm) / 2.0;
                    let to_screen = |x: f64, y: f64| {
                        egui::pos2(
                            rect.center().x + ((x - cx) as f32 * scale) + self.preview_pan.x,
                            rect.center().y - ((y - cy) as f32 * scale) + self.preview_pan.y,
                        )
                    };
                    // Bed outline + optional 20mm grid for the active profile.
                    let p = self.profile();
                    if self.show_grid {
                        let grid_stroke =
                            egui::Stroke::new(0.7, pal.card_border.gamma_multiply(0.45));
                        let mut gx = 0.0;
                        while gx <= p.bed_x_mm {
                            painter.line_segment(
                                [to_screen(gx, 0.0), to_screen(gx, p.bed_y_mm)],
                                grid_stroke,
                            );
                            gx += 20.0;
                        }
                        let mut gy = 0.0;
                        while gy <= p.bed_y_mm {
                            painter.line_segment(
                                [to_screen(0.0, gy), to_screen(p.bed_x_mm, gy)],
                                grid_stroke,
                            );
                            gy += 20.0;
                        }
                    }
                    let bed = [
                        to_screen(0.0, 0.0),
                        to_screen(p.bed_x_mm, 0.0),
                        to_screen(p.bed_x_mm, p.bed_y_mm),
                        to_screen(0.0, p.bed_y_mm),
                        to_screen(0.0, 0.0),
                    ];
                    painter.add(egui::Shape::line(
                        bed.to_vec(),
                        egui::Stroke::new(1.8, pal.accent_warn),
                    ));
                    for seg in &path.segments {
                        if seg.rapid && !self.show_rapids {
                            continue;
                        }
                        if self.z_filter_enabled && seg.to_z_mm > self.z_filter_max {
                            continue;
                        }
                        let a = to_screen(seg.from_x_mm, seg.from_y_mm);
                        let b = to_screen(seg.to_x_mm, seg.to_y_mm);
                        let stroke = if seg.rapid {
                            egui::Stroke::new(1.4, ink.danger)
                        } else {
                            egui::Stroke::new(2.4, pal.accent_a)
                        };
                        painter.line_segment([a, b], stroke);
                    }
                    if let (Some(first), Some(last)) = (path.segments.first(), path.segments.last())
                    {
                        painter.circle_filled(
                            to_screen(first.from_x_mm, first.from_y_mm),
                            6.0,
                            pal.accent_ok,
                        );
                        painter.circle_filled(
                            to_screen(last.to_x_mm, last.to_y_mm),
                            6.0,
                            pal.text_primary,
                        );
                    }
                }
                _ => {
                    painter.text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "No motion commands - see G-code tab",
                        egui::FontId::proportional(18.0),
                        pal.text_secondary,
                    );
                }
            }
        }
        ui.add_space(6.0);
        body_text(
            ui,
            "Green = start, white = end. Red rapids must stay above safe Z.",
        );
    }
}
