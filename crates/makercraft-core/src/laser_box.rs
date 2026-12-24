//! Finger-joint box panels for the laser workbench (E12): the first real job after the kerf
//! coupon, and the acceptance case of the extension.
//!
//! Panels are generated at nominal size (the size the cut parts should have). Kerf
//! compensation is applied afterwards by the laser job, like for any other drawing.

use crate::geom2d::{Drawing, Path2, Pt};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BoxParams {
    /// Outer width (X), depth (Y) and height (Z) of the assembled box.
    pub width_mm: f64,
    pub depth_mm: f64,
    pub height_mm: f64,
    /// Sheet thickness; also the depth of every finger.
    pub thickness_mm: f64,
    /// Wanted finger length; the real one divides each edge into an odd number of fingers.
    pub finger_mm: f64,
    /// A sixth panel that closes the top.
    pub lid: bool,
}

impl Default for BoxParams {
    fn default() -> Self {
        Self {
            width_mm: 100.0,
            depth_mm: 80.0,
            height_mm: 60.0,
            thickness_mm: 4.0,
            finger_mm: 12.0,
            lid: false,
        }
    }
}

/// How one edge of a panel meets its neighbour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    /// No joint: a straight edge at the outer size.
    Straight,
    /// Fingers on the even segments, so both corners stick out.
    Outer,
    /// Fingers on the odd segments, so both corners are cut back.
    Inner,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoxPanel {
    pub name: String,
    pub width_mm: f64,
    pub height_mm: f64,
    pub outline: Path2,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoxReport {
    pub params: BoxParams,
    pub panels: Vec<BoxPanel>,
    /// Fingers per edge direction: along width, depth and height.
    pub fingers_w: usize,
    pub fingers_d: usize,
    pub fingers_h: usize,
    pub inner_width_mm: f64,
    pub inner_depth_mm: f64,
    pub inner_height_mm: f64,
}

/// Odd number of segments closest to `length / finger`, at least 3.
fn segments(length: f64, finger: f64) -> usize {
    let n = (length / finger).round().max(3.0) as usize;
    if n.is_multiple_of(2) {
        n + 1
    } else {
        n
    }
}

/// Depth cut back from the outer size at segment `i` of an edge.
fn depth(edge: Edge, i: usize, t: f64) -> f64 {
    match edge {
        Edge::Straight => 0.0,
        Edge::Outer => {
            if i.is_multiple_of(2) {
                0.0
            } else {
                t
            }
        }
        Edge::Inner => {
            if i.is_multiple_of(2) {
                t
            } else {
                0.0
            }
        }
    }
}

/// Outline of a `w` x `h` panel whose edges are, counter-clockwise from the bottom:
/// bottom, right, top, left. `n_w` and `n_h` are the segment counts along width and height.
fn panel(w: f64, h: f64, edges: [Edge; 4], n_w: usize, n_h: usize, t: f64) -> Path2 {
    // Each edge runs along its own u axis from one corner to the next; v points into the
    // panel. (origin, u direction, v direction, length, segment count)
    let frames = [
        (Pt::new(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), w, n_w),
        (Pt::new(w, 0.0), (0.0, 1.0), (-1.0, 0.0), h, n_h),
        (Pt::new(w, h), (-1.0, 0.0), (0.0, -1.0), w, n_w),
        (Pt::new(0.0, h), (0.0, -1.0), (1.0, 0.0), h, n_h),
    ];
    let mut points: Vec<Pt> = Vec::new();
    for k in 0..4 {
        let (origin, u, v, len, n) = frames[k];
        let edge = edges[k];
        let prev = (k + 3) % 4;
        let next = (k + 1) % 4;
        // Where the neighbours are cut back at the shared corner, this edge starts later
        // or ends earlier.
        let start_u = depth(edges[prev], frames[prev].4 - 1, t);
        let end_u = len - depth(edges[next], 0, t);
        let seg = len / n as f64;
        let mut push = |uu: f64, vv: f64| {
            let p = Pt::new(
                origin.x + u.0 * uu + v.0 * vv,
                origin.y + u.1 * uu + v.1 * vv,
            );
            if points.last().is_none_or(|q| q.dist(p) > 1e-9) {
                points.push(p);
            }
        };
        push(start_u, depth(edge, 0, t));
        for i in 1..n {
            let at = seg * i as f64;
            let (before, after) = (depth(edge, i - 1, t), depth(edge, i, t));
            if (before - after).abs() > 1e-12 {
                push(at, before);
                push(at, after);
            }
        }
        push(end_u, depth(edge, n - 1, t));
    }
    if let (Some(first), Some(last)) = (points.first(), points.last()) {
        if first.dist(*last) <= 1e-9 {
            points.pop();
        }
    }
    Path2::new(points, true)
}

/// Generate the panels of a finger-joint box.
pub fn finger_box(params: &BoxParams) -> Result<BoxReport, String> {
    let p = params;
    let t = p.thickness_mm;
    if !(t > 0.0 && t <= 20.0) {
        return Err(format!("thickness must be between 0 and 20 mm, got {t}"));
    }
    for (name, v) in [
        ("width", p.width_mm),
        ("depth", p.depth_mm),
        ("height", p.height_mm),
    ] {
        if !(v.is_finite() && v >= 6.0 * t) {
            return Err(format!(
                "{name} {v} mm is too small for {t} mm stock: need at least six thicknesses ({:.1} mm)",
                6.0 * t
            ));
        }
    }
    if p.finger_mm.is_nan() || p.finger_mm < 2.0 * t {
        return Err(format!(
            "finger length {} mm is too short: need at least twice the thickness ({:.1} mm)",
            p.finger_mm,
            2.0 * t
        ));
    }
    let (n_w, n_d, n_h) = (
        segments(p.width_mm, p.finger_mm),
        segments(p.depth_mm, p.finger_mm),
        segments(p.height_mm, p.finger_mm),
    );
    let top = if p.lid { Edge::Outer } else { Edge::Straight };
    // Front and back own the four upright corners; the sides fit between them; bottom and
    // lid sit inside all four walls.
    let mut specs = vec![
        (
            "front",
            p.width_mm,
            p.height_mm,
            [Edge::Outer, Edge::Outer, top, Edge::Outer],
            n_w,
            n_h,
        ),
        (
            "back",
            p.width_mm,
            p.height_mm,
            [Edge::Outer, Edge::Outer, top, Edge::Outer],
            n_w,
            n_h,
        ),
        (
            "left",
            p.depth_mm,
            p.height_mm,
            [Edge::Outer, Edge::Inner, top, Edge::Inner],
            n_d,
            n_h,
        ),
        (
            "right",
            p.depth_mm,
            p.height_mm,
            [Edge::Outer, Edge::Inner, top, Edge::Inner],
            n_d,
            n_h,
        ),
        ("bottom", p.width_mm, p.depth_mm, [Edge::Inner; 4], n_w, n_d),
    ];
    if p.lid {
        specs.push(("lid", p.width_mm, p.depth_mm, [Edge::Inner; 4], n_w, n_d));
    }
    let panels = specs
        .into_iter()
        .map(|(name, w, h, edges, nu, nv)| BoxPanel {
            name: name.to_string(),
            width_mm: w,
            height_mm: h,
            outline: {
                let mut o = panel(w, h, edges, nu, nv, t);
                o.layer = name.to_string();
                o
            },
        })
        .collect();
    Ok(BoxReport {
        params: p.clone(),
        panels,
        fingers_w: n_w,
        fingers_d: n_d,
        fingers_h: n_h,
        inner_width_mm: p.width_mm - 2.0 * t,
        inner_depth_mm: p.depth_mm - 2.0 * t,
        inner_height_mm: p.height_mm - if p.lid { 2.0 * t } else { t },
    })
}

/// The panels laid out in one row with `gap_mm` between them, as one drawing.
#[must_use]
pub fn box_drawing(report: &BoxReport, gap_mm: f64) -> Drawing {
    let mut drawing = Drawing {
        units_known: true,
        ..Drawing::default()
    };
    let mut x = 0.0;
    for panel in &report.panels {
        let mut outline = panel.outline.clone();
        outline.translate(x, 0.0);
        drawing.paths.push(outline);
        x += panel.width_mm + gap_mm;
    }
    drawing
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(lid: bool) -> BoxReport {
        let r = finger_box(&BoxParams {
            lid,
            ..BoxParams::default()
        });
        assert!(r.is_ok(), "{r:?}");
        r.unwrap_or_else(|_| BoxReport {
            params: BoxParams::default(),
            panels: Vec::new(),
            fingers_w: 0,
            fingers_d: 0,
            fingers_h: 0,
            inner_width_mm: 0.0,
            inner_depth_mm: 0.0,
            inner_height_mm: 0.0,
        })
    }

    fn area_of(r: &BoxReport, name: &str) -> f64 {
        r.panels
            .iter()
            .find(|p| p.name == name)
            .map_or(0.0, |p| p.outline.area())
    }

    #[test]
    fn open_box_has_five_panels_inside_their_outer_size() {
        let r = make(false);
        assert_eq!(r.panels.len(), 5);
        for p in &r.panels {
            let b = p.outline.bbox();
            assert!(b.is_some());
            if let Some(b) = b {
                assert!(b.min_x >= -1e-9 && b.min_y >= -1e-9, "{}", p.name);
                assert!(b.max_x <= p.width_mm + 1e-9 && b.max_y <= p.height_mm + 1e-9);
            }
            // Every edge is axis-parallel.
            let pts = &p.outline.points;
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                assert!(
                    (a.x - b.x).abs() < 1e-9 || (a.y - b.y).abs() < 1e-9,
                    "{} has a slanted edge",
                    p.name
                );
            }
        }
        assert_eq!((r.fingers_w, r.fingers_d, r.fingers_h), (9, 7, 5));
    }

    /// The panels of a closed box are a partition of its shell: their areas times the
    /// thickness add up to the volume of the walls, with no corner counted twice or left out.
    #[test]
    fn closed_box_panels_fill_the_shell_exactly() {
        let r = make(true);
        assert_eq!(r.panels.len(), 6);
        let p = &r.params;
        let t = p.thickness_mm;
        let outer = p.width_mm * p.depth_mm * p.height_mm;
        let inner = (p.width_mm - 2.0 * t) * (p.depth_mm - 2.0 * t) * (p.height_mm - 2.0 * t);
        let panels: f64 = r.panels.iter().map(|x| x.outline.area() * t).sum();
        assert!(
            (panels - (outer - inner)).abs() < 1e-6,
            "panels {panels} shell {}",
            outer - inner
        );
    }

    #[test]
    fn mating_edges_are_complementary() {
        let r = make(true);
        // Front and back are the same shape, left and right too, bottom and lid too.
        assert!((area_of(&r, "front") - area_of(&r, "back")).abs() < 1e-9);
        assert!((area_of(&r, "left") - area_of(&r, "right")).abs() < 1e-9);
        assert!((area_of(&r, "bottom") - area_of(&r, "lid")).abs() < 1e-9);
        // The front owns its corners, the bottom does not.
        let front = r.panels.iter().find(|p| p.name == "front");
        let bottom = r.panels.iter().find(|p| p.name == "bottom");
        assert!(front.is_some_and(|p| p.outline.contains(Pt::new(0.5, 0.5))));
        assert!(bottom.is_some_and(|p| !p.outline.contains(Pt::new(0.5, 0.5))));
    }

    #[test]
    fn too_small_or_too_fine_boxes_are_refused_with_the_reason() {
        let small = finger_box(&BoxParams {
            height_mm: 10.0,
            ..BoxParams::default()
        });
        assert!(small.is_err_and(|e| e.contains("height") && e.contains("six thicknesses")));
        let fine = finger_box(&BoxParams {
            finger_mm: 5.0,
            ..BoxParams::default()
        });
        assert!(fine.is_err_and(|e| e.contains("finger length")));
    }

    #[test]
    fn box_drawing_lays_panels_side_by_side_without_overlap() {
        let r = make(false);
        let d = box_drawing(&r, 5.0);
        assert_eq!(d.paths.len(), 5);
        let widths: f64 = r.panels.iter().map(|p| p.width_mm).sum();
        let b = d.bbox();
        assert!(b.is_some_and(|b| (b.width() - (widths + 20.0)).abs() < 1e-9));
    }
}
