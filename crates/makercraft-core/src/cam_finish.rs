//! The finishing pass of a profile (E5): the loop at final size, tied to the roughing loop it
//! follows. It enters where the roughing pass already cut to full depth and leaves its tabs at
//! the same places. Tabs anywhere else would be cut through by one pass or the other, and the
//! part would come loose with the spindle running.

use crate::cam_path::{oriented, prepare_loop, tab_spans, wants_ccw, Cut, Kind, Loop, Plan};
use crate::cam_ramp::{distances, point_along};
use crate::geom2d::{Path2, Pt};

/// Nearest point of a closed path to `to`: the side it is on, the point, and how far away.
fn nearest_on(path: &Path2, to: Pt) -> Option<(usize, Pt, f64)> {
    let n = path.points.len();
    let mut best: Option<(usize, Pt, f64)> = None;
    for i in 0..n {
        let (a, b) = (path.points[i], path.points[(i + 1) % n]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 1e-18 {
            (((to.x - a.x) * dx + (to.y - a.y) * dy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let p = Pt::new(a.x + dx * t, a.y + dy * t);
        let away = p.dist(to);
        if best.is_none_or(|(_, _, d)| away < d) {
            best = Some((i, p, away));
        }
    }
    best
}

/// Plan the finishing loop `l` after the roughing loops in `rough`. `rough_cut` holds the tab
/// settings the roughing pass uses.
#[must_use]
pub fn prepare_finish(l: &Loop, rough_cut: &Cut, rough: &[Plan]) -> Plan {
    let path = oriented(&l.path, wants_ccw(l.kind, rough_cut.climb));
    let mut best: Option<(&Plan, Pt, usize, Pt, f64)> = None;
    for r in rough.iter().filter(|r| r.kind == l.kind) {
        let Some(begin) = r.path.points.first().copied() else {
            continue;
        };
        if let Some((side, at, away)) = nearest_on(&path, begin) {
            if best.is_none_or(|b| away < b.4) {
                best = Some((r, begin, side, at, away));
            }
        }
    }
    let Some((rough, begin, side, at, _)) = best else {
        return prepare_loop(l, rough_cut, &[]);
    };

    let n = path.points.len();
    let mut points = vec![at];
    points.extend((1..=n).map(|k| path.points[(side + k) % n]));
    let mut turned = Path2::new(points, true);
    turned.layer.clone_from(&path.layer);

    let tab_centres = (l.kind == Kind::Outside && rough_cut.tabs > 0).then(|| {
        let from = distances(&rough.path);
        let onto = distances(&turned);
        tab_spans(rough.path.length(), rough_cut)
            .iter()
            .filter_map(|(s0, s1)| {
                let centre = point_along(&rough.path, &from, (s0 + s1) / 2.0);
                let (side, p, _) = nearest_on(&turned, centre)?;
                Some(onto[side] + turned.points[side].dist(p))
            })
            .collect()
    });
    Plan {
        path: turned,
        kind: l.kind,
        lead: begin,
        tab_centres,
    }
}
