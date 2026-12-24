//! Milling page (E5): drawing, tool and stock in, linted GRBL program out.
//!
//! Planning and writing run through [`makercraft_core::dispatch`]. A file is written only by
//! the button that says so, and the core refuses to write a program that fails the lint.

use eframe::egui;
use makercraft_core::cam_mill::MillParams;
use makercraft_core::cam_tools::{builtin, load, suggest, CutSuggestion, ToolLibrary};
use makercraft_core::{dispatch, pick_profile, Command};
use serde_json::Value;
use std::path::Path;

use crate::skin_bridge::ink;
use crate::workbench_panels::{pill_badge, styled_card};

/// Page text from catalog row `mill.<id>` in the active language.
fn mill_text(id: &str) -> String {
    makercraft_core::i18n::tr(&format!("mill.{id}"))
}

/// Page text from catalog row `mill.<id>` with its `{placeholders}` filled in.
fn mill_fmt(id: &str, args: &[(&str, &str)]) -> String {
    makercraft_core::i18n::fmt(&mill_text(id), args)
}

const ACCENT: egui::Color32 = egui::Color32::from_rgb(90, 120, 170);
const GOOD: egui::Color32 = egui::Color32::from_rgb(30, 130, 65);
const BAD: egui::Color32 = egui::Color32::from_rgb(190, 32, 32);

/// Machines the page offers: name for [`pick_profile`].
const MACHINES: [&str; 2] = ["happylab_cnc", "cnc"];

pub struct MillPage {
    pub params: MillParams,
    library: ToolLibrary,
    library_error: Option<String>,
    /// Project folder the library was read for.
    library_dir: String,
    pub report: Option<Value>,
}

impl Default for MillPage {
    fn default() -> Self {
        Self {
            params: MillParams::default(),
            library: builtin(),
            library_error: None,
            library_dir: String::new(),
            report: None,
        }
    }
}

fn num(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f64,
    speed: f64,
    range: std::ops::RangeInclusive<f64>,
) {
    ui.label(label);
    ui.add(egui::DragValue::new(value).speed(speed).range(range));
}

impl MillPage {
    /// Where the program goes: the path typed in, or `cam/<drawing>.nc` in the project folder.
    fn out_path(&self) -> Option<String> {
        let typed = self.params.out.trim();
        if !typed.is_empty() {
            return Some(typed.to_string());
        }
        let dir = self.params.project_dir.trim().trim_end_matches(['/', '\\']);
        let (file, page) = makercraft_core::geom2d::split_page(Path::new(self.params.file.trim()));
        let stem = file.file_stem()?.to_str()?;
        let page = if page > 1 {
            format!("_p{page}")
        } else {
            String::new()
        };
        (!dir.is_empty()).then(|| format!("{dir}/cam/{stem}{page}.nc"))
    }

    /// Read `cam_tools.toml` again when the project folder changed.
    fn refresh_library(&mut self) {
        let dir = self.params.project_dir.trim();
        if dir == self.library_dir {
            return;
        }
        self.library_dir = dir.to_string();
        self.library_error = None;
        self.library = if dir.is_empty() {
            builtin()
        } else {
            match load(Path::new(dir)) {
                Ok(lib) => lib,
                Err(e) => {
                    self.library_error = Some(e);
                    builtin()
                }
            }
        };
    }

    fn suggestion(&self) -> Option<CutSuggestion> {
        let max_feed = pick_profile(&self.params.profile).max_feedrate_mm_min;
        Some(suggest(
            self.library.tool(&self.params.tool)?,
            self.library.stock(&self.params.stock)?,
            max_feed,
        ))
    }

    /// Plan the program; `write` also writes it to `out`.
    fn run(&mut self, write: bool) {
        let mut params = self.params.clone();
        params.file = params.file.trim().to_string();
        params.project_dir = params.project_dir.trim().to_string();
        params.out = self.out_path().unwrap_or_default();
        params.confirm = write;
        self.report = Some(dispatch(Command::CamMill {
            params: Box::new(params),
        }));
    }

    /// Draw the page. Returns a program to open in the G-code editor and preview.
    pub fn ui(&mut self, ui: &mut egui::Ui, fallback_dxf: &str) -> Option<String> {
        if self.params.file.is_empty() && !fallback_dxf.trim().is_empty() {
            self.params.file = fallback_dxf.trim().to_string();
        }
        self.refresh_library();
        let mut open = None;
        egui::ScrollArea::vertical()
            .id_salt("mill_page_scroll")
            .show(ui, |ui| {
                ui.heading(mill_text("title"));
                ui.small(mill_text("intro"));
                ui.add_space(6.0);
                styled_card(ui, ACCENT, |ui| self.job_card(ui));
                ui.add_space(8.0);
                styled_card(ui, ACCENT, |ui| self.cut_card(ui));
                ui.add_space(8.0);
                styled_card(ui, ACCENT, |ui| self.feeds_card(ui));
                ui.add_space(8.0);
                styled_card(ui, ACCENT, |ui| open = self.program_card(ui));
            });
        open
    }

    fn job_card(&mut self, ui: &mut egui::Ui) {
        ui.strong(mill_text("job_title"));
        ui.horizontal_wrapped(|ui| {
            ui.label(mill_text("file"));
            ui.add(
                egui::TextEdit::singleline(&mut self.params.file)
                    .desired_width(380.0)
                    .hint_text(mill_text("file_hint")),
            );
            ui.label(mill_text("folder"));
            ui.add(
                egui::TextEdit::singleline(&mut self.params.project_dir)
                    .desired_width(300.0)
                    .hint_text(mill_text("folder_hint")),
            );
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(mill_text("machine"));
            egui::ComboBox::from_id_salt("mill_machine")
                .selected_text(pick_profile(&self.params.profile).name)
                .show_ui(ui, |ui| {
                    for id in MACHINES {
                        ui.selectable_value(
                            &mut self.params.profile,
                            id.to_string(),
                            pick_profile(id).name,
                        );
                    }
                });
            ui.label(mill_text("tool"));
            let tool_name = self
                .library
                .tool(&self.params.tool)
                .map_or(self.params.tool.clone(), |t| t.name.clone());
            egui::ComboBox::from_id_salt("mill_tool")
                .selected_text(tool_name)
                .show_ui(ui, |ui| {
                    for t in &self.library.tools {
                        ui.selectable_value(&mut self.params.tool, t.id.clone(), &t.name);
                    }
                });
            ui.label(mill_text("stock"));
            let stock_name = self
                .library
                .stock(&self.params.stock)
                .map_or(self.params.stock.clone(), |s| s.name.clone());
            egui::ComboBox::from_id_salt("mill_stock")
                .selected_text(stock_name)
                .show_ui(ui, |ui| {
                    for s in &self.library.stock {
                        ui.selectable_value(&mut self.params.stock, s.id.clone(), &s.name);
                    }
                });
        });
        ui.small(mill_text("library_note"));
        if let Some(e) = &self.library_error {
            ui.colored_label(ink(ui.ctx()).danger, e);
        }
    }

    fn cut_card(&mut self, ui: &mut egui::Ui) {
        let p = &mut self.params;
        ui.strong(mill_text("cut_title"));
        ui.horizontal_wrapped(|ui| {
            num(ui, &mill_text("depth"), &mut p.depth_mm, 0.1, 0.1..=100.0);
            num(ui, &mill_text("finish"), &mut p.finish_mm, 0.05, 0.0..=2.0);
            num(ui, &mill_text("safe_z"), &mut p.safe_z_mm, 0.5, 5.0..=50.0);
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut p.ramp, mill_text("ramp"));
            ui.add_enabled_ui(p.ramp, |ui| {
                num(
                    ui,
                    &mill_text("ramp_angle"),
                    &mut p.ramp_angle_deg,
                    0.1,
                    0.5..=30.0,
                );
            });
            ui.checkbox(&mut p.climb, mill_text("climb"));
        });
        if !p.ramp {
            ui.colored_label(ink(ui.ctx()).warn, mill_text("plunge_note"));
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(mill_text("tabs"));
            ui.add(egui::DragValue::new(&mut p.tabs).range(0..=24));
            ui.add_enabled_ui(p.tabs > 0, |ui| {
                num(
                    ui,
                    &mill_text("tab_width"),
                    &mut p.tab_width_mm,
                    0.5,
                    1.0..=50.0,
                );
                num(
                    ui,
                    &mill_text("tab_height"),
                    &mut p.tab_height_mm,
                    0.1,
                    0.2..=20.0,
                );
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(mill_text("pocket_layer"));
            ui.add(egui::TextEdit::singleline(&mut p.pocket_layer).desired_width(120.0));
            num(ui, &mill_text("stepover"), &mut p.stepover, 0.01, 0.1..=0.9);
        });
        ui.small(mill_text("cut_note"));
    }

    fn feeds_card(&mut self, ui: &mut egui::Ui) {
        ui.strong(mill_text("feeds_title"));
        if let Some(s) = self.suggestion() {
            ui.label(mill_fmt(
                "suggested",
                &[
                    ("rpm", &s.spindle_rpm.to_string()),
                    ("feed", &format!("{:.0}", s.feed_mm_min)),
                    ("plunge", &format!("{:.0}", s.plunge_mm_min)),
                    ("step", &format!("{:.2}", s.stepdown_mm)),
                ],
            ));
        }
        let p = &mut self.params;
        ui.horizontal_wrapped(|ui| {
            ui.label(mill_text("rpm"));
            ui.add(
                egui::DragValue::new(&mut p.spindle_rpm)
                    .speed(100.0)
                    .range(0..=60000),
            );
            num(
                ui,
                &mill_text("feed"),
                &mut p.feed_mm_min,
                10.0,
                0.0..=20000.0,
            );
            num(
                ui,
                &mill_text("plunge"),
                &mut p.plunge_mm_min,
                10.0,
                0.0..=10000.0,
            );
            num(
                ui,
                &mill_text("stepdown"),
                &mut p.stepdown_mm,
                0.1,
                0.0..=20.0,
            );
        });
        ui.small(mill_text("feeds_note"));
    }

    fn program_card(&mut self, ui: &mut egui::Ui) -> Option<String> {
        let mut open = None;
        ui.strong(mill_text("program_title"));
        let default_out = self.out_path();
        ui.horizontal_wrapped(|ui| {
            ui.label(mill_text("out"));
            let hint = default_out.clone().unwrap_or_else(|| mill_text("out_hint"));
            ui.add(
                egui::TextEdit::singleline(&mut self.params.out)
                    .desired_width(420.0)
                    .hint_text(hint),
            );
        });
        ui.horizontal_wrapped(|ui| {
            let ready = !self.params.file.trim().is_empty();
            if ui
                .add_enabled(ready, egui::Button::new(mill_text("plan")))
                .clicked()
            {
                self.run(false);
            }
            if ui
                .add_enabled(
                    ready && default_out.is_some(),
                    egui::Button::new(mill_text("write")),
                )
                .clicked()
            {
                self.run(true);
            }
            let program = self
                .report
                .as_ref()
                .and_then(|r| r["gcode"].as_str())
                .filter(|g| !g.is_empty());
            if ui
                .add_enabled(program.is_some(), egui::Button::new(mill_text("open")))
                .clicked()
            {
                open = program.map(str::to_string);
            }
        });
        if let Some(report) = &self.report {
            show_report(ui, report);
        }
        open
    }
}

fn texts<'a>(report: &'a Value, key: &str) -> impl Iterator<Item = &'a str> {
    report[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

fn show_report(ui: &mut egui::Ui, r: &Value) {
    let ink = ink(ui.ctx());
    ui.add_space(6.0);
    if let Some(e) = r["error"].as_str() {
        ui.colored_label(ink.danger, e);
        return;
    }
    let count = |key: &str| r[key].as_u64().unwrap_or(0).to_string();
    let value = |key: &str, digits: usize| {
        let v = r[key].as_f64().unwrap_or(0.0);
        format!("{v:.digits$}")
    };
    ui.horizontal_wrapped(|ui| {
        let (bg, id) = if r["ok"].as_bool().unwrap_or(false) {
            (GOOD, "lint_ok")
        } else {
            (BAD, "lint_bad")
        };
        pill_badge(ui, bg, egui::Color32::WHITE, &mill_text(id));
        ui.label(mill_fmt(
            "summary",
            &[
                ("outside", &count("outside_profiles")),
                ("inside", &count("inside_profiles")),
                ("pockets", &count("pockets")),
                ("holes", &count("drilled_holes")),
                ("tabs", &count("tabs")),
            ],
        ));
    });
    ui.label(mill_fmt(
        "work",
        &[
            ("passes", &count("passes")),
            ("finish", &count("finish_passes")),
            ("length", &value("cut_length_mm", 0)),
            ("minutes", &value("estimated_minutes", 1)),
            ("lines", &count("gcode_lines")),
        ],
    ));
    ui.label(mill_fmt(
        "used",
        &[
            ("rpm", &count("spindle_rpm")),
            ("feed", &value("feed_mm_min", 0)),
            ("plunge", &value("plunge_mm_min", 0)),
        ],
    ));
    for text in texts(r, "lint_errors") {
        ui.colored_label(ink.danger, format!("• {text}"));
    }
    for text in texts(r, "warnings") {
        ui.colored_label(ink.warn, format!("• {text}"));
    }
    if texts(r, "skipped").next().is_some() {
        ui.strong(mill_text("skipped"));
        for text in texts(r, "skipped") {
            ui.colored_label(ink.warn, format!("• {text}"));
        }
    }
    for text in texts(r, "assumptions") {
        ui.small(format!("• {text}"));
    }
    // One line per hole and pass, so closed by default and capped.
    let notes = texts(r, "lint_warnings").count();
    if notes > 0 {
        egui::CollapsingHeader::new(mill_fmt("lint_notes", &[("n", &notes.to_string())]))
            .id_salt("mill_lint_notes")
            .show(ui, |ui| {
                for text in texts(r, "lint_warnings").take(200) {
                    ui.small(text);
                }
            });
    }
    if let Some(path) = r["written_path"].as_str() {
        ui.colored_label(ink.ok, mill_fmt("written", &[("path", path)]));
    }
    ui.small(mill_text("check_note"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_core::i18n::{t, Lang};

    /// Row ids chosen at run time.
    const INDIRECT: [&str; 2] = ["lint_ok", "lint_bad"];

    #[test]
    fn every_page_text_has_catalog_rows() {
        // The calls are written split in two here so this test does not find itself.
        let needles = [["mill_text", "("].concat(), ["mill_fmt", "("].concat()];
        let source = include_str!("mill_page.rs");
        let mut ids: Vec<&str> = needles
            .iter()
            .flat_map(|needle| source.split(needle.as_str()).skip(1))
            .filter_map(|rest| rest.trim_start().strip_prefix('"'))
            .filter_map(|rest| rest.split('"').next())
            .chain(INDIRECT)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        assert!(ids.len() >= 40, "found only {} page text ids", ids.len());
        for id in ids {
            let key = format!("mill.{id}");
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

    fn page_texts(page: &mut MillPage, lang: Lang) -> Vec<String> {
        makercraft_core::i18n::set_active(lang);
        let ctx = egui::Context::default();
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
                assert!(page.ui(ui, "").is_none());
            });
            output.textures_delta.clear();
            texts.clear();
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut texts);
            }
        }
        texts
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mc_millpage_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        dir
    }

    const PLATE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="120mm" height="80mm" viewBox="0 0 120 80"><rect x="0" y="0" width="120" height="80" fill="none" stroke="red"/><circle cx="60" cy="40" r="10" fill="none" stroke="red"/></svg>"#;

    /// The page plans a real drawing, shows the result in both languages, and writes only
    /// when asked to, next to the project.
    #[test]
    fn a_drawing_is_planned_shown_and_written_on_request() {
        let _lang = crate::LANG_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = scratch("plan");
        let file = dir.join("plate.svg");
        assert!(std::fs::write(&file, PLATE).is_ok());
        let mut page = MillPage::default();
        page.params.file = file.to_string_lossy().to_string();
        page.params.project_dir = dir.to_string_lossy().to_string();
        page.params.finish_mm = 0.3;
        page.run(false);
        let target = dir.join("cam").join("plate.nc");
        assert!(!target.exists(), "planning must not write");

        let en = page_texts(&mut page, Lang::En);
        let de = page_texts(&mut page, Lang::De);
        let has = |texts: &[String], want: &str| texts.iter().any(|t| t == want);
        for want in [
            "LINT PASSED",
            "1 outside, 1 inside, 0 pockets, 0 drilled holes, 4 tabs",
        ] {
            assert!(has(&en, want), "English page lacks \"{want}\": {en:?}");
        }
        for want in [
            "PRÜFUNG BESTANDEN",
            "1 außen, 1 innen, 0 Taschen, 0 Bohrungen, 4 Haltestege",
        ] {
            assert!(has(&de, want), "German page lacks \"{want}\": {de:?}");
        }

        page.run(true);
        let written = std::fs::read_to_string(&target).unwrap_or_default();
        assert!(written.contains("Finishing pass"), "{:?}", page.report);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_projects_own_tools_are_offered_and_a_bad_file_is_reported() {
        let dir = scratch("tools");
        let own = "[[tools]]\nid = \"vbit\"\nname = \"My cutter\"\ndiameter_mm = 5.0\nflutes = 1\nflute_length_mm = 17.0\n";
        assert!(std::fs::write(dir.join("cam_tools.toml"), own).is_ok());
        let mut page = MillPage::default();
        page.params.project_dir = dir.to_string_lossy().to_string();
        page.refresh_library();
        assert!(page.library_error.is_none(), "{:?}", page.library_error);
        page.params.tool = "vbit".to_string();
        assert!(page.suggestion().is_some());

        assert!(std::fs::write(dir.join("cam_tools.toml"), "tools = 3").is_ok());
        page.library_dir.clear();
        page.refresh_library();
        assert!(page.library_error.is_some());
        assert!(!page.library.tools.is_empty(), "built-in tools stay usable");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
