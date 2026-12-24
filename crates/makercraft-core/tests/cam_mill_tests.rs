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
    assert!(r.gcode.contains("Ramps in at 3 degrees"));
    assert_eq!(r.entry, "ramp");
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

/// One cutting move below the stock top: how far it went sideways and how far down.
struct Descent {
    sideways: f64,
    down: f64,
}

/// Every move of the program that takes the tool deeper while it is at or below Z0.
fn descents(gcode: &str) -> Vec<Descent> {
    let (mut x, mut y, mut z) = (0.0_f64, 0.0_f64, 10.0_f64);
    let mut out = Vec::new();
    for line in gcode
        .lines()
        .filter(|l| l.starts_with("G0 ") || l.starts_with("G1 "))
    {
        let (mut nx, mut ny, mut nz) = (x, y, z);
        for word in line.split_whitespace() {
            let value = |p: char| word.strip_prefix(p).and_then(|v| v.parse::<f64>().ok());
            if let Some(v) = value('X') {
                nx = v;
            }
            if let Some(v) = value('Y') {
                ny = v;
            }
            if let Some(v) = value('Z') {
                nz = v;
            }
        }
        if nz < z - 1e-9 && nz < -1e-9 {
            out.push(Descent {
                sideways: ((nx - x).powi(2) + (ny - y).powi(2)).sqrt(),
                down: z.min(0.0) - nz,
            });
        }
        (x, y, z) = (nx, ny, nz);
    }
    out
}

fn plate_with_hole(dir: &Path) -> String {
    write(
        dir,
        "plate.dxf",
        &dxf(&format!(
            "{}{}",
            rect("0", 0.0, 0.0, 120.0, 80.0),
            circle(40.0, 40.0, 10.0)
        )),
    )
}

#[test]
fn the_tool_ramps_into_the_stock_and_never_plunges_unless_asked_to() {
    let dir = scratch("ramp");
    let file = plate_with_hole(&dir);
    let ramped = run(&MillParams {
        file: file.clone(),
        depth_mm: 6.0,
        tabs: 0,
        ..MillParams::default()
    });
    assert!(ramped.ok, "{:?}", ramped.lint_errors);
    assert_eq!(ramped.entry, "ramp");
    let moves = descents(&ramped.gcode);
    assert!(!moves.is_empty());
    // 3 degrees: 1 mm down takes at least 19 mm of path. The 14 mm ring of the hole is
    // shorter than its ramp, so the tool goes around it more than once on the way down.
    let limit = 3.0_f64.to_radians().tan() * 1.01;
    for m in &moves {
        assert!(
            // Coordinates are written to 0.001 mm, which shows on very short moves.
            m.sideways > 0.0 && m.down <= m.sideways * limit + 0.002,
            "{} mm down over {} mm",
            m.down,
            m.sideways
        );
    }
    assert!(ramped.gcode.contains("Z-6.000"));

    let plunged = run(&MillParams {
        file,
        depth_mm: 6.0,
        tabs: 0,
        ramp: false,
        ..MillParams::default()
    });
    assert!(plunged.ok, "{:?}", plunged.lint_errors);
    assert_eq!(plunged.entry, "plunge");
    assert!(descents(&plunged.gcode).iter().all(|m| m.sideways == 0.0));
    // Ramping cuts the same loops and only adds the way down.
    assert!(ramped.cut_length_mm > plunged.cut_length_mm - 20.0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tabs_are_still_left_when_the_tool_ramps() {
    let dir = scratch("ramptabs");
    let r = run(&MillParams {
        file: plate_with_hole(&dir),
        depth_mm: 6.0,
        ..MillParams::default()
    });
    assert!(r.ok, "{:?}", r.lint_errors);
    assert_eq!(r.tabs, 4);
    // Tabs are 1.5 mm high: the last pass lifts to Z-4.5 four times and comes back down.
    let lifts = r
        .gcode
        .lines()
        .filter(|l| l.starts_with("G1 Z-4.500"))
        .count();
    assert_eq!(lifts, 4, "{}", r.gcode);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_finish_allowance_roughs_off_the_wall_and_ends_with_a_full_depth_pass() {
    let dir = scratch("finish");
    let file = plate_with_hole(&dir);
    let plain = run(&MillParams {
        file: file.clone(),
        depth_mm: 6.0,
        ..MillParams::default()
    });
    let r = run(&MillParams {
        file,
        depth_mm: 6.0,
        finish_mm: 0.3,
        ..MillParams::default()
    });
    assert!(r.ok, "{:?}", r.lint_errors);
    assert_eq!(plain.finish_passes, 0);
    // One finishing pass for the outline, one for the hole. Tabs are counted once.
    assert_eq!(
        (
            r.finish_passes,
            r.outside_profiles,
            r.inside_profiles,
            r.tabs
        ),
        (2, 1, 1, 4)
    );
    assert_eq!(r.gcode.matches("; Finishing pass, 0.30 mm").count(), 2);
    // The roughing loop is 0.3 mm further out, so the job is that much larger all round.
    assert!((r.origin_shift_mm[0] - 3.3).abs() < 0.01);
    let (min_x, min_y, max_x, max_y) = extent(&r.gcode);
    assert!(min_x.abs() < 0.02 && min_y.abs() < 0.02, "{min_x} {min_y}");
    assert!((max_x - 126.6).abs() < 0.02 && (max_y - 86.6).abs() < 0.02);
    // The outline finishing pass runs at final size: 3 mm tool radius from the plate edge,
    // and it comes after the roughing loop of the outline.
    let finish_at = r.gcode.rfind("; Finishing pass").unwrap_or(0);
    let rough_at = r.gcode.find("outside profile").unwrap_or(usize::MAX);
    assert!(rough_at < finish_at);
    let (fx0, fy0, fx1, fy1) = extent(&r.gcode[finish_at..]);
    // Its lead-in starts in the roughing slot, at most the allowance further out.
    assert!(
        (-0.02..=0.32).contains(&fx0) && (-0.02..=0.32).contains(&fy0),
        "{fx0} {fy0}"
    );
    assert!(r.gcode[finish_at..].contains("X0.300") && r.gcode[finish_at..].contains("X126.300"));
    assert!((126.28..=126.62).contains(&fx1) && (86.28..=86.62).contains(&fy1));
    // A finishing pass is a single pass at full depth.
    assert!(!r.gcode[finish_at..].contains("Z-3.000"));
    assert!(r.gcode[finish_at..].contains("Z-6.000"));
    assert!(r.cut_length_mm > plain.cut_length_mm);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Middle of every tab: halfway along the move made right after a lift to `Z-4.500`.
fn tab_middles(gcode: &str) -> Vec<(f64, f64)> {
    let word = |line: &str, p: char| {
        line.split_whitespace()
            .find_map(|w| w.strip_prefix(p).and_then(|v| v.parse::<f64>().ok()))
    };
    let (mut x, mut y, mut up) = (0.0, 0.0, None);
    let mut out = Vec::new();
    for line in gcode.lines().filter(|l| l.starts_with('G')) {
        if let (Some(nx), Some(ny)) = (word(line, 'X'), word(line, 'Y')) {
            (x, y) = (nx, ny);
        }
        if let Some(z) = word(line, 'Z') {
            if (z + 4.5).abs() < 1e-6 {
                up = Some((x, y));
            } else if let Some((ux, uy)) = up.take() {
                out.push(((ux + x) / 2.0, (uy + y) / 2.0));
            }
        }
    }
    out
}

/// A finishing pass with its tabs elsewhere would mill through the tabs of the roughing pass.
/// On a disc and on a square no side is the longest, so the start point cannot be relied on.
#[test]
fn finishing_leaves_its_tabs_where_the_roughing_pass_left_them() {
    let dir = scratch("tabalign");
    let shapes = [
        ("disc.dxf", circle(60.0, 60.0, 50.0)),
        ("square.dxf", rect("0", 0.0, 0.0, 100.0, 100.0)),
    ];
    for (name, shape) in shapes {
        for (tabs, ramp) in [(3, true), (3, false), (5, true)] {
            let r = run(&MillParams {
                file: write(&dir, name, &dxf(&shape)),
                depth_mm: 6.0,
                finish_mm: 0.5,
                tabs,
                ramp,
                ..MillParams::default()
            });
            assert!(r.ok, "{:?}", r.lint_errors);
            assert_eq!(r.tabs, tabs, "{name}");
            let at = r.gcode.find("; Finishing pass").unwrap_or(0);
            let (rough, finish) = (tab_middles(&r.gcode[..at]), tab_middles(&r.gcode[at..]));
            assert!(!rough.is_empty(), "{name}");
            assert_eq!(finish.len(), tabs, "{name} ramp {ramp}");
            for f in &finish {
                let off = rough
                    .iter()
                    .map(|q| ((f.0 - q.0).powi(2) + (f.1 - q.1).powi(2)).sqrt())
                    .fold(f64::MAX, f64::min);
                assert!(off < 1.0, "{name}: a tab is {off:.2} mm off");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pocket_with_a_finish_allowance_cuts_its_wall_last() {
    let dir = scratch("pocketfinish");
    let file = write(
        &dir,
        "pocket.dxf",
        &dxf(&rect("POCKET", 10.0, 10.0, 60.0, 40.0)),
    );
    let r = run(&MillParams {
        file,
        tool: "em4".to_string(),
        depth_mm: 3.0,
        finish_mm: 0.25,
        ..MillParams::default()
    });
    assert!(r.ok, "{:?}", r.lint_errors);
    assert_eq!((r.pockets, r.finish_passes), (1, 1));
    let wall_at = r.gcode.find("wall finishing pass").unwrap_or(0);
    assert!(wall_at > 0);
    // The rings stay 0.25 mm off the wall; the wall pass is at final size.
    let (rx0, ry0, rx1, ry1) = extent(&r.gcode[..wall_at]);
    assert!(
        (rx0 - 12.25).abs() < 0.02 && (rx1 - 67.75).abs() < 0.02,
        "{rx0} {rx1}"
    );
    assert!((ry0 - 12.25).abs() < 0.02 && (ry1 - 47.75).abs() < 0.02);
    let (wx0, wy0, wx1, wy1) = extent(&r.gcode[wall_at..]);
    assert!(
        (wx0 - 12.0).abs() < 0.02 && (wx1 - 68.0).abs() < 0.02,
        "{wx0} {wx1}"
    );
    assert!((wy0 - 12.0).abs() < 0.02 && (wy1 - 48.0).abs() < 0.02);
    let _ = std::fs::remove_dir_all(&dir);
}
