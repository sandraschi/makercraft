//! Styled L1-compliant egui workbench panels for:
//! - E15 Build-Driven Kanban (4-column gate-locked card board)
//! - E9 City-Pack Capability Planner & E11 Build Book preview/writer
//! - E12 CO2 Laser Workbench (hard PVC/ABS/PC/FR4 safety check + DXF/SVG job card)
//! - E14 Onboarding Host Tool Probe & E16 Inspectable Agentic Workflows
//!
//! All data and actions route strictly through [`makercraft_core::dispatch`].

use eframe::egui;
use makercraft_core::{dispatch, Command};
use serde_json::Value;

/// Status line text from catalog row `status.<id>` in the active language.
fn status_text(id: &str, args: &[(&str, &str)]) -> String {
    makercraft_core::i18n::fmt(&makercraft_core::i18n::tr(&format!("status.{id}")), args)
}

/// Panel text from catalog row `wb.<id>` in the active language.
fn wb_text(id: &str) -> String {
    makercraft_core::i18n::tr(&format!("wb.{id}"))
}

/// Panel text from catalog row `wb.<id>` with its `{placeholders}` filled in.
fn wb_fmt(id: &str, args: &[(&str, &str)]) -> String {
    makercraft_core::i18n::fmt(&wb_text(id), args)
}

/// Draw a rounded status pill badge with WCAG-legible text.
pub fn pill_badge(ui: &mut egui::Ui, bg: egui::Color32, fg: egui::Color32, text: &str) {
    egui::Frame::new()
        .fill(bg)
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(fg).strong().size(11.5));
        });
}

/// Draw an elevated card with rounded corners and an optional accent border.
pub fn styled_card(
    ui: &mut egui::Ui,
    border: egui::Color32,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    crate::skin_bridge::accent_card(ui, border, add_contents);
}

// ---------------------------------------------------------------------------
// 1. Project Workbench Panels: E15 Kanban + E9 Capability Planner + E11 Book
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProjectSubView {
    #[default]
    OverviewAndGates,
    KanbanBoard,
    PlanAndBook,
}

pub struct BuildWorkbenchState {
    pub sub_view: ProjectSubView,
    pub kanban_json: Option<Value>,
    pub plan_json: Option<Value>,
    pub book_json: Option<Value>,
    pub city_id: String,
    pub gear_tier: String,
    pub status_msg: Option<String>,
}

impl Default for BuildWorkbenchState {
    fn default() -> Self {
        Self {
            sub_view: ProjectSubView::OverviewAndGates,
            kanban_json: None,
            plan_json: None,
            book_json: None,
            // Empty means the home city.
            city_id: String::new(),
            gear_tier: "home_den".to_string(),
            status_msg: None,
        }
    }
}

impl BuildWorkbenchState {
    pub fn refresh_all(&mut self, dir: &str, profile: &str) {
        let trimmed = dir.trim();
        if trimmed.is_empty() {
            return;
        }
        self.kanban_json = Some(dispatch(Command::BuildKanban {
            dir: trimmed.to_string(),
            id: String::new(),
        }));
        self.plan_json = Some(dispatch(Command::BuildPlan {
            dir: trimmed.to_string(),
            id: String::new(),
            city: self.city_id.clone(),
            gear_tier: self.gear_tier.clone(),
        }));
        self.book_json = Some(dispatch(Command::BuildBook {
            dir: trimmed.to_string(),
            id: String::new(),
            profile: profile.to_string(),
            out_rel: "BUILD_BOOK.md".to_string(),
            confirm: false,
        }));
    }

    pub fn ui_subview_tabs(&mut self, ui: &mut egui::Ui, dir: &str, profile: &str) {
        ui.horizontal_wrapped(|ui| {
            for (v, label) in [
                (ProjectSubView::OverviewAndGates, wb_text("tab.overview")),
                (ProjectSubView::KanbanBoard, wb_text("tab.kanban")),
                (ProjectSubView::PlanAndBook, wb_text("tab.plan")),
            ] {
                if ui.selectable_label(self.sub_view == v, label).clicked() {
                    self.sub_view = v;
                    if v != ProjectSubView::OverviewAndGates && self.kanban_json.is_none() {
                        self.refresh_all(dir, profile);
                    }
                }
            }
        });
        ui.separator();
    }

    pub fn ui_kanban(&mut self, ui: &mut egui::Ui, dir: &str, profile: &str) {
        ui.horizontal_wrapped(|ui| {
            ui.heading(wb_text("kanban.title"));
            if ui.button(wb_text("kanban.refresh")).clicked() {
                self.refresh_all(dir, profile);
            }
            pill_badge(
                ui,
                egui::Color32::from_rgb(35, 78, 130),
                egui::Color32::WHITE,
                &wb_text("kanban.rule"),
            );
        });
        ui.add_space(6.0);

        let Some(board) = self.kanban_json.clone() else {
            ui.label(wb_text("kanban.empty_hint"));
            return;
        };
        if let Some(err) = board["error"].as_str() {
            ui.colored_label(egui::Color32::from_rgb(220, 140, 70), err);
            return;
        }

        // Column keys are the board's JSON keys and the catalog rows `wb.kanban.<key>`.
        let cols = [
            ("backlog", egui::Color32::from_rgb(120, 132, 150)),
            ("in_progress", egui::Color32::from_rgb(56, 139, 253)),
            ("blocked_or_stale", egui::Color32::from_rgb(220, 82, 82)),
            ("done", egui::Color32::from_rgb(52, 178, 98)),
        ];

        ui.columns(4, |columns| {
            for (idx, (key, accent)) in cols.iter().enumerate() {
                let col_ui = &mut columns[idx];
                let cards = board[*key].as_array().cloned().unwrap_or_default();
                col_ui.horizontal(|ui| {
                    ui.strong(wb_text(&format!("kanban.{key}")));
                    pill_badge(
                        ui,
                        *accent,
                        egui::Color32::WHITE,
                        &format!("{}", cards.len()),
                    );
                });
                col_ui.add_space(4.0);
                if cards.is_empty() {
                    col_ui.weak(wb_text("kanban.empty"));
                }
                for card in &cards {
                    let c_title = card["title"].as_str().unwrap_or("?");
                    let c_id = card["assembly_id"].as_str().unwrap_or("?");
                    let pieces = card["total_pieces"].as_u64().unwrap_or(0);
                    let pass = card["passing_gates"].as_u64().unwrap_or(0);
                    let total = card["total_gates"].as_u64().unwrap_or(0);
                    let next = card["next_action"].as_str().unwrap_or("");
                    styled_card(col_ui, *accent, |ui| {
                        ui.strong(c_title);
                        ui.small(wb_fmt(
                            "kanban.card",
                            &[
                                ("id", c_id),
                                ("pieces", &pieces.to_string()),
                                ("pass", &pass.to_string()),
                                ("total", &total.to_string()),
                            ],
                        ));
                        let frac = if total > 0 {
                            (pass as f32) / (total as f32)
                        } else {
                            0.0
                        };
                        ui.add(egui::ProgressBar::new(frac).desired_height(6.0));
                        ui.add_space(2.0);
                        ui.small(next);
                    });
                    col_ui.add_space(6.0);
                }
            }
        });
    }

    pub fn ui_plan_and_book(&mut self, ui: &mut egui::Ui, dir: &str, profile: &str) {
        ui.heading(wb_text("plan.title"));
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(wb_text("plan.city"));
            ui.add(
                egui::TextEdit::singleline(&mut self.city_id)
                    .hint_text(wb_text("plan.city_hint"))
                    .desired_width(110.0),
            );
            ui.label(wb_text("plan.gear"));
            // Tier ids are the planner's values and the catalog rows `wb.tier.<id>`.
            for id in ["apartment", "home_den", "makerspace_commuter", "full_lab"] {
                let lbl = wb_text(&format!("tier.{id}"));
                ui.selectable_value(&mut self.gear_tier, id.to_string(), lbl);
            }
            if ui.button(wb_text("plan.preview")).clicked() {
                self.refresh_all(dir, profile);
            }
            if ui.button(wb_text("plan.write")).clicked() {
                let res = dispatch(Command::BuildBook {
                    dir: dir.trim().to_string(),
                    id: String::new(),
                    profile: profile.to_string(),
                    out_rel: "BUILD_BOOK.md".to_string(),
                    confirm: true,
                });
                if let Some(p) = res["written_path"].as_str() {
                    self.status_msg = Some(status_text("book_written", &[("path", p)]));
                } else if let Some(err) = res["error"].as_str() {
                    self.status_msg = Some(status_text("book_write_failed", &[("error", err)]));
                }
                self.book_json = Some(res);
            }
        });
        if let Some(msg) = &self.status_msg {
            ui.colored_label(egui::Color32::from_rgb(72, 206, 114), msg);
        }
        ui.add_space(6.0);

        if let Some(plan) = self.plan_json.clone() {
            if let Some(err) = plan["error"].as_str() {
                ui.colored_label(egui::Color32::from_rgb(220, 140, 70), err);
            } else {
                if plan["city_note"].is_string() {
                    ui.colored_label(
                        crate::skin_bridge::ink(ui.ctx()).warn,
                        wb_text("plan.no_city"),
                    );
                    ui.add_space(6.0);
                }
                if let Some(briefings) = plan["briefings_to_book"].as_array() {
                    if !briefings.is_empty() {
                        styled_card(ui, egui::Color32::from_rgb(230, 170, 48), |ui| {
                            ui.strong(wb_text("plan.briefings"));
                            for b in briefings {
                                if let Some(s) = b.as_str() {
                                    ui.label(format!("• {s}"));
                                }
                            }
                        });
                        ui.add_space(6.0);
                    }
                }
                if let Some(routes) = plan["routes"].as_array() {
                    ui.strong(wb_fmt(
                        "plan.routing",
                        &[("count", &routes.len().to_string())],
                    ));
                    egui::Grid::new("planner_routes_grid")
                        .striped(true)
                        .min_col_width(64.0)
                        .show(ui, |ui| {
                            ui.strong(wb_text("plan.col_assembly"));
                            ui.strong(wb_text("plan.col_part"));
                            ui.strong(wb_text("plan.col_qty"));
                            ui.strong(wb_text("plan.col_process"));
                            ui.strong(wb_text("plan.col_location"));
                            ui.end_row();
                            for r in routes.iter().take(40) {
                                ui.label(r["assembly"].as_str().unwrap_or("?"));
                                ui.label(r["part"].as_str().unwrap_or("?"));
                                ui.label(format!("{}", r["qty"].as_u64().unwrap_or(0)));
                                ui.monospace(r["process"].as_str().unwrap_or("?"));
                                let place = r["location"].as_str().unwrap_or("?");
                                if r["ask_first"] == true {
                                    ui.strong(wb_fmt("plan.ask_first", &[("place", place)]));
                                } else {
                                    ui.strong(place);
                                }
                                ui.end_row();
                            }
                        });
                }
            }
        }

        ui.add_space(8.0);
        if let Some(book) = self.book_json.clone() {
            if let Some(md) = book["markdown"].as_str() {
                styled_card(ui, egui::Color32::from_rgb(76, 130, 210), |ui| {
                    ui.strong(wb_text("plan.book_preview"));
                    egui::ScrollArea::vertical()
                        .id_salt("build_book_preview_scroll")
                        .max_height(260.0)
                        .show(ui, |ui| {
                            ui.monospace(md);
                        });
                });
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 2. CO2 Laser Workbench Panel (E12)
// ---------------------------------------------------------------------------

pub struct LaserWorkbenchState {
    pub show_laser_mode: bool,
    pub material_query: String,
    pub thickness_mm: f64,
    pub file_path: String,
    pub profile: String,
    pub material_report: Option<Value>,
    pub preflight_report: Option<Value>,
    pub job: crate::laser_job_panel::LaserJobPanel,
}

impl Default for LaserWorkbenchState {
    fn default() -> Self {
        Self {
            show_laser_mode: false,
            material_query: "4mm birch plywood".to_string(),
            thickness_mm: 4.0,
            file_path: String::new(),
            profile: "happylab_laser".to_string(),
            material_report: None,
            preflight_report: None,
            job: crate::laser_job_panel::LaserJobPanel::default(),
        }
    }
}

impl LaserWorkbenchState {
    pub fn ui(&mut self, ui: &mut egui::Ui, fallback_dxf: &str) {
        if self.file_path.is_empty() && !fallback_dxf.trim().is_empty() {
            self.file_path = fallback_dxf.trim().to_string();
        }
        ui.heading(wb_text("laser.title"));
        ui.small(wb_text("laser.intro"));
        ui.add_space(6.0);

        styled_card(ui, egui::Color32::from_rgb(90, 120, 170), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(wb_text("laser.material"));
                ui.add(egui::TextEdit::singleline(&mut self.material_query).desired_width(190.0));
                if ui.button(wb_text("laser.check")).clicked() {
                    self.material_report = Some(dispatch(Command::LaserMaterialCheck {
                        material: self.material_query.clone(),
                    }));
                }
                for quick in ["birch plywood", "cast acrylic", "PVC", "ABS", "FR4"] {
                    if ui.small_button(quick).clicked() {
                        self.material_query = quick.to_string();
                        self.material_report = Some(dispatch(Command::LaserMaterialCheck {
                            material: self.material_query.clone(),
                        }));
                    }
                }
            });

            if let Some(rep) = &self.material_report {
                ui.add_space(6.0);
                let safety = rep["safety"].as_str().unwrap_or("unknown");
                let (bg, badge) = match safety {
                    "allowed" => (egui::Color32::from_rgb(30, 130, 65), "laser.allowed"),
                    "forbidden" => (egui::Color32::from_rgb(190, 32, 32), "laser.forbidden"),
                    _ => (egui::Color32::from_rgb(185, 118, 16), "laser.unverified"),
                };
                ui.horizontal_wrapped(|ui| {
                    pill_badge(ui, bg, egui::Color32::WHITE, &wb_text(badge));
                    ui.strong(rep["canonical_name"].as_str().unwrap_or(""));
                    if let Some(k) = rep["typical_kerf_mm"].as_f64() {
                        ui.small(wb_fmt("laser.kerf", &[("kerf", &format!("{k:.2}"))]));
                    }
                });
                ui.label(rep["reason"].as_str().unwrap_or(""));
                ui.small(rep["notes"].as_str().unwrap_or(""));
            }
        });

        ui.add_space(8.0);
        styled_card(ui, egui::Color32::from_rgb(90, 120, 170), |ui| {
            ui.strong(wb_text("laser.preflight_title"));
            ui.horizontal_wrapped(|ui| {
                ui.label(wb_text("laser.file"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.file_path)
                        .desired_width(340.0)
                        .hint_text(wb_text("laser.file_hint")),
                );
                ui.label(wb_text("laser.thickness"));
                ui.add(
                    egui::DragValue::new(&mut self.thickness_mm)
                        .speed(0.5)
                        .range(0.2..=25.0),
                );
                if ui.button(wb_text("laser.run")).clicked() {
                    self.preflight_report = Some(dispatch(Command::LaserPreflight {
                        file: self.file_path.clone(),
                        material: self.material_query.clone(),
                        thickness_mm: self.thickness_mm,
                        profile: self.profile.clone(),
                    }));
                }
            });

            if let Some(pre) = &self.preflight_report {
                ui.add_space(6.0);
                if let Some(err) = pre["error"].as_str() {
                    ui.colored_label(egui::Color32::from_rgb(220, 75, 75), err);
                } else {
                    let ok = pre["ok"].as_bool().unwrap_or(false);
                    let (bg, lbl) = if ok {
                        (egui::Color32::from_rgb(30, 130, 65), "laser.pass")
                    } else {
                        (egui::Color32::from_rgb(190, 32, 32), "laser.blocked")
                    };
                    ui.horizontal_wrapped(|ui| {
                        pill_badge(ui, bg, egui::Color32::WHITE, &wb_text(lbl));
                        ui.small(pre["machine"].as_str().unwrap_or(""));
                    });
                    if let Some(errs) = pre["errors"].as_array() {
                        for e in errs {
                            if let Some(s) = e.as_str() {
                                ui.colored_label(
                                    egui::Color32::from_rgb(230, 80, 80),
                                    format!("• {s}"),
                                );
                            }
                        }
                    }
                    if let Some(card) = pre["job_card_markdown"].as_str() {
                        ui.add_space(4.0);
                        egui::ScrollArea::vertical()
                            .id_salt("laser_job_card_scroll")
                            .max_height(220.0)
                            .show(ui, |ui| {
                                ui.monospace(card);
                            });
                    }
                }
            }
        });
        let material = self.material_query.clone();
        self.job
            .ui(ui, &mut self.file_path, &material, self.thickness_mm);
    }
}

// ---------------------------------------------------------------------------
// 3. Dashboard Studio Panels: E14 Onboarding Probe & E16 Agentic Workflows
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct StudioHomePanelsState {
    pub probe: Option<Value>,
    pub workflows: Option<Value>,
    pub selected_plan: Option<Value>,
}

impl StudioHomePanelsState {
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        styled_card(ui, egui::Color32::from_rgb(64, 128, 210), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(wb_text("studio.title"));
                if ui.small_button(wb_text("studio.probe")).clicked() {
                    self.probe = Some(dispatch(Command::OnboardingProbe));
                }
                if ui.small_button(wb_text("studio.load")).clicked() {
                    self.workflows = Some(dispatch(Command::WorkflowsList));
                }
            });

            if let Some(probe) = &self.probe {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(tools) = probe["tools"].as_array() {
                        for t in tools {
                            let name = t["name"].as_str().unwrap_or("?");
                            let avail = t["available"].as_bool().unwrap_or(false);
                            let hint = t["install_hint"].as_str().unwrap_or("");
                            let (bg, fg) = if avail {
                                (egui::Color32::from_rgb(28, 124, 64), egui::Color32::WHITE)
                            } else {
                                (egui::Color32::from_rgb(76, 84, 98), egui::Color32::WHITE)
                            };
                            let resp = ui.scope(|ui| pill_badge(ui, bg, fg, name)).response;
                            if !hint.is_empty() {
                                resp.on_hover_text(hint);
                            }
                        }
                    }
                });
                let llm_p = probe["llm_provider"].as_str().unwrap_or("ollama");
                let llm_ok = probe["llm_model_set"].as_bool().unwrap_or(false);
                let model = wb_text(if llm_ok {
                    "studio.model_set"
                } else {
                    "studio.model_none"
                });
                let ports = probe["serial_ports_count"].as_u64().unwrap_or(0);
                ui.small(wb_fmt(
                    "studio.llm",
                    &[
                        ("provider", llm_p),
                        ("model", &model),
                        ("ports", &ports.to_string()),
                    ],
                ));
            }

            if let Some(wfs) = self.workflows.clone() {
                if let Some(list) = wfs["workflows"].as_array() {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for w in list {
                            let id = w["id"].as_str().unwrap_or("");
                            let title = w["title"].as_str().unwrap_or(id);
                            let steps = w["step_count"].as_u64().unwrap_or(0);
                            let label = wb_fmt(
                                "studio.workflow_button",
                                &[("title", title), ("steps", &steps.to_string())],
                            );
                            if ui.button(label).clicked() {
                                self.selected_plan = Some(dispatch(Command::WorkflowPlan {
                                    id: id.to_string(),
                                    dir: String::new(),
                                }));
                            }
                        }
                    });
                }
            }

            if let Some(plan) = &self.selected_plan {
                if let Some(wf) = plan.get("workflow") {
                    ui.add_space(6.0);
                    let fallback = wb_text("studio.plan_fallback");
                    ui.strong(wf["title"].as_str().unwrap_or(&fallback));
                    if let Some(steps) = wf["steps"].as_array() {
                        for s in steps {
                            let n = s["step"].as_u64().unwrap_or(0);
                            let tool = s["tool"].as_str().unwrap_or("?");
                            let desc = s["description"].as_str().unwrap_or("");
                            let confirm = s["requires_confirm"].as_bool().unwrap_or(false);
                            ui.horizontal_wrapped(|ui| {
                                ui.monospace(format!("{n}. {tool}"));
                                if confirm {
                                    pill_badge(
                                        ui,
                                        egui::Color32::from_rgb(190, 108, 18),
                                        egui::Color32::WHITE,
                                        &wb_text("studio.confirm_gate"),
                                    );
                                }
                                ui.small(desc);
                            });
                        }
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_core::i18n::{t, Lang};
    use serde_json::json;

    /// Row ids the panels build at run time or pass through a variable.
    const INDIRECT: [&str; 13] = [
        "kanban.backlog",
        "kanban.in_progress",
        "kanban.blocked_or_stale",
        "kanban.done",
        "tier.apartment",
        "tier.home_den",
        "tier.makerspace_commuter",
        "tier.full_lab",
        "laser.allowed",
        "laser.forbidden",
        "laser.unverified",
        "laser.pass",
        "laser.blocked",
    ];

    /// Every panel text id this file asks for has an English and a German catalog row.
    #[test]
    fn every_panel_text_has_catalog_rows() {
        // The calls are written split in two here so this test does not find itself.
        let needles = [["wb_text", "("].concat(), ["wb_fmt", "("].concat()];
        let source = include_str!("workbench_panels.rs");
        let mut ids: Vec<&str> = needles
            .iter()
            .flat_map(|needle| source.split(needle.as_str()).skip(1))
            .filter_map(|rest| rest.trim_start().strip_prefix('"'))
            .filter_map(|rest| rest.split('"').next())
            .chain(INDIRECT)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        assert!(ids.len() >= 50, "found only {} panel text ids", ids.len());
        for id in ids {
            let key = format!("wb.{id}");
            assert_ne!(t(Lang::En, &key), key, "no en row {key}");
            assert_ne!(t(Lang::De, &key), key, "no de row {key}");
        }
        assert_eq!(t(Lang::De, "wb.kanban.empty"), "Leer");
    }

    fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_string()),
            egui::Shape::Vec(list) => list.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }

    /// Every text the panels draw when they hold results, in one language.
    fn panel_texts(lang: Lang) -> Vec<String> {
        makercraft_core::i18n::set_active(lang);
        let ctx = egui::Context::default();
        let mut build = BuildWorkbenchState {
            kanban_json: Some(json!({
                "backlog": [{
                    "title": "Frame", "assembly_id": "frame", "total_pieces": 4,
                    "passing_gates": 1, "total_gates": 3, "next_action": "cut"
                }],
                "in_progress": [], "blocked_or_stale": [], "done": []
            })),
            plan_json: Some(json!({
                "briefings_to_book": ["Laser"],
                "routes": [{
                    "assembly": "frame", "part": "plate", "qty": 2,
                    "process": "laser", "location": "Happylab"
                }]
            })),
            book_json: Some(json!({ "markdown": "# Book" })),
            ..BuildWorkbenchState::default()
        };
        let mut laser = LaserWorkbenchState {
            material_report: Some(json!({
                "safety": "forbidden", "canonical_name": "PVC", "typical_kerf_mm": 0.2,
                "reason": "chlorine", "notes": ""
            })),
            preflight_report: Some(json!({ "ok": false, "machine": "Trotec", "errors": [] })),
            ..LaserWorkbenchState::default()
        };
        let mut studio = StudioHomePanelsState {
            probe: Some(json!({
                "tools": [], "llm_provider": "ollama", "llm_model_set": false,
                "serial_ports_count": 2
            })),
            workflows: Some(json!({
                "workflows": [{ "id": "a", "title": "Print", "step_count": 3 }]
            })),
            selected_plan: Some(json!({
                "workflow": { "steps": [{
                    "step": 1, "tool": "slice", "description": "", "requires_confirm": true
                }] }
            })),
        };
        let mut texts = Vec::new();
        // Two frames: the first one only measures.
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1600.0, 6000.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                build.ui_subview_tabs(ui, "", "");
                build.ui_kanban(ui, "", "");
                build.ui_plan_and_book(ui, "", "");
                laser.ui(ui, "");
                studio.ui(ui);
            });
            // Nothing paints here, so the font texture is not uploaded anywhere.
            output.textures_delta.clear();
            texts.clear();
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut texts);
            }
        }
        texts
    }

    // One test for both languages: the active language is process-wide.
    #[test]
    fn panels_are_drawn_from_the_catalog_in_english_and_german() {
        let _lang = crate::LANG_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let de = panel_texts(Lang::De);
        let en = panel_texts(Lang::En);
        let has = |texts: &[String], want: &str| texts.iter().any(|t| t == want);
        for want in [
            "Kanban-Board (E15)",
            "Bau-Kanban mit Gate-Sperre",
            "In Arbeit",
            "Leer",
            "id: frame  |  4 Stk.  |  Gates 1/3",
            "Ausstattungsstufe:",
            "Hobbyraum",
            "BUILD_BOOK.md schreiben (bestätigen)",
            "Zuerst zu buchende Einweisungen",
            "Teile-Routing (1 Zeilen)",
            "Baugruppe",
            "Bauheft-Vorschau (Markdown)",
            "Material prüfen",
            "VERBOTEN - NICHT SCHNEIDEN",
            "Typische Schnittfuge: ~0.20 mm",
            "Dicke (mm):",
            "VORPRÜFUNG BLOCKIERT",
            "Host-Werkzeuge prüfen",
            "LLM: ollama (kein Modell gewählt) | Serielle Ports: 2 | App ohne LLM voll nutzbar",
            "Print (3 Schritte)",
            "Workflow-Plan",
            "BESTÄTIGUNGS-GATE",
        ] {
            assert!(has(&de, want), "German panels lack \"{want}\": {de:?}");
        }
        for want in [
            "Gate-Locked Build Kanban",
            "id: frame  |  4 pcs  |  gates 1/3",
            "Part Routing (1 lines)",
            "FORBIDDEN - DO NOT CUT",
            "PREFLIGHT BLOCKED",
            "Print (3 steps)",
            "CONFIRM GATE",
        ] {
            assert!(has(&en, want), "English panels lack \"{want}\": {en:?}");
        }
    }
}
