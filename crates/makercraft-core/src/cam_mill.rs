//! 2.5D milling from a DXF or SVG (E5): outside and inside profiles with tabs and lead-in,
//! pockets, and holes of tool size drilled, as one GRBL program that is linted before it is
//! written. Geometry comes from the shared kernel in [`crate::geom2d`].

use crate::cam_path::{emit_drill, emit_loop, emit_pocket, prepare_loop, Cut, Kind, Loop};
use crate::cam_tools::{builtin, load, suggest, ToolLibrary};
use crate::geom2d::clean::{clean, JOIN_TOL_MM};
use crate::geom2d::offset::{group_parts, offset_part, Corner, Part};
use crate::geom2d::{import_file, BBox, Path2, Pt};
use crate::{pick_profile, MachineProfile, MakerEngine};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MillParams {
    pub file: String,
    /// Machine profile name.
    pub profile: String,
    /// Tool id from the library.
    pub tool: String,
    /// Stock class or material name, for the suggested feeds.
    pub stock: String,
    /// Project folder with an optional `cam_tools.toml`.
    pub project_dir: String,
    /// Depth of cut below the stock top, usually the stock thickness.
    pub depth_mm: f64,
    /// Zero takes the suggestion for tool and stock.
    pub stepdown_mm: f64,
    pub feed_mm_min: f64,
    pub plunge_mm_min: f64,
    pub spindle_rpm: u32,
    pub safe_z_mm: f64,
    /// Holding tabs per outline; zero cuts parts free.
    pub tabs: usize,
    pub tab_width_mm: f64,
    pub tab_height_mm: f64,
    /// Length of the lead-in from the waste side; zero takes the tool diameter.
    pub lead_in_mm: f64,
    /// Pocket ring spacing as a share of the tool diameter.
    pub stepover: f64,
    /// Climb milling instead of conventional.
    pub climb: bool,
    /// Closed paths on a layer whose name contains this are pockets.
    pub pocket_layer: String,
    /// Output file for the G-code.
    pub out: String,
    pub confirm: bool,
}

impl Default for MillParams {
    fn default() -> Self {
        Self {
            file: String::new(),
            profile: "happylab_cnc".to_string(),
            tool: "em6".to_string(),
            stock: "plywood".to_string(),
            project_dir: String::new(),
            depth_mm: 6.0,
            stepdown_mm: 0.0,
            feed_mm_min: 0.0,
            plunge_mm_min: 0.0,
            spindle_rpm: 0,
            safe_z_mm: 10.0,
            tabs: 4,
            tab_width_mm: 6.0,
            tab_height_mm: 1.5,
            lead_in_mm: 0.0,
            stepover: 0.45,
            climb: false,
            pocket_layer: "pocket".to_string(),
            out: String::new(),
            confirm: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MillReport {
    pub ok: bool,
    pub source: String,
    pub machine: String,
    pub tool: String,
    pub tool_diameter_mm: f64,
    pub spindle_rpm: u32,
    pub feed_mm_min: f64,
    pub plunge_mm_min: f64,
    pub depth_mm: f64,
    pub passes: usize,
    pub drilled_holes: usize,
    pub inside_profiles: usize,
    pub outside_profiles: usize,
    pub pockets: usize,
    pub tabs: usize,
    /// What was left out, and why.
    pub skipped: Vec<String>,
    pub warnings: Vec<String>,
    pub assumptions: Vec<String>,
    /// How far the drawing was moved so every tool position is on the table.
    pub origin_shift_mm: [f64; 2],
    pub cut_length_mm: f64,
    pub lint_passed: bool,
    pub lint_errors: Vec<String>,
    pub lint_warnings: Vec<String>,
    pub estimated_minutes: f64,
    pub gcode_lines: usize,
    pub gcode: String,
    pub written_path: Option<String>,
}

/// Centre and diameter when a closed path is a circle: every vertex the same distance from
/// the middle. A flattened circle has its vertices on the true circle, however few they are.
fn as_circle(path: &Path2) -> Option<(Pt, f64)> {
    let b = path.bbox()?;
    if path.points.len() < 6 {
        return None;
    }
    let centre = Pt::new((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0);
    let radii: Vec<f64> = path.points.iter().map(|p| p.dist(centre)).collect();
    let mean = radii.iter().sum::<f64>() / radii.len() as f64;
    let spread = radii.iter().map(|r| (r - mean).abs()).fold(0.0, f64::max);
    (mean > 0.0 && spread <= (0.03 * mean).max(0.05)).then_some((centre, 2.0 * mean))
}

struct Work {
    drills: Vec<Pt>,
    inside: Vec<Loop>,
    outside: Vec<Loop>,
    pockets: Vec<Vec<Loop>>,
}

fn solid(path: &Path2) -> Part {
    Part {
        outer: path.clone(),
        holes: Vec::new(),
    }
}

/// A closed path that is cut on its inside: drilled when it is a circle of tool size, left
/// out when the tool does not fit, profiled otherwise.
fn inside_cut(path: &Path2, d: f64, work: &mut Work, report: &mut MillReport) {
    if let Some((centre, dia)) = as_circle(path) {
        if (dia - d).abs() <= 0.05 * d {
            work.drills.push(centre);
            return;
        }
        if dia < d {
            report.skipped.push(format!(
                "hole of {dia:.2} mm at x {:.1}, y {:.1} is smaller than the {d:.2} mm tool",
                centre.x, centre.y
            ));
            return;
        }
    }
    match offset_part(&solid(path), -d / 2.0, Corner::Round, 0.01) {
        Ok(loops) if !loops.is_empty() => {
            work.inside.extend(loops.into_iter().map(|p| Loop {
                path: p,
                kind: Kind::Inside,
            }));
        }
        _ => {
            let at = path.points.first().copied().unwrap_or(Pt::new(0.0, 0.0));
            report.skipped.push(format!(
                "opening near x {:.1}, y {:.1} is too narrow for the {d:.2} mm tool",
                at.x, at.y
            ));
        }
    }
}

fn collect(paths: &[Path2], p: &MillParams, d: f64, report: &mut MillReport) -> Work {
    let mut work = Work {
        drills: Vec::new(),
        inside: Vec::new(),
        outside: Vec::new(),
        pockets: Vec::new(),
    };
    let key = p.pocket_layer.trim().to_ascii_lowercase();
    let is_pocket =
        |path: &Path2| !key.is_empty() && path.layer.to_ascii_lowercase().contains(&key);
    let (pocket_paths, profile_paths): (Vec<Path2>, Vec<Path2>) =
        paths.iter().cloned().partition(|path| is_pocket(path));

    let (parts, open) = group_parts(&profile_paths);
    if !open.is_empty() {
        report.skipped.push(format!(
            "{} open path(s): a profile needs a closed outline",
            open.len()
        ));
    }
    for part in &parts {
        for hole in &part.holes {
            inside_cut(hole, d, &mut work, report);
        }
        // A lone circle of tool size is a hole to drill, not a disc to cut out.
        if part.holes.is_empty() {
            if let Some((centre, dia)) = as_circle(&part.outer) {
                if (dia - d).abs() <= 0.05 * d {
                    work.drills.push(centre);
                    continue;
                }
            }
        }
        match offset_part(&solid(&part.outer), d / 2.0, Corner::Round, 0.01) {
            Ok(loops) => work.outside.extend(loops.into_iter().map(|path| Loop {
                path,
                kind: Kind::Outside,
            })),
            Err(e) => report
                .skipped
                .push(format!("an outline could not be offset: {e}")),
        }
    }

    let (pockets, _) = group_parts(&pocket_paths);
    let step = (p.stepover.clamp(0.1, 0.9)) * d;
    for pocket in &pockets {
        let mut rings: Vec<Loop> = Vec::new();
        let mut inset = d / 2.0;
        while rings.len() < 2000 {
            match offset_part(pocket, -inset, Corner::Round, 0.01) {
                Ok(loops) if !loops.is_empty() => {
                    rings.extend(loops.into_iter().map(|path| Loop {
                        path,
                        kind: Kind::Pocket,
                    }));
                }
                _ => break,
            }
            inset += step;
        }
        if rings.is_empty() {
            report
                .skipped
                .push(format!("a pocket is too narrow for the {d:.2} mm tool"));
        } else {
            // Innermost ring first, working outward to the wall.
            rings.reverse();
            work.pockets.push(rings);
        }
    }
    work
}

fn nearest_order<T>(mut items: Vec<T>, start: Pt, at: impl Fn(&T) -> Pt) -> Vec<T> {
    let mut out = Vec::with_capacity(items.len());
    let mut head = start;
    while !items.is_empty() {
        let mut best = (0, f64::MAX);
        for (i, item) in items.iter().enumerate() {
            let d = head.dist(at(item));
            if d < best.1 {
                best = (i, d);
            }
        }
        let item = items.swap_remove(best.0);
        head = at(&item);
        out.push(item);
    }
    out
}

fn library(p: &MillParams) -> Result<ToolLibrary, String> {
    if p.project_dir.trim().is_empty() {
        Ok(builtin())
    } else {
        load(Path::new(p.project_dir.trim()))
    }
}

/// Generate the milling program.
pub fn mill_file(p: &MillParams) -> Result<MillReport, String> {
    let prof: MachineProfile = if p.profile.trim().is_empty() {
        MachineProfile::happylab_portal_cnc()
    } else {
        pick_profile(&p.profile)
    };
    let lib = library(p)?;
    let tool = lib
        .tool(&p.tool)
        .ok_or_else(|| format!("no tool with id '{}' in the library", p.tool))?
        .clone();
    let d = tool.diameter_mm;
    let mut report = MillReport {
        source: p.file.replace('\\', "/"),
        machine: prof.name.clone(),
        tool: tool.name.clone(),
        tool_diameter_mm: d,
        ..MillReport::default()
    };
    if !(p.depth_mm > 0.0 && p.depth_mm.is_finite()) {
        return Err("depth_mm must be above zero".to_string());
    }
    let suggestion = lib
        .stock(&p.stock)
        .map(|s| suggest(&tool, s, prof.max_feedrate_mm_min));
    let need_suggestion = p.feed_mm_min <= 0.0
        || p.plunge_mm_min <= 0.0
        || p.stepdown_mm <= 0.0
        || p.spindle_rpm == 0;
    if need_suggestion {
        match &suggestion {
            Some(s) => report.assumptions.clone_from(&s.assumptions),
            None => {
                return Err(format!(
                    "no stock class for '{}': give feed_mm_min, plunge_mm_min, stepdown_mm and spindle_rpm, or a stock from the library",
                    p.stock
                ))
            }
        }
    }
    let pick = |given: f64, from: fn(&crate::cam_tools::CutSuggestion) -> f64| {
        if given > 0.0 {
            given
        } else {
            suggestion.as_ref().map_or(0.0, from)
        }
    };
    let cut = Cut {
        depth: p.depth_mm,
        stepdown: pick(p.stepdown_mm, |s| s.stepdown_mm).max(0.05),
        feed: pick(p.feed_mm_min, |s| s.feed_mm_min).clamp(30.0, prof.max_feedrate_mm_min),
        plunge: pick(p.plunge_mm_min, |s| s.plunge_mm_min).clamp(30.0, prof.max_feedrate_mm_min),
        safe_z: p.safe_z_mm.max(prof.safe_z_mm).max(5.0),
        tool_d: d,
        tabs: p.tabs,
        tab_width: p.tab_width_mm.max(1.0),
        tab_height: p.tab_height_mm.clamp(0.2, p.depth_mm),
        lead: if p.lead_in_mm > 0.0 { p.lead_in_mm } else { d },
        climb: p.climb,
    };
    report.spindle_rpm = if p.spindle_rpm > 0 {
        p.spindle_rpm
    } else {
        suggestion.as_ref().map_or(12000, |s| s.spindle_rpm)
    };
    report.feed_mm_min = cut.feed;
    report.plunge_mm_min = cut.plunge;
    report.depth_mm = cut.depth;
    report.passes = cut.levels().len();
    if cut.depth > tool.flute_length_mm {
        report.warnings.push(format!(
            "Depth {} mm is more than the {} mm cutting length of the tool; the shank will rub.",
            cut.depth, tool.flute_length_mm
        ));
    }

    let mut drawing = import_file(Path::new(&p.file))?;
    if !drawing.units_known {
        report
            .warnings
            .push("The file does not state its units; millimetres were assumed.".to_string());
    }
    clean(&mut drawing, JOIN_TOL_MM);
    let mut work = collect(&drawing.paths, p, d, &mut report);
    if work.drills.is_empty()
        && work.inside.is_empty()
        && work.outside.is_empty()
        && work.pockets.is_empty()
    {
        return Err(format!(
            "nothing to mill in {}: no closed outline the {d:.2} mm tool fits",
            p.file
        ));
    }

    // Choose start points and lead-ins, then make sure every tool position is on the table.
    let outlines: Vec<Path2> = work.outside.iter().map(|l| l.path.clone()).collect();
    let mut plans = Vec::new();
    for l in work.inside.iter().chain(work.outside.iter()) {
        plans.push(prepare_loop(l, &cut, &outlines));
    }
    let mut bounds: Option<BBox> = None;
    let mut grow = |pts: &[Pt]| {
        if let Some(b) = BBox::of_points(pts) {
            bounds = Some(bounds.map_or(b, |o| o.union(&b)));
        }
    };
    grow(&work.drills);
    for plan in &plans {
        grow(&plan.path.points);
        grow(&[plan.lead]);
    }
    for ring in work.pockets.iter().flatten() {
        grow(&ring.path.points);
    }
    let (dx, dy) = bounds.map_or((0.0, 0.0), |b| ((-b.min_x).max(0.0), (-b.min_y).max(0.0)));
    report.origin_shift_mm = [dx, dy];
    if dx > 0.0 || dy > 0.0 {
        for pt in &mut work.drills {
            *pt = Pt::new(pt.x + dx, pt.y + dy);
        }
        for plan in &mut plans {
            plan.path.translate(dx, dy);
            plan.lead = Pt::new(plan.lead.x + dx, plan.lead.y + dy);
        }
        for ring in work.pockets.iter_mut().flatten() {
            ring.path.translate(dx, dy);
        }
        report.warnings.push(format!(
            "The drawing was moved by x {dx:.2}, y {dy:.2} mm so the tool stays on the table; zero the machine with that in mind."
        ));
    }

    let name = Path::new(&p.file)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("drawing");
    let mut g = String::new();
    let _ = writeln!(g, "; MakerCraft 2.5D CAM milling program (E5)");
    let _ = writeln!(g, "; Source: {name} | Machine: {}", prof.name);
    let _ = writeln!(
        g,
        "; Tool: {} | Depth: -{:.2} mm in {} pass(es) | Feed {:.0} / plunge {:.0} mm/min",
        tool.name, cut.depth, report.passes, cut.feed, cut.plunge
    );
    let _ = writeln!(
        g,
        "; Zero: X0 Y0 at the lower left of the job, Z0 on the stock top"
    );
    let _ = writeln!(g, "G21 ; millimeters");
    let _ = writeln!(g, "G90 ; absolute positioning");
    let _ = writeln!(g, "G17 ; XY plane");
    let _ = writeln!(g, "G0 Z{:.2}", cut.safe_z);
    let _ = writeln!(g, "M3 S{}", report.spindle_rpm);

    let mut head = Pt::new(0.0, 0.0);
    let drills = nearest_order(std::mem::take(&mut work.drills), head, |pt| *pt);
    for (i, at) in drills.iter().enumerate() {
        emit_drill(&mut g, *at, i + 1, &cut);
        head = *at;
    }
    report.drilled_holes = drills.len();

    for (i, rings) in work.pockets.iter().enumerate() {
        report.cut_length_mm += emit_pocket(&mut g, rings, i + 1, &cut, &mut head);
    }
    report.pockets = work.pockets.len();

    // Openings before outlines, so a part is still held while its holes are cut.
    let inside_count = work.inside.len();
    let mut ordered = Vec::new();
    let outside = plans.split_off(inside_count);
    for group in [plans, outside] {
        let sorted = nearest_order(group, head, |plan| plan.lead);
        if let Some(last) = sorted.last() {
            head = last.path.points.first().copied().unwrap_or(head);
        }
        ordered.extend(sorted);
    }
    for (i, plan) in ordered.iter().enumerate() {
        let done = emit_loop(&mut g, plan, i + 1, &cut);
        report.cut_length_mm += done.length_mm;
        report.tabs += done.tabs;
        if let Some(w) = done.warning {
            report.warnings.push(w);
        }
        match plan.kind {
            Kind::Outside => report.outside_profiles += 1,
            _ => report.inside_profiles += 1,
        }
    }
    if p.tabs == 0 && report.outside_profiles > 0 {
        report.warnings.push(
            "No tabs: parts come loose on the last pass. Hold them with tape or screws in the waste.".to_string(),
        );
    }
    let _ = writeln!(g, "M5 ; spindle off");
    let _ = writeln!(g, "G0 X0.000 Y0.000");
    let _ = writeln!(g, "M30 ; program end");

    let lint = MakerEngine::lint_gcode_with_profile(&g, &prof).map_err(|e| e.to_string())?;
    report.lint_passed = lint.passes_safety && lint.errors.is_empty();
    report.ok = report.lint_passed;
    report.estimated_minutes = (lint.estimated_minutes * 10.0).round() / 10.0;
    report.gcode_lines = lint.total_lines;
    report.lint_errors = lint.errors;
    report.lint_warnings = lint.warnings;
    report.cut_length_mm = report.cut_length_mm.round();
    if p.confirm {
        if !report.lint_passed {
            return Err(format!(
                "Refusing to write unsafe G-code: {}",
                report.lint_errors.join("; ")
            ));
        }
        if p.out.trim().is_empty() {
            return Err("out is required to write the G-code".to_string());
        }
        let out = Path::new(p.out.trim());
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(out, &g).map_err(|e| e.to_string())?;
        report.written_path = Some(out.to_string_lossy().replace('\\', "/"));
    }
    report.gcode = g;
    Ok(report)
}

#[must_use]
pub fn mill_json(p: &MillParams) -> serde_json::Value {
    if p.file.trim().is_empty() {
        return serde_json::json!({"error": "file is required"});
    }
    match mill_file(p) {
        Ok(r) => {
            serde_json::to_value(&r).unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
        }
        Err(e) => serde_json::json!({"error": e}),
    }
}
