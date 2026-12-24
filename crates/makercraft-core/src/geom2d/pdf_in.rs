//! One PDF page to [`Drawing`] over `craft-pdf`: every painted path with its transform,
//! colour, page rotation and unit applied, in millimetres, Y up.
//!
//! What a laser must not see is left out: white paint (exporters put a white sheet behind the
//! page) and shapes outside the clip, which no viewer shows.

use super::convert::bez_to_polylines;
use super::{Drawing, Path2, Pt, Rgb, FLATTEN_TOL_MM};
use craft_geom::{Affine, BezPath, Rect, Shape};
use craft_pdf::interpret::font::Glyph;
use craft_pdf::interpret::{
    BlendMode, ClipPath, Context, Device, GlyphDrawMode, Image, InterpreterCache,
    InterpreterSettings, Paint, PathDrawMode, RectExt, SoftMask, TransformExt,
};

const MM_PER_POINT: f64 = 25.4 / 72.0;
/// A page with more path pieces than this is a picture, not a drawing to cut.
const MAX_ELEMENTS: usize = 2_000_000;

struct Item {
    path: BezPath,
    fill: Option<Rgb>,
    stroke: Option<Rgb>,
}

#[derive(Default)]
struct Collector {
    items: Vec<Item>,
    clips: Vec<Rect>,
    elements: usize,
    too_big: bool,
    /// Pieces of text; letters drawn one after the other are one piece.
    texts: usize,
    in_text: bool,
    images: usize,
    white: usize,
    hidden: usize,
    cropped: usize,
    /// Shapes painted with a gradient or a pattern.
    patterns: usize,
}

fn is_white(c: Rgb) -> bool {
    c.iter().all(|v| *v >= 250)
}

fn contains(outer: &Rect, inner: &Rect) -> bool {
    // Half a point of slack: a line along the page edge is not cut off.
    let o = outer.inflate(0.5, 0.5);
    o.x0 <= inner.x0 && o.y0 <= inner.y0 && o.x1 >= inner.x1 && o.y1 >= inner.y1
}

fn apart(a: &Rect, b: &Rect) -> bool {
    a.x1 < b.x0 || b.x1 < a.x0 || a.y1 < b.y0 || b.y1 < a.y0
}

impl Device<'_> for Collector {
    fn draw_path(
        &mut self,
        path: &BezPath,
        transform: Affine,
        paint: &Paint<'_>,
        mode: &PathDrawMode,
    ) {
        self.in_text = false;
        if path.is_empty() || self.too_big {
            return;
        }
        let path = transform * path.clone();
        let colour = match paint {
            Paint::Color(c) => {
                let [r, g, b, alpha] = c.to_rgba().to_rgba8();
                if alpha == 0 {
                    self.hidden += 1;
                    return;
                }
                [r, g, b]
            }
            Paint::Pattern(_) => {
                self.patterns += 1;
                [0, 0, 0]
            }
        };
        let filled = matches!(mode, PathDrawMode::Fill(_));
        // "Fill and stroke" arrives as two calls with the same path. It is one shape.
        if !filled {
            if let Some(last) = self.items.last_mut() {
                if last.stroke.is_none() && last.path == path {
                    last.stroke = (!is_white(colour)).then_some(colour);
                    return;
                }
            }
        }
        if is_white(colour) {
            self.white += 1;
            return;
        }
        if let Some(clip) = self.clips.last() {
            let bounds = path.bounding_box();
            if apart(clip, &bounds) {
                self.hidden += 1;
                return;
            }
            if !contains(clip, &bounds) {
                self.cropped += 1;
            }
        }
        self.elements += path.elements().len();
        if self.elements > MAX_ELEMENTS {
            self.too_big = true;
            return;
        }
        self.items.push(Item {
            path,
            fill: filled.then_some(colour),
            stroke: (!filled).then_some(colour),
        });
    }

    fn push_clip_path(&mut self, clip: &ClipPath) {
        let bounds = clip.path.bounding_box();
        let bounds = match self.clips.last() {
            Some(outer) => outer.intersect(bounds),
            None => bounds,
        };
        self.clips.push(bounds);
    }

    fn pop_clip_path(&mut self) {
        self.clips.pop();
    }

    fn draw_glyph(
        &mut self,
        _: &Glyph<'_>,
        _: Affine,
        _: Affine,
        _: &Paint<'_>,
        _: &GlyphDrawMode,
    ) {
        if !self.in_text {
            self.texts += 1;
        }
        self.in_text = true;
    }

    fn draw_image(&mut self, _: Image<'_, '_>, _: Affine) {
        self.in_text = false;
        self.images += 1;
    }

    fn set_soft_mask(&mut self, _: Option<SoftMask<'_>>) {}
    fn set_blend_mode(&mut self, _: BlendMode) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'_>>, _: BlendMode) {}
    fn pop_transparency_group(&mut self) {}
}

/// Read page `page` (counted from 1) of a PDF.
pub fn parse(bytes: &[u8], page: usize) -> Result<Drawing, String> {
    let pdf = craft_pdf::open_slice(bytes, None).map_err(|e| {
        let text = e.to_string();
        if text.contains("Decrypt") {
            "The PDF is protected by a password. Save a copy without one.".to_string()
        } else {
            text
        }
    })?;
    let cache = InterpreterCache::new();
    let count = pdf.pages().len();
    let Some(sheet) = page.checked_sub(1).and_then(|i| pdf.pages().get(i)) else {
        return Err(format!(
            "the PDF has {count} page(s), there is no page {page}"
        ));
    };
    let settings = InterpreterSettings {
        // Comments and form fields are not part of the drawing.
        render_annotations: false,
        ..InterpreterSettings::default()
    };
    let mut context = Context::new(
        sheet.initial_transform(false).to_kurbo(),
        sheet.intersected_crop_box().to_kurbo(),
        &cache,
        pdf.xref(),
        settings,
    );
    let mut seen = Collector::default();
    craft_pdf::interpret_page(sheet, &mut context, &mut seen).map_err(|e| e.to_string())?;
    if seen.too_big {
        return Err(format!(
            "page {page} has more than {MAX_ELEMENTS} path pieces; it is a picture, not a drawing to cut"
        ));
    }

    let mut drawing = Drawing {
        units_known: true,
        text_elements: seen.texts,
        ..Drawing::default()
    };
    for item in &seen.items {
        let path = Affine::scale(MM_PER_POINT) * item.path.clone();
        for (points, closed) in bez_to_polylines(&path, FLATTEN_TOL_MM) {
            // A fill has no open edges: PDF closes it when painting.
            let mut out = Path2::new(
                points,
                closed || (item.fill.is_some() && item.stroke.is_none()),
            );
            out.fill = item.fill;
            out.stroke = item.stroke;
            if out.closed && out.points.len() > 2 && same(out.points.first(), out.points.last()) {
                out.points.pop();
            }
            drawing.paths.push(out);
        }
    }
    if seen.images > 0 {
        drawing.skipped.push(format!("image x{}", seen.images));
    }
    let mut note = |n: usize, text: String| {
        if n > 0 {
            drawing.notes.push(text);
        }
    };
    note(
        count - 1,
        format!("The PDF has {count} pages; page {page} was read. Add #page=2 to the file name for another one."),
    );
    note(
        seen.white,
        format!(
            "{} white shape(s) left out, such as the sheet behind the page.",
            seen.white
        ),
    );
    note(
        seen.hidden,
        format!(
            "{} shape(s) left out that a PDF viewer does not show.",
            seen.hidden
        ),
    );
    note(
        seen.cropped,
        format!(
            "{} shape(s) are cropped in the PDF but were read whole. Check their edges.",
            seen.cropped
        ),
    );
    note(
        seen.patterns,
        format!(
            "{} shape(s) with a gradient or pattern were read as black.",
            seen.patterns
        ),
    );
    Ok(drawing)
}

fn same(a: Option<&Pt>, b: Option<&Pt>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a.dist(*b) <= 1e-9)
}

/// A PDF file with the given page contents, for tests. `extra` goes into every page dictionary.
#[cfg(test)]
pub(crate) fn test_pdf(pages: &[&str], extra: &str) -> Vec<u8> {
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 4 + 2 * i))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    for (i, content) in pages.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 720 360] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R {extra} >>",
            5 + 2 * i
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }
    let mut out = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{object}\nendobj\n", i + 1));
    }
    let xref = out.len();
    out.push_str(&format!(
        "xref\n0 {}\n0000000000 65535 f \n",
        objects.len() + 1
    ));
    for offset in offsets {
        out.push_str(&format!("{offset:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objects.len() + 1
    ));
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(content: &str, extra: &str) -> Drawing {
        let d = parse(&test_pdf(&[content], extra), 1);
        assert!(d.is_ok(), "{d:?}");
        d.unwrap_or_default()
    }

    fn corners(p: &Path2) -> [f64; 4] {
        p.bbox()
            .map_or([f64::NAN; 4], |b| [b.min_x, b.min_y, b.max_x, b.max_y])
    }

    fn close(a: [f64; 4], b: [f64; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.02)
    }

    #[test]
    fn a_page_is_read_in_millimetres_with_colours_and_transforms() {
        // 72 points are one inch; the second square is moved and doubled in size.
        let d = read(
            "1 0 0 RG 72 72 144 72 re S q 2 0 0 2 72 0 cm 0 0 1 RG 0 0 36 36 re S Q 0 g 300 300 m 336 300 l 336 336 l f",
            "",
        );
        assert!(d.units_known);
        assert_eq!(d.paths.len(), 3, "{d:?}");
        assert_eq!(d.paths[0].stroke, Some([255, 0, 0]));
        assert!(d.paths[0].closed && d.paths[0].fill.is_none());
        assert_eq!(d.paths[0].points.len(), 4);
        assert!(close(corners(&d.paths[0]), [25.4, 25.4, 76.2, 50.8]));
        assert_eq!(d.paths[1].stroke, Some([0, 0, 255]));
        assert!(close(corners(&d.paths[1]), [25.4, 0.0, 50.8, 25.4]));
        assert_eq!(d.paths[2].fill, Some([0, 0, 0]));
        assert!(d.paths[2].closed, "a fill is an area");
        assert!(d.notes.is_empty(), "{:?}", d.notes);
    }

    #[test]
    fn white_hidden_and_doubled_paint_does_not_reach_the_laser() {
        let d = read(
            "1 g 0 0 720 360 re f 0 g 1 0 0 RG 72 72 72 72 re B q 0 0 100 100 re W n 200 200 20 20 re S 90 90 20 20 re S Q",
            "",
        );
        // Left: the filled and stroked square once, and the cropped one.
        assert_eq!(d.paths.len(), 2, "{d:?}");
        assert_eq!(d.paths[0].fill, Some([0, 0, 0]));
        assert_eq!(d.paths[0].stroke, Some([255, 0, 0]));
        let notes = d.notes.join("\n");
        for want in [
            "1 white shape",
            "1 shape(s) left out that",
            "1 shape(s) are cropped",
        ] {
            assert!(notes.contains(want), "no \"{want}\" in {notes}");
        }
    }

    #[test]
    fn rotation_and_the_page_unit_are_applied() {
        let square = "0 0 72 36 re S";
        let turned = read(square, "/Rotate 90");
        // A quarter turn clockwise: the lower left corner goes to the upper left.
        assert!(
            close(corners(&turned.paths[0]), [0.0, 254.0 - 25.4, 12.7, 254.0]),
            "{:?}",
            corners(&turned.paths[0])
        );
        let large = read(square, "/UserUnit 10");
        assert!(close(corners(&large.paths[0]), [0.0, 0.0, 254.0, 127.0]));
    }

    #[test]
    fn text_is_counted_by_piece_and_pages_are_chosen() {
        let bytes = test_pdf(
            &[
                "BT /F1 12 Tf 72 72 Td (Hello) Tj ET 0 0 10 10 re S BT /F1 12 Tf 72 172 Td (You) Tj ET",
                "0 0 72 72 re S 0 0 36 36 re S",
            ],
            "",
        );
        let first = parse(&bytes, 1).unwrap_or_default();
        assert_eq!((first.paths.len(), first.text_elements), (1, 2));
        assert!(first.notes.iter().any(|n| n.contains("2 pages")));
        assert_eq!(parse(&bytes, 2).map(|d| d.paths.len()), Ok(2));
        assert!(parse(&bytes, 3).is_err_and(|e| e.contains("no page 3")));
        assert!(parse(&bytes, 0).is_err());
        assert!(parse(b"not a pdf", 1).is_err());
    }

    /// Page 2 is a 4 x 2 inch plate with a hole-sized square and a score line, in the colours
    /// of the Trotec convention; page 1 is only a title.
    #[test]
    fn a_chosen_page_goes_through_preflight_laser_job_and_mill() {
        let dir = std::env::temp_dir().join(format!("mc_pdf_{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let path = dir.join("plate.pdf");
        let bytes = test_pdf(
            &[
                "BT /F1 12 Tf 72 72 Td (Title) Tj ET",
                "1 0 0 RG 72 72 288 144 re S 144 108 72 72 re S 0 0 1 RG 90 90 m 126 90 l S",
            ],
            "",
        );
        assert!(std::fs::write(&path, bytes).is_ok());
        let file = path.to_string_lossy().to_string();
        let page2 = format!("{file}#page=2");

        let first = crate::laser::preflight_laser_file(&path, "birch plywood", 4.0, "");
        assert!(first.is_ok_and(|r| !r.ok && r.errors.iter().any(|e| e.contains("no paths"))));
        let second = crate::laser::preflight_laser_file(
            std::path::Path::new(&page2),
            "birch plywood",
            4.0,
            "",
        );
        assert!(second.is_ok_and(|r| r.ok
            && r.file.ends_with("plate.pdf#page=2")
            && r.width_mm.is_some_and(|w| (w - 101.6).abs() < 0.02)));

        let job = crate::laser_job::plan_laser_job(&crate::laser_job::LaserJobParams {
            file: page2.clone(),
            material: "birch plywood".to_string(),
            thickness_mm: 4.0,
            out_dir: dir.to_string_lossy().to_string(),
            confirm: true,
            ..Default::default()
        });
        assert!(job.ok, "{:?}", job.findings);
        assert!((job.width_mm - 101.6).abs() < 0.02 && (job.height_mm - 50.8).abs() < 0.02);
        let paths = job
            .estimate
            .map(|e| (e.cut_paths, e.score_paths, e.engrave_shapes));
        assert_eq!(paths, Some((2, 1, 0)));
        assert!(
            dir.join("plate_p2_sheet1.svg").is_file(),
            "the page is in the file name"
        );

        let milled = crate::cam_mill::mill_file(&crate::cam_mill::MillParams {
            file: page2,
            ..Default::default()
        });
        assert!(milled.is_ok(), "{milled:?}");
        let milled = milled.unwrap_or_default();
        assert_eq!((milled.inside_profiles, milled.outside_profiles), (1, 1));
        assert!(milled.warnings.iter().any(|w| w.contains("2 pages")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
