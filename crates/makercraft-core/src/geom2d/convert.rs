//! Between MakerCraft's flat polylines and the Bezier paths of the craft-libs kernel.

use super::{Path2, Pt};
use craft_geom::{flatten, BezPath, PathEl};

/// Flatten a Bezier path into polylines `(points, closed)`. A closed polyline does not
/// repeat its first point.
#[must_use]
pub fn bez_to_polylines(path: &BezPath, tol: f64) -> Vec<(Vec<Pt>, bool)> {
    let mut out: Vec<(Vec<Pt>, bool)> = Vec::new();
    // Start of the current subpath: a segment may follow a close without a move.
    let mut start = Pt::new(0.0, 0.0);
    let mut open = false;
    flatten(path.iter(), tol.max(1e-6), |el| match el {
        PathEl::MoveTo(q) => {
            start = Pt::new(q.x, q.y);
            out.push((vec![start], false));
            open = true;
        }
        PathEl::LineTo(q) => {
            if !open {
                out.push((vec![start], false));
                open = true;
            }
            if let Some(last) = out.last_mut() {
                last.0.push(Pt::new(q.x, q.y));
            }
        }
        PathEl::ClosePath => {
            if let Some(last) = out.last_mut() {
                last.1 = true;
                if last.0.len() > 1 {
                    if let (Some(a), Some(b)) = (last.0.first(), last.0.last()) {
                        if a.dist(*b) <= 1e-9 {
                            last.0.pop();
                        }
                    }
                }
            }
            open = false;
        }
        // `flatten` only emits moves, lines and closes.
        _ => {}
    });
    for line in &mut out {
        line.0.dedup_by(|b, a| a.dist(*b) <= 1e-12);
    }
    out.retain(|l| l.0.len() > 1);
    out
}

/// One polyline as a Bezier path of straight segments.
#[must_use]
pub fn path_to_bez(path: &Path2) -> BezPath {
    let mut bez = BezPath::new();
    let mut points = path.points.iter();
    if let Some(first) = points.next() {
        bez.move_to((first.x, first.y));
        for p in points {
            bez.line_to((p.x, p.y));
        }
        if path.closed {
            bez.close_path();
        }
    }
    bez
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom2d::rect_path;

    #[test]
    fn a_closed_polyline_survives_the_round_trip() {
        let sq = rect_path(1.0, 2.0, 3.0, 4.0);
        let back = bez_to_polylines(&path_to_bez(&sq), 0.01);
        assert_eq!(back.len(), 1);
        assert!(back[0].1);
        assert_eq!(back[0].0, sq.points);
    }

    #[test]
    fn curves_are_flattened_within_the_tolerance() {
        let mut bez = BezPath::new();
        bez.move_to((0.0, 0.0));
        bez.curve_to((0.0, 10.0), (10.0, 10.0), (10.0, 0.0));
        let lines = bez_to_polylines(&bez, 0.01);
        assert_eq!(lines.len(), 1);
        assert!(!lines[0].1);
        assert!(lines[0].0.len() > 8, "{}", lines[0].0.len());
        // The top of this curve is at y = 7.5.
        let top = lines[0].0.iter().map(|p| p.y).fold(0.0, f64::max);
        assert!((top - 7.5).abs() < 0.02, "{top}");
    }
}
