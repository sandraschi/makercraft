//! Command helpers for the laser workbench: box generator, kerf coupon and kerf journal as
//! JSON, with the files written only on `confirm`.

use crate::geom2d::export::{self, Styled};
use crate::geom2d::{Drawing, Path2};
use crate::laser_box::{box_drawing, finger_box, BoxParams};
use crate::laser_kerf::{kerf_coupon, read_kerf_journal, record_kerf, KerfMeasurement};
use crate::laser_ops::{LaserConvention, LaserOp};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn op_of(path: &Path2) -> LaserOp {
    if path.layer.eq_ignore_ascii_case("score") {
        LaserOp::Score
    } else {
        LaserOp::Cut
    }
}

/// Write a drawing as an SVG in the unconfirmed default convention, moved to a 5 mm margin.
fn write_svg(drawing: &Drawing, out: &Path) -> Result<String, String> {
    let convention = LaserConvention::trotec_unconfirmed();
    let margin = 5.0;
    let b = drawing.bbox().ok_or("nothing to write")?;
    let mut moved = drawing.clone();
    moved.translate(margin - b.min_x, margin - b.min_y);
    let styled: Vec<Styled> = moved
        .paths
        .iter()
        .map(|p| {
            let op = op_of(p);
            Styled {
                path: p.clone(),
                colour: convention.colour(op),
                layer: op.name().to_string(),
                filled: false,
            }
        })
        .collect();
    let text = export::svg(
        b.width() + 2.0 * margin,
        b.height() + 2.0 * margin,
        &styled,
        convention.hairline_mm,
    );
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(out, text).map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(out.to_string_lossy().replace('\\', "/"))
}

fn target(out_dir: &str, name: &str) -> Result<PathBuf, String> {
    if out_dir.trim().is_empty() {
        return Err("out_dir is required to write the file".to_string());
    }
    Ok(Path::new(out_dir).join(name))
}

/// Finger-joint box panels. Written as `box_<w>x<d>x<h>.svg` in `out_dir` on confirm.
#[must_use]
pub fn box_json(params: &BoxParams, out_dir: &str, confirm: bool) -> Value {
    let report = match finger_box(params) {
        Ok(r) => r,
        Err(e) => return json!({"ok": false, "errors": [e]}),
    };
    let drawing = box_drawing(&report, 5.0);
    let mut written: Option<String> = None;
    if confirm {
        let name = format!(
            "box_{:.0}x{:.0}x{:.0}.svg",
            params.width_mm, params.depth_mm, params.height_mm
        );
        match target(out_dir, &name).and_then(|p| write_svg(&drawing, &p)) {
            Ok(p) => written = Some(p),
            Err(e) => return json!({"ok": false, "errors": [e]}),
        }
    }
    let panels: Vec<Value> = report
        .panels
        .iter()
        .map(|p| {
            json!({
                "name": p.name,
                "width_mm": p.width_mm,
                "height_mm": p.height_mm,
                "points": p.outline.points.len(),
                "cut_length_mm": p.outline.length(),
            })
        })
        .collect();
    json!({
        "ok": true,
        "params": report.params,
        "panels": panels,
        "fingers": {"width": report.fingers_w, "depth": report.fingers_d, "height": report.fingers_h},
        "inner_mm": [report.inner_width_mm, report.inner_depth_mm, report.inner_height_mm],
        "cut_length_mm": drawing.length(),
        "note": "Panels are at nominal size. Run laser_job on the written file to compensate kerf and nest it.",
        "written_path": written,
    })
}

/// Kerf and fit coupon. Written as `kerf_coupon_<t>mm.svg` in `out_dir` on confirm.
#[must_use]
pub fn coupon_json(thickness_mm: f64, out_dir: &str, confirm: bool) -> Value {
    let coupon = match kerf_coupon(thickness_mm) {
        Ok(c) => c,
        Err(e) => return json!({"ok": false, "errors": [e]}),
    };
    let mut written: Option<String> = None;
    if confirm {
        let name = format!("kerf_coupon_{thickness_mm}mm.svg");
        match target(out_dir, &name).and_then(|p| write_svg(&coupon.drawing, &p)) {
            Ok(p) => written = Some(p),
            Err(e) => return json!({"ok": false, "errors": [e]}),
        }
    }
    json!({
        "ok": true,
        "thickness_mm": coupon.thickness_mm,
        "width_mm": coupon.width_mm,
        "height_mm": coupon.height_mm,
        "slots": coupon.slots,
        "instructions": coupon.instructions,
        "written_path": written,
    })
}

/// Record a kerf measurement in the project's journal; without `confirm` it only shows what
/// would be recorded.
#[must_use]
pub fn kerf_record_json(project_dir: &str, m: &KerfMeasurement, confirm: bool) -> Value {
    if !confirm {
        let kerf = m.kerf_mm.or_else(|| {
            m.measured_square_mm
                .map(|s| crate::laser_kerf::SQUARE_MM - s)
        });
        return json!({
            "ok": kerf.is_some(),
            "preview": true,
            "kerf_mm": kerf,
            "material": m.material,
            "thickness_mm": m.thickness_mm,
            "note": "Pass confirm=true to append this to journal/laser_kerf.jsonl.",
        });
    }
    match record_kerf(Path::new(project_dir), m) {
        Ok(r) => json!({"ok": true, "recorded": r}),
        Err(e) => json!({"ok": false, "errors": [e]}),
    }
}

/// Every kerf measurement of a project, oldest first.
#[must_use]
pub fn kerf_list_json(project_dir: &str) -> Value {
    let records = read_kerf_journal(Path::new(project_dir));
    json!({"ok": true, "count": records.len(), "records": records})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mc_ltools_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn box_is_previewed_without_a_file_and_written_on_confirm() {
        let dir = scratch("box");
        let out = dir.to_string_lossy().to_string();
        let preview = box_json(&BoxParams::default(), &out, false);
        assert_eq!(preview["ok"], true);
        assert!(preview["written_path"].is_null());
        assert_eq!(std::fs::read_dir(&dir).map(Iterator::count).unwrap_or(9), 0);

        let done = box_json(&BoxParams::default(), &out, true);
        let path = done["written_path"].as_str().unwrap_or("");
        assert!(path.ends_with("box_100x80x60.svg"), "{done}");
        // The written file reads back as five closed outlines.
        let back = crate::geom2d::import_file(Path::new(path));
        assert!(back.is_ok_and(|d| d.paths.len() == 5 && d.paths.iter().all(|p| p.closed)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn coupon_file_holds_comb_square_and_score_mark() {
        let dir = scratch("coupon");
        let done = coupon_json(3.0, &dir.to_string_lossy(), true);
        assert_eq!(done["ok"], true, "{done}");
        let path = done["written_path"].as_str().unwrap_or("");
        let back = crate::geom2d::import_file(Path::new(path)).unwrap_or_default();
        assert_eq!(back.paths.len(), 3);
        assert_eq!(
            back.paths
                .iter()
                .filter(|p| p.stroke == Some([0, 0, 255]))
                .count(),
            1
        );
        assert_eq!(coupon_json(3.0, "", true)["ok"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn kerf_is_only_recorded_on_confirm() {
        let dir = scratch("kerf");
        let project = dir.to_string_lossy().to_string();
        let m = KerfMeasurement {
            material: "Birch plywood".to_string(),
            thickness_mm: 4.0,
            measured_square_mm: Some(19.85),
            ..KerfMeasurement::default()
        };
        let preview = kerf_record_json(&project, &m, false);
        assert_eq!(preview["preview"], true);
        assert_eq!(kerf_list_json(&project)["count"], 0);
        assert_eq!(kerf_record_json(&project, &m, true)["ok"], true);
        assert_eq!(kerf_list_json(&project)["count"], 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
