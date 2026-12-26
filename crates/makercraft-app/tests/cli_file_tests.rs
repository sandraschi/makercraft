//! `makercraft-cli` must fail on a file it cannot read, not check a built-in sample instead.
#![allow(clippy::expect_used)]

use std::process::Command;

#[test]
fn a_missing_file_is_an_error() {
    for verb in ["check", "lint", "estimate"] {
        let out = Command::new(env!("CARGO_BIN_EXE_makercraft-cli"))
            .args([verb, "no-such-folder/no-such-file.nc"])
            .output()
            .expect("start makercraft-cli");
        assert_eq!(out.status.code(), Some(2), "{verb}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("cannot read no-such-folder"),
            "{verb}"
        );
        assert!(out.stdout.is_empty(), "{verb} printed a report");
    }
}

#[test]
fn the_named_machine_is_used_or_the_check_stops() {
    let file = std::env::temp_dir().join(format!("makercraft-profile-{}.nc", std::process::id()));
    std::fs::write(&file, "G21\nG90\nG1 Z-10 F100\n").expect("write");
    let path = file.display().to_string();
    for profile in ["prusa_mk4s", "no_such_machine"] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_makercraft-cli"))
            .args(["check", &path, "--profile", profile])
            .output()
            .expect("start");
        assert_eq!(out.status.code(), Some(2), "{profile}: {out:?}");
    }
    let _ = std::fs::remove_file(&file);
}
