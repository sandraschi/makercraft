//! SVG to [`Drawing`] over `craft-svg`: every shape with transforms, `<use>`, CSS and the
//! view box applied, in millimetres. The result is flipped to Y up like a DXF.

use super::convert::bez_to_polylines;
use super::{Drawing, Path2, Pt, Rgb, FLATTEN_TOL_MM};
use craft_svg::color::parse_color;
use craft_svg::paths::{import, Kind, StyleMap};

/// The paint craft-svg does not keep on the shape itself.
#[derive(Clone, Default)]
struct Paint {
    fill: Option<String>,
}

impl Kind for Paint {
    fn of(style: &StyleMap, _class: &str) -> Option<Self> {
        Some(Self {
            fill: style.get("fill").cloned(),
        })
    }
}

fn rgb(text: &str) -> Option<Rgb> {
    parse_color(text).ok().map(|c| [c.r, c.g, c.b])
}

/// Remove every `<name ...>...</name>` or `<name .../>` element and say how many there were.
/// Used for parts of a file that carry no geometry but stop the importer.
fn strip_elements(svg: &str, name: &str) -> (String, usize) {
    let open = format!("<{name}");
    let close = format!("</{name}>");
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    let mut count = 0;
    while let Some(at) = rest.find(&open) {
        // Only a whole tag name: "<text" must not match "<textPath".
        let after = rest[at + open.len()..].chars().next();
        if !after.is_some_and(|c| c.is_whitespace() || c == '>' || c == '/') {
            out.push_str(&rest[..at + open.len()]);
            rest = &rest[at + open.len()..];
            continue;
        }
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(tag_end) = tail.find('>') else {
            rest = "";
            break;
        };
        count += 1;
        if tail[..tag_end].ends_with('/') {
            rest = &tail[tag_end + 1..];
        } else if let Some(end) = tail.find(&close) {
            rest = &tail[end + close.len()..];
        } else {
            rest = "";
        }
    }
    out.push_str(rest);
    (out, count)
}

/// True when the root element gives a width in a physical unit.
fn states_physical_size(svg: &str) -> bool {
    let Some(start) = svg.find("<svg") else {
        return false;
    };
    let tag = &svg[start..];
    let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
    let Some(at) = tag
        .find(" width=")
        .or_else(|| tag.find("\twidth="))
        .or_else(|| tag.find("\nwidth="))
    else {
        return false;
    };
    let value = &tag[at + 7..];
    let value = value.trim_start_matches(['"', '\'']);
    let value = &value[..value.find(['"', '\'']).unwrap_or(value.len())];
    ["mm", "cm", "in", "pt", "pc"]
        .iter()
        .any(|u| value.trim().ends_with(u))
}

/// Parse an SVG file. `name` only labels error messages.
pub fn parse(bytes: &[u8], name: &str) -> Result<Drawing, String> {
    let text = craft_svg::svgz::decode(bytes).map_err(|e| format!("{name}: {e}"))?;
    let mut drawing = Drawing {
        units_known: states_physical_size(&text),
        ..Drawing::default()
    };
    if !drawing.units_known {
        drawing.notes.push(
            "SVG gives no physical size (width in mm, cm or in); 96 units per inch or view box millimetres assumed."
                .to_string(),
        );
    }

    // Editor bookkeeping and bitmaps carry no cut geometry; the importer refuses them.
    let mut cleaned = text.into_owned();
    for element in ["metadata", "sodipodi:namedview"] {
        cleaned = strip_elements(&cleaned, element).0;
    }
    for element in ["image", "foreignObject"] {
        let (stripped, n) = strip_elements(&cleaned, element);
        cleaned = stripped;
        if n > 0 {
            drawing.skipped.push(format!("{element} x{n}"));
        }
    }
    // Text is counted here: the importer's own warnings are capped and de-duplicated.
    let (cleaned, text_elements) = strip_elements(&cleaned, "text");
    drawing.text_elements = text_elements;

    let doc = import::<Paint>(&cleaned, name).map_err(|e| e.0)?;
    let height = doc.height_mm;
    for shape in &doc.shapes {
        let path = match doc.clipped_path(shape) {
            Ok(p) => p,
            Err(_) => shape.path.clone(),
        };
        let layer = shape
            .layer
            .clone()
            .filter(|l| !l.is_empty())
            .or_else(|| {
                shape
                    .group
                    .and_then(|g| doc.groups.get(g))
                    .and_then(|g| g.label.clone())
            })
            .unwrap_or_default();
        let stroke = shape
            .has_stroke
            .then(|| shape.stroke.as_deref().and_then(rgb))
            .flatten();
        // No fill attribute at all means black in SVG.
        let fill = shape
            .has_fill
            .then(|| shape.kind.fill.as_deref().map_or(Some([0, 0, 0]), rgb))
            .flatten();
        for (points, closed) in bez_to_polylines(&path, FLATTEN_TOL_MM) {
            let mut out = Path2::new(
                points
                    .into_iter()
                    .map(|p| Pt::new(p.x, height - p.y))
                    .collect(),
                closed,
            );
            out.layer.clone_from(&layer);
            out.stroke = stroke;
            out.fill = fill;
            drawing.paths.push(out);
        }
    }
    for warning in doc.warnings {
        drawing.notes.push(warning);
    }
    Ok(drawing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(svg: &str) -> Drawing {
        let d = parse(svg.as_bytes(), "test.svg");
        assert!(d.is_ok(), "{d:?}");
        d.unwrap_or_default()
    }

    #[test]
    fn millimetre_file_is_read_in_mm_and_flipped_to_y_up() {
        let d = ok(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 100 50">
            <rect x="10" y="5" width="20" height="10" fill="none" stroke="#ff0000" stroke-width="0.1"/>
        </svg>"##,
        );
        assert!(d.units_known);
        assert_eq!(d.paths.len(), 1);
        let p = &d.paths[0];
        assert!(p.closed);
        assert_eq!(p.stroke, Some([255, 0, 0]));
        assert_eq!(p.fill, None);
        let b = p.bbox();
        assert!(b.is_some());
        if let Some(b) = b {
            assert!((b.width() - 20.0).abs() < 1e-6 && (b.height() - 10.0).abs() < 1e-6);
            // 5 mm from the top of a 50 mm page is y = 35..45 with Y up.
            assert!((b.min_y - 35.0).abs() < 1e-6 && (b.max_y - 45.0).abs() < 1e-6);
        }
    }

    #[test]
    fn pixel_file_is_scaled_at_96_per_inch_and_says_units_are_assumed() {
        let d = ok(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96">
            <line x1="0" y1="0" x2="96" y2="0" stroke="black"/>
        </svg>"#,
        );
        assert!(!d.units_known);
        assert!((d.paths[0].length() - 25.4).abs() < 1e-6);
        assert!(d.notes.iter().any(|n| n.contains("no physical size")));
    }

    #[test]
    fn transforms_fills_and_default_black_fill_are_applied() {
        let d = ok(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100">
            <g transform="translate(10 20)"><circle cx="0" cy="0" r="5"/></g>
            <rect width="4" height="4" fill="#0000ff" stroke="none"/>
        </svg>"##,
        );
        assert_eq!(d.paths.len(), 2);
        assert_eq!(d.paths[0].fill, Some([0, 0, 0]));
        assert_eq!(d.paths[0].stroke, None);
        let b = d.paths[0].bbox();
        assert!(b.is_some_and(|b| (b.min_x - 5.0).abs() < 0.01 && (b.max_y - 85.0).abs() < 0.01));
        assert_eq!(d.paths[1].fill, Some([0, 0, 255]));
    }

    #[test]
    fn text_and_images_are_counted_and_do_not_stop_the_import() {
        let d = ok(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="50mm" height="50mm" viewBox="0 0 50 50">
            <text x="1" y="9">Label</text><text x="1" y="19">Two</text>
            <image x="0" y="0" width="5" height="5" xlink:href="a.png"/>
            <path d="M0 0 L10 0" stroke="red" fill="none"/>
        </svg>"#,
        );
        assert_eq!(d.text_elements, 2);
        assert_eq!(d.skipped, vec!["image x1".to_string()]);
        assert_eq!(d.paths.len(), 1);
    }

    #[test]
    fn inkscape_bookkeeping_does_not_stop_the_import() {
        let d = ok(r#"<svg xmlns="http://www.w3.org/2000/svg"
            xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
            xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"
            xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
            width="20mm" height="20mm" viewBox="0 0 20 20">
            <sodipodi:namedview id="nv"><inkscape:grid id="g1"/></sodipodi:namedview>
            <metadata><rdf:RDF><rdf:Description/></rdf:RDF></metadata>
            <g inkscape:groupmode="layer" inkscape:label="Cut" id="layer1">
              <rect x="1" y="1" width="5" height="5" fill="none" stroke="black"/>
            </g>
        </svg>"#);
        assert_eq!(d.paths.len(), 1);
        assert_eq!(d.paths[0].layer, "Cut");
    }

    #[test]
    fn strip_does_not_touch_longer_tag_names() {
        let (out, n) = strip_elements("<a><text>x</text><textPath/><text/></a>", "text");
        assert_eq!(n, 2);
        assert_eq!(out, "<a><textPath/></a>");
    }
}
