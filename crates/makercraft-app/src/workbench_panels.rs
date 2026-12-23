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
            city_id: "vienna".to_string(),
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
                (ProjectSubView::OverviewAndGates, "Overview, Gates & BOM"),
                (ProjectSubView::KanbanBoard, "Kanban Board (E15)"),
                (
                    ProjectSubView::PlanAndBook,
                    "Makerspace Plan & Book (E9/E11)",
                ),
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
            ui.heading("Gate-Locked Build Kanban");
            if ui.button("Refresh Board").clicked() {
                self.refresh_all(dir, profile);
            }
            pill_badge(
                ui,
                egui::Color32::from_rgb(35, 78, 130),
                egui::Color32::WHITE,
                "Cards move by gate result only",
            );
        });
        ui.add_space(6.0);

        let Some(board) = self.kanban_json.clone() else {
            ui.label("Scan a project folder with a build.toml pack to populate the Kanban board.");
            return;
        };
        if let Some(err) = board["error"].as_str() {
            ui.colored_label(egui::Color32::from_rgb(220, 140, 70), err);
            return;
        }

        let cols = [
            ("Backlog", "backlog", egui::Color32::from_rgb(120, 132, 150)),
            (
                "In Progress",
                "in_progress",
                egui::Color32::from_rgb(56, 139, 253),
            ),
            (
                "Blocked / Stale",
                "blocked_or_stale",
                egui::Color32::from_rgb(220, 82, 82),
            ),
            (
                "Done (All Gates Pass)",
                "done",
                egui::Color32::from_rgb(52, 178, 98),
            ),
        ];

        ui.columns(4, |columns| {
            for (idx, (title, key, accent)) in cols.iter().enumerate() {
                let col_ui = &mut columns[idx];
                let cards = board[*key].as_array().cloned().unwrap_or_default();
                col_ui.horizontal(|ui| {
                    ui.strong(*title);
                    pill_badge(
                        ui,
                        *accent,
                        egui::Color32::WHITE,
                        &format!("{}", cards.len()),
                    );
                });
                col_ui.add_space(4.0);
                if cards.is_empty() {
                    col_ui.weak("Empty");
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
                        ui.small(format!(
                            "id: {c_id}  |  {pieces} pcs  |  gates {pass}/{total}"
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
        ui.heading("City-Pack Capability Planner (E9) & Build Book (E11)");
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("City pack:");
            ui.add(egui::TextEdit::singleline(&mut self.city_id).desired_width(110.0));
            ui.label("Gear tier:");
            for (id, lbl) in [
                ("apartment", "Apartment"),
                ("home_den", "Home Den"),
                ("makerspace_commuter", "Commuter"),
                ("full_lab", "Full Lab"),
            ] {
                ui.selectable_value(&mut self.gear_tier, id.to_string(), lbl);
            }
            if ui.button("Plan & Preview Book").clicked() {
                self.refresh_all(dir, profile);
            }
            if ui.button("Write BUILD_BOOK.md (Confirm)").clicked() {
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
                if let Some(briefings) = plan["briefings_to_book"].as_array() {
                    if !briefings.is_empty() {
                        styled_card(ui, egui::Color32::from_rgb(230, 170, 48), |ui| {
                            ui.strong("Briefings to Book First");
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
                    ui.strong(format!("Part Routing ({} lines)", routes.len()));
                    egui::Grid::new("planner_routes_grid")
                        .striped(true)
                        .min_col_width(64.0)
                        .show(ui, |ui| {
                            ui.strong("Assembly");
                            ui.strong("Part");
                            ui.strong("Qty");
                            ui.strong("Process");
                            ui.strong("Location");
                            ui.end_row();
                            for r in routes.iter().take(40) {
                                ui.label(r["assembly"].as_str().unwrap_or("?"));
                                ui.label(r["part"].as_str().unwrap_or("?"));
                                ui.label(format!("{}", r["qty"].as_u64().unwrap_or(0)));
                                ui.monospace(r["process"].as_str().unwrap_or("?"));
                                ui.strong(r["location"].as_str().unwrap_or("?"));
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
                    ui.strong("Build Book Preview (Markdown)");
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
        }
    }
}

impl LaserWorkbenchState {
    pub fn ui(&mut self, ui: &mut egui::Ui, fallback_dxf: &str) {
        if self.file_path.is_empty() && !fallback_dxf.trim().is_empty() {
            self.file_path = fallback_dxf.trim().to_string();
        }
        ui.heading("CO2 Laser Safety & Makerspace Job Card Workbench (E12)");
        ui.small("Hard material allow/deny gate (refuses PVC, vinyl, ABS, polycarbonate, FR4, PTFE) + DXF/SVG preflight.");
        ui.add_space(6.0);

        styled_card(ui, egui::Color32::from_rgb(90, 120, 170), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Material:");
                ui.add(egui::TextEdit::singleline(&mut self.material_query).desired_width(190.0));
                if ui.button("Check Material").clicked() {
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
                    "allowed" => (egui::Color32::from_rgb(30, 130, 65), "ALLOWED"),
                    "forbidden" => (
                        egui::Color32::from_rgb(190, 32, 32),
                        "FORBIDDEN - DO NOT CUT",
                    ),
                    _ => (egui::Color32::from_rgb(185, 118, 16), "UNVERIFIED"),
                };
                ui.horizontal_wrapped(|ui| {
                    pill_badge(ui, bg, egui::Color32::WHITE, badge);
                    ui.strong(rep["canonical_name"].as_str().unwrap_or(""));
                    if let Some(k) = rep["typical_kerf_mm"].as_f64() {
                        ui.small(format!("Typical kerf: ~{k:.2} mm"));
                    }
                });
                ui.label(rep["reason"].as_str().unwrap_or(""));
                ui.small(rep["notes"].as_str().unwrap_or(""));
            }
        });

        ui.add_space(8.0);
        styled_card(ui, egui::Color32::from_rgb(90, 120, 170), |ui| {
            ui.strong("DXF / SVG Laser Preflight & Job Card");
            ui.horizontal_wrapped(|ui| {
                ui.label("File:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.file_path)
                        .desired_width(340.0)
                        .hint_text("path/to/drawing.dxf or box.svg"),
                );
                ui.label("Thickness (mm):");
                ui.add(
                    egui::DragValue::new(&mut self.thickness_mm)
                        .speed(0.5)
                        .range(0.2..=25.0),
                );
                if ui.button("Run Laser Preflight").clicked() {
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
                        (egui::Color32::from_rgb(30, 130, 65), "PREFLIGHT PASS")
                    } else {
                        (egui::Color32::from_rgb(190, 32, 32), "PREFLIGHT BLOCKED")
                    };
                    ui.horizontal_wrapped(|ui| {
                        pill_badge(ui, bg, egui::Color32::WHITE, lbl);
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
                ui.strong("Host Tool Readiness (E14) & Agentic Workflows (E16)");
                if ui.small_button("Probe Host Tools").clicked() {
                    self.probe = Some(dispatch(Command::OnboardingProbe));
                }
                if ui.small_button("Load Workflows").clicked() {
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
                ui.small(format!(
                    "LLM: {llm_p} ({}) | Serial ports: {} | App fully usable without LLM",
                    if llm_ok {
                        "model configured"
                    } else {
                        "no model selected"
                    },
                    probe["serial_ports_count"].as_u64().unwrap_or(0)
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
                            if ui.button(format!("{title} ({steps} steps)")).clicked() {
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
                    ui.strong(wf["title"].as_str().unwrap_or("Workflow Plan"));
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
                                        "CONFIRM GATE",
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
