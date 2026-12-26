//! 2.5D milling from a DXF, SVG or PDF (E5): outside and inside profiles with tabs and lead-in,
//! pockets, and holes of tool size drilled, as one GRBL program that is linted before it is
//! written. Geometry comes from the shared kernel in [`crate::geom2d`].

use crate::cam_collect::collect;
use crate::cam_finish::prepare_finish;
use crate::cam_path::{emit_drill, emit_loop, emit_pocket, emit_wall, prepare_loop, Cut, Kind};
use crate::cam_tools::{builtin, load, suggest, ToolLibrary};
use crate::geom2d::clean::{clean, JOIN_TOL_MM};
use crate::geom2d::{import_file, BBox, Path2, Pt};
use crate::{find_profile, MachineProfile, MakerEngine};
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
    /// Go down along the path at `ramp_angle_deg` instead of plunging straight down.
    pub ramp: bool,
    pub ramp_angle_deg: f64,
    /// Stock left on walls by the roughing passes and taken off in one full-depth pass.
    /// Zero cuts to size directly.
    pub finish_mm: f64,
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
            ramp: true,
            ramp_angle_deg: 3.0,
            finish_mm: 0.0,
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
    /// Full-depth finishing passes along walls.
    pub finish_passes: usize,
    /// How the tool enters the stock: `ramp` or `plunge`.
    pub entry: String,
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
        find_profile(&p.profile).map_err(|e| e.to_string())?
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
        ramp: p.ramp,
        ramp_angle_deg: p.ramp_angle_deg.clamp(0.5, 30.0),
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
    if drawing.text_elements > 0 {
        report.warnings.push(format!(
            "{} piece(s) of live text will not be milled. Convert text to paths in the drawing program.",
            drawing.text_elements
        ));
    }
    if !drawing.skipped.is_empty() {
        report.warnings.push(format!(
            "Not turned into paths: {}.",
            drawing.skipped.join(", ")
        ));
    }
    report.warnings.append(&mut drawing.notes);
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
        let mut plan = prepare_loop(l, &cut, &outlines);
        if cut.ramp {
            // A ramp starts on the path itself.
            plan.lead = plan.path.points.first().copied().unwrap_or(plan.lead);
        }
        plans.push(plan);
    }
    // A finishing pass is one cut at full depth. It starts in the slot the roughing pass
    // left, so it plunges there and needs no ramp.
    let allowance = if p.finish_mm.is_finite() {
        p.finish_mm.clamp(0.0, d / 4.0)
    } else {
        0.0
    };
    let finish_cut = Cut {
        stepdown: cut.depth,
        lead: allowance,
        ramp: false,
        ..cut.clone()
    };
    let mut finish_inside: Vec<_> = work
        .inside_finish
        .iter()
        .map(|l| prepare_finish(l, &cut, &plans))
        .collect();
    let mut finish_outside: Vec<_> = work
        .outside_finish
        .iter()
        .map(|l| prepare_finish(l, &cut, &plans))
        .collect();
    report.entry = if cut.ramp { "ramp" } else { "plunge" }.to_string();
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
    // Finish loops lie inside the roughing loops, so they cannot widen the bounds.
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
        for ring in work.walls.iter_mut().flatten() {
            ring.path.translate(dx, dy);
        }
        for plan in finish_inside.iter_mut().chain(finish_outside.iter_mut()) {
            plan.path.translate(dx, dy);
            plan.lead = Pt::new(plan.lead.x + dx, plan.lead.y + dy);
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
        if let Some(wall) = work.walls.get(i).filter(|w| !w.is_empty()) {
            report.cut_length_mm += emit_wall(&mut g, wall, i + 1, &cut, &mut head);
            report.finish_passes += wall.len();
        }
    }
    report.pockets = work.pockets.len();

    // Openings before outlines, so a part is still held while its holes are cut. Within
    // each group the roughing loops come first, then their finishing passes.
    let inside_count = work.inside.len();
    let outside = plans.split_off(inside_count);
    let groups = [
        (plans, false),
        (std::mem::take(&mut finish_inside), true),
        (outside, false),
        (std::mem::take(&mut finish_outside), true),
    ];
    let mut number = 0;
    let mut rough_tabs = 0;
    for (group, finishing) in groups {
        let sorted = nearest_order(group, head, |plan| plan.lead);
        for plan in &sorted {
            number += 1;
            if finishing {
                let _ = writeln!(
                    g,
                    "; Finishing pass, {allowance:.2} mm off the wall at full depth"
                );
            }
            let done = emit_loop(
                &mut g,
                plan,
                number,
                if finishing { &finish_cut } else { &cut },
            );
            report.cut_length_mm += done.length_mm;
            head = plan.path.points.first().copied().unwrap_or(head);
            if finishing {
                report.finish_passes += 1;
                // Tabs of an outline are counted once, on the pass that ends at final size.
                report.tabs += done.tabs;
                continue;
            }
            if plan.kind == Kind::Outside {
                report.outside_profiles += 1;
                rough_tabs += done.tabs;
            } else {
                report.inside_profiles += 1;
            }
            if let Some(w) = done.warning {
                report.warnings.push(w);
            }
        }
    }
    if work.outside_finish.is_empty() {
        report.tabs += rough_tabs;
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
