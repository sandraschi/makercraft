//! Laser operations (E12): the user says cut, score or engrave; colours and stroke widths
//! are what a machine's software wants and are applied on export, not asked of the user.
//!
//! Also the cut order (engrave, score, inner cuts, outer cuts) and a rough time estimate.

use crate::geom2d::{Drawing, Path2, Pt, Rgb};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaserOp {
    /// Raster or fill engraving of an area.
    Engrave,
    /// A line burnt into the surface, not through it.
    Score,
    /// A line cut through the sheet.
    Cut,
}

impl LaserOp {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Engrave => "engrave",
            Self::Score => "score",
            Self::Cut => "cut",
        }
    }
}

/// What one machine's software expects in the file. Facts here follow the pack rule: a value
/// nobody confirmed on site is marked unconfirmed and shown that way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaserConvention {
    pub id: String,
    pub title: String,
    pub cut: Rgb,
    pub score: Rgb,
    pub engrave: Rgb,
    /// Stroke width that the software treats as a vector line.
    pub hairline_mm: f64,
    pub confirmed: bool,
    pub source: String,
}

impl LaserConvention {
    /// Colour-mapped print-driver convention commonly described for Trotec lasers.
    /// Not confirmed at any Vienna space: the Happylab machine pack lists the software path
    /// and the colour convention as unknown.
    #[must_use]
    pub fn trotec_unconfirmed() -> Self {
        Self {
            id: "trotec-rgb".to_string(),
            title: "Trotec colour mapping (red cut, blue score, black engrave)".to_string(),
            cut: [255, 0, 0],
            score: [0, 0, 255],
            engrave: [0, 0, 0],
            hairline_mm: 0.01,
            confirmed: false,
            source:
                "general Trotec practice; not confirmed on site, check the space's wiki or briefing"
                    .to_string(),
        }
    }

    #[must_use]
    pub const fn colour(&self, op: LaserOp) -> Rgb {
        match op {
            LaserOp::Cut => self.cut,
            LaserOp::Score => self.score,
            LaserOp::Engrave => self.engrave,
        }
    }
}

fn op_from_layer(layer: &str) -> Option<LaserOp> {
    let l = layer.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| l.contains(w));
    if has(&["engrave", "gravur", "gravier", "raster", "fill"]) {
        Some(LaserOp::Engrave)
    } else if has(&["score", "mark", "ritz", "fold", "falz", "kiss"]) {
        Some(LaserOp::Score)
    } else if has(&["cut", "schnitt", "schneid", "outline", "kontur"]) {
        Some(LaserOp::Cut)
    } else {
        None
    }
}

fn op_from_colour(c: Rgb) -> Option<LaserOp> {
    let [r, g, b] = c;
    if r >= 200 && g <= 60 && b <= 60 {
        Some(LaserOp::Cut)
    } else if b >= 200 && r <= 60 && g <= 60 {
        Some(LaserOp::Score)
    } else if r <= 40 && g <= 40 && b <= 40 {
        Some(LaserOp::Engrave)
    } else {
        None
    }
}

/// One path with the operation chosen for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpPath {
    pub op: LaserOp,
    pub path: Path2,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Classified {
    pub paths: Vec<OpPath>,
    /// How the operations were decided, for the report.
    pub rule: String,
    pub warnings: Vec<String>,
}

/// Decide the operation of every path.
///
/// Order of evidence: a layer name that says the operation; a filled closed shape is an
/// engraving; then, only when the drawing uses more than one stroke colour, red is cut, blue
/// is score and black is engrave. A drawing in one colour is all cuts, because a plain black
/// DXF means "cut this", not "engrave this".
#[must_use]
pub fn classify(drawing: &Drawing) -> Classified {
    let mut colours: Vec<Rgb> = drawing.paths.iter().filter_map(|p| p.stroke).collect();
    colours.sort_unstable();
    colours.dedup();
    let by_colour = colours.len() > 1;
    let mut out = Classified {
        rule: if by_colour {
            "layer name, then fill, then stroke colour (red cut, blue score, black engrave)"
        } else {
            "layer name, then fill; one stroke colour only, so every line is a cut"
        }
        .to_string(),
        ..Classified::default()
    };
    let mut unknown_colours: Vec<Rgb> = Vec::new();
    for path in &drawing.paths {
        let op = if let Some(op) = op_from_layer(&path.layer) {
            op
        } else if path.fill.is_some() && path.closed {
            LaserOp::Engrave
        } else if by_colour {
            match path.stroke.map(op_from_colour) {
                Some(Some(op)) => op,
                Some(None) => {
                    if let Some(c) = path.stroke {
                        if !unknown_colours.contains(&c) {
                            unknown_colours.push(c);
                        }
                    }
                    LaserOp::Cut
                }
                None => LaserOp::Cut,
            }
        } else {
            LaserOp::Cut
        };
        // An open path cannot be engraved as an area.
        let op = if op == LaserOp::Engrave && !path.closed {
            LaserOp::Score
        } else {
            op
        };
        out.paths.push(OpPath {
            op,
            path: path.clone(),
        });
    }
    for c in unknown_colours {
        out.warnings.push(format!(
            "Stroke colour #{:02x}{:02x}{:02x} has no operation assigned; treated as cut.",
            c[0], c[1], c[2]
        ));
    }
    out
}

/// How many closed cut paths contain this path's first point: 0 for an outline, 1 for a hole
/// in it, 2 for an island in the hole.
fn nesting_depth(path: &Path2, cuts: &[&Path2]) -> usize {
    let Some(first) = path.points.first() else {
        return 0;
    };
    cuts.iter()
        .filter(|c| !std::ptr::eq(**c, path) && c.contains(*first))
        .count()
}

fn nearest_first(mut group: Vec<OpPath>, head: &mut Pt, travel: &mut f64, out: &mut Vec<OpPath>) {
    while !group.is_empty() {
        let mut best = (0, false, f64::MAX);
        for (i, item) in group.iter().enumerate() {
            let (Some(first), Some(last)) = (item.path.points.first(), item.path.points.last())
            else {
                continue;
            };
            let d = head.dist(*first);
            if d < best.2 {
                best = (i, false, d);
            }
            // An open path may as well be run from its other end.
            if !item.path.closed {
                let d = head.dist(*last);
                if d < best.2 {
                    best = (i, true, d);
                }
            }
        }
        let mut item = group.swap_remove(best.0);
        if best.1 {
            item.path.reverse();
        }
        if best.2 < f64::MAX {
            *travel += best.2;
        }
        // A closed path ends where it starts.
        if let Some(end) = if item.path.closed {
            item.path.points.first()
        } else {
            item.path.points.last()
        } {
            *head = *end;
        }
        out.push(item);
    }
}

/// Put paths in the order they should run and return the travel between them in millimetres.
///
/// Engraving first (the sheet is still whole and flat), then scores, then cuts from the
/// innermost outward, so a part never drops out of the sheet before its holes are cut.
/// Inside each step the nearest path is taken next.
pub fn order(paths: Vec<OpPath>) -> (Vec<OpPath>, f64) {
    let depths: Vec<usize> = {
        let cuts: Vec<&Path2> = paths
            .iter()
            .filter(|p| p.op == LaserOp::Cut && p.path.closed)
            .map(|p| &p.path)
            .collect();
        paths
            .iter()
            .map(|p| {
                if p.op == LaserOp::Cut {
                    nesting_depth(&p.path, &cuts)
                } else {
                    0
                }
            })
            .collect()
    };
    let max_depth = depths.iter().copied().max().unwrap_or(0);
    let mut engrave = Vec::new();
    let mut score = Vec::new();
    let mut cuts: Vec<Vec<OpPath>> = vec![Vec::new(); max_depth + 1];
    for (item, depth) in paths.into_iter().zip(depths) {
        match item.op {
            LaserOp::Engrave => engrave.push(item),
            LaserOp::Score => score.push(item),
            LaserOp::Cut => cuts[depth].push(item),
        }
    }
    let mut out = Vec::new();
    let mut head = Pt::new(0.0, 0.0);
    let mut travel = 0.0;
    nearest_first(engrave, &mut head, &mut travel, &mut out);
    nearest_first(score, &mut head, &mut travel, &mut out);
    for group in cuts.into_iter().rev() {
        nearest_first(group, &mut head, &mut travel, &mut out);
    }
    (out, travel)
}

/// Speeds the estimate is built on. They are assumptions, not machine data: the real numbers
/// come from the material entry in the space's laser software.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EstimateParams {
    pub cut_mm_s: f64,
    pub score_mm_s: f64,
    pub travel_mm_s: f64,
    /// Raster engraving: head speed and distance between lines.
    pub engrave_mm_s: f64,
    pub engrave_line_mm: f64,
    /// Price per minute of laser time, if the space charges by time.
    pub price_per_minute: Option<f64>,
}

impl Default for EstimateParams {
    fn default() -> Self {
        Self {
            cut_mm_s: 15.0,
            score_mm_s: 60.0,
            travel_mm_s: 300.0,
            engrave_mm_s: 500.0,
            engrave_line_mm: 0.1,
            price_per_minute: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaserEstimate {
    pub cut_length_mm: f64,
    pub score_length_mm: f64,
    pub engrave_area_mm2: f64,
    pub travel_mm: f64,
    pub cut_paths: usize,
    pub score_paths: usize,
    pub engrave_shapes: usize,
    pub minutes: f64,
    pub cost: Option<f64>,
    pub assumptions: Vec<String>,
}

/// Rough machine time for ordered paths.
#[must_use]
pub fn estimate(paths: &[OpPath], travel_mm: f64, params: &EstimateParams) -> LaserEstimate {
    let mut e = LaserEstimate {
        cut_length_mm: 0.0,
        score_length_mm: 0.0,
        engrave_area_mm2: 0.0,
        travel_mm,
        cut_paths: 0,
        score_paths: 0,
        engrave_shapes: 0,
        minutes: 0.0,
        cost: None,
        assumptions: Vec::new(),
    };
    let mut engrave_s = 0.0;
    for item in paths {
        match item.op {
            LaserOp::Cut => {
                e.cut_length_mm += item.path.length();
                e.cut_paths += 1;
            }
            LaserOp::Score => {
                e.score_length_mm += item.path.length();
                e.score_paths += 1;
            }
            LaserOp::Engrave => {
                e.engrave_area_mm2 += item.path.area();
                e.engrave_shapes += 1;
                // The head sweeps the whole width of the shape's box for every line.
                if let Some(b) = item.path.bbox() {
                    let lines = b.height() / params.engrave_line_mm.max(0.01);
                    engrave_s += lines * b.width() / params.engrave_mm_s.max(1.0);
                }
            }
        }
    }
    let seconds = e.cut_length_mm / params.cut_mm_s.max(0.1)
        + e.score_length_mm / params.score_mm_s.max(0.1)
        + travel_mm / params.travel_mm_s.max(1.0)
        + engrave_s;
    e.minutes = seconds / 60.0;
    e.cost = params.price_per_minute.map(|p| p * e.minutes);
    e.assumptions = vec![
        format!(
            "Assumed speeds: cut {} mm/s, score {} mm/s, travel {} mm/s, engrave {} mm/s at {} mm line spacing.",
            params.cut_mm_s,
            params.score_mm_s,
            params.travel_mm_s,
            params.engrave_mm_s,
            params.engrave_line_mm
        ),
        "Real speeds come from the material entry in the laser software; thick or dense stock cuts several times slower.".to_string(),
        "Acceleration, focus and loading time are not counted.".to_string(),
    ];
    e
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom2d::{circle_path, rect_path};

    fn stroked(mut p: Path2, c: Rgb) -> Path2 {
        p.stroke = Some(c);
        p
    }

    #[test]
    fn a_one_colour_drawing_is_all_cuts_even_when_black() {
        let d = Drawing {
            paths: vec![
                stroked(rect_path(0.0, 0.0, 10.0, 10.0), [0, 0, 0]),
                stroked(rect_path(20.0, 0.0, 10.0, 10.0), [0, 0, 0]),
            ],
            ..Drawing::default()
        };
        let c = classify(&d);
        assert!(c.paths.iter().all(|p| p.op == LaserOp::Cut));
        assert!(c.rule.contains("one stroke colour"));
    }

    #[test]
    fn colours_layers_and_fills_choose_the_operation() {
        let mut filled = rect_path(0.0, 0.0, 5.0, 5.0);
        filled.fill = Some([0, 0, 0]);
        let mut by_layer = stroked(rect_path(0.0, 0.0, 5.0, 5.0), [255, 0, 0]);
        by_layer.layer = "Gravur".to_string();
        let open_black = stroked(
            Path2::new(vec![Pt::new(0.0, 0.0), Pt::new(9.0, 0.0)], false),
            [0, 0, 0],
        );
        let d = Drawing {
            paths: vec![
                stroked(rect_path(0.0, 0.0, 50.0, 50.0), [255, 0, 0]),
                stroked(rect_path(1.0, 1.0, 5.0, 5.0), [0, 0, 255]),
                filled,
                by_layer,
                open_black,
                stroked(rect_path(9.0, 9.0, 5.0, 5.0), [0, 200, 0]),
            ],
            ..Drawing::default()
        };
        let c = classify(&d);
        let ops: Vec<LaserOp> = c.paths.iter().map(|p| p.op).collect();
        assert_eq!(
            ops,
            vec![
                LaserOp::Cut,
                LaserOp::Score,
                LaserOp::Engrave,
                LaserOp::Engrave,
                // Black means engrave, but a line has no area: it is scored.
                LaserOp::Score,
                LaserOp::Cut,
            ]
        );
        assert_eq!(c.warnings.len(), 1);
        assert!(c.warnings[0].contains("#00c800"));
    }

    #[test]
    fn holes_are_cut_before_the_outline_that_holds_them_and_engraving_comes_first() {
        let cut = |p: Path2| OpPath {
            op: LaserOp::Cut,
            path: p,
        };
        let outline = cut(rect_path(0.0, 0.0, 100.0, 100.0));
        let hole = cut(circle_path(50.0, 50.0, 10.0, 0.05));
        let island = cut(circle_path(50.0, 50.0, 3.0, 0.05));
        let engraving = OpPath {
            op: LaserOp::Engrave,
            path: rect_path(80.0, 80.0, 5.0, 5.0),
        };
        let (ordered, travel) = order(vec![outline.clone(), hole, island, engraving]);
        assert_eq!(ordered[0].op, LaserOp::Engrave);
        let areas: Vec<f64> = ordered[1..].iter().map(|p| p.path.area()).collect();
        assert!(areas[0] < areas[1] && areas[1] < areas[2], "{areas:?}");
        assert_eq!(ordered[3].path, outline.path);
        assert!(travel > 0.0);
    }

    #[test]
    fn nearest_path_is_taken_next_and_open_paths_run_from_the_near_end() {
        let score = |x1: f64, x2: f64| OpPath {
            op: LaserOp::Score,
            path: Path2::new(vec![Pt::new(x1, 0.0), Pt::new(x2, 0.0)], false),
        };
        // Head starts at the origin; the far line is listed first and drawn right to left.
        let (ordered, travel) = order(vec![score(100.0, 60.0), score(0.0, 50.0)]);
        assert_eq!(ordered[0].path.points[0], Pt::new(0.0, 0.0));
        assert_eq!(ordered[1].path.points[0], Pt::new(60.0, 0.0));
        assert!((travel - 10.0).abs() < 1e-9);
    }

    #[test]
    fn estimate_adds_up_lengths_and_says_its_assumptions() {
        let paths = vec![
            OpPath {
                op: LaserOp::Cut,
                path: rect_path(0.0, 0.0, 100.0, 50.0),
            },
            OpPath {
                op: LaserOp::Score,
                path: Path2::new(vec![Pt::new(0.0, 0.0), Pt::new(120.0, 0.0)], false),
            },
        ];
        let params = EstimateParams {
            price_per_minute: Some(1.0),
            ..EstimateParams::default()
        };
        let e = estimate(&paths, 300.0, &params);
        assert!((e.cut_length_mm - 300.0).abs() < 1e-9);
        assert!((e.score_length_mm - 120.0).abs() < 1e-9);
        // 300/15 + 120/60 + 300/300 = 23 s.
        assert!((e.minutes - 23.0 / 60.0).abs() < 1e-9);
        assert_eq!(e.cost, Some(e.minutes));
        assert!(e.assumptions[0].contains("Assumed speeds"));
        assert_eq!(estimate(&paths, 0.0, &EstimateParams::default()).cost, None);
    }
}
