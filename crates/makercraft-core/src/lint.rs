//! The G-code safety check: every move and every heater word against one machine profile.

use crate::{toolpath, MachineProfile, MakerError, ProfileKind, REFERENCE_RIG};
use makercraft_hal::{BusPiratePinState, HardwareAdapter, MachineStatus};
use serde::{Deserialize, Serialize};

/// Hottest print bed the check accepts, above what any of the listed printers is made for.
const MAX_BED_TEMP_C: f64 = 130.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolpathSegment {
    pub line_no: usize,
    pub rapid: bool,
    pub from_x_mm: f64,
    pub from_y_mm: f64,
    pub from_z_mm: f64,
    pub to_x_mm: f64,
    pub to_y_mm: f64,
    pub to_z_mm: f64,
    pub feed_mm_min: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedToolpath {
    pub segments: Vec<ToolpathSegment>,
    pub min_x_mm: f64,
    pub max_x_mm: f64,
    pub min_y_mm: f64,
    pub max_y_mm: f64,
    pub min_z_mm: f64,
    pub max_z_mm: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolpathLintReport {
    pub total_lines: usize,
    pub travel_distance_mm: f64,
    pub max_z_mm: f64,
    pub min_z_mm: f64,
    pub passes_safety: bool,
    pub warnings: Vec<String>,
    /// Hard failures (out of envelope, rapid plunge, over-temp).
    pub errors: Vec<String>,
    pub estimated_minutes: f64,
    pub segment_count: usize,
}

pub struct MakerEngine;

impl MakerEngine {
    pub fn get_printer_status() -> MachineStatus {
        HardwareAdapter::mock_klipper_printer()
    }

    pub fn get_cnc_status() -> MachineStatus {
        HardwareAdapter::mock_grbl_cnc()
    }

    pub fn get_bus_pins() -> Vec<BusPiratePinState> {
        HardwareAdapter::mock_bus_pirate()
    }

    pub fn reference_rig() -> &'static str {
        REFERENCE_RIG
    }

    /// Lint with the default 3018-class CNC profile (back-compat entry point).
    pub fn lint_gcode(gcode: &str) -> Result<ToolpathLintReport, MakerError> {
        Self::lint_gcode_with_profile(gcode, &MachineProfile::default_cnc())
    }

    /// Full lint against an explicit machine profile.
    pub fn lint_gcode_with_profile(
        gcode: &str,
        profile: &MachineProfile,
    ) -> Result<ToolpathLintReport, MakerError> {
        let total_lines = gcode.lines().count();
        let toolpath::Parsed {
            path,
            notes: mut warnings,
            refusals: mut errors,
            printer_only,
            printer_faults,
            seen_units,
            inches,
        } = toolpath::parse(gcode)?;
        errors.extend(if profile.kind == ProfileKind::Printer {
            printer_faults
        } else {
            printer_only
        });

        if total_lines == 0 || gcode.trim().is_empty() {
            return Ok(ToolpathLintReport {
                total_lines: 0,
                travel_distance_mm: 0.0,
                max_z_mm: 0.0,
                min_z_mm: 0.0,
                passes_safety: false,
                warnings: vec![],
                errors: vec!["empty program: nothing to verify".to_string()],
                estimated_minutes: 0.0,
                segment_count: 0,
            });
        }
        if !seen_units {
            warnings.push("no G21/G20: assuming millimeters".to_string());
        }
        if path.segments.is_empty() {
            errors.push("no motion (G0/G1) commands found".to_string());
        }
        if inches {
            warnings.push("G20 inches detected: all bounds checked after conversion".to_string());
        }

        let mut travel = 0.0_f64;
        let mut seconds = 0.0_f64;
        let mut spindle_on = false;
        // Re-scan raw lines for spindle/temperature words the motion parser skips.
        for (idx, raw) in gcode.lines().enumerate() {
            let line_no = idx + 1;
            let words = toolpath::line_words(raw, line_no)?;
            if profile.kind == ProfileKind::Printer
                && raw.split(';').next().is_some_and(|code| code.contains('('))
                && !toolpath::names_object(raw)
            {
                errors.push(format!(
                    "line {line_no}: printers do not read brackets as a comment, use ;"
                ));
            }
            let has_m = |wanted: &[f64]| words.iter().any(|(k, v)| *k == 'M' && wanted.contains(v));
            if has_m(&[3.0, 4.0]) {
                spindle_on = true;
                if !words.iter().any(|(k, _)| *k == 'S') && profile.kind == ProfileKind::Cnc {
                    warnings.push(format!("line {line_no}: spindle on without S speed"));
                }
            }
            if has_m(&[5.0]) {
                spindle_on = false;
            }
            // M109 R and M190 R wait for cooling as well, but heat to the same target.
            let s = words
                .iter()
                .filter(|(k, _)| matches!(k, 'S' | 'R'))
                .fold(0.0_f64, |hottest, (_, v)| hottest.max(*v));
            if has_m(&[140.0, 190.0]) && profile.kind == ProfileKind::Printer && s > MAX_BED_TEMP_C
            {
                errors.push(format!(
                    "line {line_no}: bed {s}C exceeds {MAX_BED_TEMP_C}C ceiling"
                ));
            }
            if has_m(&[104.0, 109.0])
                && profile.kind == ProfileKind::Printer
                && s > profile.max_nozzle_temp_c
            {
                errors.push(format!(
                    "line {line_no}: nozzle {s}C exceeds {t}C ceiling",
                    t = profile.max_nozzle_temp_c
                ));
            }
        }

        for seg in &path.segments {
            let dx = seg.to_x_mm - seg.from_x_mm;
            let dy = seg.to_y_mm - seg.from_y_mm;
            let dz = seg.to_z_mm - seg.from_z_mm;
            let len = (dx * dx + dy * dy + dz * dz).sqrt();
            travel += len;
            let feed = seg.feed_mm_min.max(60.0);
            seconds += len / feed * 60.0;

            // Envelope.
            for (axis, v, lo, hi) in [
                ("X", seg.to_x_mm, 0.0, profile.bed_x_mm),
                ("Y", seg.to_y_mm, -profile.front_mm, profile.bed_y_mm),
            ] {
                // Files round to three decimals, so a path along the edge may pass it by a hair.
                let lo = lo + 0.0; // -0 would show as "-0"
                if v < lo - 5e-3 || v > hi + 5e-3 {
                    errors.push(format!(
                        "line {}: {axis}={v:.2}mm outside {lo:.0}..{hi:.0}mm envelope ({})",
                        seg.line_no, profile.name
                    ));
                }
            }
            if seg.to_z_mm > profile.max_z_mm + 1e-6 {
                errors.push(format!(
                    "line {}: Z={:.2}mm above Z-max {:.0}mm",
                    seg.line_no, seg.to_z_mm, profile.max_z_mm
                ));
            }
            match profile.kind {
                ProfileKind::Printer => {
                    if seg.to_z_mm < -1e-6 {
                        errors.push(format!(
                            "line {}: Z={:.2}mm below bed (printer cannot cut)",
                            seg.line_no, seg.to_z_mm
                        ));
                    }
                }
                ProfileKind::Cnc => {
                    if seg.to_z_mm < -profile.max_cut_depth_mm - 1e-6 {
                        errors.push(format!(
                            "line {}: Z={:.2}mm deeper than -{:.1}mm single-pass limit",
                            seg.line_no, seg.to_z_mm, profile.max_cut_depth_mm
                        ));
                    }
                    if seg.rapid && seg.to_z_mm < 0.0 && dz < -1e-9 {
                        errors.push(format!(
                            "line {}: rapid (G0) plunge below stock top - use G1 feed move",
                            seg.line_no
                        ));
                    }
                    let lowest = seg.from_z_mm.min(seg.to_z_mm);
                    if seg.rapid && lowest < -1e-6 && dx.hypot(dy) > 1e-6 {
                        errors.push(format!(
                            "line {}: rapid (G0) sideways below stock top - raise the tool first",
                            seg.line_no
                        ));
                    }
                    if !seg.rapid && seg.to_z_mm < 0.0 {
                        warnings.push(format!(
                            "line {}: sub-zero plunge - verify stock thickness",
                            seg.line_no
                        ));
                    }
                }
                ProfileKind::Laser => {
                    if seg.to_z_mm < -1e-6 {
                        errors.push(format!(
                            "line {}: Z={:.2}mm below focus plane (laser cutter)",
                            seg.line_no, seg.to_z_mm
                        ));
                    }
                }
            }
            if seg.feed_mm_min > profile.max_feedrate_mm_min + 1e-6 {
                warnings.push(format!(
                    "line {}: feed {:.0} exceeds {:.0}mm/min profile max",
                    seg.line_no, seg.feed_mm_min, profile.max_feedrate_mm_min
                ));
            }
            let _ = spindle_on;
        }

        // Cap noise: keep first 50 findings.
        warnings.truncate(50);
        errors.truncate(50);
        let passes_safety = errors.is_empty();
        Ok(ToolpathLintReport {
            total_lines,
            travel_distance_mm: (travel * 10.0).round() / 10.0,
            max_z_mm: (path.max_z_mm * 10.0).round() / 10.0,
            min_z_mm: (path.min_z_mm * 10.0).round() / 10.0,
            passes_safety,
            warnings,
            errors,
            estimated_minutes: (seconds / 60.0 * 10.0).round() / 10.0,
            segment_count: path.segments.len(),
        })
    }

    /// Motion segments for the 2D toolpath preview (no profile needed).
    pub fn preview_segments(gcode: &str) -> Result<ParsedToolpath, MakerError> {
        Ok(toolpath::parse(gcode)?.path)
    }
}
