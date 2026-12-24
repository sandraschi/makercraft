//! MakerCraft Core Engine
//!
//! Real G-code parsing, collision detection, toolpath safety linting,
//! and digital manufacturing job estimation.
//!
//! Reference rig (everything is linted against this unless a custom
//! profile is supplied):
//! - 3D printer: Ender-3 class, Klipper/Moonraker, 220 x 220 x 250 mm
//! - CNC router: 3018 class, GRBL 1.1h, 300 x 180 x 45 mm, 20k RPM spindle
//! - Logic: Bus Pirate v4, 3.3 V pullups
//!
//! L1: transports (CLI/MCP/GUI) are forbidden from touching parsing or HAL
//! directly. Everything routes through [`dispatch`] with typed [`Command`]
//! params, so the MCP server is a thin frame around one function.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]

pub mod bench;
pub mod bench_dsp;
pub mod build_book;
pub mod builds;
pub mod calc;
pub mod cam25d;
pub mod cam_collect;
pub mod cam_finish;
pub mod cam_mill;
pub mod cam_path;
pub mod cam_ramp;
pub mod cam_tools;
pub mod catalog;
pub mod catalog_builtin;
pub mod catalog_check;
pub mod catalog_kinds;
pub mod device_bench;
pub mod dxf;
pub mod gates;
pub mod gcode_v2;
pub mod geom2d;
pub mod geometry_source;
pub mod i18n;
pub mod job_queue;
pub mod kanban;
pub mod laser;
pub mod laser_box;
pub mod laser_card;
pub mod laser_job;
pub mod laser_kerf;
pub mod laser_ops;
pub mod laser_tools;
pub mod llm_config;
pub mod metrology;
pub mod onboarding;
pub mod packs;
pub mod planner;
pub mod project;
pub mod project_new;
pub mod skills;
pub mod skins;
pub mod slicer;
pub mod stencilcraft;
pub mod workflows;

/// Embedded repository help manual (`HELP.md`).
pub const HELP_MD: &str = include_str!("../../../HELP.md");

use makercraft_hal::{BusPiratePinState, HardwareAdapter, MachineStatus};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Documented reference rig. Declare it so hardware behavior stays
/// testable instead of theoretical (fleet KIBITZ rule).
pub const REFERENCE_RIG: &str = "Ender-3 class Klipper/Moonraker 220x220x250 + 3018 class GRBL 1.1h 300x180x45 + Bus Pirate v4 @3.3V";

#[derive(Error, Debug)]
pub enum MakerError {
    #[error("Safety violation: {0}")]
    Safety(String),
    #[error("Parse error: {0}")]
    Parse(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProfileKind {
    Printer,
    Cnc,
    Laser,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MachineProfile {
    pub name: String,
    pub kind: ProfileKind,
    /// Work envelope in mm.
    pub bed_x_mm: f64,
    pub bed_y_mm: f64,
    pub max_z_mm: f64,
    pub max_feedrate_mm_min: f64,
    /// Rapids at or above this Z are assumed crash-free.
    pub safe_z_mm: f64,
    /// CNC only: deepest allowed cut below stock top (positive mm).
    pub max_cut_depth_mm: f64,
    /// Printer only: hotend safety ceiling.
    pub max_nozzle_temp_c: f64,
}

impl MachineProfile {
    pub fn default_printer() -> Self {
        Self {
            name: "Ender-3 class (Klipper)".to_string(),
            kind: ProfileKind::Printer,
            bed_x_mm: 220.0,
            bed_y_mm: 220.0,
            max_z_mm: 250.0,
            max_feedrate_mm_min: 6000.0,
            safe_z_mm: 10.0,
            max_cut_depth_mm: 0.0,
            max_nozzle_temp_c: 300.0,
        }
    }

    pub fn prusa_mk4s() -> Self {
        Self {
            name: "Prusa MK4S (PrusaLink/Marlin)".to_string(),
            kind: ProfileKind::Printer,
            bed_x_mm: 250.0,
            bed_y_mm: 210.0,
            max_z_mm: 220.0,
            max_feedrate_mm_min: 12000.0,
            safe_z_mm: 10.0,
            max_cut_depth_mm: 0.0,
            max_nozzle_temp_c: 290.0,
        }
    }

    pub fn bambu_x1c() -> Self {
        Self {
            name: "Bambu Lab X1C/P1S (CoreXY)".to_string(),
            kind: ProfileKind::Printer,
            bed_x_mm: 256.0,
            bed_y_mm: 256.0,
            max_z_mm: 256.0,
            max_feedrate_mm_min: 18000.0,
            safe_z_mm: 10.0,
            max_cut_depth_mm: 0.0,
            max_nozzle_temp_c: 300.0,
        }
    }

    pub fn voron_24() -> Self {
        Self {
            name: "Voron 2.4 350 (Klipper CoreXY)".to_string(),
            kind: ProfileKind::Printer,
            bed_x_mm: 350.0,
            bed_y_mm: 350.0,
            max_z_mm: 330.0,
            max_feedrate_mm_min: 18000.0,
            safe_z_mm: 10.0,
            max_cut_depth_mm: 0.0,
            max_nozzle_temp_c: 310.0,
        }
    }

    pub fn default_cnc() -> Self {
        Self {
            name: "3018 class (GRBL 1.1h)".to_string(),
            kind: ProfileKind::Cnc,
            bed_x_mm: 300.0,
            bed_y_mm: 180.0,
            max_z_mm: 45.0,
            max_feedrate_mm_min: 2000.0,
            safe_z_mm: 5.0,
            max_cut_depth_mm: 12.0,
            max_nozzle_temp_c: 0.0,
        }
    }

    pub fn prusa_xl() -> Self {
        Self {
            name: "Prusa XL (Happylab / Multi-Tool)".to_string(),
            kind: ProfileKind::Printer,
            bed_x_mm: 360.0,
            bed_y_mm: 360.0,
            max_z_mm: 360.0,
            max_feedrate_mm_min: 18000.0,
            safe_z_mm: 10.0,
            max_cut_depth_mm: 0.0,
            max_nozzle_temp_c: 290.0,
        }
    }

    pub fn happylab_portal_cnc() -> Self {
        Self {
            name: "Portal CNC 1300x2500 (Happylab)".to_string(),
            kind: ProfileKind::Cnc,
            bed_x_mm: 1300.0,
            bed_y_mm: 2500.0,
            max_z_mm: 150.0,
            max_feedrate_mm_min: 6000.0,
            safe_z_mm: 15.0,
            max_cut_depth_mm: 25.0,
            max_nozzle_temp_c: 0.0,
        }
    }

    pub fn happylab_laser() -> Self {
        Self {
            name: "CO2 Laser 1600x1000 (Happylab)".to_string(),
            kind: ProfileKind::Laser,
            bed_x_mm: 1600.0,
            bed_y_mm: 1000.0,
            max_z_mm: 50.0,
            max_feedrate_mm_min: 12000.0,
            safe_z_mm: 0.0,
            max_cut_depth_mm: 0.0,
            max_nozzle_temp_c: 0.0,
        }
    }
}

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

/// Parse G-code into motion segments. Handles `;` and `(...)` comments,
/// G90/G91 absolute/relative, G20/G21 units, modal G0/G1, G2/G3 arcs
/// (approximated as straight moves with a warning flag via `arc`).
fn parse_toolpath(gcode: &str) -> Result<(ParsedToolpath, Vec<String>, bool, bool), MakerError> {
    let mut segments = Vec::new();
    let mut notes = Vec::new();
    let mut absolute = true;
    let mut seen_units = false;
    let mut inches = false;
    let mut seen_motion = false;
    let mut last_motion_rapid = false;
    let mut pos = (0.0_f64, 0.0_f64, 0.0_f64);
    let mut feed = 1200.0_f64;
    let mut min_x = f64::MAX;
    let mut max_x = f64::MIN;
    let mut min_y = f64::MAX;
    let mut max_y = f64::MIN;
    let mut min_z = f64::MAX;
    let mut max_z = f64::MIN;

    for (idx, raw) in gcode.lines().enumerate() {
        let line_no = idx + 1;
        // Strip ; comments and (...) comments.
        let mut line = raw.split(';').next().unwrap_or("").to_string();
        while let Some(s) = line.find('(') {
            if let Some(e) = line[s..].find(')') {
                line.replace_range(s..s + e + 1, " ");
            } else {
                line.truncate(s);
                break;
            }
        }
        let line = line.trim().to_uppercase();
        if line.is_empty() {
            continue;
        }
        let mut code: Option<(char, i32)> = None;
        let mut params: Vec<(char, f64)> = Vec::new();
        for tok in line.split_whitespace() {
            let (head, tail) = tok.split_at(1.min(tok.len()));
            let h = head
                .chars()
                .next()
                .ok_or_else(|| MakerError::Parse(format!("line {line_no}: empty token")))?;
            if !h.is_ascii_alphabetic() {
                return Err(MakerError::Parse(format!(
                    "line {line_no}: bad token '{tok}'"
                )));
            }
            let v: f64 = tail
                .parse()
                .map_err(|_| MakerError::Parse(format!("line {line_no}: bad number '{tok}'")))?;
            if code.is_none() && (h == 'G' || h == 'M') {
                code = Some((h, v as i32));
            } else {
                params.push((h, v));
            }
        }
        let param = |p: char| params.iter().find(|(k, _)| *k == p).map(|(_, v)| *v);
        if let Some(('G', n)) = code {
            match n {
                90 => absolute = true,
                91 => absolute = false,
                20 => {
                    inches = true;
                    seen_units = true;
                }
                21 => {
                    inches = false;
                    seen_units = true;
                }
                0 | 1 => {
                    seen_motion = true;
                    last_motion_rapid = n == 0;
                    let unit = if inches { 25.4 } else { 1.0 };
                    let nx = param('X').map(|v| v * unit);
                    let ny = param('Y').map(|v| v * unit);
                    let nz = param('Z').map(|v| v * unit);
                    if let Some(f) = param('F') {
                        feed = f * unit;
                    }
                    if nx.is_none() && ny.is_none() && nz.is_none() {
                        continue;
                    }
                    let target = (
                        nx.map(|v| if absolute { v } else { pos.0 + v })
                            .unwrap_or(pos.0),
                        ny.map(|v| if absolute { v } else { pos.1 + v })
                            .unwrap_or(pos.1),
                        nz.map(|v| if absolute { v } else { pos.2 + v })
                            .unwrap_or(pos.2),
                    );
                    segments.push(ToolpathSegment {
                        line_no,
                        rapid: n == 0,
                        from_x_mm: pos.0,
                        from_y_mm: pos.1,
                        from_z_mm: pos.2,
                        to_x_mm: target.0,
                        to_y_mm: target.1,
                        to_z_mm: target.2,
                        feed_mm_min: feed,
                    });
                    let (tx, ty, tz) = target;
                    min_x = min_x.min(tx);
                    max_x = max_x.max(tx);
                    min_y = min_y.min(ty);
                    max_y = max_y.max(ty);
                    min_z = min_z.min(tz);
                    max_z = max_z.max(tz);
                    pos = target;
                }
                2 | 3 => {
                    // Circular arc (G2 CW, G3 CCW) with I/J center offsets; falls back to linear if I/J omitted.
                    seen_motion = true;
                    let unit = if inches { 25.4 } else { 1.0 };
                    let nx = param('X')
                        .map(|v| if absolute { v * unit } else { pos.0 + v * unit })
                        .unwrap_or(pos.0);
                    let ny = param('Y')
                        .map(|v| if absolute { v * unit } else { pos.1 + v * unit })
                        .unwrap_or(pos.1);
                    let nz = param('Z')
                        .map(|v| if absolute { v * unit } else { pos.2 + v * unit })
                        .unwrap_or(pos.2);
                    if let Some(f) = param('F') {
                        feed = f * unit;
                    }
                    let i_off = param('I').map(|v| v * unit);
                    let j_off = param('J').map(|v| v * unit);
                    if i_off.is_some() || j_off.is_some() {
                        let cx = pos.0 + i_off.unwrap_or(0.0);
                        let cy = pos.1 + j_off.unwrap_or(0.0);
                        let r = ((pos.0 - cx).powi(2) + (pos.1 - cy).powi(2)).sqrt();
                        if r > 1e-6 {
                            let a0 = (pos.1 - cy).atan2(pos.0 - cx);
                            let a1 = (ny - cy).atan2(nx - cx);
                            let mut sweep = if n == 2 {
                                // Clockwise: negative angle delta
                                let mut d = a1 - a0;
                                if d >= 0.0 {
                                    d -= std::f64::consts::TAU;
                                }
                                d
                            } else {
                                // Counter-clockwise: positive angle delta
                                let mut d = a1 - a0;
                                if d <= 0.0 {
                                    d += std::f64::consts::TAU;
                                }
                                d
                            };
                            if (nx - pos.0).abs() < 1e-5 && (ny - pos.1).abs() < 1e-5 {
                                sweep = if n == 2 {
                                    -std::f64::consts::TAU
                                } else {
                                    std::f64::consts::TAU
                                };
                            }
                            let steps = 24usize;
                            let mut prev = pos;
                            for s in 1..=steps {
                                let t = s as f64 / steps as f64;
                                let ang = a0 + sweep * t;
                                let px = if s == steps { nx } else { cx + r * ang.cos() };
                                let py = if s == steps { ny } else { cy + r * ang.sin() };
                                let pz = pos.2 + (nz - pos.2) * t;
                                segments.push(ToolpathSegment {
                                    line_no,
                                    rapid: false,
                                    from_x_mm: prev.0,
                                    from_y_mm: prev.1,
                                    from_z_mm: prev.2,
                                    to_x_mm: px,
                                    to_y_mm: py,
                                    to_z_mm: pz,
                                    feed_mm_min: feed,
                                });
                                min_x = min_x.min(px);
                                max_x = max_x.max(px);
                                min_y = min_y.min(py);
                                max_y = max_y.max(py);
                                min_z = min_z.min(pz);
                                max_z = max_z.max(pz);
                                prev = (px, py, pz);
                            }
                            pos = (nx, ny, nz);
                            continue;
                        }
                    }
                    segments.push(ToolpathSegment {
                        line_no,
                        rapid: false,
                        from_x_mm: pos.0,
                        from_y_mm: pos.1,
                        from_z_mm: pos.2,
                        to_x_mm: nx,
                        to_y_mm: ny,
                        to_z_mm: nz,
                        feed_mm_min: feed,
                    });
                    min_x = min_x.min(nx);
                    max_x = max_x.max(nx);
                    min_y = min_y.min(ny);
                    max_y = max_y.max(ny);
                    min_z = min_z.min(nz);
                    max_z = max_z.max(nz);
                    notes.push(format!(
                        "line {line_no}: G{n} arc without I/J approximated as straight move"
                    ));
                    pos = (nx, ny, nz);
                }
                _ => {}
            }
        } else if nx_yz_only(&params) && seen_motion {
            // Modal motion: bare coordinates repeat the last G0/G1.
            let unit = if inches { 25.4 } else { 1.0 };
            let nx = param('X').map(|v| v * unit);
            let ny = param('Y').map(|v| v * unit);
            let nz = param('Z').map(|v| v * unit);
            if let Some(f) = param('F') {
                feed = f * unit;
            }
            let target = (
                nx.map(|v| if absolute { v } else { pos.0 + v })
                    .unwrap_or(pos.0),
                ny.map(|v| if absolute { v } else { pos.1 + v })
                    .unwrap_or(pos.1),
                nz.map(|v| if absolute { v } else { pos.2 + v })
                    .unwrap_or(pos.2),
            );
            segments.push(ToolpathSegment {
                line_no,
                rapid: last_motion_rapid,
                from_x_mm: pos.0,
                from_y_mm: pos.1,
                from_z_mm: pos.2,
                to_x_mm: target.0,
                to_y_mm: target.1,
                to_z_mm: target.2,
                feed_mm_min: feed,
            });
            min_x = min_x.min(target.0);
            max_x = max_x.max(target.0);
            min_y = min_y.min(target.1);
            max_y = max_y.max(target.1);
            min_z = min_z.min(target.2);
            max_z = max_z.max(target.2);
            pos = target;
        }
    }

    if segments.is_empty() {
        min_x = 0.0;
        max_x = 0.0;
        min_y = 0.0;
        max_y = 0.0;
        min_z = 0.0;
        max_z = 0.0;
    }
    Ok((
        ParsedToolpath {
            segments,
            min_x_mm: min_x,
            max_x_mm: max_x,
            min_y_mm: min_y,
            max_y_mm: max_y,
            min_z_mm: min_z,
            max_z_mm: max_z,
        },
        notes,
        seen_units,
        inches,
    ))
}

fn nx_yz_only(params: &[(char, f64)]) -> bool {
    !params.is_empty()
        && params
            .iter()
            .all(|(k, _)| matches!(*k, 'X' | 'Y' | 'Z' | 'F'))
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
        let (path, mut warnings, seen_units, inches) = parse_toolpath(gcode)?;
        let mut errors: Vec<String> = Vec::new();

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
            let code = raw.split(';').next().unwrap_or("").trim().to_uppercase();
            // The whole word: M30 (program end) and M40 are not M3 and M4.
            let m_code = code.strip_prefix('M').and_then(|rest| {
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                digits.parse::<u32>().ok()
            });
            if matches!(m_code, Some(3 | 4)) {
                spindle_on = true;
                if !code.contains('S') && profile.kind == ProfileKind::Cnc {
                    warnings.push(format!("line {line_no}: spindle on without S speed"));
                }
            }
            if m_code == Some(5) {
                spindle_on = false;
            }
            if code.starts_with("M104") || code.starts_with("M109") {
                let s = code
                    .split_whitespace()
                    .find(|t| t.starts_with('S'))
                    .and_then(|t| t[1..].parse::<f64>().ok())
                    .unwrap_or(0.0);
                if profile.kind == ProfileKind::Printer && s > profile.max_nozzle_temp_c {
                    errors.push(format!(
                        "line {line_no}: nozzle {s}C exceeds {t}C ceiling",
                        t = profile.max_nozzle_temp_c
                    ));
                }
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
                ("Y", seg.to_y_mm, 0.0, profile.bed_y_mm),
            ] {
                if v < lo - 1e-6 || v > hi + 1e-6 {
                    errors.push(format!(
                        "line {}: {axis}={v:.2}mm outside 0..{hi:.0}mm envelope ({})",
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
        Ok(parse_toolpath(gcode)?.0)
    }
}

// ---------------------------------------------------------------------------
// Universal Command Bus (ArtCraft Layer 3): one typed enum + one dispatch fn.
// CLI subcommands, MCP tools/call, and the egui GUI all execute this.
// Never panics: failures become JSON values so transports never branch.
// ---------------------------------------------------------------------------

/// Canonical string IDs exposed over MCP `tools/list` and the CLI.
pub const CMD_STATUS: &str = "status";
pub const CMD_PRINTER_STATUS: &str = "printer.status";
pub const CMD_CNC_STATUS: &str = "cnc.status";
pub const CMD_BUS_PINS: &str = "bus.pins";
pub const CMD_GCODE_LINT: &str = "gcode.lint";
pub const CMD_GCODE_PREVIEW: &str = "gcode.preview";
pub const CMD_GCODE_CHECK: &str = "gcode.check";
pub const CMD_GCODE_ESTIMATE: &str = "gcode.estimate";
pub const CMD_PRINTER_LIVE: &str = "printer.live";
pub const CMD_CNC_PROBE: &str = "cnc.probe";
pub const CMD_BUS_PROBE: &str = "bus.probe";
pub const CMD_SCOPE_IDN: &str = "scope.idn";
pub const CMD_LOGIC_CAPTURE: &str = "logic.capture";
pub const CMD_SCOPE_USB: &str = "scope.usb";
pub const CMD_LOGIC_USB: &str = "logic.usb";
pub const CMD_INSTRUMENT_SOURCES: &str = "instrument.sources";
pub const CMD_INSTRUMENT_CAPTURE: &str = "instrument.capture";
pub const CMD_PRINTER_OCTOPRINT: &str = "printer.octoprint";
pub const CMD_PRINTER_PRUSALINK: &str = "printer.prusalink";
pub const CMD_PRINTER_MARLIN: &str = "printer.marlin";
pub const CMD_DMM_SCPI: &str = "dmm.scpi";
pub const CMD_FGEN_SCPI: &str = "fgen.scpi";
pub const CMD_GRBL_JOG: &str = "grbl.jog";
pub const CMD_LIST_PORTS: &str = "ports.list";
pub const CMD_PROJECT_INSPECT: &str = "project.inspect";
pub const CMD_BATCH_STL_AUDIT: &str = "stl.batch_audit";
pub const CMD_DXF_INSPECT: &str = "dxf.inspect";
pub const CMD_MAKERSPACE_PACK: &str = "makerspace.pack";
pub const CMD_CALC_FEEDS: &str = "calc.feeds_speeds";
pub const CMD_CALC_HALL: &str = "calc.hall_magnet";
pub const CMD_CALC_SCREWS: &str = "calc.screw_drills";
pub const CMD_SERIAL_EXCHANGE: &str = "serial.exchange";
pub const CMD_MCU_PROBE: &str = "mcu.probe";
pub const CMD_MCU_FLASH_UF2: &str = "mcu.flash_uf2";
pub const CMD_PRINTER_UPLOAD: &str = "printer.upload_gcode";
pub const CMD_GRBL_STREAM: &str = "grbl.stream_gcode";
pub const CMD_PACKS_LIST: &str = "packs.list";
pub const CMD_PACK_READ: &str = "pack.read";
pub const CMD_BUILD_SHOW: &str = "build.show";
pub const CMD_BUILD_GATES: &str = "build.gates";
pub const CMD_GATE_RUN: &str = "gate.run";

/// One bench instrument that used to be its own MCP server.
pub struct InstrumentSource {
    pub id: &'static str,
    pub former_repo: &'static str,
    pub role: &'static str,
    /// Existing command that already talks to hardware, when there is one.
    pub live_command: Option<&'static str>,
}

/// The seven bench repos folded into this app. A capture from any of them is a file.
pub const INSTRUMENT_SOURCES: &[InstrumentSource] = &[
    InstrumentSource {
        id: "oscilloscope",
        former_repo: "oscilloscope-mcp",
        role: "Waveform. A live trace still goes through scope.usb or scope.idn.",
        live_command: Some(CMD_SCOPE_USB),
    },
    InstrumentSource {
        id: "logic-analyzer",
        former_repo: "logic-analyzer-mcp",
        role: "Digital capture. A live capture still goes through logic.usb or logic.capture.",
        live_command: Some(CMD_LOGIC_USB),
    },
    InstrumentSource {
        id: "multimeter",
        former_repo: "multimeter-mcp",
        role: "Voltage, current, and continuity. Live probe via dmm.scpi.",
        live_command: Some(CMD_DMM_SCPI),
    },
    InstrumentSource {
        id: "function-generator",
        former_repo: "function-generator-mcp",
        role: "Stimulus readout (FREQ?/VOLT?). Live probe via fgen.scpi.",
        live_command: Some(CMD_FGEN_SCPI),
    },
    InstrumentSource {
        id: "spectrum-analyzer",
        former_repo: "spectrum-analyzer-mcp",
        role: "Spectrum sweep. No live analyzer is wired yet.",
        live_command: None,
    },
    InstrumentSource {
        id: "jtag-swd",
        former_repo: "jtag-swd-mcp",
        role: "Debug inspect plan. This command does not halt or flash.",
        live_command: None,
    },
    InstrumentSource {
        id: "bus-pirate",
        former_repo: "bus-pirate-mcp",
        role: "Bus identity. A live probe still goes through bus.probe.",
        live_command: Some(CMD_BUS_PROBE),
    },
];

fn instrument_by_id(id: &str) -> Option<&'static InstrumentSource> {
    INSTRUMENT_SOURCES.iter().find(|s| s.id == id)
}

fn demo_reading(id: &str) -> serde_json::Value {
    match id {
        "oscilloscope" => serde_json::json!({
            "label": "DEMO",
            "unit": "V",
            "samples": [0.0, 1.0, 0.0, -1.0],
            "note": "Not a probe. Use scope.usb or scope.idn for a live instrument."
        }),
        "logic-analyzer" => serde_json::json!({
            "label": "DEMO",
            "channels": {"MOSI": [1, 0, 1, 0], "CLK": [0, 1, 0, 1]},
            "note": "Not a capture. Use logic.usb or logic.capture for a live analyzer."
        }),
        "multimeter" => serde_json::json!({
            "label": "DEMO",
            "volts": null,
            "note": "No meter was read."
        }),
        "function-generator" => serde_json::json!({
            "label": "DEMO",
            "waveform": "sine",
            "hz": 1000,
            "output_driven": false,
            "note": "Plan only. The output was not enabled."
        }),
        "spectrum-analyzer" => serde_json::json!({
            "label": "DEMO",
            "peaks": [],
            "note": "No sweep was run."
        }),
        "jtag-swd" => serde_json::json!({
            "label": "DEMO",
            "halted": false,
            "flashed": false,
            "note": "Inspect plan only. Nothing was halted or flashed."
        }),
        "bus-pirate" => serde_json::json!({
            "label": "DEMO",
            "pins": ["MOSI", "MISO", "CLK", "CS"],
            "note": "Not a live identity. Use bus.probe for the serial instrument."
        }),
        _ => serde_json::json!({"label": "DEMO", "note": "Unknown source."}),
    }
}

/// Write one capture file. Every file from this path is a demo until a live command fills it.
pub fn capture_instrument(source: &str, dir: &str) -> serde_json::Value {
    let Some(spec) = instrument_by_id(source.trim()) else {
        return serde_json::json!({
            "error": format!("unknown instrument '{source}'"),
            "sources": INSTRUMENT_SOURCES.iter().map(|s| s.id).collect::<Vec<_>>(),
        });
    };
    let folder = if dir.trim().is_empty() {
        std::env::var("MAKERCRAFT_CAPTURE_DIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir().join("makercraft-captures"))
    } else {
        std::path::PathBuf::from(dir)
    };
    if let Err(e) = std::fs::create_dir_all(&folder) {
        return serde_json::json!({"error": format!("capture dir: {e}")});
    }
    let path = folder.join(format!("{}.json", spec.id));
    let body = serde_json::json!({
        "source": spec.id,
        "former_repo": spec.former_repo,
        "role": spec.role,
        "live_command": spec.live_command,
        "demo": true,
        "live": false,
        "reading": demo_reading(spec.id),
    });
    let text = match serde_json::to_string_pretty(&body) {
        Ok(t) => t,
        Err(e) => return serde_json::json!({"error": format!("capture encode: {e}")}),
    };
    if let Err(e) = std::fs::write(&path, text) {
        return serde_json::json!({"error": format!("capture write: {e}")});
    }
    serde_json::json!({
        "source": spec.id,
        "former_repo": spec.former_repo,
        "path": path.display().to_string(),
        "demo": true,
        "live": false,
        "live_command": spec.live_command,
    })
}

/// Bounded command bus. New capability = new variant + dispatch arm + test.
#[derive(Debug, Clone)]
pub enum Command {
    Status,
    PrinterStatus,
    CncStatus,
    BusPins,
    GcodeLint {
        gcode: String,
        profile: String,
    },
    GcodePreview {
        gcode: String,
    },
    GcodeCheck {
        gcode: String,
        profile: String,
    },
    GcodeEstimate {
        gcode: String,
        profile: String,
    },
    PrinterLive {
        url: String,
    },
    CncProbe {
        port: String,
    },
    BusProbe {
        port: String,
    },
    ScopeIdn {
        addr: String,
    },
    LogicCapture {
        port: String,
        hz: u32,
        samples: usize,
    },
    ScopeUsb {
        vid: u16,
        pid: u16,
    },
    LogicUsb {
        driver: String,
        hz: u32,
        samples: usize,
        cli: String,
    },
    InstrumentSources,
    InstrumentCapture {
        source: String,
        dir: String,
    },
    PrinterOctoprint {
        url: String,
        api_key: String,
    },
    PrinterPrusalink {
        url: String,
        api_key: String,
    },
    PrinterMarlin {
        port: String,
    },
    DmmScpi {
        addr: String,
    },
    FgenScpi {
        addr: String,
    },
    GrblJog {
        port: String,
        axis: String,
        step_mm: f64,
        feed_mm_min: f64,
        confirm: bool,
    },
    ListPorts,
    ProjectInspect {
        dir: String,
        profile: String,
        material: String,
    },
    BatchStlAudit {
        dir: String,
        profile: String,
        material: String,
    },
    DxfInspect {
        path: String,
        profile: String,
    },
    MakerspacePack {
        project_dir: String,
        out_dir: String,
        printer_profile: String,
        cnc_profile: String,
        material: String,
    },
    CalcFeedsSpeeds {
        material: String,
        tool_dia_mm: f64,
        flutes: u32,
        rpm: f64,
    },
    CalcHallMagnet {
        diameter_mm: f64,
        thickness_mm: f64,
        br_mt: f64,
        gap_mm: f64,
    },
    CalcScrewDrills,
    SerialExchange {
        port: String,
        baud: u32,
        send_line: String,
        read_ms: u64,
    },
    McuProbe,
    McuFlashUf2 {
        uf2_path: String,
        drive: String,
        confirm: bool,
    },
    PrinterUploadGcode {
        firmware: String,
        url: String,
        api_key: String,
        filename: String,
        gcode: String,
        start_print: bool,
        confirm: bool,
    },
    GrblStreamGcode {
        port: String,
        gcode: String,
        confirm: bool,
    },
    /// Data packs in effect: built in, then the user's folder, then `dir` if not empty.
    PacksList {
        dir: String,
    },
    /// One file of one pack as text. `file` is relative to the pack and cannot leave it.
    PackRead {
        kind: String,
        id: String,
        file: String,
        dir: String,
    },
    /// One build pack with its assemblies, totals per process and problems. An empty `id`
    /// selects the build when exactly one is loaded.
    BuildShow {
        dir: String,
        id: String,
    },
    /// Gate state of one build: per assembly, each gate it has, pass, fail, stale or unrun.
    BuildGates {
        dir: String,
        id: String,
    },
    /// Run one gate of one assembly and append the record it produced to the gate history.
    /// The caller cannot supply an outcome; a gate with no check behind it is refused.
    GateRun {
        dir: String,
        id: String,
        assembly: String,
        gate: String,
        profile: String,
    },
    /// Discover parametric geometry source scripts (cad/*.py, SolidCraft *.sc/*.solidcraft, *.cadcraft, *.stencilcraft)
    /// and check source-newer-than-output staleness.
    GeometrySources {
        dir: String,
    },
    /// Plan or confirm-gated regenerate geometry from a parametric source script.
    GeometryRegenerate {
        dir: String,
        script: String,
        params: std::collections::BTreeMap<String, String>,
        out_dir: String,
        confirm: bool,
    },
    /// Probe installed PrusaSlicer / OrcaSlicer CLIs (E3).
    SlicerProbe,
    /// Deterministically pack a project's STL parts onto build plates (E3).
    SlicerPack {
        dir: String,
        profile: String,
    },
    /// Plan (dry-run) or execute (confirm=true) STL slicing and lint output G-code (E3).
    SlicerSlice {
        dir: String,
        stl: String,
        out_gcode: String,
        profile: String,
        layer_height_mm: f64,
        infill_pct: u8,
        confirm: bool,
    },
    /// Record a measured-vs-nominal first-article metrology reading (E8).
    MetrologyRecord {
        dir: String,
        assembly: String,
        part: String,
        printer: String,
        material: String,
        kind: String,
        nominal_mm: f64,
        measured_mm: f64,
        tolerance_mm: f64,
        fits: Option<bool>,
        note: String,
    },
    /// Read metrology records and per-printer hole-shrink compensation hints (E8).
    MetrologyReport {
        dir: String,
    },
    /// Probe embedded firmware/flash toolchain (cargo, elf2uf2-rs, picotool, probe-rs) (E10).
    DeviceBenchProbe,
    /// Plan (dry-run) or execute (confirm=true) Cargo firmware build inside a project (E10).
    FirmwareBuild {
        dir: String,
        firmware_dir: String,
        confirm: bool,
    },
    /// Verify MIDI Note-On events against a note-map plan and optionally record journal/bring_up.jsonl (E10).
    MidiVerify {
        dir: String,
        assembly: String,
        channel: u8,
        start_note: u8,
        count: u8,
        events: Vec<device_bench::MidiEvent>,
    },
    /// Generate a Markdown Build Book from a build pack, gates, plates, and journals (E11).
    BuildBook {
        dir: String,
        id: String,
        profile: String,
        out_rel: String,
        confirm: bool,
    },
    /// Produce a capability & makerspace visit plan from a build pack and city pack (E9).
    BuildPlan {
        dir: String,
        id: String,
        city: String,
        gear_tier: String,
    },
    /// Derive a gate-locked Kanban board from a build pack's assemblies and gate states (E15).
    BuildKanban {
        dir: String,
        id: String,
    },
    /// Check a material against the CO2 laser safety allow/deny list (E12).
    LaserMaterialCheck {
        material: String,
    },
    /// Run CO2 laser preflight on a DXF/SVG file and generate a makerspace job card (E12).
    LaserPreflight {
        file: String,
        material: String,
        thickness_mm: f64,
        profile: String,
    },
    /// List named inspectable agentic workflows (E16).
    WorkflowsList,
    /// Dry-run plan for one agentic workflow showing confirm checkpoints (E16).
    WorkflowPlan {
        id: String,
        dir: String,
    },
    /// Comprehensive read-only first-run onboarding tool & environment probe (E14).
    OnboardingProbe,
    /// Per-layer G-code statistics (Z height, extrusion/travel mm, filament, time) (E4).
    GcodeLayers {
        gcode: String,
    },
    /// Structural diff between two G-code programs (E4).
    GcodeDiff {
        gcode_a: String,
        gcode_b: String,
    },
    /// Generate GRBL 1.1h peck-drilling G-code from DXF circles and lint against CNC profile (E5).
    CamDrillDxf {
        file: String,
        profile: String,
        depth_mm: f64,
        peck_mm: f64,
        safe_z_mm: f64,
        plunge_feed_mm_min: f64,
        spindle_rpm: u32,
        out_gcode: String,
        confirm: bool,
    },
    /// Enqueue a fabrication job in SQLite (E6).
    JobQueueAdd {
        dir: String,
        machine: String,
        title: String,
        file_path: String,
    },
    /// List fabrication jobs from the SQLite queue (E6).
    JobQueueList {
        dir: String,
        state: String,
    },
    /// Update a fabrication job's state (paused/cancelled require confirm=true) (E6).
    JobQueueUpdate {
        dir: String,
        job_id: i64,
        state: String,
        note: String,
        confirm: bool,
    },
    /// Measure Vmin, Vmax, Vpp, Vmean, Vrms, frequency, duty cycle, and rise time on an analog waveform (E7).
    BenchMeasureWaveform {
        samples: Vec<f64>,
        sample_rate_hz: f64,
    },
    /// Decode 8N1 idle-high UART bytes from digital logic samples (E7).
    BenchDecodeUart {
        samples: Vec<u8>,
        sample_rate_hz: f64,
        baud: u32,
    },
    /// Decode SPI Mode 0 MSB-first bytes from SCK/MOSI/(optional CS) logic samples (E7).
    BenchDecodeSpi {
        sck: Vec<u8>,
        mosi: Vec<u8>,
        cs: Option<Vec<u8>>,
    },
    /// Export multi-channel digital logic captures to IEEE 1364 VCD (E7).
    BenchExportVcd {
        channels: Vec<(String, Vec<u8>)>,
        sample_rate_hz: f64,
    },
    /// Plan a laser job: repair, operations, kerf, nesting, estimate, export, job card (E12).
    LaserJob {
        params: Box<laser_job::LaserJobParams>,
    },
    /// Finger-joint box panels for the laser (E12).
    LaserBox {
        params: laser_box::BoxParams,
        out_dir: String,
        confirm: bool,
    },
    /// Kerf and fit test coupon for a sheet thickness (E12).
    LaserKerfCoupon {
        thickness_mm: f64,
        out_dir: String,
        confirm: bool,
    },
    /// Record a measured kerf in the project's journal (E12).
    LaserKerfRecord {
        project_dir: String,
        measurement: laser_kerf::KerfMeasurement,
        confirm: bool,
    },
    /// List the kerf measurements of a project (E12).
    LaserKerfList {
        project_dir: String,
    },
    /// Mill a DXF, SVG or PDF: profiles with tabs and lead-in, pockets, drilled holes (E5).
    CamMill {
        params: Box<cam_mill::MillParams>,
    },
    /// The CAM tool library, with a feed and speed suggestion for a tool and stock (E5).
    CamTools {
        project_dir: String,
        tool: String,
        stock: String,
        max_feed_mm_min: f64,
    },
    /// Browse the catalog: pages, links, workflows and skins of the loaded packs (E13).
    CatalogList {
        dir: String,
        kind: String,
        pack: String,
        tag: String,
        level: String,
    },
    /// Search the catalog; every word of the query has to be found (E13).
    CatalogSearch {
        dir: String,
        query: String,
        kind: String,
        limit: usize,
    },
    /// Check what each pack kind must contain and whether links lead anywhere (E13).
    /// `online` opens the web links too.
    CatalogCheck {
        dir: String,
        online: bool,
    },
}

/// Resolve a profile name without panicking. Unknown => CNC default.
#[must_use]
pub fn pick_profile(name: &str) -> MachineProfile {
    let lower = name.to_lowercase();
    match lower.as_str() {
        "printer" | "ender-3" | "ender3" | "ender_3" => MachineProfile::default_printer(),
        "prusa" | "mk4" | "mk4s" | "prusa_mk4s" | "prusa-mk4s" => MachineProfile::prusa_mk4s(),
        "prusa-xl" | "prusa_xl" | "xl" => MachineProfile::prusa_xl(),
        "bambu" | "x1c" | "p1s" | "bambu_x1c" => MachineProfile::bambu_x1c(),
        "voron" | "voron24" | "voron_24" => MachineProfile::voron_24(),
        "happylab-cnc" | "happylab_cnc" | "portal-cnc" | "portal_cnc" => {
            MachineProfile::happylab_portal_cnc()
        }
        "laser" | "happylab-laser" | "happylab_laser" => MachineProfile::happylab_laser(),
        _ => MachineProfile::default_cnc(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilamentMaterial {
    Pla,
    Petg,
    AbsAsa,
    Tpu95a,
}

impl FilamentMaterial {
    pub const ALL: &'static [FilamentMaterial] =
        &[Self::Pla, Self::Petg, Self::AbsAsa, Self::Tpu95a];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Pla => "PLA (205C / 60C)",
            Self::Petg => "PETG (235C / 75C)",
            Self::AbsAsa => "ABS/ASA (255C / 100C, Enclosed)",
            Self::Tpu95a => "TPU 95A (225C / 50C, Slow)",
        }
    }

    #[must_use]
    pub fn density_g_cm3(self) -> f64 {
        match self {
            Self::Pla => 1.24,
            Self::Petg => 1.27,
            Self::AbsAsa => 1.04,
            Self::Tpu95a => 1.21,
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "petg" => Self::Petg,
            "abs" | "asa" | "abs_asa" | "abs/asa" => Self::AbsAsa,
            "tpu" | "tpu95a" => Self::Tpu95a,
            _ => Self::Pla,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilamentEstimate {
    pub length_mm: f64,
    pub weight_g: f64,
    pub est_cost_eur: f64,
}

/// Estimate 1.75 mm filament usage from G-code `E` words (supports M82/M83).
#[must_use]
pub fn estimate_filament(gcode: &str, mat: FilamentMaterial) -> FilamentEstimate {
    let mut relative_e = false;
    let mut cur_e = 0.0_f64;
    let mut total_e = 0.0_f64;
    for raw in gcode.lines() {
        let line = raw.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let up = line.to_ascii_uppercase();
        if up.starts_with("M83") {
            relative_e = true;
            continue;
        }
        if up.starts_with("M82") {
            relative_e = false;
            continue;
        }
        if up.starts_with("G92") {
            for tok in up.split_whitespace() {
                if let Some(rest) = tok.strip_prefix('E') {
                    if let Ok(v) = rest.parse::<f64>() {
                        cur_e = v;
                    }
                }
            }
            continue;
        }
        if up.starts_with("G0") || up.starts_with("G1") {
            for tok in up.split_whitespace() {
                if let Some(rest) = tok.strip_prefix('E') {
                    if let Ok(v) = rest.parse::<f64>() {
                        if relative_e {
                            if v > 0.0 {
                                total_e += v;
                            }
                        } else {
                            if v > cur_e {
                                total_e += v - cur_e;
                            }
                            cur_e = v;
                        }
                    }
                }
            }
        }
    }
    let area_mm2 = std::f64::consts::PI * (1.75_f64 / 2.0).powi(2);
    let volume_cm3 = (total_e * area_mm2) / 1000.0;
    let weight_g = volume_cm3 * mat.density_g_cm3();
    let est_cost_eur = (weight_g / 1000.0) * 22.0;
    FilamentEstimate {
        length_mm: total_e,
        weight_g,
        est_cost_eur,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StlTriangle {
    pub normal: [f32; 3],
    pub verts: [[f32; 3]; 3],
}

#[derive(Debug, Clone)]
pub struct StlMesh {
    pub name: String,
    pub triangles: Vec<StlTriangle>,
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// Parse either binary or ASCII STL bytes without panicking.
pub fn parse_stl(name: &str, bytes: &[u8]) -> Result<StlMesh, MakerError> {
    if bytes.len() < 15 {
        return Err(MakerError::Parse("STL file too small".to_string()));
    }
    let looks_ascii = bytes.starts_with(b"solid")
        && std::str::from_utf8(&bytes[..bytes.len().min(512)])
            .map(|s| s.contains("facet"))
            .unwrap_or(false);

    let mut tris = Vec::new();
    if looks_ascii {
        let text = std::str::from_utf8(bytes)
            .map_err(|_| MakerError::Parse("invalid UTF-8 in ASCII STL".to_string()))?;
        let mut cur_norm = [0.0_f32, 0.0, 1.0];
        let mut cur_verts: Vec<[f32; 3]> = Vec::with_capacity(3);
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("facet normal") {
                let nums: Vec<f32> = rest
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect();
                if nums.len() == 3 {
                    cur_norm = [nums[0], nums[1], nums[2]];
                }
                cur_verts.clear();
            } else if let Some(rest) = trimmed.strip_prefix("vertex") {
                let nums: Vec<f32> = rest
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect();
                if nums.len() == 3 {
                    cur_verts.push([nums[0], nums[1], nums[2]]);
                    if cur_verts.len() == 3 {
                        tris.push(StlTriangle {
                            normal: cur_norm,
                            verts: [cur_verts[0], cur_verts[1], cur_verts[2]],
                        });
                        cur_verts.clear();
                    }
                }
            }
        }
    } else if bytes.len() >= 84 {
        let count = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
        let max_count = (bytes.len() - 84) / 50;
        let actual = count.min(max_count);
        tris.reserve(actual);
        let read_f32 = |off: usize| -> f32 {
            f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
        };
        for i in 0..actual {
            let base = 84 + i * 50;
            let normal = [read_f32(base), read_f32(base + 4), read_f32(base + 8)];
            let v0 = [
                read_f32(base + 12),
                read_f32(base + 16),
                read_f32(base + 20),
            ];
            let v1 = [
                read_f32(base + 24),
                read_f32(base + 28),
                read_f32(base + 32),
            ];
            let v2 = [
                read_f32(base + 36),
                read_f32(base + 40),
                read_f32(base + 44),
            ];
            tris.push(StlTriangle {
                normal,
                verts: [v0, v1, v2],
            });
        }
    }
    if tris.is_empty() {
        return Err(MakerError::Parse("no triangles found in STL".to_string()));
    }
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for t in &tris {
        for v in &t.verts {
            for ax in 0..3 {
                min[ax] = min[ax].min(v[ax]);
                max[ax] = max[ax].max(v[ax]);
            }
        }
    }
    Ok(StlMesh {
        name: name.to_string(),
        triangles: tris,
        min,
        max,
    })
}

/// Built-in 40x40x25 mm stepped calibration block STL for 3D preview demos.
#[must_use]
pub fn sample_calibration_part_stl() -> StlMesh {
    let mut tris = Vec::new();
    let mut add_box = |x0: f32, y0: f32, z0: f32, x1: f32, y1: f32, z1: f32| {
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            (
                [0.0, 0.0, 1.0],
                [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
            ),
            (
                [0.0, 0.0, -1.0],
                [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
            ),
            (
                [0.0, -1.0, 0.0],
                [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
            ),
            (
                [0.0, 1.0, 0.0],
                [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
            ),
            (
                [-1.0, 0.0, 0.0],
                [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
            ),
            (
                [1.0, 0.0, 0.0],
                [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
            ),
        ];
        for (normal, q) in faces {
            tris.push(StlTriangle {
                normal,
                verts: [q[0], q[1], q[2]],
            });
            tris.push(StlTriangle {
                normal,
                verts: [q[0], q[2], q[3]],
            });
        }
    };
    // Base plate + upper boss (like a stepped MakerCraft test block)
    add_box(80.0, 80.0, 0.0, 140.0, 140.0, 12.0);
    add_box(95.0, 95.0, 12.0, 125.0, 125.0, 28.0);
    StlMesh {
        name: "Calibration Block (60x60x28mm)".to_string(),
        triangles: tris,
        min: [80.0, 80.0, 0.0],
        max: [140.0, 140.0, 28.0],
    }
}

fn encode_report(op: &str, result: Result<ToolpathLintReport, MakerError>) -> serde_json::Value {
    match result {
        Ok(report) => serde_json::to_value(&report)
            .unwrap_or_else(|e| serde_json::json!({"error": format!("{op} encode: {e}")})),
        Err(e) => serde_json::json!({"error": e.to_string()}),
    }
}

/// Dispatch one command headlessly. Never panics.
#[must_use]
pub fn dispatch(cmd: Command) -> serde_json::Value {
    match cmd {
        Command::Status => serde_json::json!({
            "app": "makercraft",
            "version": env!("CARGO_PKG_VERSION"),
            "mode": "pure-rust",
            "reference_rig": MakerEngine::reference_rig(),
            "commands": [
                CMD_STATUS, CMD_PRINTER_STATUS, CMD_CNC_STATUS, CMD_BUS_PINS,
                CMD_GCODE_LINT, CMD_GCODE_PREVIEW, CMD_GCODE_CHECK, CMD_GCODE_ESTIMATE,
                CMD_PRINTER_LIVE, CMD_CNC_PROBE, CMD_BUS_PROBE, CMD_SCOPE_IDN, CMD_LOGIC_CAPTURE,
                CMD_SCOPE_USB, CMD_LOGIC_USB,
                CMD_INSTRUMENT_SOURCES, CMD_INSTRUMENT_CAPTURE,
            ],
            "instruments": INSTRUMENT_SOURCES.iter().map(|s| serde_json::json!({
                "id": s.id,
                "former_repo": s.former_repo,
                "live_command": s.live_command,
            })).collect::<Vec<_>>(),
        }),
        Command::PrinterStatus => serde_json::to_value(MakerEngine::get_printer_status())
            .unwrap_or_else(
                |e| serde_json::json!({"error": format!("printer.status encode: {e}")}),
            ),
        Command::CncStatus => serde_json::to_value(MakerEngine::get_cnc_status())
            .unwrap_or_else(|e| serde_json::json!({"error": format!("cnc.status encode: {e}")})),
        Command::BusPins => serde_json::to_value(MakerEngine::get_bus_pins())
            .unwrap_or_else(|e| serde_json::json!({"error": format!("bus.pins encode: {e}")})),
        Command::GcodeLint { gcode, profile } => encode_report(
            "gcode.lint",
            MakerEngine::lint_gcode_with_profile(&gcode, &pick_profile(&profile)),
        ),
        Command::GcodeCheck { gcode, profile } => encode_report(
            "gcode.check",
            MakerEngine::lint_gcode_with_profile(&gcode, &pick_profile(&profile)),
        ),
        Command::GcodeEstimate { gcode, profile } => {
            match MakerEngine::lint_gcode_with_profile(&gcode, &pick_profile(&profile)) {
                Ok(report) => serde_json::json!({
                    "profile": pick_profile(&profile).name,
                    "segment_count": report.segment_count,
                    "travel_distance_mm": report.travel_distance_mm,
                    "estimated_minutes": report.estimated_minutes,
                    "passes_safety": report.passes_safety,
                    "errors": report.errors,
                    "warnings": report.warnings,
                }),
                Err(e) => serde_json::json!({"error": e.to_string()}),
            }
        }
        Command::GcodePreview { gcode } => match MakerEngine::preview_segments(&gcode) {
            Ok(path) => serde_json::to_value(&path).unwrap_or_else(
                |e| serde_json::json!({"error": format!("gcode.preview encode: {e}")}),
            ),
            Err(e) => serde_json::json!({"error": e.to_string()}),
        },
        Command::PrinterLive { url } => {
            makercraft_hal::live::printer_live(if url.trim().is_empty() {
                None
            } else {
                Some(url)
            })
        }
        Command::CncProbe { port } => makercraft_hal::live::cnc_probe(if port.trim().is_empty() {
            None
        } else {
            Some(port)
        }),
        Command::BusProbe { port } => makercraft_hal::live::bus_probe(if port.trim().is_empty() {
            None
        } else {
            Some(port)
        }),
        Command::ScopeIdn { addr } => makercraft_hal::live::scope_idn(if addr.trim().is_empty() {
            None
        } else {
            Some(addr)
        }),
        Command::LogicCapture { port, hz, samples } => makercraft_hal::live::logic_capture(
            if port.trim().is_empty() {
                None
            } else {
                Some(port)
            },
            hz,
            samples,
        ),
        Command::ScopeUsb { vid, pid } => makercraft_hal::usb::scope_usb(vid, pid),
        Command::LogicUsb {
            driver,
            hz,
            samples,
            cli,
        } => makercraft_hal::usb::logic_usb(
            if driver.trim().is_empty() {
                None
            } else {
                Some(driver)
            },
            hz,
            samples,
            if cli.trim().is_empty() {
                None
            } else {
                Some(cli)
            },
        ),
        Command::InstrumentSources => serde_json::json!({
            "sources": INSTRUMENT_SOURCES.iter().map(|s| serde_json::json!({
                "id": s.id,
                "former_repo": s.former_repo,
                "role": s.role,
                "live_command": s.live_command,
            })).collect::<Vec<_>>(),
        }),
        Command::InstrumentCapture { source, dir } => capture_instrument(&source, &dir),
        Command::PrinterOctoprint { url, api_key } => {
            makercraft_hal::live::printer_octoprint(non_empty_opt(url), non_empty_opt(api_key))
        }
        Command::PrinterPrusalink { url, api_key } => {
            makercraft_hal::live::printer_prusalink(non_empty_opt(url), non_empty_opt(api_key))
        }
        Command::PrinterMarlin { port } => {
            makercraft_hal::live::printer_marlin(non_empty_opt(port))
        }
        Command::DmmScpi { addr } => makercraft_hal::live::dmm_scpi(non_empty_opt(addr)),
        Command::FgenScpi { addr } => makercraft_hal::live::fgen_scpi(non_empty_opt(addr)),
        Command::GrblJog {
            port,
            axis,
            step_mm,
            feed_mm_min,
            confirm,
        } => makercraft_hal::live::grbl_jog(
            non_empty_opt(port),
            &axis,
            step_mm,
            feed_mm_min,
            confirm,
        ),
        Command::ListPorts => makercraft_hal::live::list_serial_ports(),
        Command::ProjectInspect {
            dir,
            profile,
            material,
        } => {
            let mat = FilamentMaterial::from_name(&material);
            match project::inspect_project(std::path::Path::new(&dir), &profile, mat) {
                Ok(report) => serde_json::to_value(report)
                    .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
                Err(e) => serde_json::json!({"error": e.to_string()}),
            }
        }
        Command::BatchStlAudit {
            dir,
            profile,
            material,
        } => {
            let mat = FilamentMaterial::from_name(&material);
            match project::inspect_project(std::path::Path::new(&dir), &profile, mat) {
                Ok(report) => serde_json::json!({
                    "root": report.root,
                    "printer_profile": report.printer_profile,
                    "material": report.material,
                    "total_stl_files": report.total_stl_files,
                    "total_printed_parts": report.total_printed_parts,
                    "total_volume_cm3": report.total_volume_cm3,
                    "total_est_mass_g": report.total_est_mass_g,
                    "total_est_cost_eur": report.total_est_cost_eur,
                    "all_watertight": report.all_watertight,
                    "all_fit_bed": report.all_fit_bed,
                    "stl_audits": report.stl_audits,
                }),
                Err(e) => serde_json::json!({"error": e.to_string()}),
            }
        }
        Command::DxfInspect { path, profile } => match std::fs::read_to_string(&path) {
            Ok(text) => {
                let name = std::path::Path::new(&path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("drawing.dxf");
                match dxf::parse_dxf(name, &text, &profile) {
                    Ok(d) => serde_json::json!({
                        "name": d.name,
                        "entity_count": d.entity_count,
                        "width_mm": d.width_mm,
                        "height_mm": d.height_mm,
                        "hole_diameters": d.hole_diameters,
                        "machine_profile": d.machine_profile,
                        "fits_machine": d.fits_machine,
                        "fit_note": d.fit_note,
                    }),
                    Err(e) => serde_json::json!({"error": e.to_string()}),
                }
            }
            Err(e) => serde_json::json!({"error": format!("read {path}: {e}")}),
        },
        Command::MakerspacePack {
            project_dir,
            out_dir,
            printer_profile,
            cnc_profile,
            material,
        } => {
            let mat = FilamentMaterial::from_name(&material);
            let target = if out_dir.trim().is_empty() {
                std::env::temp_dir().join("makercraft-pack")
            } else {
                std::path::PathBuf::from(&out_dir)
            };
            match dxf::export_makerspace_pack(
                std::path::Path::new(&project_dir),
                &target,
                &printer_profile,
                &cnc_profile,
                mat,
            ) {
                Ok(rep) => serde_json::to_value(rep)
                    .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
                Err(e) => serde_json::json!({"error": e.to_string()}),
            }
        }
        Command::CalcFeedsSpeeds {
            material,
            tool_dia_mm,
            flutes,
            rpm,
        } => calc::cnc_feeds_speeds(&material, tool_dia_mm, flutes, rpm),
        Command::CalcHallMagnet {
            diameter_mm,
            thickness_mm,
            br_mt,
            gap_mm,
        } => calc::hall_magnet_field_mt(diameter_mm, thickness_mm, br_mt, gap_mm),
        Command::CalcScrewDrills => calc::screw_drill_table(),
        Command::PacksList { dir } => packs::list_json(&dir, chrono::Local::now().date_naive()),
        Command::PackRead {
            kind,
            id,
            file,
            dir,
        } => packs::read_json(&kind, &id, &file, &dir),
        Command::BuildShow { dir, id } => builds::show_json(&dir, &id),
        Command::BuildGates { dir, id } => gates::report_json(&dir, &id),
        Command::GateRun {
            dir,
            id,
            assembly,
            gate,
            profile,
        } => gates::run_json(&dir, &id, &assembly, &gate, &profile),
        Command::GeometrySources { dir } => geometry_source::sources_json(&dir),
        Command::GeometryRegenerate {
            dir,
            script,
            params,
            out_dir,
            confirm,
        } => geometry_source::regenerate_json(&dir, &script, &params, &out_dir, confirm),
        Command::SlicerProbe => slicer::probe_json(),
        Command::SlicerPack { dir, profile } => slicer::pack_project_plates(&dir, &profile),
        Command::SlicerSlice {
            dir,
            stl,
            out_gcode,
            profile,
            layer_height_mm,
            infill_pct,
            confirm,
        } => slicer::slice_json(
            &dir,
            &stl,
            &out_gcode,
            &profile,
            layer_height_mm,
            infill_pct,
            confirm,
        ),
        Command::MetrologyRecord {
            dir,
            assembly,
            part,
            printer,
            material,
            kind,
            nominal_mm,
            measured_mm,
            tolerance_mm,
            fits,
            note,
        } => metrology::record_json(
            &dir,
            &assembly,
            &part,
            &printer,
            &material,
            &kind,
            nominal_mm,
            measured_mm,
            tolerance_mm,
            fits,
            &note,
        ),
        Command::MetrologyReport { dir } => metrology::report_json(&dir),
        Command::DeviceBenchProbe => device_bench::probe_json(),
        Command::FirmwareBuild {
            dir,
            firmware_dir,
            confirm,
        } => device_bench::firmware_build_json(&dir, &firmware_dir, confirm),
        Command::MidiVerify {
            dir,
            assembly,
            channel,
            start_note,
            count,
            events,
        } => device_bench::midi_verify_json(&dir, &assembly, channel, start_note, count, &events),
        Command::BuildBook {
            dir,
            id,
            profile,
            out_rel,
            confirm,
        } => build_book::book_json(&dir, &id, &profile, &out_rel, confirm),
        Command::BuildPlan {
            dir,
            id,
            city,
            gear_tier,
        } => planner::plan_json(&dir, &id, &city, &gear_tier),
        Command::BuildKanban { dir, id } => kanban::kanban_json(&dir, &id),
        Command::LaserMaterialCheck { material } => laser::material_check_json(&material),
        Command::LaserPreflight {
            file,
            material,
            thickness_mm,
            profile,
        } => laser::preflight_json(&file, &material, thickness_mm, &profile),
        Command::LaserJob { params } => laser_job::laser_job_json(&params),
        Command::LaserBox {
            params,
            out_dir,
            confirm,
        } => laser_tools::box_json(&params, &out_dir, confirm),
        Command::LaserKerfCoupon {
            thickness_mm,
            out_dir,
            confirm,
        } => laser_tools::coupon_json(thickness_mm, &out_dir, confirm),
        Command::LaserKerfRecord {
            project_dir,
            measurement,
            confirm,
        } => laser_tools::kerf_record_json(&project_dir, &measurement, confirm),
        Command::LaserKerfList { project_dir } => laser_tools::kerf_list_json(&project_dir),
        Command::CamMill { params } => cam_mill::mill_json(&params),
        Command::CamTools {
            project_dir,
            tool,
            stock,
            max_feed_mm_min,
        } => cam_tools::tools_json(&project_dir, &tool, &stock, max_feed_mm_min),
        Command::CatalogList {
            dir,
            kind,
            pack,
            tag,
            level,
        } => catalog::list_json(
            &dir,
            &catalog::Filter {
                kind,
                pack,
                tag,
                level,
            },
        ),
        Command::CatalogSearch {
            dir,
            query,
            kind,
            limit,
        } => catalog::search_json(
            &dir,
            &query,
            &catalog::Filter {
                kind,
                ..catalog::Filter::default()
            },
            limit,
        ),
        Command::CatalogCheck { dir, online } => {
            catalog_check::check_json(&dir, online, chrono::Local::now().date_naive())
        }
        Command::WorkflowsList => workflows::list_json(),
        Command::WorkflowPlan { id, dir } => workflows::plan_json(&id, &dir),
        Command::OnboardingProbe => onboarding::probe_json(),
        Command::GcodeLayers { gcode } => gcode_v2::layers_json(&gcode),
        Command::GcodeDiff { gcode_a, gcode_b } => gcode_v2::diff_json(&gcode_a, &gcode_b),
        Command::CamDrillDxf {
            file,
            profile,
            depth_mm,
            peck_mm,
            safe_z_mm,
            plunge_feed_mm_min,
            spindle_rpm,
            out_gcode,
            confirm,
        } => {
            let params = cam25d::DrillParams {
                profile,
                depth_mm,
                peck_mm,
                safe_z_mm,
                plunge_feed_mm_min,
                spindle_rpm,
                ..cam25d::DrillParams::default()
            };
            cam25d::drill_dxf_json(&file, &params, &out_gcode, confirm)
        }
        Command::JobQueueAdd {
            dir,
            machine,
            title,
            file_path,
        } => job_queue::add_json(&dir, &machine, &title, &file_path),
        Command::JobQueueList { dir, state } => job_queue::list_json(&dir, &state),
        Command::JobQueueUpdate {
            dir,
            job_id,
            state,
            note,
            confirm,
        } => job_queue::update_json(&dir, job_id, &state, &note, confirm),
        Command::BenchMeasureWaveform {
            samples,
            sample_rate_hz,
        } => bench_dsp::measure_waveform_json(&samples, sample_rate_hz),
        Command::BenchDecodeUart {
            samples,
            sample_rate_hz,
            baud,
        } => bench_dsp::decode_uart_json(&samples, sample_rate_hz, baud),
        Command::BenchDecodeSpi { sck, mosi, cs } => {
            bench_dsp::decode_spi_json(&sck, &mosi, cs.as_deref())
        }
        Command::BenchExportVcd {
            channels,
            sample_rate_hz,
        } => bench_dsp::export_vcd_json(&channels, sample_rate_hz),
        Command::SerialExchange {
            port,
            baud,
            send_line,
            read_ms,
        } => makercraft_hal::embedded::serial_exchange(
            non_empty_opt(port),
            baud,
            non_empty_opt(send_line),
            read_ms,
        ),
        Command::McuProbe => makercraft_hal::embedded::mcu_probe_flashers(),
        Command::McuFlashUf2 {
            uf2_path,
            drive,
            confirm,
        } => makercraft_hal::embedded::mcu_flash_uf2(&uf2_path, non_empty_opt(drive), confirm),
        Command::PrinterUploadGcode {
            firmware,
            url,
            api_key,
            filename,
            gcode,
            start_print,
            confirm,
        } => {
            // Safety gate: never upload unsafe printer G-code even if confirm=true.
            match MakerEngine::lint_gcode_with_profile(&gcode, &MachineProfile::default_printer()) {
                Ok(rep) if !rep.passes_safety => serde_json::json!({
                    "uploaded": false,
                    "blocked_by_safety_lint": true,
                    "errors": rep.errors,
                    "message": "refused to upload G-code that failed printer safety lint",
                }),
                Err(e) => serde_json::json!({
                    "uploaded": false,
                    "blocked_by_safety_lint": true,
                    "error": e.to_string(),
                }),
                Ok(_) => makercraft_hal::embedded::printer_upload_gcode(
                    &firmware,
                    non_empty_opt(url),
                    non_empty_opt(api_key),
                    &filename,
                    &gcode,
                    start_print,
                    confirm,
                ),
            }
        }
        Command::GrblStreamGcode {
            port,
            gcode,
            confirm,
        } => {
            // Safety gate: never stream unsafe CNC G-code even if confirm=true.
            match MakerEngine::lint_gcode_with_profile(&gcode, &MachineProfile::default_cnc()) {
                Ok(rep) if !rep.passes_safety => serde_json::json!({
                    "streamed": false,
                    "blocked_by_safety_lint": true,
                    "errors": rep.errors,
                    "message": "refused to stream G-code that failed GRBL CNC safety lint",
                }),
                Err(e) => serde_json::json!({
                    "streamed": false,
                    "blocked_by_safety_lint": true,
                    "error": e.to_string(),
                }),
                Ok(_) => makercraft_hal::embedded::grbl_stream_gcode(
                    non_empty_opt(port),
                    &gcode,
                    confirm,
                ),
            }
        }
    }
}

fn non_empty_opt(s: String) -> Option<String> {
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}
