//! What a drawing asks the mill to do (E5): holes to drill, loops to profile inside and
//! outside, pockets as rings, and the loops at final size when a finish allowance is set.

use crate::cam_mill::{MillParams, MillReport};
use crate::cam_path::{Kind, Loop};
use crate::geom2d::offset::{group_parts, offset_part, Corner, Part};
use crate::geom2d::{Path2, Pt};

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

pub(crate) struct Work {
    pub(crate) drills: Vec<Pt>,
    pub(crate) inside: Vec<Loop>,
    pub(crate) outside: Vec<Loop>,
    pub(crate) pockets: Vec<Vec<Loop>>,
    /// Loops at final size, cut in one full-depth pass after the roughing loops. Empty
    /// without a finish allowance.
    pub(crate) inside_finish: Vec<Loop>,
    pub(crate) outside_finish: Vec<Loop>,
    /// Wall loops of each pocket, same order as `pockets`.
    pub(crate) walls: Vec<Vec<Loop>>,
}

/// Tool-centre loops for one outline: `delta` is the tool radius, negative for an inside
/// cut. With a finish allowance `f` the first list stays `f` away from the wall and the
/// second is at final size; where the tool does not fit with the allowance, the cut goes to
/// size directly.
fn rough_and_finish(path: &Path2, delta: f64, f: f64, kind: Kind) -> (Vec<Loop>, Vec<Loop>) {
    let at = |delta: f64| -> Vec<Loop> {
        offset_part(&solid(path), delta, Corner::Round, 0.01)
            .unwrap_or_default()
            .into_iter()
            .map(|path| Loop { path, kind })
            .collect()
    };
    let size = at(delta);
    if f <= 0.0 {
        return (size, Vec::new());
    }
    let rough = at(delta + f * delta.signum());
    if rough.is_empty() {
        (size, Vec::new())
    } else {
        (rough, size)
    }
}

fn solid(path: &Path2) -> Part {
    Part {
        outer: path.clone(),
        holes: Vec::new(),
    }
}

/// A closed path that is cut on its inside: drilled when it is a circle of tool size, left
/// out when the tool does not fit, profiled otherwise.
fn inside_cut(path: &Path2, d: f64, f: f64, work: &mut Work, report: &mut MillReport) {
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
    let (rough, finish) = rough_and_finish(path, -d / 2.0, f, Kind::Inside);
    if rough.is_empty() {
        let at = path.points.first().copied().unwrap_or(Pt::new(0.0, 0.0));
        report.skipped.push(format!(
            "opening near x {:.1}, y {:.1} is too narrow for the {d:.2} mm tool",
            at.x, at.y
        ));
    }
    work.inside.extend(rough);
    work.inside_finish.extend(finish);
}

pub(crate) fn collect(paths: &[Path2], p: &MillParams, d: f64, report: &mut MillReport) -> Work {
    let mut work = Work {
        drills: Vec::new(),
        inside: Vec::new(),
        outside: Vec::new(),
        pockets: Vec::new(),
        inside_finish: Vec::new(),
        outside_finish: Vec::new(),
        walls: Vec::new(),
    };
    // More allowance than a quarter of the tool is not a finishing cut any more.
    let f = if p.finish_mm.is_finite() {
        p.finish_mm.clamp(0.0, d / 4.0)
    } else {
        0.0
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
            inside_cut(hole, d, f, &mut work, report);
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
        let (rough, finish) = rough_and_finish(&part.outer, d / 2.0, f, Kind::Outside);
        if rough.is_empty() {
            report
                .skipped
                .push("an outline could not be offset by the tool radius".to_string());
        }
        work.outside.extend(rough);
        work.outside_finish.extend(finish);
    }

    let (pockets, _) = group_parts(&pocket_paths);
    let step = (p.stepover.clamp(0.1, 0.9)) * d;
    for pocket in &pockets {
        let ring_at = |inset: f64| -> Vec<Loop> {
            offset_part(pocket, -inset, Corner::Round, 0.01)
                .unwrap_or_default()
                .into_iter()
                .map(|path| Loop {
                    path,
                    kind: Kind::Pocket,
                })
                .collect()
        };
        // With an allowance the rings stay off the wall and the wall is cut last, unless the
        // pocket is too narrow for that.
        let wall = if f > 0.0 && !ring_at(d / 2.0 + f).is_empty() {
            ring_at(d / 2.0)
        } else {
            Vec::new()
        };
        let mut rings: Vec<Loop> = Vec::new();
        let mut inset = if wall.is_empty() {
            d / 2.0
        } else {
            d / 2.0 + f
        };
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
            work.walls.push(wall);
        }
    }
    work
}
