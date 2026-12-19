//! Geometry source adapters (roadmap E2 slice 1): discovery, source-newer-than-output
//! staleness, path confinement, and confirm-gated regeneration.

use makercraft_core::geometry_source::{
    regenerate_geometry, scan_geometry_sources, CadCraftAdapter, GeneratorScriptAdapter,
    GeometrySource, GeometrySourceKind, SolidCraftAdapter, SourceFreshness,
};
use makercraft_core::{dispatch, Command};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

type T = Result<(), String>;

fn scratch(name: &str) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("makercraft-geom-{}-{name}", std::process::id()));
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

fn cleanup(root: &Path) -> T {
    if root.exists() {
        std::fs::remove_dir_all(root).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[test]
fn adapters_plan_expected_cli_commands_with_params() {
    let root = Path::new("/tmp/project");
    let mut params = BTreeMap::new();
    params.insert("keys".to_string(), "30".to_string());

    let py = GeneratorScriptAdapter.plan_command(root, "cad/pedalboard.py", Some("stl"), &params);
    assert_eq!(py.adapter, GeometrySourceKind::GeneratorScript);
    assert_eq!(py.program, "uv");
    assert_eq!(
        py.args,
        vec![
            "run",
            "python",
            "cad/pedalboard.py",
            "--out",
            "stl",
            "--keys",
            "30"
        ]
    );

    // solidcraft-cli run --out takes a file (its extension picks the format), not a folder.
    let solid = SolidCraftAdapter.plan_command(root, "cad/box.sc", Some("stl"), &params);
    assert_eq!(solid.adapter, GeometrySourceKind::SolidCraft);
    assert_eq!(solid.program, "solidcraft-cli");
    assert_eq!(
        solid.args,
        vec![
            "run",
            "cad/box.sc",
            "--param",
            "keys=30",
            "--out",
            "stl/box.stl"
        ]
    );
    let to_step =
        SolidCraftAdapter.plan_command(root, "cad/box.sc", Some("step/box.step"), &params);
    assert_eq!(
        to_step.args.last().map(String::as_str),
        Some("step/box.step")
    );
    let default_out = SolidCraftAdapter.plan_command(root, "cad/box.sc", None, &BTreeMap::new());
    assert_eq!(
        default_out.args,
        vec!["run", "cad/box.sc", "--out", "stl/box.stl"]
    );

    let cad = CadCraftAdapter.plan_command(root, "cad/plate.cadcraft", Some("dxf"), &params);
    assert_eq!(cad.adapter, GeometrySourceKind::CadCraft);
    assert_eq!(cad.program, "cadcraft-cli");
    assert_eq!(
        cad.args,
        vec![
            "export",
            "cad/plate.cadcraft",
            "--param",
            "keys=30",
            "--out",
            "dxf"
        ]
    );
}

#[test]
fn scan_discovers_sources_and_reports_no_outputs_then_fresh_then_stale() -> T {
    let root = scratch("freshness")?;
    write(&root.join("cad/pedalboard.py"), "print('gen')\n")?;
    write(&root.join("cad/bracket.sc"), "{}\n")?;

    let rep1 = scan_geometry_sources(&root)?;
    assert_eq!(rep1.sources.len(), 2);
    assert_eq!(rep1.outputs_count, 0);
    assert_eq!(rep1.freshness, SourceFreshness::NoOutputs);
    assert!(rep1.stale_reason.is_some());

    // Write output after source -> Fresh (sleep 1.1s for filesystem 1s mtime granularity).
    sleep(Duration::from_millis(1100));
    write(&root.join("stl/bracket.stl"), "solid x\nendsolid x\n")?;
    let rep2 = scan_geometry_sources(&root)?;
    assert_eq!(rep2.outputs_count, 1);
    assert_eq!(rep2.freshness, SourceFreshness::Fresh);
    assert!(rep2.stale_reason.is_none());

    // Edit source after output -> StaleSourceNewer.
    sleep(Duration::from_millis(1100));
    write(&root.join("cad/pedalboard.py"), "print('gen v2')\n")?;
    let rep3 = scan_geometry_sources(&root)?;
    assert_eq!(rep3.freshness, SourceFreshness::StaleSourceNewer);
    let reason = rep3.stale_reason.as_deref().unwrap_or("");
    assert!(reason.contains("cad/pedalboard.py"), "{reason}");
    assert!(reason.contains("stl/bracket.stl"), "{reason}");

    cleanup(&root)
}

#[test]
fn regenerate_is_dry_run_by_default_and_refuses_path_traversal() -> T {
    let root = scratch("dry_run")?;
    write(&root.join("cad/part.py"), "print('hi')\n")?;
    let params = BTreeMap::new();

    let dry = regenerate_geometry(&root, "cad/part.py", &params, Some("stl"), false)?;
    assert!(dry.dry_run);
    assert!(!dry.executed);
    assert!(dry.ok);
    assert_eq!(dry.planned.program, "uv");

    let esc = regenerate_geometry(&root, "../outside.py", &params, None, false);
    assert!(esc.is_err(), "path traversal must be refused");

    let esc_out = regenerate_geometry(&root, "cad/part.py", &params, Some("../escape"), false);
    assert!(esc_out.is_err(), "out_dir traversal must be refused");

    cleanup(&root)
}

#[test]
fn command_bus_dispatches_geometry_sources_and_regenerate() -> T {
    let root = scratch("bus")?;
    write(&root.join("cad/hinge.sc"), "{}\n")?;
    let dir = root.to_string_lossy().to_string();

    let listed = dispatch(Command::GeometrySources { dir: dir.clone() });
    assert_eq!(listed["freshness"], "no_outputs", "{listed}");
    assert_eq!(listed["sources"].as_array().map(Vec::len), Some(1));

    let regen = dispatch(Command::GeometryRegenerate {
        dir,
        script: "cad/hinge.sc".to_string(),
        params: BTreeMap::from([("width".to_string(), "42".to_string())]),
        out_dir: "stl".to_string(),
        confirm: false,
    });
    assert_eq!(regen["dry_run"], true, "{regen}");
    assert_eq!(regen["planned"]["program"], "solidcraft-cli");
    assert_eq!(regen["planned"]["args"][5], "stl/hinge.stl", "{regen}");
    cleanup(&root)
}

#[test]
fn openscad_and_unknown_extensions_are_not_solidcraft_sources() {
    assert_eq!(GeometrySourceKind::from_extension("scad"), None);
    assert_eq!(GeometrySourceKind::from_extension("solid"), None);
    assert_eq!(
        GeometrySourceKind::from_extension("SC"),
        Some(GeometrySourceKind::SolidCraft)
    );
    assert_eq!(
        GeometrySourceKind::from_extension("solidcraft"),
        Some(GeometrySourceKind::SolidCraft)
    );
}
