#![forbid(unsafe_code)]
//! Workspace automation (`cargo xtask ci`):
//! Runs formatting, clippy `-D warnings`, workspace tests, and repo-hygiene guards
//! (zero hardcoded machine paths in `crates/`, zero internal `mcp-central-docs` links
//! in shipped docs).

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or(manifest_dir)
}

fn run(root: &Path, program: &str, args: &[&str]) -> Result<(), String> {
    println!(">> {program} {}", args.join(" "));
    let status = Command::new(program)
        .args(args)
        .current_dir(root)
        .status()
        .map_err(|e| format!("failed to launch {program}: {e}"))?;
    if !status.success() {
        return Err(format!(
            "{program} {} exited with {:?}",
            args.join(" "),
            status.code()
        ));
    }
    Ok(())
}

fn check_tree_for_forbidden(dir: &Path, exts: &[&str], needles: &[&str]) -> Vec<String> {
    let mut hits = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if matches!(name, "target" | ".git" | "node_modules") {
                    continue;
                }
                stack.push(path);
                continue;
            }
            // Skip backup files and the beta audit tracker itself.
            if name.ends_with(".bak") || name == "STORYTOLD_BETA_TODO.md" {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !exts.iter().any(|e| *e == ext) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let lower = text.to_ascii_lowercase();
            for needle in needles {
                if lower.contains(&needle.to_ascii_lowercase()) {
                    hits.push(format!(
                        "{}: contains forbidden reference '{needle}'",
                        path.display()
                    ));
                }
            }
        }
    }
    hits
}

fn run_ci(root: &Path, offline: bool) -> Result<(), String> {
    run(root, "cargo", &["fmt", "--all", "--", "--check"])?;

    let mut clippy_args = vec!["clippy", "--workspace", "--all-targets", "--all-features"];
    if offline {
        clippy_args.push("--offline");
    }
    clippy_args.extend(["--", "-D", "warnings"]);
    run(root, "cargo", &clippy_args)?;

    let mut test_args = vec!["test", "--workspace"];
    if offline {
        test_args.push("--offline");
    }
    run(root, "cargo", &test_args)?;

    println!(">> checking crates/ for hardcoded machine paths...");
    let crate_hits = check_tree_for_forbidden(
        &root.join("crates"),
        &["rs"],
        &[r"d:\dev\repos", r"c:\users\sandr", "mcp-central-docs"],
    );
    if !crate_hits.is_empty() {
        return Err(format!(
            "hardcoded machine paths found in crates/:\n{}",
            crate_hits.join("\n")
        ));
    }

    println!(">> checking docs/ for machine paths or internal fleet links...");
    let doc_hits = check_tree_for_forbidden(
        &root.join("docs"),
        &["md"],
        &[r"d:\dev\repos", r"c:\users\sandr", "mcp-central-docs"],
    );
    if !doc_hits.is_empty() {
        return Err(format!(
            "internal links or machine paths found in docs/:\n{}",
            doc_hits.join("\n")
        ));
    }

    println!(">> xtask ci: ALL GATES PASSED");
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = workspace_root();
    let offline = args.iter().any(|a| a == "--offline");
    match args.first().map(String::as_str) {
        Some("ci") => match run_ci(&root, offline) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("xtask ci FAILED: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("Usage: cargo xtask ci [--offline]");
            ExitCode::FAILURE
        }
    }
}
