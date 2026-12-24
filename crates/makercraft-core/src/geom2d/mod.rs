//! Shared 2D kernel for the laser workbench (E12) and 2.5D CAM (E5).
//!
//! One model for flat geometry, whatever file it came from: a [`Drawing`] is a list of
//! [`Path2`] polylines in millimetres, Y up. Curves are flattened on import to a stated
//! tolerance. The submodules import DXF and SVG, clean up the usual faults, group paths into
//! parts, nest parts on sheets and write SVG and DXF.
//!
//! Nothing here knows about lasers, mills or machines.

pub mod clean;
pub mod convert;
pub mod dxf_in;
pub mod export;
pub mod nest;
pub mod offset;
pub mod pdf_in;
pub mod svg_in;

use serde::{Deserialize, Serialize};

/// Default flattening tolerance: the largest distance between a curve and its polyline.
pub const FLATTEN_TOL_MM: f64 = 0.05;

/// RGB colour, 0 to 255 per channel.
pub type Rgb = [u8; 3];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[must_use]
    pub fn dist(self, other: Self) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// Axis-aligned bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BBox {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

impl BBox {
    #[must_use]
    pub fn width(&self) -> f64 {
        self.max_x - self.min_x
    }

    #[must_use]
    pub fn height(&self) -> f64 {
        self.max_y - self.min_y
    }

    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        Self {
            min_x: self.min_x.min(other.min_x),
            min_y: self.min_y.min(other.min_y),
            max_x: self.max_x.max(other.max_x),
            max_y: self.max_y.max(other.max_y),
        }
    }

    /// Box around a set of points; `None` for an empty set.
    #[must_use]
    pub fn of_points(points: &[Pt]) -> Option<Self> {
        let first = points.first()?;
        let mut b = Self {
            min_x: first.x,
            min_y: first.y,
            max_x: first.x,
            max_y: first.y,
        };
        for p in points {
            b.min_x = b.min_x.min(p.x);
            b.min_y = b.min_y.min(p.y);
            b.max_x = b.max_x.max(p.x);
            b.max_y = b.max_y.max(p.y);
        }
        Some(b)
    }
}

/// One polyline. A closed path does not repeat its first point at the end.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Path2 {
    pub points: Vec<Pt>,
    pub closed: bool,
    /// DXF layer or SVG group id; empty when the file gave none.
    pub layer: String,
    /// Stroke colour from the file, if it had one.
    pub stroke: Option<Rgb>,
    /// Fill colour from the file; a filled shape is an area, not a line.
    pub fill: Option<Rgb>,
}

impl Path2 {
    #[must_use]
    pub fn new(points: Vec<Pt>, closed: bool) -> Self {
        Self {
            points,
            closed,
            layer: String::new(),
            stroke: None,
            fill: None,
        }
    }

    /// Length along the path, including the closing segment of a closed path.
    #[must_use]
    pub fn length(&self) -> f64 {
        let mut total: f64 = self.points.windows(2).map(|w| w[0].dist(w[1])).sum();
        if self.closed {
            if let (Some(first), Some(last)) = (self.points.first(), self.points.last()) {
                total += last.dist(*first);
            }
        }
        total
    }

    /// Shoelace area; positive for counter-clockwise. Zero for an open path.
    #[must_use]
    pub fn signed_area(&self) -> f64 {
        if !self.closed || self.points.len() < 3 {
            return 0.0;
        }
        let n = self.points.len();
        let mut twice = 0.0;
        for i in 0..n {
            let a = self.points[i];
            let b = self.points[(i + 1) % n];
            twice += a.x * b.y - b.x * a.y;
        }
        twice / 2.0
    }

    #[must_use]
    pub fn area(&self) -> f64 {
        self.signed_area().abs()
    }

    #[must_use]
    pub fn bbox(&self) -> Option<BBox> {
        BBox::of_points(&self.points)
    }

    /// Even-odd test; always false for an open path.
    #[must_use]
    pub fn contains(&self, p: Pt) -> bool {
        if !self.closed || self.points.len() < 3 {
            return false;
        }
        let n = self.points.len();
        let mut inside = false;
        let mut j = n - 1;
        for i in 0..n {
            let a = self.points[i];
            let b = self.points[j];
            if (a.y > p.y) != (b.y > p.y) {
                let x_at = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
                if p.x < x_at {
                    inside = !inside;
                }
            }
            j = i;
        }
        inside
    }

    pub fn reverse(&mut self) {
        self.points.reverse();
    }

    pub fn translate(&mut self, dx: f64, dy: f64) {
        for p in &mut self.points {
            p.x += dx;
            p.y += dy;
        }
    }

    /// Quarter turn counter-clockwise about the origin.
    pub fn rotate90(&mut self) {
        for p in &mut self.points {
            let (x, y) = (p.x, p.y);
            p.x = -y;
            p.y = x;
        }
    }
}

/// Flat geometry from one file, in millimetres, Y up.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    pub paths: Vec<Path2>,
    /// False when the file did not say what its units are and millimetres were assumed.
    pub units_known: bool,
    /// Live text elements found (they do not become paths).
    pub text_elements: usize,
    /// Entities the importer could not turn into paths, by name.
    pub skipped: Vec<String>,
    /// Things a person should know about the import.
    pub notes: Vec<String>,
}

impl Drawing {
    #[must_use]
    pub fn bbox(&self) -> Option<BBox> {
        let mut out: Option<BBox> = None;
        for b in self.paths.iter().filter_map(Path2::bbox) {
            out = Some(out.map_or(b, |o| o.union(&b)));
        }
        out
    }

    /// Total path length in millimetres.
    #[must_use]
    pub fn length(&self) -> f64 {
        self.paths.iter().map(Path2::length).sum()
    }

    pub fn translate(&mut self, dx: f64, dy: f64) {
        for p in &mut self.paths {
            p.translate(dx, dy);
        }
    }
}

/// Split `plan.pdf#page=2` into the file and the page, counted from 1. A name without a page
/// is page 1.
#[must_use]
pub fn split_page(path: &std::path::Path) -> (std::path::PathBuf, usize) {
    let found = path.to_str().and_then(|text| {
        let (file, page) = text.rsplit_once("#page=")?;
        Some((std::path::PathBuf::from(file), page.trim().parse().ok()?))
    });
    found.unwrap_or_else(|| (path.to_path_buf(), 1))
}

/// Read a DXF, SVG or PDF file by its extension. `#page=2` after a PDF name picks a page.
pub fn import_file(path: &std::path::Path) -> Result<Drawing, String> {
    let (path, page) = split_page(path);
    if !path.is_file() {
        return Err(format!("file not found: {}", path.display()));
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("drawing");
    match ext.as_str() {
        "dxf" => dxf_in::parse(&bytes),
        "svg" | "svgz" => svg_in::parse(&bytes, name),
        // Illustrator files carry a PDF unless saved without one.
        "pdf" | "ai" => pdf_in::parse(&bytes, page),
        other => Err(format!(
            "unsupported 2D file format '{other}' (expected .dxf, .svg or .pdf)"
        )),
    }
}

/// Number of segments so that a circular arc of `radius` over `sweep` radians stays within
/// `tol` of the true curve.
#[must_use]
pub fn arc_segments(radius: f64, sweep: f64, tol: f64) -> usize {
    let radius = radius.abs();
    if radius <= tol || sweep == 0.0 {
        return 1;
    }
    let step = 2.0 * (1.0 - tol / radius).clamp(-1.0, 1.0).acos();
    if step <= 0.0 {
        return 1;
    }
    // A full circle never gets fewer than 12 segments, so small holes stay round.
    let by_tol = (sweep.abs() / step).ceil();
    let by_min = (sweep.abs() / std::f64::consts::TAU * 12.0).ceil();
    by_tol.max(by_min).max(1.0) as usize
}

/// Points on a circular arc from angle `a0` to `a1` (radians), both ends included.
#[must_use]
pub fn arc_points(cx: f64, cy: f64, radius: f64, a0: f64, a1: f64, tol: f64) -> Vec<Pt> {
    let n = arc_segments(radius, a1 - a0, tol);
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * (i as f64) / (n as f64);
            Pt::new(cx + radius * a.cos(), cy + radius * a.sin())
        })
        .collect()
}

/// A full circle as a closed path.
#[must_use]
pub fn circle_path(cx: f64, cy: f64, radius: f64, tol: f64) -> Path2 {
    let mut points = arc_points(cx, cy, radius, 0.0, std::f64::consts::TAU, tol);
    points.pop();
    Path2::new(points, true)
}

/// A rectangle as a closed counter-clockwise path.
#[must_use]
pub fn rect_path(x: f64, y: f64, w: f64, h: f64) -> Path2 {
    Path2::new(
        vec![
            Pt::new(x, y),
            Pt::new(x + w, y),
            Pt::new(x + w, y + h),
            Pt::new(x, y + h),
        ],
        true,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_has_length_area_and_containment() {
        let sq = rect_path(10.0, 20.0, 30.0, 40.0);
        assert!((sq.length() - 140.0).abs() < 1e-9);
        assert!((sq.signed_area() - 1200.0).abs() < 1e-9);
        assert!(sq.contains(Pt::new(25.0, 40.0)));
        assert!(!sq.contains(Pt::new(5.0, 40.0)));
        let b = sq.bbox().map(|b| (b.width(), b.height()));
        assert_eq!(b, Some((30.0, 40.0)));
    }

    #[test]
    fn open_path_has_no_area_and_contains_nothing() {
        let open = Path2::new(vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0)], false);
        assert_eq!(open.area(), 0.0);
        assert!(!open.contains(Pt::new(5.0, 0.0)));
        assert!((open.length() - 10.0).abs() < 1e-9);
    }

    #[test]
    fn circle_stays_within_tolerance_and_small_holes_stay_round() {
        let c = circle_path(0.0, 0.0, 50.0, 0.05);
        let true_area = std::f64::consts::PI * 2500.0;
        assert!((c.area() - true_area).abs() / true_area < 0.002);
        // Every chord midpoint is within the tolerance of the true radius.
        let n = c.points.len();
        for i in 0..n {
            let a = c.points[i];
            let b = c.points[(i + 1) % n];
            let mid = Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            assert!(50.0 - mid.dist(Pt::new(0.0, 0.0)) <= 0.05 + 1e-9);
        }
        assert!(circle_path(0.0, 0.0, 0.5, 0.05).points.len() >= 12);
    }

    #[test]
    fn rotate90_turns_counter_clockwise() {
        let mut p = Path2::new(vec![Pt::new(1.0, 0.0)], false);
        p.rotate90();
        assert!((p.points[0].x).abs() < 1e-12 && (p.points[0].y - 1.0).abs() < 1e-12);
    }
}
