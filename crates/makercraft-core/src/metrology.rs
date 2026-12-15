//! First-article metrology and "one before many" batch guard (roadmap E8 slice 1).
//!
//! Records measured-vs-nominal dimensions in append-only `journal/metrology.jsonl`,
//! derives per-printer/material XY hole-shrink compensation hints, and enforces the
//! "one before many" rule so printing 28 spacers is blocked until 1 measured spacer
//! is recorded as fitting.

use crate::builds::{Assembly, Process, JOURNAL_DIR};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

/// File name of the metrology log inside the build's `journal/` folder.
pub const METROLOGY_FILE: &str = "metrology.jsonl";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeasurementKind {
    HoleDiameter,
    ShaftDiameter,
    OuterDimension,
    SlotWidth,
    FitCheck,
}

impl MeasurementKind {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "hole" | "hole_diameter" => Some(Self::HoleDiameter),
            "shaft" | "shaft_diameter" => Some(Self::ShaftDiameter),
            "outer" | "outer_dimension" => Some(Self::OuterDimension),
            "slot" | "slot_width" => Some(Self::SlotWidth),
            "fit" | "fit_check" => Some(Self::FitCheck),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetrologyRecord {
    pub seq: u64,
    pub at: String,
    pub assembly: String,
    pub part: String,
    pub printer: String,
    pub material: String,
    pub kind: MeasurementKind,
    pub nominal_mm: f64,
    pub measured_mm: f64,
    pub delta_mm: f64,
    pub tolerance_mm: f64,
    pub fits: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompensationHint {
    pub printer: String,
    pub material: String,
    pub kind: MeasurementKind,
    pub sample_count: usize,
    pub mean_delta_mm: f64,
    pub suggested_xy_comp_mm: f64,
    pub advice: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchReadinessReport {
    pub assembly: String,
    pub ready_for_batch: bool,
    pub cleared_parts: Vec<String>,
    pub blocked_parts: Vec<String>,
}

fn log_path(root: &Path) -> PathBuf {
    root.join(JOURNAL_DIR).join(METROLOGY_FILE)
}

/// Read all valid metrology records from `<root>/journal/metrology.jsonl`.
pub fn read_measurements(root: &Path) -> Result<Vec<MetrologyRecord>, String> {
    let path = log_path(root);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(rec) = serde_json::from_str::<MetrologyRecord>(trimmed) {
            out.push(rec);
        }
    }
    Ok(out)
}

/// Append one measured-vs-nominal first-article record to `<root>/journal/metrology.jsonl`.
#[allow(clippy::too_many_arguments)]
pub fn record_measurement(
    root: &Path,
    assembly: &str,
    part: &str,
    printer: &str,
    material: &str,
    kind: MeasurementKind,
    nominal_mm: f64,
    measured_mm: f64,
    tolerance_mm: f64,
    fits_override: Option<bool>,
    note: &str,
) -> Result<MetrologyRecord, String> {
    if !root.is_dir() {
        return Err(format!("not a directory: {}", root.display()));
    }
    if assembly.trim().is_empty() || part.trim().is_empty() {
        return Err("assembly and part are required".to_string());
    }
    let existing = read_measurements(root)?;
    let seq = existing.iter().map(|r| r.seq).max().unwrap_or(0) + 1;
    let delta_mm = ((measured_mm - nominal_mm) * 1000.0).round() / 1000.0;
    let tol = tolerance_mm.abs();
    let fits = fits_override.unwrap_or_else(|| delta_mm.abs() <= tol);
    let rec = MetrologyRecord {
        seq,
        at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        assembly: assembly.trim().to_string(),
        part: part.trim().to_string(),
        printer: if printer.trim().is_empty() {
            "default".to_string()
        } else {
            printer.trim().to_string()
        },
        material: if material.trim().is_empty() {
            "PETG".to_string()
        } else {
            material.trim().to_string()
        },
        kind,
        nominal_mm,
        measured_mm,
        delta_mm,
        tolerance_mm: tol,
        fits,
        note: note.trim().to_string(),
    };
    let dir = root.join(JOURNAL_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut line = serde_json::to_string(&rec).map_err(|e| e.to_string())?;
    line.push('\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path(root))
        .map_err(|e| e.to_string())?;
    file.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    Ok(rec)
}

/// Derive per-(printer, material, kind) compensation hints from recorded measurements.
#[must_use]
pub fn compensation_hints(records: &[MetrologyRecord]) -> Vec<CompensationHint> {
    let mut groups: BTreeMap<(String, String, MeasurementKind), Vec<f64>> = BTreeMap::new();
    for r in records {
        if r.kind == MeasurementKind::FitCheck {
            continue;
        }
        groups
            .entry((r.printer.clone(), r.material.clone(), r.kind))
            .or_default()
            .push(r.delta_mm);
    }
    let mut hints = Vec::new();
    for ((printer, material, kind), deltas) in groups {
        let count = deltas.len();
        let mean = deltas.iter().sum::<f64>() / (count as f64);
        let mean_r = (mean * 1000.0).round() / 1000.0;
        // For a hole that shrinks by -0.20 mm in diameter, slicer XY hole compensation is +0.10 mm radius.
        let xy_comp = ((-mean / 2.0) * 1000.0).round() / 1000.0;
        let advice = if mean_r.abs() < 0.03 {
            format!("{printer} / {material}: within 0.03 mm nominal (no compensation needed)")
        } else if kind == MeasurementKind::HoleDiameter && mean_r < 0.0 {
            format!(
                "{printer} / {material}: holes shrink by {:.2} mm -> set XY Hole Compensation to {:+.2} mm (radius)",
                mean_r.abs(),
                xy_comp
            )
        } else {
            format!(
                "{printer} / {material}: mean delta {:+.2} mm -> adjust XY contour/size compensation by {:+.2} mm",
                mean_r, xy_comp
            )
        };
        hints.push(CompensationHint {
            printer,
            material,
            kind,
            sample_count: count,
            mean_delta_mm: mean_r,
            suggested_xy_comp_mm: xy_comp,
            advice,
        });
    }
    hints
}

/// Enforce the "one before many" rule on an assembly: any printed part with `qty > 1` is blocked
/// from batch production until at least one first-article measurement with `fits == true` is
/// recorded in `journal/metrology.jsonl`.
pub fn check_batch_readiness(
    root: &Path,
    assembly: &Assembly,
) -> Result<BatchReadinessReport, String> {
    let records = read_measurements(root)?;
    let mut cleared = Vec::new();
    let mut blocked = Vec::new();
    for part in &assembly.parts {
        if part.process != Process::Print || part.qty <= 1 {
            continue;
        }
        let has_fit = records.iter().any(|r| {
            r.assembly.eq_ignore_ascii_case(&assembly.id)
                && r.part.eq_ignore_ascii_case(&part.name)
                && r.fits
        });
        if has_fit {
            cleared.push(format!(
                "{} (qty {}): first-article fit verified",
                part.name, part.qty
            ));
        } else {
            blocked.push(format!(
                "{} (qty {}): blocked by one-before-many rule; print & measure 1 first article with fits=true",
                part.name, part.qty
            ));
        }
    }
    Ok(BatchReadinessReport {
        assembly: assembly.id.clone(),
        ready_for_batch: blocked.is_empty(),
        cleared_parts: cleared,
        blocked_parts: blocked,
    })
}

/// JSON dispatch helper for `metrology.record`.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn record_json(
    dir: &str,
    assembly: &str,
    part: &str,
    printer: &str,
    material: &str,
    kind: &str,
    nominal_mm: f64,
    measured_mm: f64,
    tolerance_mm: f64,
    fits: Option<bool>,
    note: &str,
) -> serde_json::Value {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return serde_json::json!({"error": "dir is required"});
    }
    let Some(k) = MeasurementKind::parse(kind) else {
        return serde_json::json!({
            "error": format!("unknown measurement kind: {kind} (expected hole_diameter, shaft_diameter, outer_dimension, slot_width, fit_check)")
        });
    };
    match record_measurement(
        Path::new(trimmed),
        assembly,
        part,
        printer,
        material,
        k,
        nominal_mm,
        measured_mm,
        tolerance_mm,
        fits,
        note,
    ) {
        Ok(rec) => serde_json::to_value(&rec)
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Err(e) => serde_json::json!({"error": e}),
    }
}

/// JSON dispatch helper for `metrology.report`.
#[must_use]
pub fn report_json(dir: &str) -> serde_json::Value {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return serde_json::json!({"error": "dir is required"});
    }
    let root = Path::new(trimmed);
    match read_measurements(root) {
        Ok(records) => {
            let hints = compensation_hints(&records);
            serde_json::json!({
                "records_count": records.len(),
                "records": records,
                "compensation_hints": hints,
            })
        }
        Err(e) => serde_json::json!({"error": e}),
    }
}
