//! Build gates (roadmap E1): per assembly, in a fixed order, each one passing only through
//! its own tool run, going stale when its inputs change, with every run kept in a history.

use makercraft_core::builds::{load_build, parse_assembly, parse_build, Build};
use makercraft_core::gates::{
    gate_applies, gate_inputs, gate_report, run_gate, run_gate_with_profile, sha256_file,
    GateError, GateId, GateOutcome, GateState, GATES_FILE,
};
use makercraft_core::packs::{scan_dir, Pack, PackKind, PackOrigin};
use makercraft_core::{dispatch, Command};
use std::path::{Path, PathBuf};

type T = Result<(), String>;

fn scratch(name: &str) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("makercraft-gates-{}-{name}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn write(path: &Path, text: &str) -> T {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, text).map_err(|e| e.to_string())
}

const TETRA: &str = "solid t\n\
facet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 10 0 0\nvertex 0 10 0\nendloop\nendfacet\n\
facet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 0 0 10\nvertex 10 0 0\nendloop\nendfacet\n\
facet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 0 10 0\nvertex 0 0 10\nendloop\nendfacet\n\
facet normal 0 0 0\nouter loop\nvertex 10 0 0\nvertex 0 0 10\nvertex 0 10 0\nendloop\nendfacet\n\
endsolid t\n";

const TETRA_OPEN: &str = "solid t\n\
facet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 10 0 0\nvertex 0 10 0\nendloop\nendfacet\n\
facet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 0 0 10\nvertex 10 0 0\nendloop\nendfacet\n\
facet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 0 10 0\nvertex 0 0 10\nendloop\nendfacet\n\
endsolid t\n";

const DXF: &str = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0.0\n20\n0.0\n30\n0.0\n11\n10.0\n21\n0.0\n31\n0.0\n0\nENDSEC\n0\nEOF\n";

const BUILD: &str = "status = \"design\"\nassemblies = [\"frame\", \"lamp\"]\n";

const FRAME: &str = "title = \"Frame\"\n\n[[part]]\nname = \"side panel\"\nqty = 2\nprocess = \"laser\"\nsource = \"drawings/side.dxf\"\n\n[[part]]\nname = \"corner bracket\"\nqty = 4\nprocess = \"print\"\nsource = \"stl/bracket.stl\"\n\n[[part]]\nname = \"wood screw\"\nqty = 16\nprocess = \"buy\"\n";

const LAMP: &str = "title = \"Lamp\"\n\n[[part]]\nname = \"led board\"\nqty = 1\nprocess = \"solder\"\n\n[[part]]\nname = \"lamp firmware\"\nqty = 1\nprocess = \"flash\"\n";

fn shelf(name: &str) -> Result<PathBuf, String> {
    let root = scratch(name)?;
    let b = root.join("shelf");
    write(
        &b.join("pack.toml"),
        "kind = \"build\"\nid = \"shelf\"\ntitle = \"shelf\"\nversion = \"0.1.0\"\n",
    )?;
    write(&b.join("build.toml"), BUILD)?;
    write(&b.join("assemblies/frame.toml"), FRAME)?;
    write(&b.join("assemblies/lamp.toml"), LAMP)?;
    write(&b.join("drawings/side.dxf"), DXF)?;
    write(&b.join("stl/bracket.stl"), TETRA)?;
    Ok(root)
}

fn loaded(root: &Path) -> Result<(Pack, Build), String> {
    let pack = scan_dir(root, PackOrigin::Project)
        .packs
        .into_iter()
        .next()
        .ok_or("no pack")?;
    let build = load_build(&pack).map_err(|e| e.to_string())?;
    if !build.problems.is_empty() {
        return Err(format!("build problems: {:?}", build.problems));
    }
    Ok((pack, build))
}

/// Like `loaded`, but a build with problems (a deleted source, say) still loads.
fn loaded_with_problems(root: &Path) -> Result<(Pack, Build), String> {
    let pack = scan_dir(root, PackOrigin::Project)
        .packs
        .into_iter()
        .next()
        .ok_or("no pack")?;
    let build = load_build(&pack).map_err(|e| e.to_string())?;
    Ok((pack, build))
}

fn state_of(root: &Path, assembly: &str, gate: GateId) -> Result<GateState, String> {
    let (pack, build) = loaded_with_problems(root)?;
    let report = gate_report(&pack, &build).map_err(|e| e.to_string())?;
    report
        .assemblies
        .iter()
        .find(|a| a.id == assembly)
        .and_then(|a| a.gates.iter().find(|g| g.gate == gate))
        .map(|g| g.state)
        .ok_or_else(|| format!("no gate {} on {assembly}", gate.as_str()))
}

fn record_lines(root: &Path) -> Result<Vec<String>, String> {
    let path = root.join("shelf/journal").join(GATES_FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(text.lines().map(str::to_string).collect()),
        Err(_) => Ok(Vec::new()),
    }
}

fn cleanup(root: &Path) -> T {
    std::fs::remove_dir_all(root).map_err(|e| e.to_string())
}

#[test]
fn the_seven_gates_have_a_fixed_order_and_stable_names() -> T {
    let names: Vec<&str> = GateId::ALL.iter().map(|g| g.as_str()).collect();
    assert_eq!(
        names,
        [
            "geometry_ready",
            "printable",
            "sliced",
            "toolpath_safe",
            "fabricated",
            "fits",
            "bring_up"
        ]
    );
    for g in GateId::ALL {
        assert_eq!(GateId::parse(g.as_str()), Some(g));
    }
    assert_eq!(GateId::parse("done"), None);
    Ok(())
}

#[test]
fn which_gates_an_assembly_has_follows_the_processes_of_its_parts() -> T {
    let root = shelf("applies")?;
    let (_, build) = loaded(&root)?;
    let frame = build
        .assemblies
        .iter()
        .find(|a| a.id == "frame")
        .ok_or("frame")?;
    let lamp = build
        .assemblies
        .iter()
        .find(|a| a.id == "lamp")
        .ok_or("lamp")?;
    let on = |a, g: GateId| gate_applies(a, g);
    // Frame has a print part and a laser part with files, plus bought screws.
    for g in [
        GateId::GeometryReady,
        GateId::Printable,
        GateId::Sliced,
        GateId::ToolpathSafe,
        GateId::Fabricated,
        GateId::Fits,
    ] {
        assert!(on(frame, g), "frame should have {}", g.as_str());
    }
    assert!(!on(frame, GateId::BringUp));
    // Lamp has no geometry, nothing printed or cut, but is made, fitted and brought up.
    assert!(!on(lamp, GateId::GeometryReady));
    assert!(!on(lamp, GateId::Printable));
    assert!(!on(lamp, GateId::Sliced));
    assert!(!on(lamp, GateId::ToolpathSafe));
    assert!(on(lamp, GateId::Fabricated));
    assert!(on(lamp, GateId::Fits));
    assert!(on(lamp, GateId::BringUp));
    cleanup(&root)
}

#[test]
fn nothing_is_green_before_a_run() -> T {
    let root = shelf("fresh")?;
    let (pack, build) = loaded(&root)?;
    let report = gate_report(&pack, &build).map_err(|e| e.to_string())?;
    assert_eq!(report.assemblies.len(), 2);
    for a in &report.assemblies {
        for g in &a.gates {
            assert_eq!(g.state, GateState::Unrun, "{} {}", a.id, g.gate.as_str());
            assert!(g.last.is_none());
        }
    }
    assert!(report.problems.is_empty());
    cleanup(&root)
}

#[test]
fn a_geometry_run_over_good_files_passes_and_records_what_it_looked_at() -> T {
    let root = shelf("pass")?;
    let (pack, build) = loaded(&root)?;
    let rec = run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    assert_eq!(rec.outcome, GateOutcome::Pass, "detail: {:?}", rec.detail);
    assert_eq!(rec.seq, 1);
    let mut keys: Vec<&str> = rec.inputs.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "assemblies/frame.toml",
            "drawings/side.dxf",
            "stl/bracket.stl"
        ]
    );
    assert_eq!(
        rec.inputs.get("stl/bracket.stl").map(String::as_str),
        Some(
            sha256_file(&root.join("shelf/stl/bracket.stl"))
                .map_err(|e| e.to_string())?
                .as_str()
        )
    );
    assert_eq!(
        state_of(&root, "frame", GateId::GeometryReady)?,
        GateState::Pass
    );
    // Other gates stay unrun; one pass does not turn the rest green.
    assert_eq!(
        state_of(&root, "frame", GateId::Printable)?,
        GateState::Unrun
    );
    cleanup(&root)
}

#[test]
fn an_open_mesh_fails_the_gate_and_says_which_file() -> T {
    let root = shelf("open")?;
    write(&root.join("shelf/stl/bracket.stl"), TETRA_OPEN)?;
    let (pack, build) = loaded(&root)?;
    let rec = run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    assert_eq!(rec.outcome, GateOutcome::Fail);
    assert!(
        rec.detail.iter().any(|d| d.contains("stl/bracket.stl")),
        "{:?}",
        rec.detail
    );
    assert_eq!(
        state_of(&root, "frame", GateId::GeometryReady)?,
        GateState::Fail
    );
    cleanup(&root)
}

#[test]
fn a_dxf_with_no_drawing_in_it_fails_the_gate() -> T {
    let root = shelf("emptydxf")?;
    write(
        &root.join("shelf/drawings/side.dxf"),
        "0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n",
    )?;
    let (pack, build) = loaded(&root)?;
    let rec = run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    assert_eq!(rec.outcome, GateOutcome::Fail);
    assert!(
        rec.detail.iter().any(|d| d.contains("drawings/side.dxf")),
        "{:?}",
        rec.detail
    );
    cleanup(&root)
}

#[test]
fn a_geometry_file_the_tool_cannot_read_is_inconclusive_never_a_pass() -> T {
    let root = shelf("odd")?;
    // A STEP file: the gate has no reader for it yet.
    write(&root.join("shelf/step/bracket.step"), "ISO-10303-21;\n")?;
    write(
        &root.join("shelf/assemblies/frame.toml"),
        &FRAME.replace("stl/bracket.stl", "step/bracket.step"),
    )?;
    let (pack, build) = loaded(&root)?;
    let rec = run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    assert_eq!(rec.outcome, GateOutcome::Inconclusive);
    assert!(rec.detail.iter().any(|d| d.contains("step/bracket.step")));
    assert_eq!(
        state_of(&root, "frame", GateId::GeometryReady)?,
        GateState::Inconclusive
    );
    cleanup(&root)
}

#[test]
fn changing_a_source_file_turns_the_gate_stale() -> T {
    let root = shelf("stale-src")?;
    let (pack, build) = loaded(&root)?;
    run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    assert_eq!(
        state_of(&root, "frame", GateId::GeometryReady)?,
        GateState::Pass
    );
    write(
        &root.join("shelf/stl/bracket.stl"),
        &TETRA.replace("10", "12"),
    )?;
    assert_eq!(
        state_of(&root, "frame", GateId::GeometryReady)?,
        GateState::Stale
    );
    cleanup(&root)
}

#[test]
fn editing_the_assembly_file_turns_the_gate_stale() -> T {
    let root = shelf("stale-asm")?;
    let (pack, build) = loaded(&root)?;
    run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    write(
        &root.join("shelf/assemblies/frame.toml"),
        &FRAME.replace("qty = 4", "qty = 6"),
    )?;
    assert_eq!(
        state_of(&root, "frame", GateId::GeometryReady)?,
        GateState::Stale
    );
    cleanup(&root)
}

#[test]
fn a_deleted_input_turns_the_gate_stale_not_an_error() -> T {
    let root = shelf("stale-del")?;
    let (pack, build) = loaded(&root)?;
    run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    std::fs::remove_file(root.join("shelf/drawings/side.dxf")).map_err(|e| e.to_string())?;
    assert_eq!(
        state_of(&root, "frame", GateId::GeometryReady)?,
        GateState::Stale
    );
    cleanup(&root)
}

#[test]
fn a_gate_with_no_check_behind_it_cannot_be_passed_and_writes_nothing() -> T {
    let root = shelf("nocheck")?;
    let (pack, build) = loaded(&root)?;
    let before = record_lines(&root)?.len();
    // `lamp` has only solder/flash parts, so its first gate is `fabricated` (manual physical step, no check).
    let err = run_gate(&pack, &build, "lamp", GateId::Fabricated);
    assert!(matches!(err, Err(GateError::NoCheck(_))), "{err:?}");
    assert_eq!(
        record_lines(&root)?.len(),
        before,
        "a refused run must leave no record"
    );
    assert_eq!(
        state_of(&root, "lamp", GateId::Fabricated)?,
        GateState::Unrun
    );
    cleanup(&root)
}

#[test]
fn a_gate_waits_for_the_ones_before_it() -> T {
    let root = shelf("blocked")?;
    let (pack, build) = loaded(&root)?;
    let err = run_gate(&pack, &build, "frame", GateId::Printable);
    match err {
        Err(GateError::Blocked(by)) => assert_eq!(by, "geometry_ready"),
        other => return Err(format!("expected Blocked, got {other:?}")),
    }
    assert!(record_lines(&root)?.is_empty());
    cleanup(&root)
}

#[test]
fn a_gate_the_assembly_does_not_have_is_refused() -> T {
    let root = shelf("notapp")?;
    let (pack, build) = loaded(&root)?;
    let err = run_gate(&pack, &build, "lamp", GateId::GeometryReady);
    assert!(
        matches!(err, Err(GateError::NotApplicable { .. })),
        "{err:?}"
    );
    let err = run_gate(&pack, &build, "nope", GateId::GeometryReady);
    assert!(matches!(err, Err(GateError::NoSuchAssembly(_))), "{err:?}");
    cleanup(&root)
}

#[test]
fn a_pack_that_is_not_on_disk_cannot_hold_gate_records() -> T {
    let spec = parse_build(BUILD).map_err(|e| e.to_string())?;
    let frame = parse_assembly("frame", FRAME).map_err(|e| e.to_string())?;
    let build = Build {
        spec,
        assemblies: vec![frame],
        problems: Vec::new(),
    };
    let manifest = makercraft_core::packs::parse_manifest(
        "kind = \"build\"\nid = \"mem\"\ntitle = \"mem\"\nversion = \"0.1.0\"\n",
    )
    .map_err(|e| e.to_string())?;
    assert_eq!(manifest.kind, PackKind::Build);
    let pack = Pack::in_memory(manifest, PackOrigin::Builtin);
    let err = run_gate(&pack, &build, "frame", GateId::GeometryReady);
    assert!(matches!(err, Err(GateError::NotWritable)), "{err:?}");
    Ok(())
}

#[test]
fn every_run_is_kept_in_order_pass_after_fail_included() -> T {
    let root = shelf("history")?;
    write(&root.join("shelf/stl/bracket.stl"), TETRA_OPEN)?;
    let (pack, build) = loaded(&root)?;
    let first =
        run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    assert_eq!(first.outcome, GateOutcome::Fail);
    write(&root.join("shelf/stl/bracket.stl"), TETRA)?;
    let second =
        run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    assert_eq!(second.outcome, GateOutcome::Pass);
    assert_eq!((first.seq, second.seq), (1, 2));
    assert_eq!(
        record_lines(&root)?.len(),
        2,
        "the fail must stay in the history"
    );
    let (pack, build) = loaded(&root)?;
    let report = gate_report(&pack, &build).map_err(|e| e.to_string())?;
    let frame = report
        .assemblies
        .iter()
        .find(|a| a.id == "frame")
        .ok_or("frame")?;
    let geo = frame
        .gates
        .iter()
        .find(|g| g.gate == GateId::GeometryReady)
        .ok_or("geo")?;
    assert_eq!(geo.runs, 2);
    assert_eq!(geo.state, GateState::Pass);
    cleanup(&root)
}

#[test]
fn a_hand_written_pass_with_the_wrong_hashes_is_stale_not_green() -> T {
    let root = shelf("forged")?;
    let line = r#"{"seq":1,"at":"2026-01-01T00:00:00Z","assembly":"frame","gate":"geometry_ready","outcome":"pass","inputs":{"assemblies/frame.toml":"00"},"upstream":{},"checker":"by hand","detail":[]}"#;
    write(
        &root.join("shelf/journal").join(GATES_FILE),
        &format!("{line}\n"),
    )?;
    assert_eq!(
        state_of(&root, "frame", GateId::GeometryReady)?,
        GateState::Stale
    );
    cleanup(&root)
}

#[test]
fn a_damaged_line_is_reported_and_the_rest_still_count() -> T {
    let root = shelf("damaged")?;
    let (pack, build) = loaded(&root)?;
    run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    let path = root.join("shelf/journal").join(GATES_FILE);
    let mut text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    text.push_str("this is not json\n");
    text.push_str(r#"{"seq":3,"at":"x","assembly":"frame","gate":"launch","outcome":"pass","inputs":{},"upstream":{},"checker":"x","detail":[]}"#);
    text.push('\n');
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    let (pack, build) = loaded(&root)?;
    let report = gate_report(&pack, &build).map_err(|e| e.to_string())?;
    assert_eq!(report.problems.len(), 2, "{:?}", report.problems);
    assert!(report.problems.iter().any(|p| p.contains("line 2")));
    assert!(report.problems.iter().any(|p| p.contains("launch")));
    assert_eq!(
        state_of(&root, "frame", GateId::GeometryReady)?,
        GateState::Pass
    );
    cleanup(&root)
}

#[test]
fn rerunning_an_earlier_gate_makes_a_later_record_stale() -> T {
    let root = shelf("cascade")?;
    let (pack, build) = loaded(&root)?;
    run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    // No tool can pass `printable` yet, so write the record a future tool would write, with the
    // true input hashes and the upstream run it was made against.
    let inputs = gate_inputs(&build, "frame", GateId::Printable).map_err(|e| e.to_string())?;
    let mut map = String::new();
    for rel in &inputs {
        let h = sha256_file(&root.join("shelf").join(rel)).map_err(|e| e.to_string())?;
        if !map.is_empty() {
            map.push(',');
        }
        map.push_str(&format!("\"{rel}\":\"{h}\""));
    }
    let line = format!(
        "{{\"seq\":2,\"at\":\"2026-01-01T00:00:00Z\",\"assembly\":\"frame\",\"gate\":\"printable\",\"outcome\":\"pass\",\"inputs\":{{{map}}},\"upstream\":{{\"geometry_ready\":1}},\"checker\":\"future\",\"detail\":[]}}\n"
    );
    let path = root.join("shelf/journal").join(GATES_FILE);
    let mut text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    text.push_str(&line);
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    assert_eq!(
        state_of(&root, "frame", GateId::Printable)?,
        GateState::Pass
    );
    // Run the earlier gate again, even though nothing changed: the later record was made
    // against run 1, so it no longer follows from the latest geometry run.
    let (pack, build) = loaded(&root)?;
    run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    assert_eq!(
        state_of(&root, "frame", GateId::Printable)?,
        GateState::Stale
    );
    cleanup(&root)
}

#[test]
fn a_failed_earlier_gate_turns_later_ones_stale() -> T {
    let root = shelf("failcascade")?;
    let (pack, build) = loaded(&root)?;
    run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    write(&root.join("shelf/stl/bracket.stl"), TETRA_OPEN)?;
    let (pack, build) = loaded(&root)?;
    run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    assert_eq!(
        state_of(&root, "frame", GateId::GeometryReady)?,
        GateState::Fail
    );
    assert_eq!(
        state_of(&root, "frame", GateId::Printable)?,
        GateState::Unrun
    );
    cleanup(&root)
}

#[test]
fn the_command_bus_shows_and_runs_gates() -> T {
    let root = shelf("bus")?;
    let dir = root.to_string_lossy().to_string();
    let shown = dispatch(Command::BuildGates {
        dir: dir.clone(),
        id: "shelf".to_string(),
    });
    assert_eq!(shown["id"], "shelf");
    assert_eq!(shown["assemblies"].as_array().map(Vec::len), Some(2));
    assert_eq!(shown["assemblies"][0]["gates"][0]["state"], "unrun");

    let ran = dispatch(Command::GateRun {
        dir: dir.clone(),
        id: "shelf".to_string(),
        assembly: "frame".to_string(),
        gate: "geometry_ready".to_string(),
        profile: String::new(),
    });
    assert_eq!(ran["outcome"], "pass", "{ran}");
    assert_eq!(ran["seq"], 1);

    let shown = dispatch(Command::BuildGates {
        dir: dir.clone(),
        id: String::new(),
    });
    assert_eq!(shown["assemblies"][0]["gates"][0]["state"], "pass");

    let printable = dispatch(Command::GateRun {
        dir: dir.clone(),
        id: "shelf".to_string(),
        assembly: "frame".to_string(),
        gate: "printable".to_string(),
        profile: "prusa_mk4s".to_string(),
    });
    assert_eq!(printable["outcome"], "pass", "{printable}");
    assert_eq!(printable["seq"], 2);

    let sliced_inconc = dispatch(Command::GateRun {
        dir: dir.clone(),
        id: "shelf".to_string(),
        assembly: "frame".to_string(),
        gate: "sliced".to_string(),
        profile: String::new(),
    });
    assert_eq!(sliced_inconc["outcome"], "inconclusive", "{sliced_inconc}");

    let refused = dispatch(Command::GateRun {
        dir: dir.clone(),
        id: "shelf".to_string(),
        assembly: "lamp".to_string(),
        gate: "fabricated".to_string(),
        profile: String::new(),
    });
    assert!(refused["error"].as_str().is_some(), "{refused}");
    let unknown = dispatch(Command::GateRun {
        dir,
        id: "shelf".to_string(),
        assembly: "frame".to_string(),
        gate: "launch".to_string(),
        profile: String::new(),
    });
    assert!(unknown["error"].as_str().is_some(), "{unknown}");
    cleanup(&root)
}

fn tetra_stl(dx: f32, dy: f32, dz: f32) -> String {
    format!(
        "solid t\n\
facet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex {dx} 0 0\nvertex 0 {dy} 0\nendloop\nendfacet\n\
facet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 0 0 {dz}\nvertex {dx} 0 0\nendloop\nendfacet\n\
facet normal 0 0 0\nouter loop\nvertex 0 0 0\nvertex 0 {dy} 0\nvertex 0 0 {dz}\nendloop\nendfacet\n\
facet normal 0 0 0\nouter loop\nvertex {dx} 0 0\nvertex 0 0 {dz}\nvertex 0 {dy} 0\nendloop\nendfacet\n\
endsolid t\n"
    )
}

#[test]
fn printable_checks_bed_envelope_and_passes_on_larger_printer() -> T {
    let root = shelf("printable_bed")?;
    // 280x280x20 mm closed tetrahedron: too large for Ender-3 (220x220x250), fits Prusa XL (360x360x360).
    write(
        &root.join("shelf/stl/bracket.stl"),
        &tetra_stl(280.0, 280.0, 20.0),
    )?;
    let (pack, build) = loaded(&root)?;
    let geo = run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    assert_eq!(geo.outcome, GateOutcome::Pass);

    let small = run_gate_with_profile(&pack, &build, "frame", GateId::Printable, Some("ender3"))
        .map_err(|e| e.to_string())?;
    assert_eq!(small.outcome, GateOutcome::Fail);
    assert!(
        small.detail.iter().any(|d| d.contains("exceeds")),
        "{small:?}"
    );
    assert_eq!(
        state_of(&root, "frame", GateId::Printable)?,
        GateState::Fail
    );

    let large = run_gate_with_profile(&pack, &build, "frame", GateId::Printable, Some("prusa_xl"))
        .map_err(|e| e.to_string())?;
    assert_eq!(large.outcome, GateOutcome::Pass);
    assert_eq!(large.upstream.get("geometry_ready"), Some(&geo.seq));
    assert_eq!(
        state_of(&root, "frame", GateId::Printable)?,
        GateState::Pass
    );

    // Changing the STL after printable passes makes both geometry_ready and printable stale.
    write(
        &root.join("shelf/stl/bracket.stl"),
        &tetra_stl(20.0, 20.0, 20.0),
    )?;
    assert_eq!(
        state_of(&root, "frame", GateId::GeometryReady)?,
        GateState::Stale
    );
    assert_eq!(
        state_of(&root, "frame", GateId::Printable)?,
        GateState::Stale
    );
    cleanup(&root)
}

#[test]
fn printable_rejects_degenerate_thin_mesh() -> T {
    let root = shelf("printable_thin")?;
    write(
        &root.join("shelf/stl/bracket.stl"),
        &tetra_stl(20.0, 20.0, 0.1),
    )?;
    let (pack, build) = loaded(&root)?;
    run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    let rec = run_gate(&pack, &build, "frame", GateId::Printable).map_err(|e| e.to_string())?;
    assert_eq!(rec.outcome, GateOutcome::Fail);
    assert!(
        rec.detail.iter().any(|d| d.contains("degenerate")),
        "{rec:?}"
    );
    cleanup(&root)
}

#[test]
fn toolpath_safe_lints_cnc_gcode_and_flags_raw_dxf_inconclusive() -> T {
    let root = scratch("toolpath_safe")?;
    let b = root.join("router");
    write(
        &b.join("pack.toml"),
        "kind = \"build\"\nid = \"router\"\ntitle = \"router\"\nversion = \"0.1.0\"\n",
    )?;
    write(
        &b.join("build.toml"),
        "status = \"design\"\nassemblies = [\"plate\", \"raw\"]\n",
    )?;
    write(
        &b.join("assemblies/plate.toml"),
        "title = \"Plate\"\n\n[[part]]\nname = \"base\"\nqty = 1\nprocess = \"mill\"\nsource = \"gcode/base.nc\"\n",
    )?;
    write(
        &b.join("assemblies/raw.toml"),
        "title = \"Raw\"\n\n[[part]]\nname = \"side\"\nqty = 1\nprocess = \"mill\"\nsource = \"dxf/side.dxf\"\n",
    )?;
    // Safe GRBL program inside 300x180x45 envelope
    write(
        &b.join("gcode/base.nc"),
        "G21\nG90\nG0 Z10\nG0 X10 Y10\nG1 Z-2 F200\nG1 X50 Y10 F400\nG0 Z10\nM30\n",
    )?;
    write(&b.join("dxf/side.dxf"), DXF)?;
    let (pack, build) = loaded(&root)?;

    // Raw DXF passes geometry_ready, then toolpath_safe is inconclusive (no CAM G-code yet).
    let raw_geo =
        run_gate(&pack, &build, "raw", GateId::GeometryReady).map_err(|e| e.to_string())?;
    assert_eq!(raw_geo.outcome, GateOutcome::Pass);
    let raw_tp = run_gate(&pack, &build, "raw", GateId::ToolpathSafe).map_err(|e| e.to_string())?;
    assert_eq!(raw_tp.outcome, GateOutcome::Inconclusive);
    assert_eq!(
        state_of(&root, "raw", GateId::ToolpathSafe)?,
        GateState::Inconclusive
    );

    // Plate assembly with safe .nc file passes geometry_ready and toolpath_safe.
    let plate_geo =
        run_gate(&pack, &build, "plate", GateId::GeometryReady).map_err(|e| e.to_string())?;
    assert_eq!(plate_geo.outcome, GateOutcome::Pass);
    let plate_tp =
        run_gate(&pack, &build, "plate", GateId::ToolpathSafe).map_err(|e| e.to_string())?;
    assert_eq!(plate_tp.outcome, GateOutcome::Pass, "{plate_tp:?}");
    assert_eq!(
        state_of(&root, "plate", GateId::ToolpathSafe)?,
        GateState::Pass
    );

    // Replace with out-of-envelope + rapid-plunge G-code: geometry_ready & toolpath_safe go stale,
    // re-running geometry_ready passes syntax, and toolpath_safe fails safety lint.
    write(
        &b.join("gcode/base.nc"),
        "G21\nG90\nG0 X999 Y999 Z-25\nM30\n",
    )?;
    assert_eq!(
        state_of(&root, "plate", GateId::ToolpathSafe)?,
        GateState::Stale
    );
    run_gate(&pack, &build, "plate", GateId::GeometryReady).map_err(|e| e.to_string())?;
    let unsafe_tp =
        run_gate(&pack, &build, "plate", GateId::ToolpathSafe).map_err(|e| e.to_string())?;
    assert_eq!(unsafe_tp.outcome, GateOutcome::Fail, "{unsafe_tp:?}");
    assert!(
        unsafe_tp.detail.iter().any(|d| d.contains("error(s)")),
        "{unsafe_tp:?}"
    );
    assert_eq!(
        state_of(&root, "plate", GateId::ToolpathSafe)?,
        GateState::Fail
    );
    cleanup(&root)
}

#[test]
fn sliced_gate_passes_with_safe_sliced_gcode_and_reports_time_and_mass() -> T {
    let root = shelf("sliced_ok")?;
    let b = root.join("shelf");
    write(
        &b.join("gcode/bracket.gcode"),
        "; generated by PrusaSlicer 2.8.1\n\
; estimated printing time (normal mode) = 45m 0s\n\
; filament used [g] = 18.5\n\
G21\nG90\nG0 Z5\nG1 X50 Y50 F1200\nM104 S210\nM84\n",
    )?;
    let (pack, build) = loaded(&root)?;
    run_gate(&pack, &build, "frame", GateId::GeometryReady).map_err(|e| e.to_string())?;
    run_gate(&pack, &build, "frame", GateId::Printable).map_err(|e| e.to_string())?;
    let sliced = run_gate(&pack, &build, "frame", GateId::Sliced).map_err(|e| e.to_string())?;
    assert_eq!(sliced.outcome, GateOutcome::Pass, "{sliced:?}");
    assert!(
        sliced.detail.iter().any(|d| d.contains("18.5 g")),
        "{sliced:?}"
    );
    assert_eq!(state_of(&root, "frame", GateId::Sliced)?, GateState::Pass);
    cleanup(&root)
}
