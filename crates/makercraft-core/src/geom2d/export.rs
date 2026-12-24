//! Writing paths back out as SVG or DXF, over `craft-svg` and `craft-dxf`.
//!
//! The caller says what each path looks like (colour, layer, filled or stroked); nothing here
//! knows why.

use super::convert::path_to_bez;
use super::{Path2, Rgb};
use craft_dxf::model::write::{Drawing as DxfDrawing, Format};
use craft_dxf::model::{
    Color, Common, Entity, EntityKind, Layer, Lineweight, LwPolyline, LwVertex, Transparency,
};
use craft_dxf::write_ascii_as;
use craft_geom::kurbo::Affine;
use craft_svg::write::{Attribute, Element, Scene};

/// One path with the way it is to be drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Styled {
    pub path: Path2,
    pub colour: Rgb,
    /// Layer name in a DXF, group id in an SVG.
    pub layer: String,
    /// Filled with the colour instead of stroked.
    pub filled: bool,
}

fn hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Layer names in first-use order.
fn layers(items: &[Styled]) -> Vec<(String, Rgb)> {
    let mut out: Vec<(String, Rgb)> = Vec::new();
    for item in items {
        if !out.iter().any(|(name, _)| *name == item.layer) {
            out.push((item.layer.clone(), item.colour));
        }
    }
    out
}

/// An SVG page of `width_mm` x `height_mm`, one group per layer. Paths are in millimetres
/// with Y up and are flipped to the SVG's Y down. Strokes are `stroke_mm` wide.
#[must_use]
pub fn svg(width_mm: f64, height_mm: f64, items: &[Styled], stroke_mm: f64) -> String {
    let flip = Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, height_mm]);
    let elements = layers(items)
        .into_iter()
        .map(|(layer, _)| Element::Group {
            attributes: vec![Attribute::text("id", layer.clone())],
            children: items
                .iter()
                .filter(|i| i.layer == layer)
                .map(|i| {
                    let attributes = if i.filled {
                        vec![
                            Attribute::text("fill", hex(i.colour)),
                            Attribute::text("stroke", "none"),
                        ]
                    } else {
                        vec![
                            Attribute::text("fill", "none"),
                            Attribute::text("stroke", hex(i.colour)),
                            Attribute::number("stroke-width", stroke_mm),
                        ]
                    };
                    Element::Path {
                        attributes,
                        path: flip * path_to_bez(&i.path),
                    }
                })
                .collect(),
        })
        .collect();
    Scene {
        width_mm,
        height_mm,
        view_box: [0.0, 0.0, width_mm, height_mm],
        elements,
    }
    .write()
}

/// An ASCII DXF in millimetres: one LWPOLYLINE per path, one coloured layer per layer name.
#[must_use]
pub fn dxf(width_mm: f64, height_mm: f64, items: &[Styled]) -> String {
    let layer_list = layers(items)
        .into_iter()
        .map(|(name, colour)| Layer {
            handle: None,
            name,
            color: Color::Rgb(colour),
            on: true,
            frozen: false,
            vp_freeze_new: false,
            locked: false,
            plot: true,
            linetype: "Continuous".to_string(),
            lineweight: Lineweight::Default,
            plot_style: None,
            transparency: Transparency::ByLayer,
            description: None,
        })
        .collect();
    let entities = items
        .iter()
        .filter(|i| i.path.points.len() >= 2)
        .map(|i| Entity {
            common: Common {
                layer: i.layer.clone(),
                color: Color::ByLayer,
                ..Common::read(&[])
            },
            kind: EntityKind::LwPolyline(LwPolyline {
                vertices: i
                    .path
                    .points
                    .iter()
                    .map(|p| LwVertex {
                        x: p.x,
                        y: p.y,
                        ..LwVertex::default()
                    })
                    .collect(),
                closed: i.path.closed,
                plinegen: false,
                const_width: 0.0,
                elevation: 0.0,
            }),
        })
        .collect();
    let drawing = DxfDrawing {
        format: Format::R2018,
        insunits: 4,
        metric: true,
        extents: [0.0, 0.0, width_mm, height_mm],
        layers: layer_list,
        entities,
        ..DxfDrawing::default()
    };
    let (tags, _left_out) = drawing.tags();
    write_ascii_as(&tags, drawing.format.utf8())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom2d::{dxf_in, rect_path, svg_in, Pt};

    fn items() -> Vec<Styled> {
        vec![
            Styled {
                path: rect_path(10.0, 5.0, 30.0, 20.0),
                colour: [255, 0, 0],
                layer: "cut".to_string(),
                filled: false,
            },
            Styled {
                path: Path2::new(vec![Pt::new(0.0, 0.0), Pt::new(50.0, 0.0)], false),
                colour: [0, 0, 255],
                layer: "score".to_string(),
                filled: false,
            },
            Styled {
                path: rect_path(60.0, 5.0, 8.0, 8.0),
                colour: [0, 0, 0],
                layer: "engrave".to_string(),
                filled: true,
            },
        ]
    }

    #[test]
    fn svg_reads_back_with_the_same_geometry_colours_and_layers() {
        let text = svg(100.0, 50.0, &items(), 0.01);
        assert!(text.contains("width=\"100.000mm\""), "{text}");
        let back = svg_in::parse(text.as_bytes(), "out.svg");
        assert!(back.is_ok(), "{back:?}");
        let back = back.unwrap_or_default();
        assert!(back.units_known);
        assert_eq!(back.paths.len(), 3);
        assert_eq!(back.paths[0].stroke, Some([255, 0, 0]));
        assert_eq!(back.paths[0].layer, "cut");
        assert!(back.paths[2].fill == Some([0, 0, 0]) && back.paths[2].stroke.is_none());
        let b = back.paths[0].bbox();
        assert!(b.is_some_and(|b| (b.min_x - 10.0).abs() < 1e-3
            && (b.min_y - 5.0).abs() < 1e-3
            && (b.max_y - 25.0).abs() < 1e-3));
        assert!(!back.paths[1].closed);
    }

    #[test]
    fn dxf_reads_back_in_millimetres_with_layers_and_colours() {
        let text = dxf(100.0, 50.0, &items());
        let back = dxf_in::parse(text.as_bytes());
        assert!(back.is_ok(), "{back:?}");
        let back = back.unwrap_or_default();
        assert!(back.units_known);
        assert_eq!(back.paths.len(), 3);
        assert_eq!(back.paths[0].layer, "cut");
        assert_eq!(back.paths[0].stroke, Some([255, 0, 0]));
        assert_eq!(back.paths[1].stroke, Some([0, 0, 255]));
        assert!(back.paths[0].closed && !back.paths[1].closed);
        assert!((back.paths[0].area() - 600.0).abs() < 1e-6);
    }
}
