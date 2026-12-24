//! Nesting parts on sheets, over `craft-nest`: true-shape packing with right-angle
//! rotation, a margin to the sheet edge and a gap between parts, on as many sheets as needed.

use super::convert::path_to_bez;
use super::{BBox, Path2, Pt};
use craft_geom::kurbo::{Affine, BezPath, Point, Rect, Shape};
use craft_nest::voxel::{pack, Options, Part};
use craft_nest::Skyline;

#[derive(Debug, Clone, PartialEq)]
pub struct NestOptions {
    pub sheet_w_mm: f64,
    pub sheet_h_mm: f64,
    /// Kept free along the sheet edges.
    pub margin_mm: f64,
    /// Smallest distance between two parts.
    pub gap_mm: f64,
    /// Parts may be turned by 90, 180 and 270 degrees. Switch off for material with grain.
    pub rotate: bool,
    /// Stop after this many sheets.
    pub max_sheets: usize,
}

/// One part placed on a sheet, with every path of it moved there.
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    /// Index into the parts given to [`nest`].
    pub index: usize,
    pub rotation_deg: f64,
    pub paths: Vec<Path2>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NestResult {
    pub sheets: Vec<Vec<Placed>>,
    /// Parts that fit on no sheet, by index.
    pub unplaced: Vec<usize>,
    /// "shape" for true-shape packing, "boxes" when it fell back to bounding boxes.
    pub method: String,
}

fn bounds_of(paths: &[Path2]) -> Option<BBox> {
    let mut out: Option<BBox> = None;
    for b in paths.iter().filter_map(Path2::bbox) {
        out = Some(out.map_or(b, |o| o.union(&b)));
    }
    out
}

fn transformed(paths: &[Path2], affine: Affine) -> Vec<Path2> {
    paths
        .iter()
        .map(|p| {
            let mut out = p.clone();
            for q in &mut out.points {
                let moved = affine * Point::new(q.x, q.y);
                *q = Pt::new(moved.x, moved.y);
            }
            out
        })
        .collect()
}

/// One pass of true-shape packing on one sheet. `None` when the packer gives up.
fn pack_shapes(
    parts: &[Vec<Path2>],
    todo: &[usize],
    opts: &NestOptions,
) -> Option<(Vec<Placed>, Vec<usize>)> {
    let (w, h) = (opts.sheet_w_mm, opts.sheet_h_mm);
    // Keep the grid under two million cells; a millimetre is fine enough for a sheet.
    let cell = (w * h / 2.0e6).sqrt().max(1.0);
    // The packer keeps half the gap (rounded up to whole cells) clear at the sheet edge too;
    // the area is widened by that much so the margin stays what was asked.
    let edge = (opts.gap_mm / (2.0 * cell)).ceil() * cell;
    let inset = opts.margin_mm - edge;
    let area = Rect::new(inset, inset, w - inset, h - inset);
    let shapes: Vec<Vec<BezPath>> = todo
        .iter()
        .map(|i| {
            parts[*i]
                .iter()
                .filter(|p| p.closed)
                .map(path_to_bez)
                .collect()
        })
        .collect();
    let bounds: Vec<Rect> = shapes
        .iter()
        .map(|s| {
            s.iter()
                .map(Shape::bounding_box)
                .reduce(|a, b| a.union(b))
                .unwrap_or_default()
        })
        .collect();
    let items: Vec<Part> = shapes
        .iter()
        .zip(&bounds)
        .map(|(s, b)| Part::new(s, *b))
        .collect();
    let angles: Vec<f64> = if opts.rotate {
        vec![0.0, 90.0, 180.0, 270.0]
    } else {
        vec![0.0]
    };
    let options = Options::new(cell)
        .with_angles(angles)
        .with_spacing(opts.gap_mm);
    let outcome = pack(&items, area, &options)?;
    let placed = outcome
        .placed
        .iter()
        .map(|p| Placed {
            index: todo[p.index],
            rotation_deg: p.deg,
            paths: transformed(&parts[todo[p.index]], p.affine),
        })
        .collect();
    let left = outcome.unplaced.iter().map(|i| todo[*i]).collect();
    Some((placed, left))
}

/// One pass of bounding-box packing on one sheet.
fn pack_boxes(
    parts: &[Vec<Path2>],
    todo: &[usize],
    opts: &NestOptions,
) -> (Vec<Placed>, Vec<usize>) {
    let gap = opts.gap_mm;
    let usable_w = opts.sheet_w_mm - 2.0 * opts.margin_mm + gap;
    let usable_h = opts.sheet_h_mm - 2.0 * opts.margin_mm + gap;
    let mut sky = Skyline::new(usable_w.max(0.0), usable_h.max(0.0));
    let (mut placed, mut left) = (Vec::new(), Vec::new());
    for &i in todo {
        let Some(b) = bounds_of(&parts[i]) else {
            continue;
        };
        let (bw, bh) = (b.width() + gap, b.height() + gap);
        let upright = sky.find(bw, bh).map(|at| (at, false));
        let turned = if opts.rotate {
            sky.find(bh, bw).map(|at| (at, true))
        } else {
            None
        };
        // Take the placement whose top edge is lower.
        let choice = match (upright, turned) {
            (Some(u), Some(t)) => Some(if t.0 .1 + bw < u.0 .1 + bh { t } else { u }),
            (u, t) => u.or(t),
        };
        let Some(((x, y), turn)) = choice else {
            left.push(i);
            continue;
        };
        let (pw, ph) = if turn { (bh, bw) } else { (bw, bh) };
        sky.place(x, y, pw, ph);
        let (ox, oy) = (opts.margin_mm + x, opts.margin_mm + y);
        // A quarter turn about the origin maps the box to x in [-max_y, -min_y].
        let affine = if turn {
            Affine::translate((ox + b.max_y, oy - b.min_x))
                * Affine::rotate(std::f64::consts::FRAC_PI_2)
        } else {
            Affine::translate((ox - b.min_x, oy - b.min_y))
        };
        placed.push(Placed {
            index: i,
            rotation_deg: if turn { 90.0 } else { 0.0 },
            paths: transformed(&parts[i], affine),
        });
    }
    (placed, left)
}

/// Nest `parts` (each a list of paths that move together, outline first) on sheets.
pub fn nest(parts: &[Vec<Path2>], opts: &NestOptions) -> Result<NestResult, String> {
    let usable_w = opts.sheet_w_mm - 2.0 * opts.margin_mm;
    let usable_h = opts.sheet_h_mm - 2.0 * opts.margin_mm;
    if !(usable_w > 0.0 && usable_h > 0.0 && usable_w.is_finite() && usable_h.is_finite()) {
        return Err(format!(
            "sheet {} x {} mm leaves no room inside a {} mm margin",
            opts.sheet_w_mm, opts.sheet_h_mm, opts.margin_mm
        ));
    }
    if !(opts.gap_mm >= 0.0 && opts.margin_mm >= 0.0) {
        return Err("gap and margin must not be negative".to_string());
    }
    // Largest first: big parts are hard to place late.
    let mut todo: Vec<usize> = (0..parts.len())
        .filter(|i| bounds_of(&parts[*i]).is_some())
        .collect();
    let size = |i: &usize| bounds_of(&parts[*i]).map_or(0.0, |b| b.width() * b.height());
    todo.sort_by(|a, b| {
        size(b)
            .partial_cmp(&size(a))
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut result = NestResult {
        method: "shape".to_string(),
        ..NestResult::default()
    };
    while !todo.is_empty() && result.sheets.len() < opts.max_sheets.max(1) {
        let (placed, left) = if result.method == "shape" {
            match pack_shapes(parts, &todo, opts) {
                Some(done) => done,
                None => {
                    result.method = "boxes".to_string();
                    pack_boxes(parts, &todo, opts)
                }
            }
        } else {
            pack_boxes(parts, &todo, opts)
        };
        if placed.is_empty() {
            break;
        }
        result.sheets.push(placed);
        todo = left;
    }
    result.unplaced = todo;
    result.unplaced.sort_unstable();
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom2d::rect_path;

    fn opts(w: f64, h: f64) -> NestOptions {
        NestOptions {
            sheet_w_mm: w,
            sheet_h_mm: h,
            margin_mm: 5.0,
            gap_mm: 2.0,
            rotate: true,
            max_sheets: 10,
        }
    }

    fn boxes_of(sheet: &[Placed]) -> Vec<BBox> {
        sheet.iter().filter_map(|p| bounds_of(&p.paths)).collect()
    }

    fn check_sheet(sheet: &[Placed], o: &NestOptions) {
        let boxes = boxes_of(sheet);
        for b in &boxes {
            assert!(
                b.min_x >= o.margin_mm - 1e-6 && b.min_y >= o.margin_mm - 1e-6,
                "{b:?}"
            );
            assert!(b.max_x <= o.sheet_w_mm - o.margin_mm + 1e-6, "{b:?}");
            assert!(b.max_y <= o.sheet_h_mm - o.margin_mm + 1e-6, "{b:?}");
        }
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                let apart_x = (b.min_x - a.max_x).max(a.min_x - b.max_x);
                let apart_y = (b.min_y - a.max_y).max(a.min_y - b.max_y);
                assert!(
                    apart_x.max(apart_y) >= o.gap_mm - 1e-6,
                    "parts closer than the gap: {a:?} {b:?}"
                );
            }
        }
    }

    #[test]
    fn rectangles_are_packed_inside_the_margin_with_the_gap_between_them() {
        let parts: Vec<Vec<Path2>> = (0..6)
            .map(|_| vec![rect_path(0.0, 0.0, 40.0, 30.0)])
            .collect();
        let o = opts(150.0, 100.0);
        let r = nest(&parts, &o);
        assert!(r.is_ok(), "{r:?}");
        let r = r.unwrap_or_default();
        assert_eq!(r.method, "shape");
        assert!(r.unplaced.is_empty());
        assert_eq!(r.sheets.len(), 1, "{:?}", r.sheets.len());
        assert_eq!(r.sheets[0].len(), 6);
        check_sheet(&r.sheets[0], &o);
    }

    #[test]
    fn a_long_part_is_turned_to_fit_and_its_hole_moves_with_it() {
        let part = vec![
            rect_path(0.0, 0.0, 20.0, 90.0),
            rect_path(5.0, 5.0, 4.0, 4.0),
        ];
        let o = opts(120.0, 40.0);
        let r = nest(&[part], &o).unwrap_or_default();
        assert_eq!(r.sheets.len(), 1);
        let placed = &r.sheets[0][0];
        assert!((placed.rotation_deg % 180.0 - 90.0).abs() < 1e-9);
        check_sheet(&r.sheets[0], &o);
        // Still a 20 x 90 plate with a 4 x 4 hole 5 mm from one corner.
        assert!((placed.paths[0].area() - 1800.0).abs() < 1e-6);
        let (outer, hole) = (placed.paths[0].bbox(), placed.paths[1].bbox());
        assert!(outer.is_some() && hole.is_some());
        if let (Some(o), Some(h)) = (outer, hole) {
            let near = [
                h.min_x - o.min_x,
                o.max_x - h.max_x,
                h.min_y - o.min_y,
                o.max_y - h.max_y,
            ];
            assert_eq!(
                near.iter().filter(|d| (**d - 5.0).abs() < 1e-6).count(),
                2,
                "{near:?}"
            );
        }
    }

    #[test]
    fn overflow_goes_to_more_sheets_and_an_oversize_part_is_reported() {
        let mut parts: Vec<Vec<Path2>> = (0..5)
            .map(|_| vec![rect_path(0.0, 0.0, 60.0, 60.0)])
            .collect();
        parts.push(vec![rect_path(0.0, 0.0, 500.0, 10.0)]);
        let o = opts(150.0, 80.0);
        let r = nest(&parts, &o).unwrap_or_default();
        assert_eq!(r.unplaced, vec![5]);
        assert_eq!(r.sheets.len(), 3);
        assert_eq!(r.sheets.iter().map(Vec::len).sum::<usize>(), 5);
        for sheet in &r.sheets {
            check_sheet(sheet, &o);
        }
    }

    #[test]
    fn box_packing_keeps_margin_and_gap_and_turns_parts() {
        let parts = vec![
            vec![rect_path(3.0, 7.0, 20.0, 90.0)],
            vec![rect_path(0.0, 0.0, 30.0, 20.0)],
        ];
        let o = opts(140.0, 40.0);
        let (placed, left) = pack_boxes(&parts, &[0, 1], &o);
        assert!(left.is_empty());
        assert_eq!(placed.len(), 2);
        assert!((placed[0].rotation_deg - 90.0).abs() < 1e-9);
        check_sheet(&placed, &o);
    }

    #[test]
    fn a_sheet_smaller_than_its_margin_is_an_error() {
        assert!(nest(&[], &opts(8.0, 100.0)).is_err());
    }
}
