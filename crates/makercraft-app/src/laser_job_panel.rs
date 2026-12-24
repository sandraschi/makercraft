//! Laser job panel (E12): kerf test, box generator and the job from drawing to sheets.
//!
//! Drawn below the material check of the laser workbench. Everything runs through
//! [`makercraft_core::dispatch`]; files are written only by the buttons that say so.

use eframe::egui;
use makercraft_core::laser_box::BoxParams;
use makercraft_core::laser_job::LaserJobParams;
use makercraft_core::laser_kerf::KerfMeasurement;
use makercraft_core::{dispatch, Command};
use serde_json::Value;

use crate::workbench_panels::{pill_badge, styled_card};

/// Panel text from catalog row `wb.lj.<id>` in the active language.
fn lj_text(id: &str) -> String {
    makercraft_core::i18n::tr(&format!("wb.lj.{id}"))
}

/// Panel text from catalog row `wb.lj.<id>` with its `{placeholders}` filled in.
fn lj_fmt(id: &str, args: &[(&str, &str)]) -> String {
    makercraft_core::i18n::fmt(&lj_text(id), args)
}

const ACCENT: egui::Color32 = egui::Color32::from_rgb(90, 120, 170);
const GOOD: egui::Color32 = egui::Color32::from_rgb(30, 130, 65);
const BAD: egui::Color32 = egui::Color32::from_rgb(190, 32, 32);
const WARN: egui::Color32 = egui::Color32::from_rgb(185, 118, 16);

pub struct LaserJobPanel {
    /// Folder for the kerf journal and for the coupon and box files.
    pub work_dir: String,
    pub machine: String,
    pub sheet_w_mm: f64,
    pub sheet_h_mm: f64,
    pub copies: usize,
    pub margin_mm: f64,
    pub gap_mm: f64,
    pub rotate: bool,
    pub compensate: bool,
    /// Zero means: take the measured or typical kerf.
    pub kerf_mm: f64,
    pub as_dxf: bool,
    pub measured_square_mm: f64,
    pub slot: usize,
    pub box_params: BoxParams,
    pub job: Option<Value>,
    pub kerf_result: Option<Value>,
    pub box_result: Option<Value>,
}

impl Default for LaserJobPanel {
    fn default() -> Self {
        Self {
            work_dir: String::new(),
            machine: String::new(),
            sheet_w_mm: 600.0,
            sheet_h_mm: 300.0,
            copies: 1,
            margin_mm: 5.0,
            gap_mm: 2.0,
            rotate: true,
            compensate: true,
            kerf_mm: 0.0,
            as_dxf: false,
            measured_square_mm: 0.0,
            slot: 0,
            box_params: BoxParams::default(),
            job: None,
            kerf_result: None,
            box_result: None,
        }
    }
}

fn num(ui: &mut egui::Ui, label: &str, value: &mut f64, range: std::ops::RangeInclusive<f64>) {
    ui.label(label);
    ui.add(egui::DragValue::new(value).speed(0.5).range(range));
}

/// Show `{"ok": false, "errors": [...]}` or `{"error": ...}` answers; true when there was one.
fn show_errors(ui: &mut egui::Ui, answer: &Value) -> bool {
    let mut any = false;
    if let Some(e) = answer["error"].as_str() {
        ui.colored_label(BAD, e);
        any = true;
    }
    for e in answer["errors"].as_array().into_iter().flatten() {
        if let Some(text) = e.as_str() {
            ui.colored_label(BAD, text);
            any = true;
        }
    }
    any
}

impl LaserJobPanel {
    fn laser_dir(&self) -> String {
        let base = self.work_dir.trim().trim_end_matches(['/', '\\']);
        if base.is_empty() {
            String::new()
        } else {
            format!("{base}/laser")
        }
    }

    fn params(
        &self,
        file: &str,
        material: &str,
        thickness_mm: f64,
        confirm: bool,
    ) -> LaserJobParams {
        LaserJobParams {
            file: file.to_string(),
            material: material.to_string(),
            thickness_mm,
            machine: self.machine.clone(),
            sheet_w_mm: self.sheet_w_mm,
            sheet_h_mm: self.sheet_h_mm,
            margin_mm: self.margin_mm,
            gap_mm: self.gap_mm,
            copies: self.copies.max(1),
            rotate: self.rotate,
            kerf_mm: (self.kerf_mm > 0.0).then_some(self.kerf_mm),
            compensate: self.compensate,
            project_dir: self.work_dir.trim().to_string(),
            cut_mm_s: None,
            price_per_minute: None,
            format: if self.as_dxf { "dxf" } else { "svg" }.to_string(),
            out_dir: self.laser_dir(),
            confirm,
        }
    }

    /// Draw the three cards. `file` is shared with the preflight card and is set to a box
    /// this panel writes.
    pub fn ui(&mut self, ui: &mut egui::Ui, file: &mut String, material: &str, thickness_mm: f64) {
        ui.add_space(8.0);
        styled_card(ui, ACCENT, |ui| {
            ui.strong(lj_text("folder_title"));
            ui.horizontal_wrapped(|ui| {
                ui.label(lj_text("folder"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.work_dir)
                        .desired_width(340.0)
                        .hint_text(lj_text("folder_hint")),
                );
                ui.label(lj_text("machine"));
                ui.add(egui::TextEdit::singleline(&mut self.machine).desired_width(140.0));
            });
            ui.small(lj_text("folder_note"));
        });
        let has_dir = !self.work_dir.trim().is_empty();

        ui.add_space(8.0);
        styled_card(ui, ACCENT, |ui| {
            self.kerf_card(ui, material, thickness_mm, has_dir)
        });
        ui.add_space(8.0);
        styled_card(ui, ACCENT, |ui| {
            self.box_card(ui, file, thickness_mm, has_dir)
        });
        ui.add_space(8.0);
        styled_card(ui, ACCENT, |ui| {
            self.job_card(ui, file, material, thickness_mm)
        });
    }

    fn kerf_card(&mut self, ui: &mut egui::Ui, material: &str, thickness_mm: f64, has_dir: bool) {
        ui.strong(lj_text("kerf_title"));
        ui.small(lj_text("kerf_intro"));
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(has_dir, egui::Button::new(lj_text("coupon_write")))
                .clicked()
            {
                self.kerf_result = Some(dispatch(Command::LaserKerfCoupon {
                    thickness_mm,
                    out_dir: self.laser_dir(),
                    confirm: true,
                }));
            }
            num(
                ui,
                &lj_text("square"),
                &mut self.measured_square_mm,
                0.0..=20.0,
            );
            ui.label(lj_text("slot"));
            ui.add(egui::DragValue::new(&mut self.slot).range(0..=9));
            let ready = has_dir && self.measured_square_mm > 0.0;
            if ui
                .add_enabled(ready, egui::Button::new(lj_text("kerf_record")))
                .clicked()
            {
                self.kerf_result = Some(dispatch(Command::LaserKerfRecord {
                    project_dir: self.work_dir.trim().to_string(),
                    measurement: KerfMeasurement {
                        machine: self.machine.clone(),
                        material: material.to_string(),
                        thickness_mm,
                        measured_square_mm: Some(self.measured_square_mm),
                        kerf_mm: None,
                        slot: (self.slot > 0).then_some(self.slot),
                        note: String::new(),
                    },
                    confirm: true,
                }));
            }
        });
        if !has_dir {
            ui.small(lj_text("need_folder"));
        }
        if let Some(answer) = &self.kerf_result {
            if show_errors(ui, answer) {
                return;
            }
            if let Some(path) = answer["written_path"].as_str() {
                ui.label(lj_fmt("written", &[("path", path)]));
                for line in answer["instructions"].as_array().into_iter().flatten() {
                    ui.small(format!("• {}", line.as_str().unwrap_or("")));
                }
            }
            if let Some(kerf) = answer["recorded"]["kerf_mm"].as_f64() {
                ui.label(lj_fmt("kerf_recorded", &[("kerf", &format!("{kerf:.2}"))]));
            }
        }
    }

    fn box_card(&mut self, ui: &mut egui::Ui, file: &mut String, thickness_mm: f64, has_dir: bool) {
        ui.strong(lj_text("box_title"));
        ui.horizontal_wrapped(|ui| {
            num(
                ui,
                &lj_text("box_w"),
                &mut self.box_params.width_mm,
                10.0..=2000.0,
            );
            num(
                ui,
                &lj_text("box_d"),
                &mut self.box_params.depth_mm,
                10.0..=2000.0,
            );
            num(
                ui,
                &lj_text("box_h"),
                &mut self.box_params.height_mm,
                10.0..=2000.0,
            );
            num(
                ui,
                &lj_text("box_finger"),
                &mut self.box_params.finger_mm,
                2.0..=100.0,
            );
            ui.checkbox(&mut self.box_params.lid, lj_text("box_lid"));
            if ui
                .add_enabled(has_dir, egui::Button::new(lj_text("box_write")))
                .clicked()
            {
                self.box_params.thickness_mm = thickness_mm;
                let answer = dispatch(Command::LaserBox {
                    params: self.box_params.clone(),
                    out_dir: self.laser_dir(),
                    confirm: true,
                });
                if let Some(path) = answer["written_path"].as_str() {
                    *file = path.to_string();
                }
                self.box_result = Some(answer);
            }
        });
        if let Some(answer) = &self.box_result {
            if show_errors(ui, answer) {
                return;
            }
            if let Some(path) = answer["written_path"].as_str() {
                ui.label(lj_fmt("written", &[("path", path)]));
                let panels = answer["panels"].as_array().map_or(0, Vec::len);
                let length = answer["cut_length_mm"].as_f64().unwrap_or(0.0);
                ui.small(lj_fmt(
                    "box_summary",
                    &[
                        ("panels", &panels.to_string()),
                        ("length", &format!("{length:.0}")),
                    ],
                ));
            }
        }
    }

    fn job_card(&mut self, ui: &mut egui::Ui, file: &str, material: &str, thickness_mm: f64) {
        ui.strong(lj_text("job_title"));
        ui.small(lj_text("job_intro"));
        ui.horizontal_wrapped(|ui| {
            num(ui, &lj_text("sheet_w"), &mut self.sheet_w_mm, 0.0..=3000.0);
            num(ui, &lj_text("sheet_h"), &mut self.sheet_h_mm, 0.0..=3000.0);
            ui.label(lj_text("copies"));
            ui.add(egui::DragValue::new(&mut self.copies).range(1..=500));
            num(ui, &lj_text("margin"), &mut self.margin_mm, 0.0..=100.0);
            num(ui, &lj_text("gap"), &mut self.gap_mm, 0.0..=50.0);
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.rotate, lj_text("rotate"));
            ui.checkbox(&mut self.compensate, lj_text("compensate"));
            ui.label(lj_text("kerf_override"));
            ui.add(
                egui::DragValue::new(&mut self.kerf_mm)
                    .speed(0.01)
                    .range(0.0..=0.6),
            );
            ui.checkbox(&mut self.as_dxf, lj_text("as_dxf"));
        });
        ui.horizontal_wrapped(|ui| {
            let ready = !file.trim().is_empty();
            if ui
                .add_enabled(ready, egui::Button::new(lj_text("plan")))
                .clicked()
            {
                self.job = Some(dispatch(Command::LaserJob {
                    params: Box::new(self.params(file, material, thickness_mm, false)),
                }));
            }
            if ui
                .add_enabled(ready, egui::Button::new(lj_text("write")))
                .clicked()
            {
                self.job = Some(dispatch(Command::LaserJob {
                    params: Box::new(self.params(file, material, thickness_mm, true)),
                }));
            }
        });
        if let Some(job) = &self.job {
            show_job(ui, job);
        }
    }
}

fn show_job(ui: &mut egui::Ui, job: &Value) {
    ui.add_space(6.0);
    if let Some(e) = job["error"].as_str() {
        ui.colored_label(BAD, e);
        return;
    }
    let ok = job["ok"].as_bool().unwrap_or(false);
    ui.horizontal_wrapped(|ui| {
        let (bg, id) = if ok {
            (GOOD, "ready")
        } else {
            (BAD, "not_ready")
        };
        pill_badge(ui, bg, egui::Color32::WHITE, &lj_text(id));
        ui.small(lj_fmt(
            "size",
            &[
                (
                    "w",
                    &format!("{:.1}", job["width_mm"].as_f64().unwrap_or(0.0)),
                ),
                (
                    "h",
                    &format!("{:.1}", job["height_mm"].as_f64().unwrap_or(0.0)),
                ),
                ("parts", &job["parts"].as_u64().unwrap_or(0).to_string()),
            ],
        ));
    });
    for finding in job["findings"].as_array().into_iter().flatten() {
        let text = finding["text"].as_str().unwrap_or("");
        match finding["level"].as_str().unwrap_or("") {
            "error" => ui.colored_label(BAD, format!("• {text}")),
            "warning" => ui.colored_label(WARN, format!("• {text}")),
            "repaired" => ui.colored_label(GOOD, format!("• {text}")),
            _ => ui.small(format!("• {text}")),
        };
    }
    let kerf = &job["kerf"];
    match kerf["kerf_mm"].as_f64() {
        Some(k) => ui.label(lj_fmt(
            "kerf_used",
            &[
                ("kerf", &format!("{k:.2}")),
                ("source", kerf["source"].as_str().unwrap_or("")),
                (
                    "parts",
                    &kerf["compensated_parts"].as_u64().unwrap_or(0).to_string(),
                ),
            ],
        )),
        None => ui.label(lj_text("kerf_none")),
    };
    let sheets = job["sheets"].as_array().map_or(0, Vec::len);
    if sheets > 0 {
        let minutes = job["estimate"]["minutes"].as_f64().unwrap_or(0.0);
        let used = job["utilisation"]
            .as_f64()
            .map_or(String::from("-"), |u| format!("{:.0}", u * 100.0));
        ui.label(lj_fmt(
            "sheets",
            &[
                ("sheets", &sheets.to_string()),
                ("minutes", &format!("{minutes:.1}")),
                ("used", &used),
            ],
        ));
        ui.small(lj_text("estimate_note"));
    }
    for sheet in job["sheets"].as_array().into_iter().flatten() {
        if let Some(path) = sheet["written_path"].as_str() {
            ui.label(lj_fmt("written", &[("path", path)]));
        }
    }
    if job["convention"]["confirmed"].as_bool() == Some(false) {
        ui.colored_label(WARN, lj_text("unconfirmed"));
    }
    if let Some(card) = job["job_card_markdown"].as_str() {
        ui.add_space(4.0);
        egui::ScrollArea::vertical()
            .id_salt("laser_job_plan_card_scroll")
            .max_height(260.0)
            .show(ui, |ui| {
                ui.monospace(card);
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_core::i18n::{t, Lang};
    use serde_json::json;

    /// Row ids chosen at run time.
    const INDIRECT: [&str; 2] = ["ready", "not_ready"];

    #[test]
    fn every_panel_text_has_catalog_rows() {
        // The calls are written split in two here so this test does not find itself.
        let needles = [["lj_text", "("].concat(), ["lj_fmt", "("].concat()];
        let source = include_str!("laser_job_panel.rs");
        let mut ids: Vec<&str> = needles
            .iter()
            .flat_map(|needle| source.split(needle.as_str()).skip(1))
            .filter_map(|rest| rest.trim_start().strip_prefix('"'))
            .filter_map(|rest| rest.split('"').next())
            .chain(INDIRECT)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        assert!(ids.len() >= 35, "found only {} panel text ids", ids.len());
        for id in ids {
            let key = format!("wb.lj.{id}");
            assert_ne!(t(Lang::En, &key), key, "no en row {key}");
            assert_ne!(t(Lang::De, &key), key, "no de row {key}");
        }
    }

    fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_string()),
            egui::Shape::Vec(list) => list.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }

    fn panel_texts(lang: Lang) -> Vec<String> {
        makercraft_core::i18n::set_active(lang);
        let ctx = egui::Context::default();
        let mut panel = LaserJobPanel {
            job: Some(json!({
                "ok": false, "width_mm": 60.0, "height_mm": 40.0, "parts": 1,
                "findings": [{"level": "warning", "code": "x", "text": "check this"}],
                "kerf": {"kerf_mm": 0.18, "source": "measured", "compensated_parts": 1},
                "sheets": [{"written_path": "out/a_sheet1.svg"}],
                "estimate": {"minutes": 4.2}, "utilisation": 0.3,
                "convention": {"confirmed": false},
                "job_card_markdown": "# card"
            })),
            kerf_result: Some(json!({"recorded": {"kerf_mm": 0.18}})),
            box_result: Some(json!({
                "written_path": "out/box.svg", "panels": [1, 2, 3, 4, 5], "cut_length_mm": 1890.0
            })),
            ..LaserJobPanel::default()
        };
        let mut file = String::from("out/box.svg");
        let mut texts = Vec::new();
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1600.0, 4000.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                panel.ui(ui, &mut file, "birch plywood", 4.0);
            });
            output.textures_delta.clear();
            texts.clear();
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut texts);
            }
        }
        texts
    }

    #[test]
    fn the_panel_is_drawn_from_the_catalog_in_english_and_german() {
        let _lang = crate::LANG_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let de = panel_texts(Lang::De);
        let en = panel_texts(Lang::En);
        let has = |texts: &[String], want: &str| texts.iter().any(|t| t == want);
        for want in [
            "Schnittfuge und Passung testen",
            "Fingerzinken-Kiste",
            "Laserjob: von der Zeichnung zum Bogen",
            "NICHT BEREIT",
            "Schnittfuge 0.18 mm (measured), an 1 Teil(en) ausgeglichen",
            "1 Bogen, etwa 4.2 Minuten, 30 % der Fläche genutzt",
            "• check this",
        ] {
            assert!(has(&de, want), "German panel lacks \"{want}\": {de:?}");
        }
        for want in [
            "Kerf and fit test",
            "Finger-joint box",
            "NOT READY",
            "Kerf 0.18 mm (measured), compensated on 1 part(s)",
            "5 panels, 1890 mm of cut",
            "Kerf 0.18 mm recorded",
            "Written: out/a_sheet1.svg",
        ] {
            assert!(has(&en, want), "English panel lacks \"{want}\": {en:?}");
        }
    }
}
