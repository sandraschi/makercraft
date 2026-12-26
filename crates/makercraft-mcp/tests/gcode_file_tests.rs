//! Commands that take a G-code file must stop when the file cannot be read. They once replaced it
//! with a built-in sample, which passed the check and could be sent to a machine.
#![allow(clippy::expect_used)]

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_makercraft-mcp"))
        .args(args)
        .output()
        .expect("start makercraft-mcp")
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

const MISSING: &str = "no-such-folder/no-such-file.nc";

#[test]
fn a_missing_file_stops_every_command_that_reads_one() {
    // No command here is confirmed, so nothing can reach a machine even if this test fails.
    for args in [
        vec!["check", MISSING],
        vec!["lint", MISSING],
        vec!["estimate", MISSING],
        vec!["preview", MISSING],
        vec!["grbl-stream-gcode", "--path", MISSING],
        vec!["printer-upload-gcode", "--path", MISSING],
    ] {
        let out = run(&args);
        let shown = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {shown}");
        assert!(
            shown.contains("cannot read no-such-folder"),
            "{args:?}: {shown}"
        );
    }
}

#[test]
fn check_fails_on_a_file_it_cannot_parse() {
    let file = std::env::temp_dir().join(format!("makercraft-bad-{}.nc", std::process::id()));
    std::fs::write(&file, "G21\nG90\nthis is not g-code\n").expect("write");
    let out = run(&["check", &file.to_string_lossy()]);
    let _ = std::fs::remove_file(&file);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
}

#[test]
fn the_streamer_sends_the_lines_that_were_checked() {
    // The check reads past a `;` inside brackets, so the streamer must do the same.
    let file = std::env::temp_dir().join(format!("makercraft-stream-{}.nc", std::process::id()));
    std::fs::write(
        &file,
        "G21\nG90\n(raise; clear clamps) G0 Z15\nG0 X20 (a;b)\nM2 ; end\n",
    )
    .expect("write");
    // Without --confirm it only shows the lines.
    let out = run(&["grbl-stream-gcode", "--path", &file.display().to_string()]);
    let _ = std::fs::remove_file(&file);
    let shown: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json");
    let lines = &shown["preview_first_5"];
    assert_eq!(
        *lines,
        serde_json::json!(["G21", "G90", "G0 Z15", "G0 X20", "M2"]),
        "{shown}"
    );
}
