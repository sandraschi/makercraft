//! Ramp entry for milling (E5): the tool goes down along the path it is about to cut instead
//! of plunging. On a loop shorter than the ramp it goes around more than once, a helix.

use crate::cam_path::{to_z, xy, Cut};
use crate::geom2d::{Path2, Pt};
use std::fmt::Write as _;

/// Most laps a ramp may take around a small ring before it is made steeper instead.
const MAX_RAMP_LAPS: f64 = 40.0;

/// Length of path over which the tool goes down by `drop` at the ramp angle. On a loop
/// shorter than that the ramp takes whole laps, which makes it a helix.
fn ramp_length(drop: f64, perimeter: f64, cut: &Cut) -> f64 {
    let angle = cut.ramp_angle_deg.clamp(0.5, 30.0).to_radians();
    let needed = drop.abs() / angle.tan();
    if needed <= perimeter || perimeter <= 1e-9 {
        needed
    } else {
        (needed / perimeter).ceil().min(MAX_RAMP_LAPS) * perimeter
    }
}

/// Distance of each point of a closed path from its first, along the path; the last entry is
/// the perimeter.
pub(crate) fn distances(path: &Path2) -> Vec<f64> {
    let n = path.points.len();
    let mut out = Vec::with_capacity(n + 1);
    let mut total = 0.0;
    out.push(total);
    for i in 0..n {
        total += path.points[i].dist(path.points[(i + 1) % n]);
        out.push(total);
    }
    out
}

/// Point of a closed path at distance `s` along it from its first point. `cum` comes from
/// [`distances`].
pub(crate) fn point_along(path: &Path2, cum: &[f64], s: f64) -> Pt {
    let n = path.points.len();
    let perimeter = cum.last().copied().unwrap_or(0.0);
    if n == 0 || perimeter <= 1e-9 {
        return path.points.first().copied().unwrap_or(Pt::new(0.0, 0.0));
    }
    let pos = s.rem_euclid(perimeter);
    let i = cum
        .iter()
        .rposition(|c| *c <= pos + 1e-9)
        .unwrap_or(0)
        .min(n - 1);
    let (a, b) = (path.points[i], path.points[(i + 1) % n]);
    let len = cum[i + 1] - cum[i];
    let t = if len > 1e-9 {
        ((pos - cum[i]) / len).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Pt::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

/// One pass that ramps in: from `offset` along the closed path, go down from `z_from` to
/// `z` over the ramp length, then once around at `z` so the ramp itself is cut away. Tabs
/// are left as in [`around`]. The tool has to be at the start point at `z_from`. Returns the
/// distance travelled and where the tool ends.
#[allow(clippy::too_many_arguments)]
pub(crate) fn ramp_pass(
    g: &mut String,
    path: &Path2,
    offset: f64,
    z_from: f64,
    z: f64,
    spans: &[(f64, f64)],
    tab_top: f64,
    cut: &Cut,
) -> (f64, Pt) {
    let n = path.points.len();
    let cum = distances(path);
    let perimeter = cum.last().copied().unwrap_or(0.0);
    let start = point_along(path, &cum, offset);
    if perimeter <= 1e-9 {
        return (0.0, start);
    }
    let ramp = ramp_length(z_from - z, perimeter, cut);
    let total = ramp + perimeter;
    // Distances at which the direction or the depth changes: corners, tab edges, ramp end.
    let mut stops = vec![ramp, total];
    let laps = ((offset + total) / perimeter).ceil() as usize + 1;
    for lap in 0..laps {
        let base = lap as f64 * perimeter - offset;
        stops.extend(cum.iter().take(n).map(|c| base + c));
        stops.extend(spans.iter().flat_map(|(s0, s1)| [base + s0, base + s1]));
    }
    stops.retain(|d| *d > 1e-6 && *d <= total + 1e-9);
    stops.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    stops.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    let ideal = |d: f64| {
        if ramp > 1e-9 && d < ramp {
            z_from + (z - z_from) * d / ramp
        } else {
            z
        }
    };
    let mut current_z = z_from;
    let mut from = 0.0;
    for stop in stops {
        let mid = (offset + (from + stop) / 2.0).rem_euclid(perimeter);
        let on_tab = spans.iter().any(|(s0, s1)| mid > *s0 && mid < *s1);
        let level = |d: f64| {
            if on_tab {
                ideal(d).max(tab_top)
            } else {
                ideal(d)
            }
        };
        let (z_start, z_end) = (level(from), level(stop));
        if (z_start - current_z).abs() > 1e-9 {
            to_z(g, current_z, z_start, cut);
        }
        let p = point_along(path, &cum, offset + stop);
        if (z_end - z_start).abs() > 1e-9 {
            let _ = writeln!(
                g,
                "G1 X{:.3} Y{:.3} Z{z_end:.3} F{:.0}",
                p.x, p.y, cut.plunge
            );
        } else {
            xy(g, "G1", p, Some(cut.feed));
        }
        current_z = z_end;
        from = stop;
    }
    if (current_z - z).abs() > 1e-9 {
        to_z(g, current_z, z, cut);
    }
    (total, point_along(path, &cum, offset + total))
}
