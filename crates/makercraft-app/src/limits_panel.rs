//! The limits of a build below its gates (E15): target, measurement and state of each, with
//! fields to record what was measured on the finished thing (`Command::BuildLimits`).

use crate::workbench_panels::{pill_badge, styled_card};
use eframe::egui;
use makercraft_core::i18n::{fmt, tr};
use makercraft_core::limits_check::Measured;
use makercraft_core::{dispatch, Command};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct LimitsPanelState {
    /// Text of each field, by limit id.
    inputs: BTreeMap<String, String>,
    error: Option<String>,
}

impl LimitsPanelState {
    /// Draws `limits` of a `build.gates` result. True when a measurement was recorded.
    pub fn ui(&mut self, ui: &mut egui::Ui, project_dir: &str, limits: &Value) -> bool {
        let Some(rows) = limits["limits"].as_array() else {
            return false;
        };
        let mut recorded = false;
        ui.add_space(8.0);
        ui.strong(tr("limits.title"));
        ui.small(tr("limits.hint"));
        let pal = crate::skin_bridge::palette(ui.ctx());
        styled_card(ui, pal.accent_a, |ui| {
            egui::Grid::new("project_limits_grid")
                .striped(true)
                .show(ui, |ui| {
                    for id in ["limits.col.limit", "limits.col.target", "limits.col.state"] {
                        ui.strong(tr(id));
                    }
                    ui.strong(tr("limits.col.measured"));
                    ui.end_row();
                    for row in rows {
                        let id = row["limit"].as_str().unwrap_or("");
                        let unit = row["unit"].as_str().unwrap_or("");
                        ui.label(tr(&format!("limits.name.{id}")));
                        let target = row["target"].as_u64().unwrap_or(0);
                        let key = if id == "runtime_h" {
                            "limits.at_least"
                        } else {
                            "limits.at_most"
                        };
                        ui.label(fmt(
                            &tr(key),
                            &[("value", &target.to_string()), ("unit", unit)],
                        ));
                        let state = row["state"].as_str().unwrap_or("unmeasured");
                        let bg = state_colour(ui.ctx(), state);
                        ui.scope(|ui| {
                            pill_badge(
                                ui,
                                bg,
                                crate::skin_bridge::on_color(bg),
                                &tr(&format!("limits.state.{state}")),
                            );
                        })
                        .response
                        .on_hover_text(row["detail"].as_str().unwrap_or(""));
                        ui.horizontal(|ui| {
                            let last = row["measured"]
                                .as_f64()
                                .map(|v| v.to_string())
                                .unwrap_or_default();
                            ui.add(
                                egui::TextEdit::singleline(
                                    self.inputs.entry(id.to_string()).or_default(),
                                )
                                .desired_width(70.0)
                                .hint_text(last),
                            );
                            ui.label(unit);
                        });
                        ui.end_row();
                    }
                });
            if ui.button(tr("limits.record")).clicked() {
                recorded = self.record(project_dir);
            }
            for p in limits["problems"].as_array().into_iter().flatten() {
                ui.colored_label(ui.visuals().error_fg_color, p.as_str().unwrap_or(""));
            }
            if let Some(e) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
        });
        recorded
    }

    fn record(&mut self, project_dir: &str) -> bool {
        self.error = None;
        let measured = match read_inputs(&self.inputs) {
            Ok(m) => m,
            Err(text) => {
                self.error = Some(fmt(&tr("limits.err.number"), &[("text", &text)]));
                return false;
            }
        };
        if measured.is_empty() {
            self.error = Some(tr("limits.err.empty"));
            return false;
        }
        let out = dispatch(Command::BuildLimits {
            dir: project_dir.trim().to_string(),
            id: String::new(),
            measured,
            confirm: true,
        });
        if let Some(e) = out["error"].as_str() {
            self.error = Some(e.to_string());
            return false;
        }
        self.inputs.clear();
        true
    }
}

/// The filled fields as numbers; the text of the first bad one otherwise. A decimal comma is
/// read as a point, but `1,200` and `1.200` are refused: they may mean either.
fn read_inputs(inputs: &BTreeMap<String, String>) -> Result<Measured, String> {
    let get = |id: &str| -> Result<Option<f64>, String> {
        let text = inputs.get(id).map_or("", |s| s.trim());
        if text.is_empty() {
            return Ok(None);
        }
        if text
            .split_once([',', '.'])
            .is_some_and(|(_, after)| after.len() == 3)
        {
            return Err(text.to_string());
        }
        match text.replace(',', ".").parse::<f64>() {
            Ok(v) if v.is_finite() && v > 0.0 => Ok(Some(v)),
            _ => Err(text.to_string()),
        }
    };
    Ok(Measured {
        length_mm: get("max_length_mm")?,
        width_mm: get("max_width_mm")?,
        height_mm: get("max_height_mm")?,
        weight_g: get("max_weight_g")?,
        runtime_h: get("runtime_h")?,
        note: String::new(),
    })
}

fn state_colour(ctx: &egui::Context, state: &str) -> egui::Color32 {
    let pal = crate::skin_bridge::palette(ctx);
    let ink = crate::skin_bridge::ink(ctx);
    match state {
        "pass" => ink.ok,
        "fail" => ink.danger,
        "stale" | "at_risk" => ink.warn,
        _ => pal.text_secondary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_become_numbers_and_bad_text_is_named() {
        let mut inputs = BTreeMap::new();
        inputs.insert("max_weight_g".to_string(), " 320,5 ".to_string());
        inputs.insert("runtime_h".to_string(), String::new());
        let m = read_inputs(&inputs).unwrap_or_default();
        assert_eq!((m.weight_g, m.runtime_h), (Some(320.5), None));
        for bad in ["heavy", "-3", "0", "inf", "1,200", "1.200"] {
            inputs.insert("runtime_h".to_string(), bad.to_string());
            assert_eq!(read_inputs(&inputs), Err(bad.to_string()));
        }
    }

    #[test]
    fn every_limit_and_state_has_a_catalog_row() {
        let mut ids: Vec<String> = [
            "title",
            "hint",
            "record",
            "at_least",
            "at_most",
            "err.number",
            "err.empty",
            "col.limit",
            "col.target",
            "col.state",
            "col.measured",
        ]
        .map(|s| format!("limits.{s}"))
        .to_vec();
        for name in [
            "max_length_mm",
            "max_width_mm",
            "max_height_mm",
            "max_weight_g",
            "runtime_h",
        ] {
            ids.push(format!("limits.name.{name}"));
        }
        for state in ["pass", "fail", "at_risk", "stale", "unmeasured"] {
            ids.push(format!("limits.state.{state}"));
        }
        for id in ids {
            for lang in [
                makercraft_core::i18n::Lang::En,
                makercraft_core::i18n::Lang::De,
            ] {
                assert_ne!(makercraft_core::i18n::t(lang, &id), id);
            }
        }
    }
}
