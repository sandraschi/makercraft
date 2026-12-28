//! Slicer orchestration (roadmap E3 slice 1):
//! - Probe PrusaSlicer / OrcaSlicer CLIs without panicking when absent.
//! - Deterministic 2D shelf plate packing for multi-part builds (e.g. 184 pedalboard parts).
//! - Parse real print time and filament grams from PrusaSlicer / OrcaSlicer G-code comments.
//! - Confirm-gated slicing (`slice_stl`) feeding output through `MakerEngine::lint_gcode_with_profile`.

use crate::geometry_source::find_on_path;
use crate::packs::is_confined;
use crate::{pick_profile, FilamentMaterial, MakerEngine};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlicerKind {
    PrusaSlicer,
    OrcaSlicer,
}

impl SlicerKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PrusaSlicer => "prusa_slicer",
            Self::OrcaSlicer => "orca_slicer",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlicerProbe {
    pub kind: SlicerKind,
    pub available: bool,
    pub executable: Option<String>,
}

/// Probe installed PrusaSlicer and OrcaSlicer CLIs on `PATH` and standard install locations.
#[must_use]
pub fn probe_slicers() -> Vec<SlicerProbe> {
    let prusa = find_slicer_exe(
        &["prusa-slicer-console", "prusa-slicer", "prusaslicer"],
        &[
            r"C:\Program Files\Prusa3D\PrusaSlicer\prusa-slicer-console.exe",
            r"C:\Program Files\Prusa3D\PrusaSlicer\prusa-slicer.exe",
            "/Applications/Original Prusa Drivers/PrusaSlicer.app/Contents/MacOS/PrusaSlicer",
            "/usr/bin/prusa-slicer",
        ],
    );
    let orca = find_slicer_exe(
        &["orca-slicer", "orcaslicer"],
        &[
            r"C:\Program Files\OrcaSlicer\orca-slicer.exe",
            "/Applications/OrcaSlicer.app/Contents/MacOS/OrcaSlicer",
            "/usr/bin/orca-slicer",
        ],
    );
    vec![
        SlicerProbe {
            kind: SlicerKind::PrusaSlicer,
            available: prusa.is_some(),
            executable: prusa.map(|p| p.to_string_lossy().replace('\\', "/")),
        },
        SlicerProbe {
            kind: SlicerKind::OrcaSlicer,
            available: orca.is_some(),
            executable: orca.map(|p| p.to_string_lossy().replace('\\', "/")),
        },
    ]
}

/// PrusaSlicer, the one slicer whose command line is supported. OrcaSlicer has no
/// `--export-gcode` and refuses options it does not know (its wiki, CLI pages, 2026-12-27).
pub(crate) fn prusa_exe() -> Result<String, String> {
    let probes = probe_slicers();
    let exe_of = |kind| {
        probes
            .iter()
            .find(|p| p.kind == kind)
            .and_then(|p| p.executable.clone())
    };
    exe_of(SlicerKind::PrusaSlicer).ok_or_else(|| {
        if exe_of(SlicerKind::OrcaSlicer).is_some() {
            "not_implemented: only OrcaSlicer was found, and its command line takes other options. Install PrusaSlicer to slice from here."
        } else {
            "PrusaSlicer was not found on PATH or in the usual install folders."
        }
        .to_string()
    })
}

fn find_slicer_exe(names: &[&str], fallbacks: &[&str]) -> Option<PathBuf> {
    for name in names {
        if let Some(p) = find_on_path(name) {
            return Some(p);
        }
    }
    for fb in fallbacks {
        let p = Path::new(fb);
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    None
}

/// One part type with quantity and bounding box to be packed onto build plates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlateItem {
    pub name: String,
    pub qty: u32,
    pub dx_mm: f64,
    pub dy_mm: f64,
    pub dz_mm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlacedPart {
    pub name: String,
    pub x_mm: f64,
    pub y_mm: f64,
    pub dx_mm: f64,
    pub dy_mm: f64,
    pub rotated_90: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackedPlate {
    pub plate_index: usize,
    pub part_count: usize,
    pub parts: Vec<PlacedPart>,
    pub used_area_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlatePlan {
    pub printer_profile: String,
    pub bed_x_mm: f64,
    pub bed_y_mm: f64,
    pub max_z_mm: f64,
    pub total_parts: usize,
    pub plate_count: usize,
    pub plates: Vec<PackedPlate>,
    pub oversized: Vec<String>,
}

/// Deterministically pack `items` onto 2D build plates for `profile_name` using shelf packing
/// (allowing 90 deg XY rotation) with `margin_mm` border and `gap_mm` inter-part clearance.
#[must_use]
pub fn pack_plates(
    items: &[PlateItem],
    profile_name: &str,
    margin_mm: f64,
    gap_mm: f64,
) -> PlatePlan {
    let prof = if profile_name.trim().is_empty() {
        crate::MachineProfile::default_printer()
    } else {
        pick_profile(profile_name)
    };
    let usable_x = (prof.bed_x_mm - 2.0 * margin_mm).max(1.0);
    let usable_y = (prof.bed_y_mm - 2.0 * margin_mm).max(1.0);

    // Expand quantities into individual instances and sort largest-footprint first.
    let mut instances: Vec<(String, f64, f64, f64)> = Vec::new();
    let mut oversized = Vec::new();
    for item in items {
        let fits_normal = item.dx_mm <= usable_x && item.dy_mm <= usable_y;
        let fits_rot = item.dy_mm <= usable_x && item.dx_mm <= usable_y;
        if item.dz_mm > prof.max_z_mm || (!fits_normal && !fits_rot) {
            oversized.push(format!(
                "{} ({:.1}x{:.1}x{:.1} mm > {:.0}x{:.0}x{:.0} mm)",
                item.name,
                item.dx_mm,
                item.dy_mm,
                item.dz_mm,
                prof.bed_x_mm,
                prof.bed_y_mm,
                prof.max_z_mm
            ));
            continue;
        }
        for _ in 0..item.qty {
            instances.push((item.name.clone(), item.dx_mm, item.dy_mm, item.dz_mm));
        }
    }
    instances.sort_by(|a, b| {
        let area_b = b.1 * b.2;
        let area_a = a.1 * a.2;
        area_b
            .partial_cmp(&area_a)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });

    struct OpenPlate {
        parts: Vec<PlacedPart>,
        cur_x: f64,
        cur_y: f64,
        shelf_h: f64,
        used_area: f64,
    }

    let mut open: Vec<OpenPlate> = Vec::new();
    for (name, dx, dy, _dz) in &instances {
        let mut placed = false;
        for plate in &mut open {
            if let Some((x, y, w, h, rot)) = try_place_on_plate(
                plate.cur_x,
                plate.cur_y,
                plate.shelf_h,
                *dx,
                *dy,
                usable_x,
                usable_y,
                gap_mm,
            ) {
                if y > plate.cur_y {
                    plate.cur_y = y;
                    plate.shelf_h = h;
                    plate.cur_x = w + gap_mm;
                } else {
                    plate.cur_x = x + w + gap_mm;
                    plate.shelf_h = plate.shelf_h.max(h);
                }
                plate.used_area += w * h;
                plate.parts.push(PlacedPart {
                    name: name.clone(),
                    x_mm: margin_mm + x,
                    y_mm: margin_mm + y,
                    dx_mm: w,
                    dy_mm: h,
                    rotated_90: rot,
                });
                placed = true;
                break;
            }
        }
        if !placed {
            let (w, h, rot) = if *dx <= usable_x && *dy <= usable_y {
                (*dx, *dy, false)
            } else {
                (*dy, *dx, true)
            };
            open.push(OpenPlate {
                parts: vec![PlacedPart {
                    name: name.clone(),
                    x_mm: margin_mm,
                    y_mm: margin_mm,
                    dx_mm: w,
                    dy_mm: h,
                    rotated_90: rot,
                }],
                cur_x: w + gap_mm,
                cur_y: 0.0,
                shelf_h: h,
                used_area: w * h,
            });
        }
    }

    let bed_area = (prof.bed_x_mm * prof.bed_y_mm).max(1.0);
    let plates: Vec<PackedPlate> = open
        .into_iter()
        .enumerate()
        .map(|(idx, p)| PackedPlate {
            plate_index: idx + 1,
            part_count: p.parts.len(),
            parts: p.parts,
            used_area_pct: ((p.used_area / bed_area) * 100.0 * 10.0).round() / 10.0,
        })
        .collect();

    PlatePlan {
        printer_profile: prof.name,
        bed_x_mm: prof.bed_x_mm,
        bed_y_mm: prof.bed_y_mm,
        max_z_mm: prof.max_z_mm,
        total_parts: instances.len(),
        plate_count: plates.len(),
        plates,
        oversized,
    }
}

#[allow(clippy::too_many_arguments)]
fn try_place_on_plate(
    cur_x: f64,
    cur_y: f64,
    shelf_h: f64,
    dx: f64,
    dy: f64,
    usable_x: f64,
    usable_y: f64,
    gap: f64,
) -> Option<(f64, f64, f64, f64, bool)> {
    // Try current shelf (normal then rotated)
    for (w, h, rot) in [(dx, dy, false), (dy, dx, true)] {
        if cur_x + w <= usable_x && cur_y + h <= usable_y {
            return Some((cur_x, cur_y, w, h, rot));
        }
    }
    // Try next shelf
    let next_y = cur_y + shelf_h + gap;
    for (w, h, rot) in [(dx, dy, false), (dy, dx, true)] {
        if w <= usable_x && next_y + h <= usable_y {
            return Some((0.0, next_y, w, h, rot));
        }
    }
    None
}

/// Parsed time & filament metadata from PrusaSlicer / OrcaSlicer G-code comments.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlicedGcodeMeta {
    pub estimated_minutes: Option<f64>,
    pub filament_grams: Option<f64>,
    /// Volume, which the slicer also knows when its filament has no density.
    #[serde(default)]
    pub filament_cm3: Option<f64>,
    pub layer_count: Option<u32>,
    pub slicer_banner: Option<String>,
}

/// Extract print time, filament mass (g), and layer count from PrusaSlicer / OrcaSlicer G-code.
#[must_use]
pub fn parse_sliced_gcode_meta(gcode: &str) -> SlicedGcodeMeta {
    let mut meta = SlicedGcodeMeta::default();
    for line in gcode.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with(';') {
            continue;
        }
        let body = trimmed.trim_start_matches(';').trim();
        if meta.slicer_banner.is_none()
            && (body.starts_with("generated by PrusaSlicer")
                || body.starts_with("generated by OrcaSlicer")
                || body.starts_with("generated by BambuStudio"))
        {
            meta.slicer_banner = Some(body.to_string());
        }
        let lower = body.to_ascii_lowercase();
        if lower.starts_with("estimated printing time (normal mode)")
            || lower.starts_with("total estimated time:")
        {
            if let Some(val) = body.split(['=', ':']).nth(1) {
                if let Some(mins) = parse_duration_minutes(val) {
                    meta.estimated_minutes = Some(mins);
                }
            }
        } else if lower.starts_with("filament used [cm3]") {
            let sum: f64 = body
                .split(['=', ':'])
                .nth(1)
                .into_iter()
                .flat_map(|v| v.split(','))
                .filter_map(|s| s.trim().parse::<f64>().ok())
                .sum();
            if sum > 0.0 {
                meta.filament_cm3 = Some(sum);
            }
        } else if lower.starts_with("filament used [g]")
            || lower.starts_with("total filament used [g]")
        {
            if let Some(val) = body.split(['=', ':']).nth(1) {
                let sum: f64 = val
                    .split(',')
                    .filter_map(|s| s.trim().parse::<f64>().ok())
                    .sum();
                if sum > 0.0 {
                    meta.filament_grams = Some((sum * 100.0).round() / 100.0);
                }
            }
        } else if lower.starts_with("total layer number:")
            || lower.starts_with("total layers count")
        {
            if let Some(val) = body.split(['=', ':']).nth(1) {
                if let Ok(n) = val.trim().parse::<u32>() {
                    meta.layer_count = Some(n);
                }
            }
        }
    }
    meta
}

fn parse_duration_minutes(raw: &str) -> Option<f64> {
    let mut total_secs = 0.0_f64;
    let mut matched = false;
    for token in raw.split_whitespace() {
        if let Some(d) = token.strip_suffix('d') {
            if let Ok(v) = d.parse::<f64>() {
                total_secs += v * 86400.0;
                matched = true;
            }
        } else if let Some(h) = token.strip_suffix('h') {
            if let Ok(v) = h.parse::<f64>() {
                total_secs += v * 3600.0;
                matched = true;
            }
        } else if let Some(m) = token.strip_suffix('m') {
            if let Ok(v) = m.parse::<f64>() {
                total_secs += v * 60.0;
                matched = true;
            }
        } else if let Some(s) = token.strip_suffix('s') {
            if let Ok(v) = s.parse::<f64>() {
                total_secs += v;
                matched = true;
            }
        }
    }
    matched.then_some((total_secs / 60.0 * 10.0).round() / 10.0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SliceReport {
    pub executed: bool,
    pub dry_run: bool,
    pub ok: bool,
    pub slicer: String,
    pub command: Vec<String>,
    pub output_gcode: String,
    pub meta: Option<SlicedGcodeMeta>,
    pub lint_passed: Option<bool>,
    pub lint_errors: Vec<String>,
    pub note: String,
}

/// Plan (dry-run) or execute (`confirm = true`) slicing of an STL inside `root`, then lint output.
#[allow(clippy::too_many_arguments)]
pub fn slice_stl(
    root: &Path,
    stl_rel: &str,
    out_gcode_rel: &str,
    profile_name: &str,
    layer_height_mm: f64,
    infill_pct: u8,
    confirm: bool,
) -> Result<SliceReport, String> {
    if !root.is_dir() {
        return Err(format!("not a directory: {}", root.display()));
    }
    let stl = stl_rel.trim();
    let out = out_gcode_rel.trim();
    if stl.is_empty() || !is_confined(stl) {
        return Err(format!("stl path must stay inside project folder: {stl}"));
    }
    if out.is_empty() || !is_confined(out) {
        return Err(format!(
            "output path must stay inside project folder: {out}"
        ));
    }
    let stl_abs = root.join(stl);
    if !stl_abs.is_file() {
        return Err(format!("STL file not found: {stl}"));
    }

    let found = prusa_exe();
    let exe = found
        .clone()
        .unwrap_or_else(|_| "prusa-slicer-console".to_string());
    let slicer_name = SlicerKind::PrusaSlicer.as_str().to_string();

    let lh = layer_height_mm.clamp(0.05, 0.6);
    let infill = infill_pct.min(100);
    let args = vec![
        "--export-gcode".to_string(),
        "--layer-height".to_string(),
        format!("{lh:.2}"),
        "--fill-density".to_string(),
        format!("{infill}%"),
        "--output".to_string(),
        out.to_string(),
        stl.to_string(),
    ];
    let mut full_cmd = vec![exe.clone()];
    full_cmd.extend(args.clone());

    if !confirm {
        return Ok(SliceReport {
            executed: false,
            dry_run: true,
            ok: true,
            slicer: slicer_name,
            command: full_cmd,
            output_gcode: out.to_string(),
            meta: None,
            lint_passed: None,
            lint_errors: Vec::new(),
            note: "Dry-run only. Re-run with confirm=true to invoke the slicer CLI.".to_string(),
        });
    }

    found?;

    let out_abs = root.join(out);
    if let Some(parent) = out_abs.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    let res = ProcessCommand::new(&exe)
        .args(&args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("failed to run {exe}: {e}"))?;
    if !res.status.success() {
        let stderr = String::from_utf8_lossy(&res.stderr);
        return Err(format!(
            "slicer exited with {:?}: {stderr}",
            res.status.code()
        ));
    }

    let gcode = std::fs::read_to_string(&out_abs)
        .map_err(|e| format!("failed to read sliced G-code {out}: {e}"))?;
    let meta = parse_sliced_gcode_meta(&gcode);
    let prof = if profile_name.trim().is_empty() {
        crate::MachineProfile::default_printer()
    } else {
        crate::find_profile(profile_name).map_err(|e| e.to_string())?
    };
    let lint = MakerEngine::lint_gcode_with_profile(&gcode, &prof).map_err(|e| e.to_string())?;

    Ok(SliceReport {
        executed: true,
        dry_run: false,
        ok: lint.passes_safety && lint.errors.is_empty(),
        slicer: slicer_name,
        command: full_cmd,
        output_gcode: out.to_string(),
        meta: Some(meta),
        lint_passed: Some(lint.passes_safety && lint.errors.is_empty()),
        lint_errors: lint.errors,
        note: "Sliced and linted output G-code.".to_string(),
    })
}

/// Pack all STLs in a hardware project directory onto build plates using `project::inspect_project`.
pub fn pack_project_plates(dir: &str, profile: &str) -> serde_json::Value {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return serde_json::json!({"error": "dir is required"});
    }
    match crate::project::inspect_project(Path::new(trimmed), profile, FilamentMaterial::Petg) {
        Ok(rep) => {
            let items: Vec<PlateItem> = rep
                .stl_audits
                .iter()
                .map(|a| PlateItem {
                    name: a.file_name.clone(),
                    qty: a.qty,
                    dx_mm: a.size_mm[0],
                    dy_mm: a.size_mm[1],
                    dz_mm: a.size_mm[2],
                })
                .collect();
            let plan = pack_plates(&items, profile, 8.0, 5.0);
            serde_json::to_value(&plan)
                .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
        }
        Err(e) => serde_json::json!({"error": e.to_string()}),
    }
}

/// JSON dispatch helper for `slicer.probe`.
#[must_use]
pub fn probe_json() -> serde_json::Value {
    serde_json::json!({ "slicers": probe_slicers() })
}

/// JSON dispatch helper for `slicer.slice`.
#[must_use]
pub fn slice_json(
    dir: &str,
    stl: &str,
    out_gcode: &str,
    profile: &str,
    layer_height_mm: f64,
    infill_pct: u8,
    confirm: bool,
) -> serde_json::Value {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return serde_json::json!({"error": "dir is required"});
    }
    match slice_stl(
        Path::new(trimmed),
        stl,
        out_gcode,
        profile,
        layer_height_mm,
        infill_pct,
        confirm,
    ) {
        Ok(rep) => serde_json::to_value(&rep)
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Err(e) => serde_json::json!({"error": e}),
    }
}
