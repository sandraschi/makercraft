//! Parts (an outline with its holes) and offsetting them, over `craft-pathops`.
//!
//! Used for kerf compensation on the laser and for tool-radius paths in CAM. A positive
//! distance grows the part: the outline moves outward and its holes get smaller.

use super::convert::bez_to_polylines;
use super::{Path2, Pt};
use craft_geom::{PathData, Point, SubPath};
use craft_pathops::{try_offset_path, Join, PathOpsError};

/// One closed outline with the holes cut into it.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub outer: Path2,
    pub holes: Vec<Path2>,
}

impl Part {
    /// Area of material: outline minus holes.
    #[must_use]
    pub fn area(&self) -> f64 {
        self.outer.area() - self.holes.iter().map(Path2::area).sum::<f64>()
    }
}

/// Sort closed paths into parts by how they sit inside each other: a path inside an odd
/// number of others is a hole of the smallest one around it; a path inside an even number is
/// a part of its own (an island inside a hole included). Open paths are returned apart.
#[must_use]
pub fn group_parts(paths: &[Path2]) -> (Vec<Part>, Vec<Path2>) {
    let closed: Vec<&Path2> = paths
        .iter()
        .filter(|p| p.closed && p.points.len() >= 3)
        .collect();
    let open: Vec<Path2> = paths
        .iter()
        .filter(|p| !(p.closed && p.points.len() >= 3))
        .cloned()
        .collect();
    // For each closed path, the paths that contain its first point.
    let around: Vec<Vec<usize>> = closed
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let probe = p.points[0];
            closed
                .iter()
                .enumerate()
                .filter(|(j, c)| *j != i && c.contains(probe))
                .map(|(j, _)| j)
                .collect()
        })
        .collect();
    let mut parts: Vec<(usize, Part)> = Vec::new();
    for (i, p) in closed.iter().enumerate() {
        if around[i].len().is_multiple_of(2) {
            parts.push((
                i,
                Part {
                    outer: (*p).clone(),
                    holes: Vec::new(),
                },
            ));
        }
    }
    for (i, p) in closed.iter().enumerate() {
        if !around[i].len().is_multiple_of(2) {
            // The parent is the smallest path around it.
            let parent = around[i].iter().copied().min_by(|a, b| {
                closed[*a]
                    .area()
                    .partial_cmp(&closed[*b].area())
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            if let Some(slot) = parts.iter_mut().find(|(k, _)| Some(*k) == parent) {
                slot.1.holes.push((*p).clone());
            }
        }
    }
    (parts.into_iter().map(|(_, p)| p).collect(), open)
}

/// How offset corners are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    /// Sharp corners stay sharp (up to a limit); right for kerf compensation.
    Sharp,
    /// Corners are rounded with the offset distance; right for a round tool.
    Round,
}

fn subpath(path: &Path2, counter_clockwise: bool) -> SubPath {
    let mut points: Vec<Point> = path.points.iter().map(|p| Point::new(p.x, p.y)).collect();
    if (path.signed_area() > 0.0) != counter_clockwise {
        points.reverse();
    }
    SubPath::polyline(&points, true)
}

fn explain(e: PathOpsError) -> String {
    match e {
        PathOpsError::NonFinite => "the outline has a coordinate that is not a number",
        PathOpsError::OpenPath => "the outline is not closed",
        PathOpsError::Degenerate => "the outline has no area",
        PathOpsError::TooComplex => "the outline is too complex to offset",
    }
    .to_string()
}

/// Offset a part by `delta_mm` (positive grows it). The result is closed paths: outlines
/// counter-clockwise, holes clockwise. It is empty when the part vanishes, and can be
/// several outlines when an inset splits it.
pub fn offset_part(
    part: &Part,
    delta_mm: f64,
    corner: Corner,
    tol_mm: f64,
) -> Result<Vec<Path2>, String> {
    let mut subpaths = vec![subpath(&part.outer, true)];
    subpaths.extend(part.holes.iter().map(|h| subpath(h, false)));
    let shape = PathData::new(subpaths);
    if delta_mm.abs() < 1e-9 {
        let mut same = vec![part.outer.clone()];
        same.extend(part.holes.iter().cloned());
        return Ok(same);
    }
    let join = match corner {
        Corner::Sharp => Join::Miter,
        Corner::Round => Join::Round,
    };
    let result = try_offset_path(&shape, delta_mm, join, 4.0).map_err(explain)?;
    let mut out = Vec::new();
    for (points, closed) in bez_to_polylines(&result.to_bezpath(), tol_mm) {
        if !closed || points.len() < 3 {
            continue;
        }
        let mut path = Path2::new(points, true);
        path.layer.clone_from(&part.outer.layer);
        path.stroke = part.outer.stroke;
        // A sliver left by rounding is not a path worth cutting.
        if path.area() > 1e-6 {
            out.push(path);
        }
    }
    Ok(out)
}

/// A point that lies on the path at `along_mm` from its start, and the unit direction there.
#[must_use]
pub fn point_at(path: &Path2, along_mm: f64) -> Option<(Pt, (f64, f64))> {
    let n = path.points.len();
    if n < 2 {
        return None;
    }
    let segments = if path.closed { n } else { n - 1 };
    let mut left = along_mm.max(0.0);
    for i in 0..segments {
        let (a, b) = (path.points[i], path.points[(i + 1) % n]);
        let len = a.dist(b);
        if len <= 1e-12 {
            continue;
        }
        if left <= len || i + 1 == segments {
            let t = (left / len).min(1.0);
            let dir = ((b.x - a.x) / len, (b.y - a.y) / len);
            return Some((Pt::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t), dir));
        }
        left -= len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom2d::{circle_path, rect_path};

    fn plate_with_hole() -> Part {
        Part {
            outer: rect_path(0.0, 0.0, 100.0, 60.0),
            holes: vec![circle_path(50.0, 30.0, 10.0, 0.01)],
        }
    }

    #[test]
    fn nested_paths_become_a_part_with_a_hole_and_an_island_of_its_own() {
        let paths = vec![
            circle_path(50.0, 30.0, 10.0, 0.05),
            rect_path(0.0, 0.0, 100.0, 60.0),
            circle_path(50.0, 30.0, 3.0, 0.05),
            rect_path(200.0, 0.0, 10.0, 10.0),
            Path2::new(vec![Pt::new(0.0, 0.0), Pt::new(5.0, 5.0)], false),
        ];
        let (parts, open) = group_parts(&paths);
        assert_eq!(open.len(), 1);
        assert_eq!(parts.len(), 3);
        let plate = parts.iter().find(|p| p.outer.area() > 5000.0);
        assert!(plate.is_some_and(|p| p.holes.len() == 1));
        assert!(parts.iter().filter(|p| p.holes.is_empty()).count() == 2);
    }

    #[test]
    fn growing_moves_the_outline_out_and_makes_the_hole_smaller() {
        let part = plate_with_hole();
        let grown = offset_part(&part, 0.1, Corner::Sharp, 0.005);
        assert!(grown.is_ok(), "{grown:?}");
        let grown = grown.unwrap_or_default();
        assert_eq!(grown.len(), 2);
        let (parts, _) = group_parts(&grown);
        assert_eq!(parts.len(), 1);
        let p = &parts[0];
        // Sharp corners: the outline is exactly 0.2 mm larger each way.
        assert!(
            (p.outer.area() - 100.2 * 60.2).abs() < 0.05,
            "{}",
            p.outer.area()
        );
        let hole_r = (p.holes[0].area() / std::f64::consts::PI).sqrt();
        assert!((hole_r - 9.9).abs() < 0.02, "{hole_r}");
    }

    #[test]
    fn round_corners_cost_the_corner_area() {
        let part = Part {
            outer: rect_path(0.0, 0.0, 20.0, 20.0),
            holes: Vec::new(),
        };
        let grown = offset_part(&part, 2.0, Corner::Round, 0.005).unwrap_or_default();
        assert_eq!(grown.len(), 1);
        // 24 x 24 minus four corner squares plus a full circle of radius 2.
        let expect = 24.0 * 24.0 - 16.0 + std::f64::consts::PI * 4.0;
        assert!(
            (grown[0].area() - expect).abs() < 0.1,
            "{}",
            grown[0].area()
        );
    }

    #[test]
    fn an_inset_larger_than_the_part_leaves_nothing() {
        let part = Part {
            outer: rect_path(0.0, 0.0, 10.0, 4.0),
            holes: Vec::new(),
        };
        let gone = offset_part(&part, -3.0, Corner::Round, 0.01);
        assert!(gone.is_ok_and(|g| g.is_empty()));
        let left = offset_part(&part, -1.0, Corner::Sharp, 0.01).unwrap_or_default();
        assert_eq!(left.len(), 1);
        assert!((left[0].area() - 8.0 * 2.0).abs() < 0.01);
    }

    #[test]
    fn point_at_walks_along_the_path() {
        let sq = rect_path(0.0, 0.0, 10.0, 10.0);
        let hit = point_at(&sq, 15.0);
        assert!(hit.is_some());
        if let Some((p, dir)) = hit {
            assert!((p.x - 10.0).abs() < 1e-9 && (p.y - 5.0).abs() < 1e-9);
            assert!(dir.0.abs() < 1e-9 && (dir.1 - 1.0).abs() < 1e-9);
        }
    }
}
