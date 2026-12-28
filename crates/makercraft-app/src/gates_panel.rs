//! Build Gates Dashboard panel (E1) embedded inside the Project Workspace tab.
//!
//! Strictly honors L1: all gate reads and runs go through [`makercraft_core::dispatch`]
//! (`Command::BuildGates` and `Command::GateRun`).

use crate::limits_panel::LimitsPanelState;
use crate::workbench_panels::{pill_badge, styled_card};
use eframe::egui;
use makercraft_core::{dispatch, Command};
use serde_json::Value;

const GATE_COLUMNS: [&str; 7] = [
    "geometry_ready",
    "printable",
    "sliced",
    "toolpath_safe",
    "fabricated",
    "fits",
    "bring_up",
];

#[derive(Default)]
pub struct GatesPanelState {
    pub report: Option<Value>,
    pub last_run_msg: Option<String>,
    pub error: Option<String>,
    limits: LimitsPanelState,
}

impl GatesPanelState {
    pub fn refresh(&mut self, project_dir: &str) {
        let trimmed = project_dir.trim();
        if trimmed.is_empty() {
            self.report = None;
            self.error = None;
            return;
        }
        let out = dispatch(Command::BuildGates {
            dir: trimmed.to_string(),
            id: String::new(),
        });
        if let Some(err) = out["error"].as_str() {
            self.error = Some(err.to_string());
            self.report = None;
        } else {
            self.error = None;
            self.report = Some(out);
        }
    }

    fn run_gate(&mut self, project_dir: &str, assembly: &str, gate: &str, profile: &str) {
        let out = dispatch(Command::GateRun {
            dir: project_dir.trim().to_string(),
            id: String::new(),
            assembly: assembly.to_string(),
            gate: gate.to_string(),
            profile: profile.to_string(),
        });
        if let Some(err) = out["error"].as_str() {
            self.error = Some(format!("{assembly}/{gate}: {err}"));
        } else {
            let outcome = out["outcome"].as_str().unwrap_or("unknown");
            let seq = out["seq"].as_u64().unwrap_or(0);
            self.error = None;
            self.last_run_msg = Some(format!("{assembly} / {gate} -> {outcome} (seq #{seq})"));
            self.refresh(project_dir);
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, project_dir: &str, printer_profile: &str) {
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.strong("Build Gates Dashboard (E1)");
            if ui.small_button("Refresh Gates").clicked() {
                self.refresh(project_dir);
            }
            if let Some(rep) = &self.report {
                if let Some(id) = rep["id"].as_str() {
                    ui.small(format!("build: {id}"));
                }
            }
        });

        let pal = crate::skin_bridge::palette(ui.ctx());
        let ink = crate::skin_bridge::ink(ui.ctx());
        if let Some(msg) = &self.last_run_msg {
            ui.colored_label(ink.ok, msg);
        }
        if let Some(err) = &self.error {
            ui.colored_label(ink.warn, err);
        }

        let Some(rep) = self.report.clone() else {
            ui.small("No build.toml pack loaded for this folder yet (click Refresh Gates if the folder holds a build pack).");
            return;
        };

        let Some(assemblies) = rep["assemblies"].as_array() else {
            return;
        };

        let mut pending_run: Option<(String, String)> = None;

        styled_card(ui, pal.accent_a, |ui| {
            egui::Grid::new("project_gates_grid")
                .striped(true)
                .min_col_width(78.0)
                .show(ui, |ui| {
                    ui.strong("Assembly");
                    for col in GATE_COLUMNS {
                        ui.strong(short_gate_label(col));
                    }
                    ui.end_row();

                    for asm in assemblies {
                        let asm_id = assembly_id(asm);
                        let title = asm["title"].as_str().unwrap_or(asm_id);
                        ui.strong(title).on_hover_text(format!("id: {asm_id}"));

                        let gates = asm["gates"].as_array();
                        for col in GATE_COLUMNS {
                            let entry = gates.and_then(|list| {
                                list.iter().find(|g| g["gate"].as_str() == Some(col))
                            });
                            if let Some(g) = entry {
                                let state = g["state"].as_str().unwrap_or("unrun");
                                let (bg, badge) = state_badge(ui.ctx(), state);
                                let tooltip = build_gate_tooltip(g);
                                ui.horizontal(|ui| {
                                    ui.scope(|ui| {
                                        pill_badge(ui, bg, crate::skin_bridge::on_color(bg), badge);
                                    })
                                    .response
                                    .on_hover_text(&tooltip);
                                    if is_runnable(col)
                                        && ui
                                            .small_button("Run")
                                            .on_hover_text(format!(
                                                "Run {col} on {asm_id} (profile: {printer_profile})"
                                            ))
                                            .clicked()
                                    {
                                        pending_run = Some((asm_id.to_string(), col.to_string()));
                                    }
                                });
                            } else {
                                ui.weak("-");
                            }
                        }
                        ui.end_row();
                    }
                });
        });

        if let Some((asm_id, gate)) = pending_run {
            let prof = if matches!(gate.as_str(), "printable" | "sliced") {
                printer_profile
            } else {
                ""
            };
            self.run_gate(project_dir, &asm_id, &gate, prof);
        }
        if self.limits.ui(ui, project_dir, &rep["limits"]) {
            self.refresh(project_dir);
        }
    }
}

fn assembly_id(assembly: &Value) -> &str {
    assembly["id"].as_str().unwrap_or("?")
}

fn short_gate_label(gate: &str) -> &'static str {
    match gate {
        "geometry_ready" => "Geometry",
        "printable" => "Printable",
        "sliced" => "Sliced",
        "toolpath_safe" => "Toolpath",
        "fabricated" => "Fabricated",
        "fits" => "Fits",
        "bring_up" => "Bring-Up",
        _ => "Gate",
    }
}

fn is_runnable(gate: &str) -> bool {
    matches!(
        gate,
        "geometry_ready" | "printable" | "sliced" | "toolpath_safe" | "fits" | "bring_up"
    )
}

fn state_badge(ctx: &egui::Context, state: &str) -> (egui::Color32, &'static str) {
    let pal = crate::skin_bridge::palette(ctx);
    let ink = crate::skin_bridge::ink(ctx);
    match state {
        "pass" => (ink.ok, "PASS"),
        "stale" => (ink.warn, "STALE"),
        "fail" => (ink.danger, "FAIL"),
        "inconclusive" => (pal.accent_a, "INCONC"),
        _ => (pal.text_secondary, "UNRUN"),
    }
}

fn build_gate_tooltip(g: &Value) -> String {
    let mut lines = Vec::new();
    let gate = g["gate"].as_str().unwrap_or("?");
    let state = g["state"].as_str().unwrap_or("unrun");
    lines.push(format!("{gate}: {state}"));
    if let Some(why) = g["reason"].as_str().filter(|s| !s.is_empty()) {
        lines.push(why.to_string());
    }
    if let Some(last) = g.get("last").filter(|v| !v.is_null()) {
        if let Some(checker) = last["checker"].as_str() {
            lines.push(format!("checker: {checker}"));
        }
        if let Some(at) = last["at"].as_str() {
            lines.push(format!("at: {at}"));
        }
        if let Some(details) = last["detail"].as_array() {
            for d in details.iter().take(6) {
                if let Some(s) = d.as_str() {
                    lines.push(format!("  {s}"));
                }
            }
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names the panel reads have to be the names the report has.
    #[test]
    fn a_gate_run_from_the_panel_reaches_the_assembly_of_the_report() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("makercraft-panel-{}", std::process::id()));
        let dir = root.join("lamp");
        std::fs::create_dir_all(dir.join("assemblies")).map_err(|e| e.to_string())?;
        for (file, text) in [
            (
                "pack.toml",
                "kind = \"build\"\nid = \"lamp\"\ntitle = \"lamp\"\nversion = \"0.1.0\"\n",
            ),
            (
                "build.toml",
                "status = \"design\"\nassemblies = [\"head\"]\n\n[limits]\nmax_weight_g = 300\n",
            ),
            (
                "assemblies/head.toml",
                "[[part]]\nname = \"shade\"\nqty = 1\nprocess = \"print\"\nsource = \"shade.stl\"\n",
            ),
            ("shade.stl", "solid nothing\nendsolid nothing\n"),
        ] {
            std::fs::write(dir.join(file), text).map_err(|e| e.to_string())?;
        }
        let project = dir.display().to_string();
        let mut panel = GatesPanelState::default();
        panel.refresh(&project);
        let report = panel.report.clone().ok_or("no report")?;
        let id = assembly_id(&report["assemblies"][0]).to_string();
        assert_eq!(id, "head");
        assert_eq!(report["limits"]["limits"][0]["limit"], "max_weight_g");
        panel.run_gate(&project, &id, "geometry_ready", "");
        assert_eq!(panel.error, None);
        let report = panel.report.clone().ok_or("no report after the run")?;
        let gate = &report["assemblies"][0]["gates"][0];
        assert_eq!(gate["state"], "fail");
        assert!(build_gate_tooltip(gate).contains("shade.stl"));
        std::fs::remove_dir_all(&root).map_err(|e| e.to_string())
    }
}
