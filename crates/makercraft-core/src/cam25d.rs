//! 2.5D CAM DXF Peck-Drilling Generator (roadmap E5 slice 1):
//! Extracts `CIRCLE` entities from a DXF drawing, orders holes via nearest-neighbor TSP
//! to minimize rapid travel, emits GRBL 1.1h peck-drilling G-code, and immediately
//! verifies the output through [`MakerEngine::lint_gcode_with_profile`].

use crate::dxf::{parse_dxf, DxfEntity};
use crate::{find_profile, MachineProfile, MakerEngine};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DrillParams {
    pub profile: String,
    pub depth_mm: f64,
    pub peck_mm: f64,
    pub safe_z_mm: f64,
    pub plunge_feed_mm_min: f64,
    pub spindle_rpm: u32,
    pub min_diameter_mm: f64,
    pub max_diameter_mm: f64,
}

impl Default for DrillParams {
    fn default() -> Self {
        Self {
            profile: "happylab_cnc".to_string(),
            depth_mm: 6.0,
            peck_mm: 2.0,
            safe_z_mm: 10.0,
            plunge_feed_mm_min: 200.0,
            spindle_rpm: 12000,
            min_diameter_mm: 0.5,
            max_diameter_mm: 25.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CamDrillReport {
    pub ok: bool,
    pub source_dxf: String,
    pub machine: String,
    pub hole_count: usize,
    pub ordered_travel_mm: f64,
    pub lint_passed: bool,
    pub lint_errors: Vec<String>,
    pub lint_warnings: Vec<String>,
    pub estimated_minutes: f64,
    pub gcode_lines: usize,
    pub gcode: String,
    pub written_path: Option<String>,
}

/// Generate a GRBL 1.1h peck-drilling program from all qualifying `CIRCLE` entities in `dxf_path`,
/// ordered by nearest-neighbor TSP and verified against `MakerEngine::lint_gcode_with_profile`.
pub fn generate_dxf_drill_gcode(
    dxf_path: &Path,
    params: &DrillParams,
    out_path: Option<&Path>,
    confirm: bool,
) -> Result<CamDrillReport, String> {
    if !dxf_path.is_file() {
        return Err(format!("DXF file not found: {}", dxf_path.display()));
    }
    let prof = if params.profile.trim().is_empty() {
        MachineProfile::happylab_portal_cnc()
    } else {
        find_profile(&params.profile).map_err(|e| e.to_string())?
    };
    let text = std::fs::read_to_string(dxf_path).map_err(|e| e.to_string())?;
    let name = dxf_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("drawing.dxf");
    let drawing = parse_dxf(name, &text, &prof.name).map_err(|e| e.to_string())?;

    let mut raw_holes: Vec<(f64, f64, f64)> = Vec::new();
    for ent in &drawing.entities {
        if let DxfEntity::Circle { cx, cy, r, .. } = ent {
            let dia = r * 2.0;
            if dia >= params.min_diameter_mm && dia <= params.max_diameter_mm {
                // Shift coordinates so drawing min_x/min_y sits at >= 0 if negative
                let ox = if drawing.min_x < 0.0 {
                    cx - drawing.min_x
                } else {
                    *cx
                };
                let oy = if drawing.min_y < 0.0 {
                    cy - drawing.min_y
                } else {
                    *cy
                };
                raw_holes.push((ox, oy, dia));
            }
        }
    }
    if raw_holes.is_empty() {
        return Err(format!(
            "No CIRCLE holes in diameter range {:.1}..={:.1} mm found in {name}",
            params.min_diameter_mm, params.max_diameter_mm
        ));
    }

    // Nearest-neighbor TSP ordering starting from (0, 0)
    let mut ordered = Vec::with_capacity(raw_holes.len());
    let mut remaining = raw_holes;
    let (mut cur_x, mut cur_y) = (0.0_f64, 0.0_f64);
    let mut rapid_travel = 0.0_f64;
    while !remaining.is_empty() {
        let mut best_idx = 0usize;
        let mut best_d2 = f64::MAX;
        for (i, &(hx, hy, _)) in remaining.iter().enumerate() {
            let d2 = (hx - cur_x).powi(2) + (hy - cur_y).powi(2);
            if d2 < best_d2 {
                best_d2 = d2;
                best_idx = i;
            }
        }
        let (hx, hy, dia) = remaining.swap_remove(best_idx);
        rapid_travel += best_d2.sqrt();
        cur_x = hx;
        cur_y = hy;
        ordered.push((hx, hy, dia));
    }

    let safe_z = params.safe_z_mm.max(prof.safe_z_mm).max(5.0);
    let depth = params.depth_mm.abs().max(0.5);
    let peck = params.peck_mm.abs().clamp(0.5, depth);
    let feed = params
        .plunge_feed_mm_min
        .clamp(30.0, prof.max_feedrate_mm_min);

    let mut gcode = String::new();
    let _ = writeln!(gcode, "; MakerCraft 2.5D CAM Peck-Drilling Program (E5)");
    let _ = writeln!(gcode, "; Source: {name} | Machine: {}", prof.name);
    let _ = writeln!(
        gcode,
        "; Holes: {} | Depth: -{depth:.2} mm | Peck: {peck:.2} mm | Safe Z: {safe_z:.1} mm",
        ordered.len()
    );
    let _ = writeln!(gcode, "G21 ; millimeters");
    let _ = writeln!(gcode, "G90 ; absolute positioning");
    let _ = writeln!(gcode, "G17 ; XY plane");
    let _ = writeln!(gcode, "G0 Z{safe_z:.2}");
    let _ = writeln!(gcode, "M3 S{}", params.spindle_rpm);

    for (idx, (hx, hy, dia)) in ordered.iter().enumerate() {
        let _ = writeln!(
            gcode,
            "; Hole {} (dia {:.2} mm) at X{hx:.3} Y{hy:.3}",
            idx + 1,
            dia
        );
        let _ = writeln!(gcode, "G0 X{hx:.3} Y{hy:.3}");
        let mut cur_z = 0.0_f64;
        while cur_z < depth - 1e-6 {
            cur_z = (cur_z + peck).min(depth);
            let _ = writeln!(gcode, "G1 Z-{cur_z:.3} F{feed:.0}");
            let _ = writeln!(gcode, "G0 Z{safe_z:.2}");
        }
    }
    let _ = writeln!(gcode, "M5 ; spindle off");
    let _ = writeln!(gcode, "G0 X0.000 Y0.000");
    let _ = writeln!(gcode, "M30 ; program end");

    let lint = MakerEngine::lint_gcode_with_profile(&gcode, &prof).map_err(|e| e.to_string())?;
    let lint_passed = lint.passes_safety && lint.errors.is_empty();

    let mut written_path = None;
    if confirm {
        if !lint_passed {
            return Err(format!(
                "Refusing to write unsafe G-code: {}",
                lint.errors.join("; ")
            ));
        }
        if let Some(out) = out_path {
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(out, &gcode).map_err(|e| e.to_string())?;
            written_path = Some(out.to_string_lossy().replace('\\', "/"));
        }
    }

    Ok(CamDrillReport {
        ok: lint_passed,
        source_dxf: dxf_path.to_string_lossy().replace('\\', "/"),
        machine: prof.name,
        hole_count: ordered.len(),
        ordered_travel_mm: (rapid_travel * 10.0).round() / 10.0,
        lint_passed,
        lint_errors: lint.errors,
        lint_warnings: lint.warnings,
        estimated_minutes: (lint.estimated_minutes * 10.0).round() / 10.0,
        gcode_lines: lint.total_lines,
        gcode,
        written_path,
    })
}

/// JSON dispatch helper for `cam.drill_dxf`.
#[must_use]
pub fn drill_dxf_json(
    dxf_file: &str,
    params: &DrillParams,
    out_gcode: &str,
    confirm: bool,
) -> serde_json::Value {
    let trimmed = dxf_file.trim();
    if trimmed.is_empty() {
        return serde_json::json!({"error": "file is required"});
    }
    let out = (!out_gcode.trim().is_empty()).then(|| Path::new(out_gcode.trim()));
    match generate_dxf_drill_gcode(Path::new(trimmed), params, out, confirm) {
        Ok(rep) => serde_json::to_value(&rep)
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Err(e) => serde_json::json!({"error": e}),
    }
}
