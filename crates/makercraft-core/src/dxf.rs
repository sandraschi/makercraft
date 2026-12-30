//! Native ASCII DXF 2D parser (`LINE`, `CIRCLE`, `ARC`, `LWPOLYLINE`),
//! hole-diameter / sheet-fit preflight, and Makerspace Export Pack builder.

use crate::project::inspect_project;
use crate::{pick_profile, FilamentMaterial, MakerError};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum DxfEntity {
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        layer: String,
    },
    Circle {
        cx: f64,
        cy: f64,
        r: f64,
        layer: String,
    },
    Arc {
        cx: f64,
        cy: f64,
        r: f64,
        start_deg: f64,
        end_deg: f64,
        layer: String,
    },
    Polyline {
        points: Vec<[f64; 2]>,
        closed: bool,
        layer: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HoleSummary {
    pub diameter_mm: f64,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DxfDrawing {
    pub name: String,
    pub entities: Vec<DxfEntity>,
    pub entity_count: usize,
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub hole_diameters: Vec<HoleSummary>,
    pub machine_profile: String,
    pub fits_machine: bool,
    pub fit_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackReport {
    pub project_name: String,
    pub output_dir: String,
    pub checklist_path: String,
    pub copied_stls: usize,
    pub copied_drawings: usize,
    pub dxf_audits: Vec<DxfAuditSummary>,
    pub total_printed_parts: u32,
    pub total_est_mass_g: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DxfAuditSummary {
    pub file_name: String,
    pub width_mm: f64,
    pub height_mm: f64,
    pub entity_count: usize,
    pub hole_count: usize,
    pub fits_machine: bool,
    pub fit_note: String,
}

/// Parse an ASCII DXF file's `ENTITIES` section (`LINE`, `CIRCLE`, `ARC`, `LWPOLYLINE`).
pub fn parse_dxf(name: &str, text: &str, profile_name: &str) -> Result<DxfDrawing, MakerError> {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    if lines.len() < 4 {
        return Err(MakerError::Parse("DXF text too short".to_string()));
    }

    let mut pairs: Vec<(i32, &str)> = Vec::with_capacity(lines.len() / 2);
    let mut i = 0;
    while i + 1 < lines.len() {
        if let Ok(code) = lines[i].parse::<i32>() {
            pairs.push((code, lines[i + 1]));
        }
        i += 2;
    }

    let mut in_entities = false;
    let mut entities: Vec<DxfEntity> = Vec::new();
    let mut idx = 0;

    while idx < pairs.len() {
        let (code, val) = pairs[idx];
        if code == 2 && val.eq_ignore_ascii_case("ENTITIES") {
            in_entities = true;
            idx += 1;
            continue;
        }
        if in_entities && code == 0 && val.eq_ignore_ascii_case("ENDSEC") {
            break;
        }
        if !in_entities || code != 0 {
            idx += 1;
            continue;
        }

        let kind = val.to_ascii_uppercase();
        idx += 1;
        let start = idx;
        while idx < pairs.len() && pairs[idx].0 != 0 {
            idx += 1;
        }
        let slice = &pairs[start..idx];

        let mut layer = "0".to_string();
        for &(c, v) in slice {
            if c == 8 {
                layer = v.to_string();
            }
        }

        match kind.as_str() {
            "LINE" => {
                let (mut x1, mut y1, mut x2, mut y2) = (0.0, 0.0, 0.0, 0.0);
                for &(c, v) in slice {
                    if let Ok(num) = v.parse::<f64>() {
                        match c {
                            10 => x1 = num,
                            20 => y1 = num,
                            11 => x2 = num,
                            21 => y2 = num,
                            _ => {}
                        }
                    }
                }
                entities.push(DxfEntity::Line {
                    x1,
                    y1,
                    x2,
                    y2,
                    layer,
                });
            }
            "CIRCLE" => {
                let (mut cx, mut cy, mut r) = (0.0, 0.0, 0.0);
                for &(c, v) in slice {
                    if let Ok(num) = v.parse::<f64>() {
                        match c {
                            10 => cx = num,
                            20 => cy = num,
                            40 => r = num.abs(),
                            _ => {}
                        }
                    }
                }
                if r > 0.0 {
                    entities.push(DxfEntity::Circle { cx, cy, r, layer });
                }
            }
            "ARC" => {
                let (mut cx, mut cy, mut r, mut s_deg, mut e_deg) = (0.0, 0.0, 0.0, 0.0, 360.0);
                for &(c, v) in slice {
                    if let Ok(num) = v.parse::<f64>() {
                        match c {
                            10 => cx = num,
                            20 => cy = num,
                            40 => r = num.abs(),
                            50 => s_deg = num,
                            51 => e_deg = num,
                            _ => {}
                        }
                    }
                }
                if r > 0.0 {
                    entities.push(DxfEntity::Arc {
                        cx,
                        cy,
                        r,
                        start_deg: s_deg,
                        end_deg: e_deg,
                        layer,
                    });
                }
            }
            "LWPOLYLINE" => {
                let mut closed = false;
                let mut points: Vec<[f64; 2]> = Vec::new();
                let mut pending_x: Option<f64> = None;
                for &(c, v) in slice {
                    match c {
                        70 => {
                            if let Ok(flags) = v.parse::<i32>() {
                                closed = (flags & 1) != 0;
                            }
                        }
                        10 => {
                            if let Ok(x) = v.parse::<f64>() {
                                pending_x = Some(x);
                            }
                        }
                        20 => {
                            if let (Some(x), Ok(y)) = (pending_x.take(), v.parse::<f64>()) {
                                points.push([x, y]);
                            }
                        }
                        _ => {}
                    }
                }
                if points.len() >= 2 {
                    entities.push(DxfEntity::Polyline {
                        points,
                        closed,
                        layer,
                    });
                }
            }
            _ => {}
        }
    }

    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut hole_bins: BTreeMap<i64, usize> = BTreeMap::new();

    let mut grow = |x: f64, y: f64| {
        if x < min_x {
            min_x = x;
        }
        if y < min_y {
            min_y = y;
        }
        if x > max_x {
            max_x = x;
        }
        if y > max_y {
            max_y = y;
        }
    };

    for ent in &entities {
        match ent {
            DxfEntity::Line { x1, y1, x2, y2, .. } => {
                grow(*x1, *y1);
                grow(*x2, *y2);
            }
            DxfEntity::Circle { cx, cy, r, .. } => {
                grow(cx - r, cy - r);
                grow(cx + r, cy + r);
                let dia_tenth = ((r * 2.0) * 10.0).round() as i64;
                *hole_bins.entry(dia_tenth).or_insert(0) += 1;
            }
            DxfEntity::Arc { cx, cy, r, .. } => {
                grow(cx - r, cy - r);
                grow(cx + r, cy + r);
            }
            DxfEntity::Polyline { points, .. } => {
                for p in points {
                    grow(p[0], p[1]);
                }
            }
        }
    }

    if !min_x.is_finite() {
        min_x = 0.0;
        min_y = 0.0;
        max_x = 0.0;
        max_y = 0.0;
    }

    let width_mm = ((max_x - min_x) * 10.0).round() / 10.0;
    let height_mm = ((max_y - min_y) * 10.0).round() / 10.0;
    let hole_diameters: Vec<HoleSummary> = hole_bins
        .into_iter()
        .map(|(d10, count)| HoleSummary {
            diameter_mm: (d10 as f64) / 10.0,
            count,
        })
        .collect();

    let profile = pick_profile(if profile_name.trim().is_empty() {
        "portal-cnc"
    } else {
        profile_name
    });
    let fits_normal = width_mm <= profile.bed_x_mm && height_mm <= profile.bed_y_mm;
    let fits_rot = height_mm <= profile.bed_x_mm && width_mm <= profile.bed_y_mm;
    let fits_machine = fits_normal || fits_rot;
    let fit_note = if fits_normal {
        format!(
            "fits {} ({}x{} mm)",
            profile.name, profile.bed_x_mm, profile.bed_y_mm
        )
    } else if fits_rot {
        format!(
            "fits {} rotated 90 deg ({}x{} mm)",
            profile.name, profile.bed_x_mm, profile.bed_y_mm
        )
    } else {
        format!(
            "EXCEEDS {} ({}x{} mm)",
            profile.name, profile.bed_x_mm, profile.bed_y_mm
        )
    };

    Ok(DxfDrawing {
        name: name.to_string(),
        entity_count: entities.len(),
        entities,
        min_x,
        min_y,
        max_x,
        max_y,
        width_mm,
        height_mm,
        hole_diameters,
        machine_profile: profile.name,
        fits_machine,
        fit_note,
    })
}

/// Build a portable Makerspace Export Pack ("USB Stick Builder") from a project folder.
pub fn export_makerspace_pack(
    project_dir: &Path,
    out_dir: &Path,
    printer_profile: &str,
    cnc_profile: &str,
    material: FilamentMaterial,
) -> Result<PackReport, MakerError> {
    let report = inspect_project(project_dir, printer_profile, material)?;
    let stl_out = out_dir.join("stl");
    let draw_out = out_dir.join("drawings");
    std::fs::create_dir_all(&stl_out)
        .map_err(|e| MakerError::Parse(format!("create {}: {e}", stl_out.display())))?;
    std::fs::create_dir_all(&draw_out)
        .map_err(|e| MakerError::Parse(format!("create {}: {e}", draw_out.display())))?;

    let mut copied_stls = 0usize;
    for a in &report.stl_audits {
        let src = Path::new(&a.path);
        if let Some(fname) = src.file_name() {
            if std::fs::copy(src, stl_out.join(fname)).is_ok() {
                copied_stls += 1;
            }
        }
    }

    let mut copied_drawings = 0usize;
    let mut dxf_audits = Vec::new();
    for d in &report.drawings {
        let src = Path::new(d);
        if let Some(fname) = src.file_name() {
            if std::fs::copy(src, draw_out.join(fname)).is_ok() {
                copied_drawings += 1;
            }
            if src
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("dxf"))
                .unwrap_or(false)
            {
                if let Ok(text) = std::fs::read_to_string(src) {
                    if let Ok(parsed) = parse_dxf(&fname.to_string_lossy(), &text, cnc_profile) {
                        let hole_count: usize = parsed.hole_diameters.iter().map(|h| h.count).sum();
                        dxf_audits.push(DxfAuditSummary {
                            file_name: parsed.name,
                            width_mm: parsed.width_mm,
                            height_mm: parsed.height_mm,
                            entity_count: parsed.entity_count,
                            hole_count,
                            fits_machine: parsed.fits_machine,
                            fit_note: parsed.fit_note,
                        });
                    }
                }
            }
        }
    }

    if let Some(csv) = &report.bom_csv_path {
        let src = Path::new(csv);
        if let Some(fname) = src.file_name() {
            let _ = std::fs::copy(src, out_dir.join(fname));
        }
    }

    let has_wood = report
        .bom_items
        .iter()
        .any(|b| b.kind.eq_ignore_ascii_case("wood"));
    let mut md = String::new();
    md.push_str(&format!("# Makerspace Job Pack: {}\n\n", report.name));
    md.push_str(&format!(
        "- **Printer target**: {} ({})\n- **3D Printed Parts**: {} files -> {} total parts (~{:.1} g, ~{:.2} EUR)\n- **Mesh Checks**: watertight={}, bed_fit={}\n",
        report.printer_profile,
        report.material,
        report.total_stl_files,
        report.total_printed_parts,
        report.total_est_mass_g,
        report.total_est_cost_eur,
        report.all_watertight,
        report.all_fit_bed,
    ));
    if let Some(fw) = &report.firmware_detected {
        md.push_str(&format!("- **Embedded Firmware**: {fw}\n"));
    }
    md.push_str("\n## 2D DXF Preflight\n\n");
    if dxf_audits.is_empty() {
        md.push_str("_No DXF files found._\n");
    } else {
        for d in &dxf_audits {
            md.push_str(&format!(
                "- `{}`: {:.1} x {:.1} mm | {} entities | {} holes | {}\n",
                d.file_name, d.width_mm, d.height_mm, d.entity_count, d.hole_count, d.fit_note
            ));
        }
    }
    md.push_str("\n## Before You Go Checklist\n\n");
    md.push_str("- [ ] Prototype 1 unit first before running full batch quantities.\n");
    if has_wood {
        md.push_str(
            "- [ ] Wood workshop safety briefing active (e.g. makerspace woodshop induction).\n",
        );
    }
    md.push_str("- [ ] Verify material thickness, clamps, and endmill/nozzle diameters.\n");
    md.push_str("- [ ] Bring calipers, felt pen (for magnet polarity), and spare fasteners.\n");

    let checklist_path = out_dir.join("MAKERSPACE_CHECKLIST.md");
    std::fs::write(&checklist_path, md)
        .map_err(|e| MakerError::Parse(format!("write checklist: {e}")))?;

    Ok(PackReport {
        project_name: report.name,
        output_dir: out_dir.display().to_string(),
        checklist_path: checklist_path.display().to_string(),
        copied_stls,
        copied_drawings,
        dxf_audits,
        total_printed_parts: report.total_printed_parts,
        total_est_mass_g: report.total_est_mass_g,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_synthetic_dxf_rect_and_holes() {
        let sample = "0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n8\nOUTLINE\n70\n1\n10\n0\n20\n0\n10\n100\n20\n0\n10\n100\n20\n50\n10\n0\n20\n50\n0\nCIRCLE\n8\nHOLES\n10\n20\n20\n25\n40\n3.0\n0\nCIRCLE\n8\nHOLES\n10\n80\n20\n25\n40\n3.0\n0\nENDSEC\n0\nEOF\n";
        let d = parse_dxf("panel.dxf", sample, "cnc");
        assert!(d.is_ok());
        if let Ok(d) = d {
            assert_eq!(d.entity_count, 3);
            assert!((d.width_mm - 100.0).abs() < 0.1);
            assert!((d.height_mm - 50.0).abs() < 0.1);
            assert!(d.fits_machine);
            assert_eq!(d.hole_diameters.len(), 1);
            assert!((d.hole_diameters[0].diameter_mm - 6.0).abs() < 0.1);
            assert_eq!(d.hole_diameters[0].count, 2);
        }
    }
}
