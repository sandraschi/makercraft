//! Programs as PrusaSlicer writes them for a real printer: texts in quotes, letters without a
//! number, and a nozzle that is cleaned in front of the bed.
#![allow(clippy::expect_used)]

use makercraft_core::{dispatch, Command, MachineProfile, MakerEngine};

/// The start of a file sliced by PrusaSlicer 2.9.8 with Prusa's own MK4S profile.
const MK4S_START: &str = r#"M73 P0 R6
M201 X4000 Y4000 Z200 E2500 ; sets maximum accelerations, mm/sec^2
M205 X8.00 Y8.00 Z2.00 E10.00 ; sets the jerk limits, mm/sec
M486 S0
M486 Acube.stl
M486 S-1
M17 ; enable steppers
M862.1 P0.4 A0 F0 ; nozzle check
M862.3 P "MK4S" ; printer model check
M862.5 P2 ; g-code level check
M862.6 P"Input shaper" ; FW feature check
M115 U6.5.3+12780
M555 X115 Y91 W32 H24
G90 ; use absolute coordinates
M83 ; extruder relative mode
M140 S60 ; set bed temp
M109 T0 R170 ; wait for temp
M84 E ; turn off E motor
G28 ; home all without mesh bed level
G1 X42 Y-4 Z5 F4800
M302 S155 ; lower cold extrusion limit to 155C
G29 P9 X10 Y-4 W32 H4
G0 Z40 F10000
G29 P1 X0 Y0 W50 H20 C ; probe near purge place
G29 P3.13 ; extrapolate mbl outside probe area
G29 A ; activate mbl
G0 X0 Y-4 Z15 F4800 ; move away and ready for the purge
G92 E0
M569 S0 E ; set spreadcycle mode for extruder
G0 E7 X15 Z0.2 F500 ; purge
G0 X48 Z0.05 F8000 ; wipe, move close to the bed
G21 ; set units to millimeters
G1 X134.093 Y114.093 F18000
M593 X T2 F0 ; disable IS
M84 X Y E ; disable motors
"#;

fn errors(program: &str, machine: &MachineProfile) -> Vec<String> {
    match MakerEngine::lint_gcode_with_profile(program, machine) {
        Ok(report) => report.errors,
        Err(e) => vec![e.to_string()],
    }
}

fn on_mk4s(line: &str) -> Vec<String> {
    errors(
        &format!("{MK4S_START}{line}\n"),
        &MachineProfile::prusa_mk4s(),
    )
}

#[test]
fn the_start_of_a_real_mk4s_file_passes() {
    assert_eq!(on_mk4s("G1 X10 Y10"), Vec::<String>::new());
}

#[test]
fn a_bad_move_after_it_is_still_found() {
    for line in [
        "G1 X251",
        "G1 Y-5",
        "G1 X-1",
        "G1 Z-1",
        "M104 S400",
        // A text or a switch does not hide what follows it.
        "M862.3 P \"MK4S\" G0 X900",
        "M84 E G0 X900",
        "M84 E\nX900",
    ] {
        assert!(!on_mk4s(line).is_empty(), "{line}");
    }
}

/// Found by an independent review: each line made the check follow a path the printer does not take.
#[test]
fn a_printer_is_followed_command_by_command() {
    let base = "G21\nG90\nG28\nG1 X200 Y200 Z50 F3000\n";
    let check = |lines: &str| errors(&format!("{base}{lines}\n"), &MachineProfile::prusa_mk4s());
    for lines in [
        "G91\nM84 E G90\nG1 X100\nG1 X100",
        "G91\nM862.3 P \"MK4S\" G90\nG1 X100",
        "M84 E G0 X0\nG91\nG1 X100",
        "G91\nM104 S0 G90\nG1 X100",
        "G28 O\nG91\nG1 X100",
        "G28 O\nG91\nG1 Z190",
        "G28\nG91\nG1 X200",
        "G28 Z\nG91\nG1 X-150",
        "G29 A\nG91\nG1 X40",
        "M84 X G0 X900",
        "G28 X G0 X900",
        "M17 Z G1 Z-5",
        "M84 X0 G0 X900",
        // A second command behind another letter, and a move without its command.
        "G91\nT0 G90\nG1 X100",
        "G91\nN5 T0 G90\nG1 X100",
        "T0 G0 X0\nG91\nG1 X100",
        "X0\nG91\nG1 X100",
        "G28\nX0 Y0\nG91\nG1 X200",
        "M5 X0\nG91\nG1 X100",
        // An origin set at a place nobody knows.
        "G28\nG92 X0 Y0\nG1 X200 Y190",
        "G29\nG92 X200 Y200\nG1 X0 Y0",
        "G28 O\nG92 Z0\nG1 Z200",
        "G29\nG91\nG1 Z-40",
        // Other commands that leave the head elsewhere.
        "G30\nG91\nG1 X100",
        "G60\nG1 X0\nG61\nG91\nG1 X100",
        "G27\nG91\nG1 X10",
        "M600\nG91\nG1 X10",
        "T1 S1\nG91\nG1 X10",
    ] {
        assert!(!check(lines).is_empty(), "{lines}");
    }
    for lines in [
        "G91\nG1 X20\nG90\nG1 X10",
        "G28\nG91\nG1 Z10\nG90\nG1 X5 Y5\nG91\nG1 X5",
        "G28 XY\nG1 X5 Y5",
        "G29 G ; absorb heat",
        "G29\nG91\nG1 Z5\nG90\nG1 Z1",
        "N10 G90",
        "T0 S1 L0 D0",
        "G92 E0",
        "M104 T0 S200\nG91\nG1 X5",
        "M591 S1 R",
        "M486 Acube.stl (Instance 1)",
    ] {
        assert_eq!(check(lines), Vec::<String>::new(), "{lines}");
    }
    assert!(!check("M862.3 P \"a(b\" G0 X900 )c\"").is_empty());
    assert!(!check("G1 X5 (note)").is_empty());
}

#[test]
fn nobody_knows_where_the_last_job_ended() {
    let mk4s = MachineProfile::prusa_mk4s();
    assert!(!errors("G21\nG91\nG1 X200 F900\n", &mk4s).is_empty());
    let lift_first = "G21\nG91\nG1 Z5 F600\nG90\nG28\nG1 X10 Y10\n";
    assert_eq!(errors(lift_first, &mk4s), Vec::<String>::new());
}

#[test]
fn an_option_letter_is_no_command() {
    let path = MakerEngine::preview_segments("G1 X10 F500\nG29 G\nM84 G X50\nX5").expect("read");
    assert_eq!(path.segments.len(), 2);
    assert!(!path.segments[1].rapid);
}

#[test]
fn the_xl_cleans_its_nozzle_further_out() {
    let program = "G28 XY\nG28 Z\nG29 G ; absorb heat\nG0 X30 Y-8 F6000\nG0 X70 E9 Z0.2\n";
    assert_eq!(
        errors(program, &MachineProfile::prusa_xl()),
        Vec::<String>::new()
    );
    assert!(!errors(program, &MachineProfile::prusa_mk4s()).is_empty());
}

#[test]
fn an_upload_is_checked_for_the_named_printer() {
    let send = |profile: &str| {
        dispatch(Command::PrinterUploadGcode {
            firmware: "prusalink".to_string(),
            url: "http://127.0.0.1:9".to_string(),
            api_key: String::new(),
            filename: "a.gcode".to_string(),
            gcode: MK4S_START.to_string(),
            profile: profile.to_string(),
            start_print: false,
            confirm: false,
        })
    };
    assert_eq!(send("")["blocked_by_safety_lint"], true);
    assert!(send("mk4s")["blocked_by_safety_lint"].is_null());
    for wrong in ["cnc", "no such machine"] {
        let said = send(wrong);
        assert_eq!(said["uploaded"], false);
        assert!(said["error"].is_string(), "{said}");
    }
}

#[test]
fn only_the_named_commands_may_carry_text_or_bare_letters() {
    for line in [
        "G1 X",
        "G0 X Y10",
        "M104 S",
        "G92 X",
        "G1 X\"5\"",
        "M862.3 P \"MK4S",
        "PRINT_START BED=60",
    ] {
        assert!(!on_mk4s(line).is_empty(), "{line}");
    }
}

#[test]
fn other_machines_keep_their_limits() {
    let mill = MachineProfile::default_cnc();
    for line in ["M84 X", "M862.3 P \"MK4S\"", "M486 AG0 X900", "G28 X"] {
        let program = format!("G21\nG90\nG0 Z5\nG1 X10 Y10 F500\n{line}\nM2\n");
        assert!(!errors(&program, &mill).is_empty(), "{line}");
    }
    // Only the MK4S may go in front of its bed.
    let front = "G21\nG90\nG0 Z5 Y-3 F500\n";
    assert!(errors(front, &MachineProfile::prusa_mk4s()).is_empty());
    assert!(!errors(front, &MachineProfile::default_printer()).is_empty());
}
