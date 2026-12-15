//! G-code Engine v2 (roadmap E4 slice 1):
//! - Per-layer statistics (Z height, segment count, extrusion vs travel mm, filament extruded mm,
//!   estimated layer duration).
//! - Structural G-code diff comparing two programs (line/layer counts, travel/extrusion/time
//!   deltas, and first differing motion lines).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerStat {
    pub layer_index: usize,
    pub z_mm: f64,
    pub segments: usize,
    pub extrusion_mm: f64,
    pub travel_mm: f64,
    pub filament_e_mm: f64,
    pub est_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayerAnalysisReport {
    pub total_lines: usize,
    pub layer_count: usize,
    pub total_extrusion_mm: f64,
    pub total_travel_mm: f64,
    pub total_filament_e_mm: f64,
    pub total_est_minutes: f64,
    pub max_z_mm: f64,
    pub layers: Vec<LayerStat>,
}

/// Parse G-code into per-layer statistics (grouping extrusion/travel moves by Z height).
#[must_use]
pub fn analyze_layers(gcode: &str) -> LayerAnalysisReport {
    let mut x = 0.0_f64;
    let mut y = 0.0_f64;
    let mut z = 0.0_f64;
    let mut e = 0.0_f64;
    let mut feed_mm_min = 1200.0_f64;
    let mut rel_xyz = false;
    let mut rel_e = false;
    let mut max_z = 0.0_f64;

    // Keyed by Z in microns (i64) so floating-point noise does not split a layer.
    struct Accum {
        z_mm: f64,
        segments: usize,
        extrusion_mm: f64,
        travel_mm: f64,
        filament_e_mm: f64,
        est_seconds: f64,
    }
    let mut by_z: BTreeMap<i64, Accum> = BTreeMap::new();
    let mut total_lines = 0usize;

    for raw_line in gcode.lines() {
        total_lines += 1;
        let code = raw_line.split(';').next().unwrap_or("").trim();
        if code.is_empty() {
            continue;
        }
        let mut cmd = "";
        let mut nx: Option<f64> = None;
        let mut ny: Option<f64> = None;
        let mut nz: Option<f64> = None;
        let mut ne: Option<f64> = None;
        let mut nf: Option<f64> = None;

        for tok in code.split_whitespace() {
            let up = tok.to_ascii_uppercase();
            if cmd.is_empty() && (up.starts_with('G') || up.starts_with('M')) {
                cmd = tok;
                continue;
            }
            if let Some(v) = up.strip_prefix('X').and_then(|s| s.parse::<f64>().ok()) {
                nx = Some(v);
            } else if let Some(v) = up.strip_prefix('Y').and_then(|s| s.parse::<f64>().ok()) {
                ny = Some(v);
            } else if let Some(v) = up.strip_prefix('Z').and_then(|s| s.parse::<f64>().ok()) {
                nz = Some(v);
            } else if let Some(v) = up.strip_prefix('E').and_then(|s| s.parse::<f64>().ok()) {
                ne = Some(v);
            } else if let Some(v) = up.strip_prefix('F').and_then(|s| s.parse::<f64>().ok()) {
                if v > 0.0 {
                    nf = Some(v);
                }
            }
        }

        let cmd_up = cmd.to_ascii_uppercase();
        match cmd_up.as_str() {
            "G90" => {
                rel_xyz = false;
                continue;
            }
            "G91" => {
                rel_xyz = true;
                continue;
            }
            "M82" => {
                rel_e = false;
                continue;
            }
            "M83" => {
                rel_e = true;
                continue;
            }
            "G92" => {
                if let Some(v) = nx {
                    x = v;
                }
                if let Some(v) = ny {
                    y = v;
                }
                if let Some(v) = nz {
                    z = v;
                }
                if let Some(v) = ne {
                    e = v;
                }
                continue;
            }
            "G0" | "G00" | "G1" | "G01" => {}
            _ => continue,
        }

        if let Some(f) = nf {
            feed_mm_min = f;
        }
        let tx = match nx {
            Some(v) if rel_xyz => x + v,
            Some(v) => v,
            None => x,
        };
        let ty = match ny {
            Some(v) if rel_xyz => y + v,
            Some(v) => v,
            None => y,
        };
        let tz = match nz {
            Some(v) if rel_xyz => z + v,
            Some(v) => v,
            None => z,
        };
        let de = match ne {
            Some(v) if rel_e => v,
            Some(v) => v - e,
            None => 0.0,
        };
        if let Some(v) = ne {
            e = if rel_e { e + v } else { v };
        }

        let dist = ((tx - x).powi(2) + (ty - y).powi(2) + (tz - z).powi(2)).sqrt();
        x = tx;
        y = ty;
        z = tz;
        if z > max_z {
            max_z = z;
        }

        if dist > 0.0 || de > 0.0 {
            let z_key = (z * 1000.0).round() as i64;
            let acc = by_z.entry(z_key).or_insert(Accum {
                z_mm: (z * 1000.0).round() / 1000.0,
                segments: 0,
                extrusion_mm: 0.0,
                travel_mm: 0.0,
                filament_e_mm: 0.0,
                est_seconds: 0.0,
            });
            acc.segments += 1;
            if de > 0.0 {
                acc.extrusion_mm += dist;
                acc.filament_e_mm += de;
            } else {
                acc.travel_mm += dist;
            }
            let speed_mm_s = (feed_mm_min / 60.0).max(1.0);
            acc.est_seconds += dist / speed_mm_s;
        }
    }

    let mut total_ext = 0.0;
    let mut total_trav = 0.0;
    let mut total_e = 0.0;
    let mut total_secs = 0.0;
    let layers: Vec<LayerStat> = by_z
        .into_values()
        .enumerate()
        .map(|(idx, a)| {
            total_ext += a.extrusion_mm;
            total_trav += a.travel_mm;
            total_e += a.filament_e_mm;
            total_secs += a.est_seconds;
            LayerStat {
                layer_index: idx,
                z_mm: a.z_mm,
                segments: a.segments,
                extrusion_mm: (a.extrusion_mm * 100.0).round() / 100.0,
                travel_mm: (a.travel_mm * 100.0).round() / 100.0,
                filament_e_mm: (a.filament_e_mm * 100.0).round() / 100.0,
                est_seconds: (a.est_seconds * 10.0).round() / 10.0,
            }
        })
        .collect();

    LayerAnalysisReport {
        total_lines,
        layer_count: layers.len(),
        total_extrusion_mm: (total_ext * 100.0).round() / 100.0,
        total_travel_mm: (total_trav * 100.0).round() / 100.0,
        total_filament_e_mm: (total_e * 100.0).round() / 100.0,
        total_est_minutes: ((total_secs / 60.0) * 100.0).round() / 100.0,
        max_z_mm: (max_z * 1000.0).round() / 1000.0,
        layers,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffLineSample {
    pub line_number: usize,
    pub a: String,
    pub b: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GcodeDiffReport {
    pub identical: bool,
    pub lines_a: usize,
    pub lines_b: usize,
    pub layers_a: usize,
    pub layers_b: usize,
    pub extrusion_delta_mm: f64,
    pub travel_delta_mm: f64,
    pub filament_delta_mm: f64,
    pub est_minutes_delta: f64,
    pub differing_lines_count: usize,
    pub first_diffs: Vec<DiffLineSample>,
}

/// Compare two G-code programs structurally (layer/distance/time deltas + first 20 line diffs).
#[must_use]
pub fn diff_gcode(a: &str, b: &str) -> GcodeDiffReport {
    let la = analyze_layers(a);
    let lb = analyze_layers(b);

    let norm_a: Vec<&str> = a
        .lines()
        .map(|l| l.split(';').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .collect();
    let norm_b: Vec<&str> = b
        .lines()
        .map(|l| l.split(';').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .collect();

    let max_len = norm_a.len().max(norm_b.len());
    let mut diff_count = 0usize;
    let mut first_diffs = Vec::new();
    for idx in 0..max_len {
        let sa = norm_a.get(idx).copied().unwrap_or("");
        let sb = norm_b.get(idx).copied().unwrap_or("");
        if sa != sb {
            diff_count += 1;
            if first_diffs.len() < 20 {
                first_diffs.push(DiffLineSample {
                    line_number: idx + 1,
                    a: sa.to_string(),
                    b: sb.to_string(),
                });
            }
        }
    }

    GcodeDiffReport {
        identical: diff_count == 0,
        lines_a: la.total_lines,
        lines_b: lb.total_lines,
        layers_a: la.layer_count,
        layers_b: lb.layer_count,
        extrusion_delta_mm: ((lb.total_extrusion_mm - la.total_extrusion_mm) * 100.0).round()
            / 100.0,
        travel_delta_mm: ((lb.total_travel_mm - la.total_travel_mm) * 100.0).round() / 100.0,
        filament_delta_mm: ((lb.total_filament_e_mm - la.total_filament_e_mm) * 100.0).round()
            / 100.0,
        est_minutes_delta: ((lb.total_est_minutes - la.total_est_minutes) * 100.0).round() / 100.0,
        differing_lines_count: diff_count,
        first_diffs,
    }
}

/// JSON dispatch helper for `gcode.layers`.
#[must_use]
pub fn layers_json(gcode: &str) -> serde_json::Value {
    let rep = analyze_layers(gcode);
    serde_json::to_value(&rep).unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
}

/// JSON dispatch helper for `gcode.diff`.
#[must_use]
pub fn diff_json(gcode_a: &str, gcode_b: &str) -> serde_json::Value {
    let rep = diff_gcode(gcode_a, gcode_b);
    serde_json::to_value(&rep).unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
}
