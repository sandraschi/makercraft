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
