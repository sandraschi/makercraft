//! Clean-up of the usual faults in drawings that arrive at a laser or a mill: zero-length
//! stubs, the same line drawn twice, outlines made of loose segments, and outlines that do
//! not quite close.

use super::{Drawing, Path2, Pt};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Default distance under which two points count as the same point.
pub const JOIN_TOL_MM: f64 = 0.02;

/// An end of a path that is still open after clean-up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenEnd {
    pub x: f64,
    pub y: f64,
    /// Distance from this path's end back to its own start.
    pub gap_mm: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CleanReport {
    pub paths_before: usize,
    pub paths_after: usize,
    pub removed_zero_length: usize,
    pub removed_duplicates: usize,
    /// Loose paths merged into a longer one.
    pub joined: usize,
    /// Paths that became closed because their ends met.
    pub closed: usize,
    pub open_paths_left: usize,
    /// At most 20 of the open ends, so a person can find them.
    pub open_ends: Vec<OpenEnd>,
}

impl CleanReport {
    /// True when clean-up changed the drawing.
    #[must_use]
    pub fn changed(&self) -> bool {
        self.removed_zero_length + self.removed_duplicates + self.joined + self.closed > 0
    }
}

fn cell(p: Pt, tol: f64) -> (i64, i64) {
    ((p.x / tol).round() as i64, (p.y / tol).round() as i64)
}

/// Drop repeated points and, when the ends meet, turn the path into a closed one.
/// Returns true when it closed the path.
fn tidy(path: &mut Path2, tol: f64) -> bool {
    path.points.dedup_by(|b, a| a.dist(*b) <= tol);
    let mut closed_now = false;
    if path.points.len() >= 3 {
        if let (Some(first), Some(last)) = (path.points.first(), path.points.last()) {
            if first.dist(*last) <= tol {
                path.points.pop();
                if !path.closed {
                    path.closed = true;
                    closed_now = true;
                }
            }
        }
    }
    closed_now
}

/// A key that is the same for two paths with the same points, whatever their direction and,
/// for closed paths, whatever point they start at.
fn shape_key(path: &Path2, tol: f64) -> (bool, Vec<(i64, i64)>) {
    let cells: Vec<(i64, i64)> = path.points.iter().map(|p| cell(*p, tol)).collect();
    if cells.is_empty() {
        return (path.closed, cells);
    }
    let candidates: Vec<Vec<(i64, i64)>> = if path.closed {
        let n = cells.len();
        let start = (0..n).min_by_key(|i| cells[*i]).unwrap_or(0);
        let forward: Vec<_> = (0..n).map(|i| cells[(start + i) % n]).collect();
        let backward: Vec<_> = (0..n).map(|i| cells[(start + n - i) % n]).collect();
        vec![forward, backward]
    } else {
        let mut backward = cells.clone();
        backward.reverse();
        vec![cells, backward]
    };
    let best = candidates.into_iter().min().unwrap_or_default();
    (path.closed, best)
}

/// Index of path ends by grid cell: `(path index, true for the start)`.
type EndIndex = HashMap<(i64, i64), Vec<(usize, bool)>>;

fn find_partner(
    at: Pt,
    paths: &[Path2],
    used: &[bool],
    index: &EndIndex,
    tol: f64,
) -> Option<(usize, bool)> {
    let (cx, cy) = cell(at, tol);
    let mut best: Option<(usize, bool, f64)> = None;
    for dx in -1..=1 {
        for dy in -1..=1 {
            let Some(list) = index.get(&(cx + dx, cy + dy)) else {
                continue;
            };
            for (i, is_start) in list {
                if used[*i] {
                    continue;
                }
                let end = if *is_start {
                    paths[*i].points.first()
                } else {
                    paths[*i].points.last()
                };
                let Some(end) = end else { continue };
                let d = at.dist(*end);
                if d <= tol && best.is_none_or(|b| d < b.2) {
                    best = Some((*i, *is_start, d));
                }
            }
        }
    }
    best.map(|b| (b.0, b.1))
}

/// Chain open paths whose ends meet. Returns the new list and how many paths were merged away.
fn join_open(open: Vec<Path2>, tol: f64) -> (Vec<Path2>, usize) {
    let mut index: EndIndex = HashMap::new();
    for (i, p) in open.iter().enumerate() {
        if let (Some(first), Some(last)) = (p.points.first(), p.points.last()) {
            index.entry(cell(*first, tol)).or_default().push((i, true));
            index.entry(cell(*last, tol)).or_default().push((i, false));
        }
    }
    let mut used = vec![false; open.len()];
    let mut out = Vec::new();
    let mut merged = 0;
    for seed in 0..open.len() {
        if used[seed] {
            continue;
        }
        used[seed] = true;
        let mut chain = open[seed].clone();
        // Grow at the end, then turn the chain round and grow at what was the start.
        for _ in 0..2 {
            while let Some(last) = chain.points.last().copied() {
                let Some((i, is_start)) = find_partner(last, &open, &used, &index, tol) else {
                    break;
                };
                used[i] = true;
                merged += 1;
                let mut next = open[i].points.clone();
                if !is_start {
                    next.reverse();
                }
                chain.points.extend(next.into_iter().skip(1));
            }
            chain.reverse();
        }
        out.push(chain);
    }
    (out, merged)
}

/// Clean a drawing in place and say what was done.
pub fn clean(drawing: &mut Drawing, tol_mm: f64) -> CleanReport {
    let tol = if tol_mm > 0.0 { tol_mm } else { JOIN_TOL_MM };
    let mut report = CleanReport {
        paths_before: drawing.paths.len(),
        ..CleanReport::default()
    };

    let mut closed = Vec::new();
    let mut open = Vec::new();
    for mut path in std::mem::take(&mut drawing.paths) {
        if tidy(&mut path, tol) {
            report.closed += 1;
        }
        if path.points.len() < 2 || path.length() <= tol {
            report.removed_zero_length += 1;
        } else if path.closed {
            closed.push(path);
        } else {
            open.push(path);
        }
    }

    // Duplicates go before joining, so a doubled outline does not chain into a tangle.
    let mut seen = HashSet::new();
    let mut keep = |list: Vec<Path2>, removed: &mut usize| -> Vec<Path2> {
        list.into_iter()
            .filter(|p| {
                let fresh = seen.insert(shape_key(p, tol));
                if !fresh {
                    *removed += 1;
                }
                fresh
            })
            .collect()
    };
    let closed = keep(closed, &mut report.removed_duplicates);
    let open = keep(open, &mut report.removed_duplicates);

    let (joined, merged) = join_open(open, tol);
    report.joined = merged;

    drawing.paths = closed;
    for mut path in joined {
        if tidy(&mut path, tol) {
            report.closed += 1;
        }
        if !path.closed {
            report.open_paths_left += 1;
            if report.open_ends.len() < 20 {
                if let (Some(first), Some(last)) = (path.points.first(), path.points.last()) {
                    report.open_ends.push(OpenEnd {
                        x: last.x,
                        y: last.y,
                        gap_mm: first.dist(*last),
                    });
                }
            }
        }
        drawing.paths.push(path);
    }
    report.paths_after = drawing.paths.len();
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom2d::rect_path;

    fn seg(x1: f64, y1: f64, x2: f64, y2: f64) -> Path2 {
        Path2::new(vec![Pt::new(x1, y1), Pt::new(x2, y2)], false)
    }

    #[test]
    fn four_loose_segments_in_any_order_become_one_closed_square() {
        let mut d = Drawing {
            paths: vec![
                seg(0.0, 0.0, 10.0, 0.0),
                seg(10.0, 10.0, 0.0, 10.0),
                // Drawn backwards and 0.01 mm off: still the same corner.
                seg(10.0, 10.005, 10.0, 0.0),
                seg(0.0, 10.0, 0.0, 0.0),
            ],
            ..Drawing::default()
        };
        let r = clean(&mut d, JOIN_TOL_MM);
        assert_eq!(d.paths.len(), 1, "{d:?}");
        assert!(d.paths[0].closed);
        assert_eq!(d.paths[0].points.len(), 4);
        assert!((d.paths[0].area() - 100.0).abs() < 0.1);
        assert_eq!((r.joined, r.closed, r.open_paths_left), (3, 1, 0));
    }

    #[test]
    fn a_doubled_outline_is_removed_whatever_its_start_and_direction() {
        let a = rect_path(0.0, 0.0, 20.0, 10.0);
        let mut b = rect_path(0.0, 0.0, 20.0, 10.0);
        b.points.rotate_left(2);
        b.reverse();
        let mut d = Drawing {
            paths: vec![a, b, seg(0.0, 0.0, 5.0, 5.0), seg(5.0, 5.0, 0.0, 0.0)],
            ..Drawing::default()
        };
        let r = clean(&mut d, JOIN_TOL_MM);
        assert_eq!(r.removed_duplicates, 2);
        assert_eq!(d.paths.len(), 2);
    }

    #[test]
    fn a_gap_wider_than_the_tolerance_stays_open_and_is_reported() {
        let mut d = Drawing {
            paths: vec![Path2::new(
                vec![
                    Pt::new(0.0, 0.0),
                    Pt::new(10.0, 0.0),
                    Pt::new(10.0, 10.0),
                    Pt::new(0.0, 10.0),
                    Pt::new(0.0, 0.5),
                ],
                false,
            )],
            ..Drawing::default()
        };
        let r = clean(&mut d, JOIN_TOL_MM);
        assert_eq!(r.open_paths_left, 1);
        assert!(!d.paths[0].closed);
        assert!((r.open_ends[0].gap_mm - 0.5).abs() < 1e-9);
        assert!(!r.changed());
    }

    #[test]
    fn zero_length_stubs_are_dropped() {
        let mut d = Drawing {
            paths: vec![seg(1.0, 1.0, 1.0, 1.0), seg(0.0, 0.0, 3.0, 0.0)],
            ..Drawing::default()
        };
        let r = clean(&mut d, JOIN_TOL_MM);
        assert_eq!(r.removed_zero_length, 1);
        assert_eq!(d.paths.len(), 1);
    }
}
