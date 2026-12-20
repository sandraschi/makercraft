//! Multi-discipline Project Workspace, Interactive BOM / Cut-List Tracker,
//! and Batch STL Auditor UI tab (`BenchTab::Project`).

use crate::gates_panel::GatesPanelState;
use crate::project_picker::ProjectPicker;
use crate::workbench_panels::{BuildWorkbenchState, ProjectSubView};
use eframe::egui;
use makercraft_core::project::{inspect_project, ProjectReport};
use makercraft_core::FilamentMaterial;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BomStatus {
    Todo,
    Ordered,
    Ready,
    Done,
}

impl BomStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Todo => "Todo",
            Self::Ordered => "Ordered",
            Self::Ready => "In Stock / Cut",
            Self::Done => "Done / Tested",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::Todo => Self::Ordered,
            Self::Ordered => Self::Ready,
            Self::Ready => Self::Done,
            Self::Done => Self::Todo,
        }
    }
}

pub struct ProjectTabState {
    pub dir_input: String,
    pub printer_profile: String,
    pub material: FilamentMaterial,
    pub kind_filter: String,
    pub report: Option<ProjectReport>,
    pub error: Option<String>,
    pub bom_status: HashMap<String, BomStatus>,
    pub pending_stl_preview: Option<String>,
    pub gates_panel: GatesPanelState,
    pub workbench: BuildWorkbenchState,
    pub picker: ProjectPicker,
}

impl Default for ProjectTabState {
    fn default() -> Self {
        let picker = ProjectPicker::default();
        let default_dir = if let Some(recent) = picker.latest_existing() {
            recent
        } else if Path::new(r"d:\Dev\repos\organcraft\hardware\pedalboard").is_dir() {
            r"d:\Dev\repos\organcraft\hardware\pedalboard".to_string()
        } else {
            String::new()
        };
        Self {
            dir_input: default_dir,
            printer_profile: "printer".to_string(),
            material: FilamentMaterial::Petg,
            kind_filter: "all".to_string(),
            report: None,
            error: None,
            bom_status: HashMap::new(),
            pending_stl_preview: None,
            gates_panel: GatesPanelState::default(),
            workbench: BuildWorkbenchState::default(),
            picker,
        }
    }
}

impl ProjectTabState {
    pub fn scan(&mut self) {
        let trimmed = self.dir_input.trim();
        if trimmed.is_empty() {
            self.error = Some("Enter a hardware project folder path first.".to_string());
            return;
        }
        match inspect_project(Path::new(trimmed), &self.printer_profile, self.material) {
            Ok(rep) => {
                self.error = None;
                self.report = Some(rep);
                self.picker.remember(trimmed);
            }
            Err(e) => {
                self.error = Some(e.to_string());
                self.report = None;
            }
        }
        self.gates_panel.refresh(trimmed);
        self.workbench.refresh_all(trimmed, &self.printer_profile);
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .id_salt("project_tab_scroll")
            .show(ui, |ui| {
                ui.heading("Project Workspace, BOM & Batch STL Auditor");
                ui.small("Load any multi-discipline hardware folder (cut_list CSV, stl/, drawings/, firmware/) to audit print mass, bed fit, watertightness, and build progress.");
                ui.add_space(6.0);

                ui.horizontal_wrapped(|ui| {
                    ui.label("Project:");
                    let current = self.dir_input.clone();
                    if let Some(dir) = self.picker.ui(ui, &current) {
                        self.dir_input = dir;
                        self.scan();
                    }
                });

                ui.horizontal_wrapped(|ui| {
                    ui.label("Project folder:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.dir_input)
                            .desired_width(360.0)
                            .hint_text(r"d:\Dev\repos\organcraft\hardware\pedalboard"),
                    );
                    if ui.button("Scan Project").clicked() {
                        self.scan();
                    }
                    if Path::new(r"d:\Dev\repos\organcraft\hardware\pedalboard").is_dir()
                        && ui.small_button("Load OrganCraft Pedalboard").clicked()
                    {
                        self.dir_input =
                            r"d:\Dev\repos\organcraft\hardware\pedalboard".to_string();
                        self.scan();
                    }
                });

                ui.horizontal_wrapped(|ui| {
                    ui.label("Printer profile:");
                    for (id, lbl) in [
                        ("printer", "Ender-3 (220)"),
                        ("prusa-mk4s", "Prusa MK4S (250)"),
                        ("prusa-xl", "Prusa XL (360)"),
                        ("bambu", "Bambu X1C (256)"),
                        ("voron", "Voron 2.4 (350)"),
                    ] {
                        if ui
                            .selectable_label(self.printer_profile == id, lbl)
                            .clicked()
                        {
                            self.printer_profile = id.to_string();
                            if self.report.is_some() {
                                self.scan();
                            }
                        }
                    }
                    ui.separator();
                    ui.label("Material:");
                    for mat in FilamentMaterial::ALL {
                        let short = match mat {
                            FilamentMaterial::Pla => "PLA",
                            FilamentMaterial::Petg => "PETG",
                            FilamentMaterial::AbsAsa => "ABS/ASA",
                            FilamentMaterial::Tpu95a => "TPU",
                        };
                        if ui.selectable_label(self.material == *mat, short).clicked() {
                            self.material = *mat;
                            if self.report.is_some() {
                                self.scan();
                            }
                        }
                    }
                });

                let dir_snapshot = self.dir_input.clone();
                let profile_snapshot = self.printer_profile.clone();
                ui.add_space(4.0);
                self.workbench
                    .ui_subview_tabs(ui, &dir_snapshot, &profile_snapshot);

                match self.workbench.sub_view {
                    ProjectSubView::KanbanBoard => {
                        self.workbench
                            .ui_kanban(ui, &dir_snapshot, &profile_snapshot);
                        return;
                    }
                    ProjectSubView::PlanAndBook => {
                        self.workbench
                            .ui_plan_and_book(ui, &dir_snapshot, &profile_snapshot);
                        return;
                    }
                    ProjectSubView::OverviewAndGates => {}
                }

                if let Some(err) = &self.error {
                    ui.add_space(4.0);
                    ui.colored_label(egui::Color32::from_rgb(220, 70, 70), err);
                }

                let Some(rep) = self.report.clone() else {
                    ui.add_space(10.0);
                    ui.label("Click 'Scan Project' to inspect BOM CSVs, STL meshes, 2D drawings, and firmware.");
                    return;
                };

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.group(|ui| {
                        ui.strong(&rep.name);
                        ui.small(format!("BOM rows: {}", rep.bom_items.len()));
                        ui.small(format!("Drawings: {} | Docs: {}", rep.drawings.len(), rep.docs.len()));
                        if let Some(fw) = &rep.firmware_detected {
                            ui.small(format!("Firmware: {fw}"));
                        }
                    });
                    ui.group(|ui| {
                        ui.strong("Batch 3D Print Summary");
                        ui.small(format!(
                            "{} STL files -> {} total parts",
                            rep.total_stl_files, rep.total_printed_parts
                        ));
                        ui.small(format!(
                            "Est. mass: {:.1} g (~{:.2} EUR) | Solid vol: {:.1} cm3",
                            rep.total_est_mass_g, rep.total_est_cost_eur, rep.total_volume_cm3
                        ));
                        let wt = if rep.all_watertight {
                            "ALL WATERTIGHT"
                        } else {
                            "CHECK NON-MANIFOLD"
                        };
                        let fit = if rep.all_fit_bed {
                            "ALL FIT BED"
                        } else {
                            "OVERSIZED PART"
                        };
                        ui.small(format!("Mesh: {wt} | Bed: {fit} ({})", rep.printer_profile));
                    });
                });

                let dir_snapshot = self.dir_input.clone();
                let profile_snapshot = self.printer_profile.clone();
                self.gates_panel.ui(ui, &dir_snapshot, &profile_snapshot);

                if !rep.stl_audits.is_empty() {
                    ui.add_space(8.0);
                    ui.strong("Batch STL Audit");
                    egui::Grid::new("project_stl_grid")
                        .striped(true)
                        .min_col_width(50.0)
                        .show(ui, |ui| {
                            ui.strong("STL");
                            ui.strong("Qty");
                            ui.strong("Size (mm)");
                            ui.strong("Mass Total");
                            ui.strong("Manifold");
                            ui.strong("Bed Fit");
                            ui.strong("3D");
                            ui.end_row();

                            for a in &rep.stl_audits {
                                ui.monospace(&a.file_name);
                                ui.label(format!("{}", a.qty));
                                ui.label(format!(
                                    "{:.1}x{:.1}x{:.1}",
                                    a.size_mm[0], a.size_mm[1], a.size_mm[2]
                                ));
                                ui.label(format!("{:.1} g", a.est_mass_g_total));
                                ui.label(a.topology.summary()).on_hover_text(
                                    "Edges checked after welding vertices to 0.001 mm. \
                                     Open edges are holes; non-manifold edges are shared by more \
                                     than two triangles. Slivers are zero-area triangles: \
                                     counted, but slicers drop them, so they do not open a part.",
                                );
                                ui.label(&a.fit_note);
                                if ui.small_button("View 3D").clicked() {
                                    self.pending_stl_preview = Some(a.path.clone());
                                }
                                ui.end_row();
                            }
                        });
                }

                if !rep.bom_items.is_empty() {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.strong("BOM / Cut-List Tracker");
                        for f in ["all", "wood", "steel", "printed", "buy"] {
                            ui.selectable_value(&mut self.kind_filter, f.to_string(), f);
                        }
                    });
                    egui::Grid::new("project_bom_grid")
                        .striped(true)
                        .min_col_width(55.0)
                        .show(ui, |ui| {
                            ui.strong("Status");
                            ui.strong("Kind");
                            ui.strong("Part");
                            ui.strong("Qty");
                            ui.strong("Size");
                            ui.strong("Where");
                            ui.strong("Notes");
                            ui.end_row();

                            for item in &rep.bom_items {
                                if self.kind_filter != "all"
                                    && !item.kind.eq_ignore_ascii_case(&self.kind_filter)
                                {
                                    continue;
                                }
                                let key = format!("{}:{}", item.kind, item.part);
                                let st = *self.bom_status.get(&key).unwrap_or(&BomStatus::Todo);
                                if ui.small_button(st.label()).clicked() {
                                    self.bom_status.insert(key, st.next());
                                }
                                ui.label(&item.kind);
                                ui.label(&item.part);
                                ui.label(format!("{}", item.qty));
                                ui.label(&item.size_mm);
                                ui.small(&item.suggested_location);
                                ui.small(&item.notes);
                                ui.end_row();
                            }
                        });
                }
            });
    }
}
