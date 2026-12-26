//! Moves that an earlier version of the safety check did not see. Each program below would send a
//! real machine somewhere it must not go, so none of them may pass.
#![allow(clippy::expect_used)]

use makercraft_core::{MachineProfile, MakerEngine};

const SAFE_START: &str = "G21\nG90\nG0 Z5\nG1 X10 Y10 F500\n";

/// Appends `line` to a safe program and reports whether the check refused it.
fn refused(line: &str) -> bool {
    match MakerEngine::lint_gcode(&format!("{SAFE_START}{line}\nM2\n")) {
        Ok(report) => !report.passes_safety,
        Err(_) => true,
    }
}

#[test]
fn the_safe_start_used_by_these_tests_passes() {
    assert!(!refused("G0 Z5"));
}

#[test]
fn a_move_behind_a_mode_word_is_checked() {
    assert!(refused("G90 G0 X900 Y900 Z-50"));
    assert!(refused("M3 S1000 G0 X900"));
    assert!(refused("G90 X900"));
}

#[test]
fn a_move_behind_a_line_number_is_checked() {
    assert!(refused("N10 G0 X900"));
    assert!(refused("N10 X900"));
}

#[test]
fn a_repeated_move_with_extra_words_is_checked() {
    assert!(refused("X900 S1000"));
    assert!(refused("X900 E1"));
}

#[test]
fn a_move_before_any_motion_word_is_checked() {
    let report = MakerEngine::lint_gcode("G21\nG90\nX900\nG0 X10 Y10 Z5\n").expect("lint");
    assert!(!report.passes_safety);
}

#[test]
fn words_joined_without_spaces_are_read_one_by_one() {
    let ok = MakerEngine::lint_gcode("G21G90\nG0Z5\nG1X10Y10F500\n").expect("joined words");
    assert!(ok.passes_safety);
    assert_eq!(ok.segment_count, 2);
    let bad = MakerEngine::lint_gcode("G21\nG90G0X900\n").expect("joined words");
    assert!(!bad.passes_safety);
}

#[test]
fn a_mode_word_counts_even_when_it_follows_the_move() {
    // Controllers set the distance mode before they move, whatever the order on the line.
    let path = MakerEngine::preview_segments("G21\nG90\nG1 X10 F500\nG1 X5 G91\n").expect("parse");
    assert!((path.segments[1].to_x_mm - 15.0).abs() < 1e-9);
}

#[test]
fn a_semicolon_inside_brackets_does_not_hide_the_rest_of_the_line() {
    assert!(refused("(tool 1; 3 mm) G0 X900"));
}

#[test]
fn values_that_are_not_numbers_are_refused() {
    for line in ["G1 Xnan", "G1 Xinf", "G1 X-inf", "G1 X", "G1 X1.2.3"] {
        assert!(refused(line), "{line}");
    }
}

#[test]
fn the_same_axis_twice_or_two_moves_on_one_line_are_refused() {
    assert!(refused("G0 X10 X900"));
    assert!(refused("G0 X10 G1 Y900"));
}

#[test]
fn moves_the_check_cannot_follow_are_refused() {
    for line in [
        "G53 G0 Z0",
        "G92 X100",
        "G10 L2 P1 X50",
        "G81 X20 Y20 Z-3 R2",
        "G38.2 Z-10 F50",
        "G5 X20 Y20 I1 J1 P1 Q1",
        "G90.1",
    ] {
        assert!(refused(line), "{line}");
    }
    let xz = "G18\nG2 X20 Z0 I5 K0";
    assert!(refused(xz));
}

#[test]
fn setting_the_current_point_to_itself_is_allowed() {
    let report =
        MakerEngine::lint_gcode("G92 X0 Y0 Z0\nG21\nG90\nG0 Z5\nG1 X10 F500\n").expect("lint");
    assert!(report.passes_safety, "{:?}", report.errors);
}

#[test]
fn an_incremental_arc_centre_mode_does_not_switch_to_relative_moves() {
    let path = MakerEngine::preview_segments("G21\nG90\nG1 X10 F500\nG91.1\nG1 X5\n").expect("ok");
    assert!((path.segments[1].to_x_mm - 5.0).abs() < 1e-9);
}

#[test]
fn an_arc_given_by_radius_is_checked_along_its_curve() {
    // From (10,10) to (10,110) the curve reaches X = -40, although both ends are on the bed.
    assert!(refused("G2 X10 Y110 R50 F500"));
    assert!(!refused("G3 X10 Y110 R50 F500"));
}

#[test]
fn a_repeated_arc_word_is_not_read_as_a_straight_line() {
    // The second line repeats G2 from (100,50) back to (0,50) around (50,50): Y stays above 0,
    // but around (50,-40) it leaves the bed.
    let g = "G21\nG90\nG0 Z5\nG0 X0 Y50\nG3 X100 Y50 I50 J0 F500\nG2\nX0 Y50 I-50 J-90\n";
    let report = MakerEngine::lint_gcode(g).expect("lint");
    assert!(!report.passes_safety);
}

#[test]
fn machine_settings_are_not_read_as_moves() {
    // Slicers write these at the start of every file.
    let g = "M201 X9000 Y9000 Z500 E10000\nM203 X500 Y500 Z12 E120\nM205 X10 Y10 Z0.2 E4.5\n\
             G28\nG90\nG21\nG92 E0\nG1 Z0.2 F1200\nG1 X50 Y50 E2 F1500\n";
    let report =
        MakerEngine::lint_gcode_with_profile(g, &MachineProfile::default_printer()).expect("lint");
    assert!(report.passes_safety, "{:?}", report.errors);
}

#[test]
fn nozzle_temperature_is_checked_wherever_it_stands_on_the_line() {
    for line in [
        "G90 M104 S350",
        "N5 M109 S350",
        "M109 R350",
        "M104S350",
        "M104 S 350",
    ] {
        let report = MakerEngine::lint_gcode_with_profile(
            &format!("G21\nG90\nG1 Z1 F600\n{line}\n"),
            &MachineProfile::default_printer(),
        )
        .expect("lint");
        assert!(!report.passes_safety, "{line}");
    }
}
