//! End-to-end tests of 2.5D milling (E5): drawing in, linted G-code out.

use makercraft_core::cam_mill::{mill_file, MillParams, MillReport};
use makercraft_core::{dispatch, Command};
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mc_cammill_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn write(dir: &Path, name: &str, text: &str) -> String {
    let path = dir.join(name);
    assert!(std::fs::write(&path, text).is_ok());
    path.to_string_lossy().to_string()
}

fn rect(layer: &str, x: f64, y: f64, w: f64, h: f64) -> String {
    format!(
        "0\nLWPOLYLINE\n8\n{layer}\n90\n4\n70\n1\n10\n{x}\n20\n{y}\n10\n{}\n20\n{y}\n10\n{}\n20\n{}\n10\n{x}\n20\n{}\n",
        x + w,
        x + w,
        y + h,
        y + h
    )
}

fn circle(x: f64, y: f64, r: f64) -> String {
    format!("0\nCIRCLE\n8\n0\n10\n{x}\n20\n{y}\n40\n{r}\n")
}

fn dxf(entities: &str) -> String {
    format!("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n")
}

fn run(params: &MillParams) -> MillReport {
    let r = mill_file(params);
    assert!(r.is_ok(), "{r:?}");
    r.unwrap_or_default()
}

/// Largest and smallest X and Y the program moves to while the spindle runs (the return to
/// the origin after M5 is left out).
fn extent(gcode: &str) -> (f64, f64, f64, f64) {
    let mut e = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let cutting = gcode.split("M5").next().unwrap_or(gcode);
    for line in cutting
        .lines()
        .filter(|l| l.starts_with("G0 X") || l.starts_with("G1 X"))
    {
        for word in line.split_whitespace() {
            if let Some(v) = word.strip_prefix('X').and_then(|v| v.parse::<f64>().ok()) {
                e.0 = e.0.min(v);
                e.2 = e.2.max(v);
            }
            if let Some(v) = word.strip_prefix('Y').and_then(|v| v.parse::<f64>().ok()) {
                e.1 = e.1.min(v);
                e.3 = e.3.max(v);
            }
        }
    }
    e
}

/// A 120 x 80 plate with a 20 mm hole, a 6 mm hole and a 3 mm hole, milled with a 6 mm tool.
#[test]
fn plate_is_profiled_outside_its_holes_inside_drilled_or_left_out() {
    let dir = scratch("plate");
    let file = write(
        &dir,
        "plate.dxf",
        &dxf(&format!(
            "{}{}{}{}",
            rect("0", 0.0, 0.0, 120.0, 80.0),
            circle(40.0, 40.0, 10.0),
            circle(90.0, 40.0, 3.0),
            circle(90.0, 60.0, 1.5)
        )),
    );
    let r = run(&MillParams {
        file,
        depth_mm: 6.0,
        ..MillParams::default()
    });
    assert!(r.ok, "{:?}", r.lint_errors);
    assert_eq!(
        (
            r.outside_profiles,
            r.inside_profiles,
            r.drilled_holes,
            r.pockets
        ),
        (1, 1, 1, 0)
    );
    assert_eq!(r.skipped.len(), 1);
    assert!(r.skipped[0].contains("smaller than the 6.00 mm tool"));
    assert_eq!(r.tabs, 4);
    // Suggested values for plywood with the 6 mm cutter: 3 mm stepdown, so two passes.
    assert_eq!(r.passes, 2);
    assert!((r.feed_mm_min - 2880.0).abs() < 1e-9);
    assert!(r
        .assumptions
        .iter()
        .any(|a| a.contains("not tested on this machine")));

    // The tool centre runs 3 mm outside the plate, so the drawing is moved to keep it on the
    // table: by the tool radius plus the lead-in on the side it enters from.
    let (min_x, min_y, max_x, max_y) = extent(&r.gcode);
    assert!(min_x >= -1e-6 && min_y >= -1e-6, "{min_x} {min_y}");
    assert!(
        (r.origin_shift_mm[0] - 3.0).abs() < 0.02,
        "{:?}",
        r.origin_shift_mm
    );
    assert!((max_x - min_x - 126.0).abs() < 0.05, "{}", max_x - min_x);
    assert!(max_y - min_y >= 86.0 - 0.05);
    // The 20 mm hole is cut as a 14 mm circle of tool centres: 7 mm radius.
    assert!(
        r.gcode.contains("inside profile, 43.9 mm around")
            || r.gcode.contains("inside profile, 44.0 mm around"),
        "{}",
        r.gcode
    );
    // Openings are cut before the outline.
    let inside_at = r.gcode.find("inside profile").unwrap_or(usize::MAX);
    let outside_at = r.gcode.find("outside profile").unwrap_or(0);
    assert!(inside_at < outside_at);
    assert!(r.written_path.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pocket_layer_is_cleared_in_rings_and_islands_are_left_standing() {
    let dir = scratch("pocket");
    let file = write(
        &dir,
        "pocket.dxf",
        &dxf(&format!(
            "{}{}",
            rect("POCKET", 10.0, 10.0, 60.0, 40.0),
            rect("POCKET", 30.0, 25.0, 10.0, 10.0)
        )),
    );
    let r = run(&MillParams {
        file,
        tool: "em4".to_string(),
        depth_mm: 3.0,
        ..MillParams::default()
    });
    assert!(r.ok, "{:?}", r.lint_errors);
    assert_eq!(
        (r.pockets, r.outside_profiles, r.inside_profiles),
        (1, 0, 0)
    );
    assert!(r.gcode.contains("centre-cutting"));
    // The tool centre stays 2 mm inside the wall and 2 mm off the island.
    let (min_x, min_y, max_x, max_y) = extent(&r.gcode);
    assert!(
        (min_x - 12.0).abs() < 0.02 && (max_x - 68.0).abs() < 0.02,
        "{min_x} {max_x}"
    );
    assert!((min_y - 12.0).abs() < 0.02 && (max_y - 48.0).abs() < 0.02);
    for line in r.gcode.lines().filter(|l| l.starts_with("G1 X")) {
        let mut xy = (0.0, 0.0);
        for word in line.split_whitespace() {
            if let Some(v) = word.strip_prefix('X').and_then(|v| v.parse::<f64>().ok()) {
                xy.0 = v;
            }
            if let Some(v) = word.strip_prefix('Y').and_then(|v| v.parse::<f64>().ok()) {
                xy.1 = v;
            }
        }
        // Distance from the tool centre to the island (30..40 x 25..35); corners are rounded.
        let dx = (30.0 - xy.0).max(xy.0 - 40.0).max(0.0);
        let dy = (25.0 - xy.1).max(xy.1 - 35.0).max(0.0);
        let away = (dx * dx + dy * dy).sqrt();
        assert!(
            away >= 1.95,
            "tool centre {away:.2} mm from the island: {line}"
        );
    }
    // Cleared area is about ring length times stepover; at least the pocket's own perimeter.
    assert!(r.cut_length_mm > 1000.0, "{}", r.cut_length_mm);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn given_feeds_replace_the_suggestion_and_the_file_is_written_only_on_confirm() {
    let dir = scratch("write");
    let file = write(&dir, "part.dxf", &dxf(&rect("0", 0.0, 0.0, 50.0, 30.0)));
    let out = dir
        .join("out")
        .join("part.nc")
        .to_string_lossy()
        .to_string();
    let params = MillParams {
        file,
        stock: "unobtainium".to_string(),
        feed_mm_min: 900.0,
        plunge_mm_min: 300.0,
        stepdown_mm: 1.0,
        spindle_rpm: 10000,
        depth_mm: 3.0,
        tabs: 0,
        out: out.clone(),
        ..MillParams::default()
    };
    let dry = run(&params);
    assert!(dry.ok && dry.written_path.is_none());
    assert_eq!((dry.passes, dry.tabs), (3, 0));
    // The program end (M30) is not a spindle start without a speed.
    assert!(
        !dry.lint_warnings
            .iter()
            .any(|w| w.contains("spindle on without S")),
        "{:?}",
        dry.lint_warnings
    );
    assert!(dry.assumptions.is_empty());
    assert!(dry.warnings.iter().any(|w| w.contains("No tabs")));
    assert!(dry.gcode.contains("M3 S10000") && dry.gcode.contains("F900"));
    assert!(!Path::new(&out).exists());

    let done = dispatch(Command::CamMill {
        params: Box::new(MillParams {
            confirm: true,
            ..params.clone()
        }),
    });
    assert_eq!(done["ok"], true, "{done}");
    assert!(Path::new(&out).is_file());

    // An unknown stock without feeds is an error that says what to give.
    let missing = mill_file(&MillParams {
        feed_mm_min: 0.0,
        ..params
    });
    assert!(missing.is_err_and(|e| e.contains("no stock class")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_cut_deeper_than_the_machine_allows_fails_the_lint_and_is_not_written() {
    let dir = scratch("deep");
    let file = write(&dir, "part.dxf", &dxf(&rect("0", 0.0, 0.0, 50.0, 30.0)));
    let out = dir.join("deep.nc").to_string_lossy().to_string();
    let params = MillParams {
        file,
        depth_mm: 40.0,
        out: out.clone(),
        ..MillParams::default()
    };
    let dry = run(&params);
    assert!(!dry.ok && !dry.lint_errors.is_empty());
    assert!(dry.warnings.iter().any(|w| w.contains("shank will rub")));
    let refused = mill_file(&MillParams {
        confirm: true,
        ..params
    });
    assert!(refused.is_err_and(|e| e.contains("Refusing to write unsafe G-code")));
    assert!(!Path::new(&out).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tool_library_command_lists_tools_and_suggests() {
    let answer = dispatch(Command::CamTools {
        project_dir: String::new(),
        tool: "em3".to_string(),
        stock: "acrylic".to_string(),
        max_feed_mm_min: 0.0,
    });
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(answer["suggestion"]["stepdown_mm"]
        .as_f64()
        .is_some_and(|s| s > 0.0));
}
