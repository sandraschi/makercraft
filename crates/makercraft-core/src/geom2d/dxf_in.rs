//! DXF to [`Drawing`] over `craft-dxf`: ASCII and binary files, lines, arcs, circles,
//! polylines with bulges, ellipses, splines and block inserts. Layer and colour are kept per
//! path, `$INSUNITS` is honoured, and what cannot become a path is counted by entity name.

use super::convert::bez_to_polylines;
use super::{Drawing, Path2, Pt, Rgb, FLATTEN_TOL_MM};
use craft_dxf::model::{Color, Document, Entity, EntityKind, EntityRecord};
use craft_dxf::{paths, write_ascii_as, Tag};
use craft_geom::kurbo::{Affine, BezPath, Vec2};
use std::collections::{BTreeMap, HashMap};

/// Millimetres per drawing unit for an `$INSUNITS` code that states a length unit.
fn unit_scale(code: i64) -> Option<f64> {
    match code {
        1 => Some(25.4),
        2 => Some(304.8),
        4 => Some(1.0),
        5 => Some(10.0),
        6 => Some(1000.0),
        8 => Some(0.000_025_4),
        9 => Some(0.0254),
        10 => Some(914.4),
        13 => Some(0.001),
        14 => Some(100.0),
        _ => None,
    }
}

/// Most block cells one INSERT array may expand to.
const MAX_ARRAY_CELLS: i64 = 10_000;

struct Walk<'d, 'a> {
    doc: &'d Document<'a>,
    /// Layer name in lower case to (visible, colour).
    layers: HashMap<String, (bool, Option<Rgb>)>,
    /// `(path in drawing units, layer, colour)`.
    out: Vec<(BezPath, String, Option<Rgb>)>,
    text: usize,
    skipped: BTreeMap<String, usize>,
}

fn rgb_of(color: Color) -> Option<Rgb> {
    match color {
        Color::Index(i) => Some(craft_dxf::model::aci::rgb(i)),
        Color::Rgb(c) => Some(c),
        Color::ByLayer | Color::ByBlock => None,
    }
}

/// The geometry of one entity, by handing it to craft-dxf as a drawing of its own. That
/// reuses its bulge, ellipse, spline and extrusion code.
fn record_paths(r: &EntityRecord<'_>) -> Result<Vec<BezPath>, paths::Error> {
    let mut tags = vec![
        Tag::s(0, "SECTION"),
        Tag::s(2, "ENTITIES"),
        Tag::s(0, r.kind),
    ];
    tags.extend(r.tags.iter().cloned());
    for follower in r.followers.iter().chain(r.seqend.iter()) {
        tags.push(Tag::s(0, follower.kind));
        tags.extend(follower.tags.iter().cloned());
    }
    tags.push(Tag::s(0, "ENDSEC"));
    tags.push(Tag::s(0, "EOF"));
    Ok(paths::import(write_ascii_as(&tags, true).as_bytes())?.paths)
}

impl Walk<'_, '_> {
    /// `inherit` is the layer and colour of the INSERT this entity sits in, which entities
    /// on layer 0 or coloured "by block" take over.
    fn entity(
        &mut self,
        r: &EntityRecord<'_>,
        xf: Affine,
        depth: usize,
        inherit: Option<&(String, Option<Rgb>)>,
    ) {
        let e = Entity::read(r);
        if !e.common.visible {
            return;
        }
        let mut layer = e.common.layer.clone();
        if layer == "0" {
            if let Some((outer, _)) = inherit {
                layer.clone_from(outer);
            }
        }
        let (layer_on, layer_colour) = self
            .layers
            .get(&layer.to_ascii_lowercase())
            .copied()
            .unwrap_or((true, None));
        if !layer_on {
            return;
        }
        let colour = match e.common.color {
            Color::ByLayer => layer_colour,
            Color::ByBlock => inherit.and_then(|(_, c)| *c),
            other => rgb_of(other),
        };
        match &e.kind {
            EntityKind::Insert(insert) => {
                let cells = insert.rows.max(1).saturating_mul(insert.columns.max(1));
                let block = self.doc.block(insert.block.trim());
                let (Some(block), true) = (
                    block,
                    depth < paths::MAX_INSERT_DEPTH && cells <= MAX_ARRAY_CELLS,
                ) else {
                    *self.skipped.entry("INSERT".to_string()).or_insert(0) += 1;
                    return;
                };
                let [bx, by, _] = block.base();
                let own = (layer, colour);
                for row in 0..insert.rows.max(1) {
                    for col in 0..insert.columns.max(1) {
                        let cell = Vec2::new(
                            col as f64 * insert.column_spacing,
                            row as f64 * insert.row_spacing,
                        );
                        let local = Affine::translate((insert.insert[0], insert.insert[1]))
                            * Affine::rotate(insert.rotation.to_radians())
                            * Affine::translate(cell)
                            * Affine::scale_non_uniform(insert.scale[0], insert.scale[1])
                            * Affine::translate((-bx, -by));
                        for child in &block.entities {
                            self.entity(child, xf * local, depth + 1, Some(&own));
                        }
                    }
                }
            }
            EntityKind::Text(_) | EntityKind::MText(_) | EntityKind::AttDef(_) => self.text += 1,
            _ => match record_paths(r) {
                Ok(list) if !list.is_empty() => {
                    for p in list {
                        self.out.push((xf * p, layer.clone(), colour));
                    }
                }
                _ => *self.skipped.entry(r.kind.to_string()).or_insert(0) += 1,
            },
        }
    }
}

/// Parse a DXF file.
pub fn parse(bytes: &[u8]) -> Result<Drawing, String> {
    let tags = craft_dxf::parse(bytes).map_err(|e| format!("not a readable DXF file: {e}"))?;
    let doc = Document::read(&tags);

    let mut drawing = Drawing::default();
    let scale = match doc.header.i("INSUNITS") {
        Some(code) => match unit_scale(code) {
            Some(s) => {
                drawing.units_known = true;
                s
            }
            None => {
                drawing
                    .notes
                    .push("DXF $INSUNITS is unitless or unusual; millimetres assumed.".to_string());
                1.0
            }
        },
        None => {
            drawing
                .notes
                .push("DXF does not state its units; millimetres assumed.".to_string());
            1.0
        }
    };

    let mut walk = Walk {
        doc: &doc,
        layers: doc
            .layers()
            .into_iter()
            .map(|l| {
                (
                    l.name.to_ascii_lowercase(),
                    (l.on && !l.frozen, rgb_of(l.color)),
                )
            })
            .collect(),
        out: Vec::new(),
        text: 0,
        skipped: BTreeMap::new(),
    };
    for record in doc.entities.iter().filter(|r| !r.paper_space()) {
        walk.entity(record, Affine::IDENTITY, 0, None);
    }

    let tol = FLATTEN_TOL_MM / scale;
    for (bez, layer, colour) in &walk.out {
        for (points, closed) in bez_to_polylines(bez, tol) {
            let mut path = Path2::new(
                points
                    .into_iter()
                    .map(|p| Pt::new(p.x * scale, p.y * scale))
                    .collect(),
                closed,
            );
            path.layer.clone_from(layer);
            path.stroke = *colour;
            drawing.paths.push(path);
        }
    }
    drawing.text_elements = walk.text;
    drawing.skipped = walk
        .skipped
        .into_iter()
        .map(|(name, n)| format!("{name} x{n}"))
        .collect();
    Ok(drawing)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dxf(header: &str, body: &str) -> Vec<u8> {
        format!("0\nSECTION\n2\nHEADER\n{header}0\nENDSEC\n{body}0\nEOF\n").into_bytes()
    }

    fn entities(e: &str) -> String {
        format!("0\nSECTION\n2\nENTITIES\n{e}0\nENDSEC\n")
    }

    const MM: &str = "9\n$INSUNITS\n70\n4\n";

    fn ok(bytes: &[u8]) -> Drawing {
        let d = parse(bytes);
        assert!(d.is_ok(), "{d:?}");
        d.unwrap_or_default()
    }

    #[test]
    fn line_circle_layer_and_colour_are_read() {
        let d = ok(&dxf(
            MM,
            &entities("0\nLINE\n8\ncut\n62\n1\n10\n0\n20\n0\n11\n30\n21\n0\n0\nCIRCLE\n8\nholes\n62\n5\n10\n10\n20\n10\n40\n2\n"),
        ));
        assert!(d.units_known);
        assert_eq!(d.paths.len(), 2);
        assert_eq!(d.paths[0].layer, "cut");
        assert_eq!(d.paths[0].stroke, Some([255, 0, 0]));
        assert!(d.paths[1].closed);
        assert_eq!(d.paths[1].stroke, Some([0, 0, 255]));
        let area = d.paths[1].area();
        assert!((area - std::f64::consts::PI * 4.0).abs() / area < 0.05);
    }

    #[test]
    fn inch_drawings_are_scaled_to_millimetres() {
        let d = ok(&dxf(
            "9\n$INSUNITS\n70\n1\n",
            &entities("0\nLINE\n8\n0\n10\n0\n20\n0\n11\n2\n21\n0\n"),
        ));
        assert!((d.paths[0].length() - 50.8).abs() < 1e-9);
    }

    #[test]
    fn missing_units_are_said_and_text_and_hatches_are_counted_not_dropped() {
        let d = ok(&dxf(
            "",
            &entities("0\nHATCH\n8\n0\n0\nTEXT\n8\n0\n10\n0\n20\n0\n40\n3\n1\nhello\n"),
        ));
        assert!(!d.units_known);
        assert_eq!(d.text_elements, 1);
        assert_eq!(d.skipped, vec!["HATCH x1".to_string()]);
        assert!(d.notes.iter().any(|n| n.contains("millimetres assumed")));
    }

    #[test]
    fn a_bulged_lwpolyline_is_a_true_circle_not_two_chords() {
        // Two vertices, closed, bulge 1 on both: a full circle of diameter 10.
        let d = ok(&dxf(
            MM,
            &entities(
                "0\nLWPOLYLINE\n8\n0\n90\n2\n70\n1\n10\n0\n20\n0\n42\n1\n10\n10\n20\n0\n42\n1\n",
            ),
        ));
        assert_eq!(d.paths.len(), 1);
        assert!(d.paths[0].closed);
        let len = d.paths[0].length();
        assert!((len - std::f64::consts::PI * 10.0).abs() < 0.2, "{len}");
    }

    #[test]
    fn a_block_insert_is_expanded_and_takes_the_inserts_layer() {
        let blocks = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n8\n0\n2\nHOLE\n70\n0\n10\n0\n20\n0\n30\n0\n3\nHOLE\n0\nCIRCLE\n8\n0\n10\n0\n20\n0\n40\n1\n0\nENDBLK\n8\n0\n0\nENDSEC\n";
        let body = format!(
            "{blocks}{}",
            entities("0\nINSERT\n8\ndrill\n2\nHOLE\n10\n50\n20\n20\n41\n2\n42\n2\n")
        );
        let d = ok(&dxf(MM, &body));
        assert_eq!(d.paths.len(), 1, "{d:?}");
        assert_eq!(d.paths[0].layer, "drill");
        let b = d.paths[0].bbox();
        assert!(b.is_some());
        if let Some(b) = b {
            // Radius 1 scaled by 2, centred on the insertion point.
            assert!((b.min_x - 48.0).abs() < 0.01 && (b.max_x - 52.0).abs() < 0.01);
            assert!((b.min_y - 18.0).abs() < 0.01 && (b.max_y - 22.0).abs() < 0.01);
        }
    }

    #[test]
    fn not_a_dxf_is_an_error() {
        assert!(parse(b"hello world").is_err());
    }
}
