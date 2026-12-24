//! End-to-end tests of the laser workbench (E12): drawing in, sheets and job card out.

use makercraft_core::geom2d::import_file;
use makercraft_core::laser_box::BoxParams;
use makercraft_core::laser_job::{plan_laser_job, LaserJobParams, LaserJobReport};
use makercraft_core::laser_kerf::{record_kerf, KerfMeasurement};
use makercraft_core::{dispatch, Command};
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mc_laserjob_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn write(dir: &Path, name: &str, text: &str) -> String {
    let path = dir.join(name);
    assert!(std::fs::write(&path, text).is_ok());
    path.to_string_lossy().to_string()
}

fn has(report: &LaserJobReport, level: &str, code: &str) -> bool {
    report
        .findings
        .iter()
        .any(|f| f.level == level && f.code == code)
}

/// A 60 x 40 plate drawn as four loose lines, with its bottom edge drawn twice, a 10 mm hole,
/// a blue score line across it, and a text label. No units in the file.
const FAULTY_DXF: &str = "0\nSECTION\n2\nENTITIES\n\
0\nLINE\n8\n0\n62\n1\n10\n0\n20\n0\n11\n60\n21\n0\n\
0\nLINE\n8\n0\n62\n1\n10\n60\n20\n0\n11\n0\n21\n0\n\
0\nLINE\n8\n0\n62\n1\n10\n60\n20\n0\n11\n60\n21\n40\n\
0\nLINE\n8\n0\n62\n1\n10\n60\n20\n40\n11\n0\n21\n40\n\
0\nLINE\n8\n0\n62\n1\n10\n0\n20\n40\n11\n0\n21\n0\n\
0\nCIRCLE\n8\n0\n62\n1\n10\n30\n20\n20\n40\n5\n\
0\nLINE\n8\n0\n62\n5\n10\n5\n20\n5\n11\n55\n21\n5\n\
0\nTEXT\n8\n0\n10\n2\n20\n30\n40\n3\n1\nPART A\n\
0\nENDSEC\n0\nEOF\n";

#[test]
fn a_faulty_drawing_is_repaired_and_every_fault_is_named() {
    let dir = scratch("faults");
    let file = write(&dir, "plate.dxf", FAULTY_DXF);
    let r = plan_laser_job(&LaserJobParams {
        file,
        material: "birch plywood".to_string(),
        thickness_mm: 4.0,
        kerf_mm: Some(0.2),
        ..LaserJobParams::default()
    });
    assert!(r.ok, "{:?}", r.findings);
    assert!(has(&r, "warning", "units_assumed"));
    assert!(has(&r, "warning", "text_not_converted"));
    assert!(has(&r, "repaired", "doubled_lines"));
    assert!(has(&r, "repaired", "loose_segments"));
    assert!(!has(&r, "warning", "open_cut_paths"));
    assert_eq!(r.repair.removed_duplicates, 1);
    assert_eq!(r.parts, 1);
    assert_eq!(r.kerf.source, "given");
    assert_eq!(r.kerf.compensated_parts, 1);
    assert!((r.width_mm - 60.0).abs() < 1e-6 && (r.height_mm - 40.0).abs() < 1e-6);

    let e = r.estimate.as_ref();
    assert!(e.is_some());
    if let Some(e) = e {
        assert_eq!((e.cut_paths, e.score_paths, e.engrave_shapes), (2, 1, 0));
        // Outline grown by 0.1 mm each side, hole shrunk by 0.1 mm in radius.
        let expect = 2.0 * (60.2 + 40.2) + 2.0 * std::f64::consts::PI * 4.9;
        assert!(
            (e.cut_length_mm - expect).abs() < 0.2,
            "{} vs {expect}",
            e.cut_length_mm
        );
        assert!((e.score_length_mm - 50.0).abs() < 1e-6);
    }
    // Nothing is written without confirm.
    assert!(r.sheets.iter().all(|s| s.written_path.is_none()));
    assert!(r.job_card_path.is_none());
    assert!(!dir.join("laser").exists());
    assert!(r.job_card_markdown.contains("UNCONFIRMED"));
    assert!(r.job_card_markdown.contains("doubled line"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn forbidden_material_stops_the_job_and_writes_nothing() {
    let dir = scratch("pvc");
    let file = write(&dir, "plate.dxf", FAULTY_DXF);
    let r = plan_laser_job(&LaserJobParams {
        file,
        material: "PVC".to_string(),
        confirm: true,
        ..LaserJobParams::default()
    });
    assert!(!r.ok);
    assert!(has(&r, "error", "material_forbidden"));
    assert!(r.sheets.iter().all(|s| s.written_path.is_none()));
    assert!(!dir.join("laser").exists());
    assert!(r.job_card_markdown.contains("NOT ready"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_open_outline_is_reported_with_where_the_gap_is() {
    let dir = scratch("open");
    // Three sides of a square; the gap is 1 mm short of closing.
    let dxf = "0\nSECTION\n2\nENTITIES\n\
0\nLWPOLYLINE\n8\n0\n90\n4\n70\n0\n10\n0\n20\n0\n10\n30\n20\n0\n10\n30\n20\n30\n10\n1\n20\n30\n\
0\nENDSEC\n0\nEOF\n";
    let file = write(&dir, "open.dxf", dxf);
    let r = plan_laser_job(&LaserJobParams {
        file,
        material: "acrylic".to_string(),
        ..LaserJobParams::default()
    });
    assert!(has(&r, "warning", "open_cut_paths"), "{:?}", r.findings);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The acceptance case of E12: a finger-joint box, kerf from the project's own measurement,
/// two copies nested on a sheet, written and read back.
#[test]
fn a_box_is_generated_nested_compensated_with_measured_kerf_and_written() {
    let dir = scratch("box");
    let out = dir.to_string_lossy().to_string();
    let made = dispatch(Command::LaserBox {
        params: BoxParams::default(),
        out_dir: out.clone(),
        confirm: true,
    });
    let box_file = made["written_path"].as_str().unwrap_or("").to_string();
    assert!(!box_file.is_empty(), "{made}");

    let recorded = record_kerf(
        &dir,
        &KerfMeasurement {
            machine: "Speedy 400".to_string(),
            material: "birch plywood".to_string(),
            thickness_mm: 4.0,
            measured_square_mm: Some(19.82),
            slot: Some(4),
            ..KerfMeasurement::default()
        },
    );
    assert!(recorded.is_ok(), "{recorded:?}");

    let params = LaserJobParams {
        file: box_file,
        material: "birch plywood".to_string(),
        thickness_mm: 4.0,
        machine: "Speedy 400".to_string(),
        sheet_w_mm: 600.0,
        sheet_h_mm: 300.0,
        copies: 2,
        project_dir: out.clone(),
        out_dir: dir.join("out").to_string_lossy().to_string(),
        price_per_minute: Some(0.5),
        confirm: true,
        ..LaserJobParams::default()
    };
    let r = plan_laser_job(&params);
    assert!(r.ok, "{:?}", r.findings);
    assert_eq!(r.kerf.source, "measured");
    assert!(r.kerf.kerf_mm.is_some_and(|k| (k - 0.18).abs() < 1e-9));
    assert_eq!((r.parts, r.copies, r.unplaced_parts), (5, 2, 0));
    assert_eq!(r.kerf.compensated_parts, 5);
    assert_eq!(r.sheets.iter().map(|s| s.parts).sum::<usize>(), 10);
    assert!(
        r.utilisation.is_some_and(|u| u > 0.2 && u < 1.0),
        "{:?}",
        r.utilisation
    );
    assert!(r
        .estimate
        .as_ref()
        .is_some_and(|e| e.cost.is_some() && e.minutes > 0.0));

    // Every sheet reads back as closed red hairline outlines inside the margin.
    let mut outlines = 0;
    for sheet in &r.sheets {
        let path = sheet.written_path.as_deref().unwrap_or("");
        let text = std::fs::read_to_string(path).unwrap_or_default();
        assert!(text.contains("stroke-width=\"0.010\""), "{path}");
        let back = import_file(Path::new(path));
        assert!(back.is_ok(), "{back:?}");
        let back = back.unwrap_or_default();
        assert!(back.units_known);
        assert!(back
            .paths
            .iter()
            .all(|p| p.closed && p.stroke == Some([255, 0, 0])));
        let b = back.bbox();
        assert!(b.is_some_and(|b| b.min_x >= 5.0 - 1e-3
            && b.min_y >= 5.0 - 1e-3
            && b.max_x <= 595.0 + 1e-3
            && b.max_y <= 295.0 + 1e-3));
        outlines += back.paths.len();
    }
    assert_eq!(outlines, 10);
    let card = r.job_card_path.as_deref().unwrap_or("");
    let card_text = std::fs::read_to_string(card).unwrap_or_default();
    assert!(card_text.contains("measured"));
    assert!(card_text.contains("Speedy 400"));

    // The same job as DXF.
    let as_dxf = plan_laser_job(&LaserJobParams {
        format: "dxf".to_string(),
        ..params
    });
    assert!(as_dxf.ok);
    let first = as_dxf.sheets[0].written_path.as_deref().unwrap_or("");
    assert!(first.ends_with(".dxf"));
    let back = import_file(Path::new(first)).unwrap_or_default();
    assert!(back.units_known && back.paths.iter().all(|p| p.layer == "cut"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_part_larger_than_the_sheet_is_an_error_and_copies_need_a_sheet() {
    let dir = scratch("big");
    let file = write(&dir, "plate.dxf", FAULTY_DXF);
    let base = LaserJobParams {
        file,
        material: "mdf".to_string(),
        ..LaserJobParams::default()
    };
    let small = plan_laser_job(&LaserJobParams {
        sheet_w_mm: 50.0,
        sheet_h_mm: 30.0,
        ..base.clone()
    });
    assert!(
        has(&small, "error", "larger_than_sheet"),
        "{:?}",
        small.findings
    );
    let copies = plan_laser_job(&LaserJobParams { copies: 3, ..base });
    assert!(has(&copies, "error", "copies_need_sheet"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_missing_file_is_an_error_not_a_panic() {
    let r = plan_laser_job(&LaserJobParams {
        file: "no/such/file.dxf".to_string(),
        material: "mdf".to_string(),
        ..LaserJobParams::default()
    });
    assert!(!r.ok && has(&r, "error", "import_failed"));
}
