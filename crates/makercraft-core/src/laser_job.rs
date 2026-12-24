//! The laser job (E12): from a drawing to sheets ready for the machine.
//!
//! Import, repair, operations, kerf compensation, nesting, cut order, estimate, export and
//! job card in one pass. Nothing is written unless `confirm` is set; the report says what a
//! person has to look at first.

use crate::geom2d::clean::{clean, CleanReport, JOIN_TOL_MM};
use crate::geom2d::export::{self, Styled};
use crate::geom2d::nest::{nest, NestOptions};
use crate::geom2d::offset::{group_parts, offset_part, Corner, Part};
use crate::geom2d::{import_file, split_page, BBox, Drawing, Path2, FLATTEN_TOL_MM};
use crate::laser::{check_laser_material, MaterialCheckReport, MaterialSafety};
use crate::laser_kerf::latest_kerf;
use crate::laser_ops::{
    classify, estimate, order, EstimateParams, LaserConvention, LaserEstimate, LaserOp, OpPath,
};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LaserJobParams {
    /// DXF, SVG or PDF drawing; `plan.pdf#page=2` picks a page.
    pub file: String,
    pub material: String,
    pub thickness_mm: f64,
    /// Machine name, for the kerf journal and the job card.
    pub machine: String,
    /// Sheet size; zero keeps the drawing's own layout and only checks nothing.
    pub sheet_w_mm: f64,
    pub sheet_h_mm: f64,
    pub margin_mm: f64,
    pub gap_mm: f64,
    pub copies: usize,
    /// Parts may be turned in steps of 90 degrees when nesting.
    pub rotate: bool,
    /// Kerf to compensate; otherwise the newest measurement in the project, otherwise none.
    pub kerf_mm: Option<f64>,
    /// Grow cut parts by half the kerf so they come out at drawn size.
    pub compensate: bool,
    /// Project folder holding the kerf journal.
    pub project_dir: String,
    pub cut_mm_s: Option<f64>,
    pub price_per_minute: Option<f64>,
    /// "svg" or "dxf".
    pub format: String,
    /// Folder for the output; default is a `laser` folder next to the drawing.
    pub out_dir: String,
    pub confirm: bool,
}

impl Default for LaserJobParams {
    fn default() -> Self {
        Self {
            file: String::new(),
            material: String::new(),
            thickness_mm: 3.0,
            machine: String::new(),
            sheet_w_mm: 0.0,
            sheet_h_mm: 0.0,
            margin_mm: 5.0,
            gap_mm: 2.0,
            copies: 1,
            rotate: true,
            kerf_mm: None,
            compensate: true,
            project_dir: String::new(),
            cut_mm_s: None,
            price_per_minute: None,
            format: "svg".to_string(),
            out_dir: String::new(),
            confirm: false,
        }
    }
}

/// One thing the job found. `level` is "error" (the job is not written), "warning" (look
/// before cutting), "repaired" (fixed here) or "info".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub level: String,
    pub code: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KerfUsed {
    pub kerf_mm: Option<f64>,
    /// "given", "measured", "typical" or "none".
    pub source: String,
    pub detail: String,
    pub compensated_parts: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SheetReport {
    pub number: usize,
    pub width_mm: f64,
    pub height_mm: f64,
    pub parts: usize,
    pub cut_paths: usize,
    pub score_paths: usize,
    pub engrave_shapes: usize,
    pub minutes: f64,
    pub written_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaserJobReport {
    pub ok: bool,
    pub file: String,
    pub material: MaterialCheckReport,
    pub thickness_mm: f64,
    pub machine: String,
    pub findings: Vec<Finding>,
    pub paths_in_file: usize,
    pub width_mm: f64,
    pub height_mm: f64,
    pub repair: CleanReport,
    pub operation_rule: String,
    pub convention: LaserConvention,
    pub kerf: KerfUsed,
    pub parts: usize,
    pub copies: usize,
    pub unplaced_parts: usize,
    pub nest_method: String,
    /// Share of the sheet area covered by parts, 0 to 1.
    pub utilisation: Option<f64>,
    pub sheets: Vec<SheetReport>,
    pub estimate: Option<LaserEstimate>,
    pub job_card_markdown: String,
    pub job_card_path: Option<String>,
}

impl LaserJobReport {
    fn add(&mut self, level: &str, code: &str, text: String) {
        if level == "error" {
            self.ok = false;
        }
        self.findings.push(Finding {
            level: level.to_string(),
            code: code.to_string(),
            text,
        });
    }
}

/// A rigid group: one part's cut outline and holes plus the scores and engravings on it.
type Group = Vec<OpPath>;

fn bbox_of(paths: &[OpPath]) -> Option<BBox> {
    let mut out: Option<BBox> = None;
    for b in paths.iter().filter_map(|p| p.path.bbox()) {
        out = Some(out.map_or(b, |o| o.union(&b)));
    }
    out
}

/// Sort classified paths into rigid groups and compensate the kerf of each part.
fn build_groups(
    paths: Vec<OpPath>,
    half_kerf: f64,
    report: &mut LaserJobReport,
) -> (Vec<Group>, f64) {
    let (cuts, others): (Vec<OpPath>, Vec<OpPath>) =
        paths.into_iter().partition(|p| p.op == LaserOp::Cut);
    let cut_paths: Vec<Path2> = cuts.into_iter().map(|p| p.path).collect();
    let (parts, open_cuts) = group_parts(&cut_paths);
    let mut material_area = 0.0;
    let mut groups: Vec<(Option<Part>, Group)> = Vec::new();
    let mut failed = 0;
    for part in parts {
        material_area += part.area();
        let mut outlines = vec![part.outer.clone()];
        outlines.extend(part.holes.iter().cloned());
        if half_kerf > 0.0 {
            match offset_part(&part, half_kerf, Corner::Sharp, FLATTEN_TOL_MM / 5.0) {
                Ok(grown) if !grown.is_empty() => {
                    outlines = grown;
                    report.kerf.compensated_parts += 1;
                }
                _ => failed += 1,
            }
        }
        let group = outlines
            .into_iter()
            .map(|path| OpPath {
                op: LaserOp::Cut,
                path,
            })
            .collect();
        groups.push((Some(part), group));
    }
    if failed > 0 {
        report.add(
            "warning",
            "kerf_not_compensated",
            format!("{failed} part(s) could not be kerf-compensated and are cut as drawn."),
        );
    }
    // Scores, engravings and open cuts ride on the smallest part they lie in.
    let mut loose: Group = Vec::new();
    let riders = others
        .into_iter()
        .chain(open_cuts.into_iter().map(|path| OpPath {
            op: LaserOp::Cut,
            path,
        }));
    for rider in riders {
        let home = rider.path.points.first().and_then(|probe| {
            groups
                .iter()
                .enumerate()
                .filter(|(_, (part, _))| part.as_ref().is_some_and(|p| p.outer.contains(*probe)))
                .min_by(|a, b| {
                    let area =
                        |g: &(Option<Part>, Group)| g.0.as_ref().map_or(0.0, |p| p.outer.area());
                    area(a.1)
                        .partial_cmp(&area(b.1))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
        });
        match home {
            Some(i) => groups[i].1.push(rider),
            None => loose.push(rider),
        }
    }
    let mut out: Vec<Group> = groups.into_iter().map(|(_, g)| g).collect();
    if !loose.is_empty() {
        out.push(loose);
    }
    (out, material_area)
}

fn choose_kerf(p: &LaserJobParams, material: &MaterialCheckReport) -> KerfUsed {
    if let Some(k) = p.kerf_mm {
        return KerfUsed {
            kerf_mm: Some(k),
            source: "given".to_string(),
            detail: "kerf given for this job".to_string(),
            compensated_parts: 0,
        };
    }
    if !p.project_dir.is_empty() {
        if let Some(r) = latest_kerf(
            Path::new(&p.project_dir),
            &p.machine,
            &p.material,
            p.thickness_mm,
        ) {
            return KerfUsed {
                kerf_mm: Some(r.kerf_mm),
                source: "measured".to_string(),
                detail: format!(
                    "measured {} on {}",
                    r.recorded_at,
                    if r.machine.is_empty() {
                        "an unnamed machine"
                    } else {
                        &r.machine
                    }
                ),
                compensated_parts: 0,
            };
        }
    }
    match material.typical_kerf_mm {
        Some(k) => KerfUsed {
            kerf_mm: Some(k),
            source: "typical".to_string(),
            detail: "typical value for the material, not measured on this machine".to_string(),
            compensated_parts: 0,
        },
        None => KerfUsed {
            source: "none".to_string(),
            detail: "no kerf known for this material".to_string(),
            ..KerfUsed::default()
        },
    }
}

fn import_findings(drawing: &Drawing, report: &mut LaserJobReport) {
    if !drawing.units_known {
        report.add(
            "warning",
            "units_assumed",
            "The file does not state its units; millimetres were assumed. Check the size below against the real part.".to_string(),
        );
    }
    if drawing.text_elements > 0 {
        report.add(
            "warning",
            "text_not_converted",
            format!(
                "{} text element(s) are live text and will not be cut or engraved. Convert text to paths in the drawing program.",
                drawing.text_elements
            ),
        );
    }
    if !drawing.skipped.is_empty() {
        report.add(
            "warning",
            "entities_skipped",
            format!("Not turned into paths: {}.", drawing.skipped.join(", ")),
        );
    }
    for note in &drawing.notes {
        report.add("info", "import_note", note.clone());
    }
}

fn repair_findings(repair: &CleanReport, report: &mut LaserJobReport) {
    if repair.removed_duplicates > 0 {
        report.add(
            "repaired",
            "doubled_lines",
            format!(
                "{} doubled line(s) removed; they would have been cut twice.",
                repair.removed_duplicates
            ),
        );
    }
    if repair.joined > 0 || repair.closed > 0 {
        report.add(
            "repaired",
            "loose_segments",
            format!(
                "{} loose segment(s) joined, {} outline(s) closed.",
                repair.joined, repair.closed
            ),
        );
    }
    if repair.removed_zero_length > 0 {
        report.add(
            "repaired",
            "zero_length",
            format!(
                "{} zero-length stub(s) removed.",
                repair.removed_zero_length
            ),
        );
    }
}

/// Plan a laser job and, with `confirm`, write the sheets and the job card.
#[must_use]
pub fn plan_laser_job(p: &LaserJobParams) -> LaserJobReport {
    let material = check_laser_material(&p.material);
    let mut report = LaserJobReport {
        ok: true,
        file: p.file.clone(),
        material: material.clone(),
        thickness_mm: p.thickness_mm,
        machine: p.machine.clone(),
        findings: Vec::new(),
        paths_in_file: 0,
        width_mm: 0.0,
        height_mm: 0.0,
        repair: CleanReport::default(),
        operation_rule: String::new(),
        convention: LaserConvention::trotec_unconfirmed(),
        kerf: KerfUsed::default(),
        parts: 0,
        copies: p.copies.max(1),
        unplaced_parts: 0,
        nest_method: String::new(),
        utilisation: None,
        sheets: Vec::new(),
        estimate: None,
        job_card_markdown: String::new(),
        job_card_path: None,
    };
    match material.safety {
        MaterialSafety::Forbidden => report.add(
            "error",
            "material_forbidden",
            format!(
                "{} must not be laser cut: {}",
                material.canonical_name, material.reason
            ),
        ),
        MaterialSafety::Unknown => report.add(
            "warning",
            "material_unknown",
            format!(
                "Material '{}' is not in the list; ask the space before cutting it.",
                p.material
            ),
        ),
        MaterialSafety::Allowed => {}
    }
    let mut drawing = match import_file(Path::new(&p.file)) {
        Ok(d) => d,
        Err(e) => {
            report.add("error", "import_failed", e);
            return report;
        }
    };
    report.paths_in_file = drawing.paths.len();
    import_findings(&drawing, &mut report);
    report.repair = clean(&mut drawing, JOIN_TOL_MM);
    let repair = report.repair.clone();
    repair_findings(&repair, &mut report);
    if drawing.paths.is_empty() {
        report.add(
            "error",
            "nothing_to_cut",
            "The drawing has no paths.".to_string(),
        );
        return report;
    }
    if let Some(b) = drawing.bbox() {
        report.width_mm = b.width();
        report.height_mm = b.height();
    }

    let classified = classify(&drawing);
    report.operation_rule.clone_from(&classified.rule);
    for w in &classified.warnings {
        report.add("warning", "colour_unassigned", w.clone());
    }
    let open_cuts = classified
        .paths
        .iter()
        .filter(|c| c.op == LaserOp::Cut && !c.path.closed)
        .count();
    if open_cuts > 0 {
        let first = repair.open_ends.first().map_or(String::new(), |e| {
            format!(
                " First gap: {:.2} mm near x {:.1}, y {:.1}.",
                e.gap_mm, e.x, e.y
            )
        });
        report.add(
            "warning",
            "open_cut_paths",
            format!("{open_cuts} cut path(s) are not closed, so no part drops out there.{first}"),
        );
    }

    report.kerf = choose_kerf(p, &material);
    let half_kerf = if p.compensate {
        report.kerf.kerf_mm.map_or(0.0, |k| k / 2.0)
    } else {
        0.0
    };
    if p.compensate && report.kerf.source == "typical" {
        report.add(
            "warning",
            "kerf_typical",
            "Kerf is a typical value. Cut the kerf coupon and record the measurement for parts that must fit.".to_string(),
        );
    }
    let (groups, material_area) = build_groups(classified.paths, half_kerf, &mut report);
    report.parts = groups.len();

    let layouts = layout(p, &groups, material_area, &mut report);
    finish(p, layouts, &mut report);
    report
}

/// A sheet's size and the paths on it.
type Layout = (f64, f64, usize, Vec<OpPath>);

fn layout(
    p: &LaserJobParams,
    groups: &[Group],
    material_area: f64,
    report: &mut LaserJobReport,
) -> Vec<Layout> {
    let copies = p.copies.max(1);
    let has_sheet = p.sheet_w_mm > 0.0 && p.sheet_h_mm > 0.0;
    if !has_sheet {
        if copies > 1 {
            report.add(
                "error",
                "copies_need_sheet",
                "Give the sheet size to lay out more than one copy.".to_string(),
            );
            return Vec::new();
        }
        // Keep the drawing's own layout on a page that just holds it.
        let mut all: Vec<OpPath> = groups.iter().flatten().cloned().collect();
        let Some(b) = bbox_of(&all) else {
            return Vec::new();
        };
        for item in &mut all {
            item.path
                .translate(p.margin_mm - b.min_x, p.margin_mm - b.min_y);
        }
        report.nest_method = "as drawn".to_string();
        return vec![(
            b.width() + 2.0 * p.margin_mm,
            b.height() + 2.0 * p.margin_mm,
            groups.len(),
            all,
        )];
    }
    let mut many: Vec<&Group> = Vec::new();
    for _ in 0..copies {
        many.extend(groups.iter());
    }
    let shapes: Vec<Vec<Path2>> = many
        .iter()
        .map(|g| g.iter().map(|o| o.path.clone()).collect())
        .collect();
    let options = NestOptions {
        sheet_w_mm: p.sheet_w_mm,
        sheet_h_mm: p.sheet_h_mm,
        margin_mm: p.margin_mm,
        gap_mm: p.gap_mm,
        rotate: p.rotate,
        max_sheets: 50,
    };
    let nested = match nest(&shapes, &options) {
        Ok(n) => n,
        Err(e) => {
            report.add("error", "nesting_failed", e);
            return Vec::new();
        }
    };
    report.nest_method.clone_from(&nested.method);
    report.unplaced_parts = nested.unplaced.len();
    if !nested.unplaced.is_empty() {
        report.add(
            "error",
            "larger_than_sheet",
            format!(
                "{} part(s) do not fit a {} x {} mm sheet with a {} mm margin.",
                nested.unplaced.len(),
                p.sheet_w_mm,
                p.sheet_h_mm,
                p.margin_mm
            ),
        );
    }
    if !nested.sheets.is_empty() {
        let sheet_area = p.sheet_w_mm * p.sheet_h_mm * nested.sheets.len() as f64;
        let placed = (shapes.len() - nested.unplaced.len()) as f64 / shapes.len().max(1) as f64;
        report.utilisation = Some(material_area * copies as f64 * placed / sheet_area);
    }
    nested
        .sheets
        .into_iter()
        .map(|sheet| {
            let parts = sheet.len();
            let paths = sheet
                .into_iter()
                .flat_map(|placed| {
                    let ops: Vec<LaserOp> = many[placed.index].iter().map(|o| o.op).collect();
                    placed
                        .paths
                        .into_iter()
                        .zip(ops)
                        .map(|(path, op)| OpPath { op, path })
                })
                .collect();
            (p.sheet_w_mm, p.sheet_h_mm, parts, paths)
        })
        .collect()
}

fn out_dir(p: &LaserJobParams) -> PathBuf {
    if p.out_dir.is_empty() {
        Path::new(&p.file)
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("laser")
    } else {
        PathBuf::from(&p.out_dir)
    }
}

/// Order each sheet, add up the estimate, render the job card and write the files.
fn finish(p: &LaserJobParams, layouts: Vec<Layout>, report: &mut LaserJobReport) {
    let dxf = p.format.eq_ignore_ascii_case("dxf");
    if !dxf && !p.format.eq_ignore_ascii_case("svg") && !p.format.is_empty() {
        report.add(
            "error",
            "format_unknown",
            format!("Output format '{}' is not svg or dxf.", p.format),
        );
    }
    let mut params = EstimateParams {
        price_per_minute: p.price_per_minute,
        ..EstimateParams::default()
    };
    if let Some(speed) = p.cut_mm_s.filter(|s| *s > 0.0) {
        params.cut_mm_s = speed;
    }
    let (source, page) = split_page(Path::new(&p.file));
    let mut stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("job")
        .to_string();
    if page > 1 {
        let _ = write!(stem, "_p{page}");
    }
    let dir = out_dir(p);
    let write = p.confirm && report.ok;
    if write {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            report.add("error", "write_failed", format!("{}: {e}", dir.display()));
        }
    }
    let write = write && report.ok;

    let mut all_ordered: Vec<OpPath> = Vec::new();
    let mut travel_total = 0.0;
    for (i, (w, h, parts, paths)) in layouts.into_iter().enumerate() {
        let (ordered, travel) = order(paths);
        let e = estimate(&ordered, travel, &params);
        let mut sheet = SheetReport {
            number: i + 1,
            width_mm: w,
            height_mm: h,
            parts,
            cut_paths: e.cut_paths,
            score_paths: e.score_paths,
            engrave_shapes: e.engrave_shapes,
            minutes: e.minutes,
            written_path: None,
        };
        if write {
            let styled: Vec<Styled> = ordered
                .iter()
                .map(|o| Styled {
                    path: o.path.clone(),
                    colour: report.convention.colour(o.op),
                    layer: o.op.name().to_string(),
                    filled: o.op == LaserOp::Engrave,
                })
                .collect();
            let (text, ext) = if dxf {
                (export::dxf(w, h, &styled), "dxf")
            } else {
                (
                    export::svg(w, h, &styled, report.convention.hairline_mm),
                    "svg",
                )
            };
            let path = dir.join(format!("{stem}_sheet{}.{ext}", i + 1));
            match std::fs::write(&path, text) {
                Ok(()) => sheet.written_path = Some(path.to_string_lossy().replace('\\', "/")),
                Err(e) => report.add("error", "write_failed", format!("{}: {e}", path.display())),
            }
        }
        report.sheets.push(sheet);
        travel_total += travel;
        all_ordered.extend(ordered);
    }
    if !all_ordered.is_empty() {
        report.estimate = Some(estimate(&all_ordered, travel_total, &params));
    }
    report.job_card_markdown = crate::laser_card::render(report);
    if write && report.ok {
        let path = dir.join(format!("{stem}_job_card.md"));
        match std::fs::write(&path, &report.job_card_markdown) {
            Ok(()) => report.job_card_path = Some(path.to_string_lossy().replace('\\', "/")),
            Err(e) => report.add("error", "write_failed", format!("{}: {e}", path.display())),
        }
    }
}

#[must_use]
pub fn laser_job_json(params: &LaserJobParams) -> serde_json::Value {
    serde_json::to_value(plan_laser_job(params))
        .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
}
