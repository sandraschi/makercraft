//! Geometry source adapters (roadmap E2 slice 1): discovery, source-newer-than-output
//! staleness, path confinement, and confirm-gated regeneration.

use makercraft_core::geometry_source::{
    regenerate_geometry, scan_geometry_sources, CadCraftAdapter, GeneratorScriptAdapter,
    GeometrySource, GeometrySourceKind, SolidCraftAdapter, SourceFreshness, StencilCraftAdapter,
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

/// Smallest StencilCraft document the kerf check reads.
fn stencil_doc(doc_kerf: &str, op_kerf: &str) -> String {
    format!(
        r#"{{"kerf": {doc_kerf}, "operations": [{{"kind": "cut", "visible": true, "settings": {{"kerf_mm": {op_kerf}}}}}]}}"#
    )
}

const NO_KERF: &str = r#"{"apply_to_exports": false, "width_mm": 0.0}"#;

#[test]
fn stencilcraft_plans_a_dxf_by_default_and_a_width_limited_plotter_file_for_plt() {
    let root = Path::new("/tmp/project");
    let none = BTreeMap::new();
    let src = "cad/label.stencilcraft";

    for (out, want) in [
        (None, "dxf/label.dxf"),
        (Some("drawings"), "drawings/label.dxf"),
        (Some("dxf/other.DXF"), "dxf/other.DXF"),
    ] {
        let plan = StencilCraftAdapter.plan_command(root, src, out, &none);
        assert_eq!(plan.adapter, GeometrySourceKind::StencilCraft);
        assert_eq!(plan.program, "stencilcraft-cli");
        assert_eq!(plan.args, vec!["run", "--in", src, "--export", want]);
    }

    let plt = StencilCraftAdapter.plan_command(root, src, Some("plt/label.plt"), &none);
    assert_eq!(
        plt.args,
        vec![
            "cut",
            "--in",
            src,
            "--model",
            "graphtec-ce7000-130",
            "--media-size",
            "1270x50000",
            "--out",
            "plt/label.plt"
        ]
    );
}

#[test]
fn stencilcraft_refuses_kerf_parameters_and_other_output_formats() -> T {
    let root = scratch("stencil_refuse")?;
    let doc_on = r#"{"apply_to_exports": true, "width_mm": 0.2}"#;
    write(&root.join("ok.stencilcraft"), &stencil_doc(NO_KERF, "0.0"))?;
    write(&root.join("doc.stencilcraft"), &stencil_doc(doc_on, "0.0"))?;
    write(&root.join("op.stencilcraft"), &stencil_doc(NO_KERF, "0.2"))?;
    write(&root.join("broken.stencilcraft"), "not json")?;
    let none = BTreeMap::new();
    let device = BTreeMap::from([("device".to_string(), "usb".to_string())]);

    let ok = regenerate_geometry(&root, "ok.stencilcraft", &none, None, false)?;
    assert!(ok.dry_run && ok.ok);

    for (src, params, out, want) in [
        ("doc.stencilcraft", &none, None, "kerf"),
        ("op.stencilcraft", &none, None, "kerf"),
        ("broken.stencilcraft", &none, None, "not a readable"),
        ("ok.stencilcraft", &device, None, "no parameters"),
        ("ok.stencilcraft", &none, Some("out/a.svg"), ".dxf or .plt"),
    ] {
        match regenerate_geometry(&root, src, params, out, false) {
            Ok(rep) => return Err(format!("{src} {out:?} was accepted: {rep:?}")),
            Err(e) => assert!(e.contains(want), "{src}: {e}"),
        }
    }
    cleanup(&root)
}

#[test]
fn scan_lists_stencilcraft_sources_and_counts_plotter_files_as_outputs() -> T {
    let root = scratch("stencil_scan")?;
    write(
        &root.join("cad/label.stencilcraft"),
        &stencil_doc(NO_KERF, "0.0"),
    )?;
    write(&root.join("plt/label.plt"), "x")?;
    let rep = scan_geometry_sources(&root)?;
    assert_eq!(rep.sources.len(), 1);
    assert_eq!(rep.sources[0].kind, GeometrySourceKind::StencilCraft);
    assert_eq!(rep.outputs_count, 1);
    assert!(rep
        .adapters
        .iter()
        .any(|a| a.kind == GeometrySourceKind::StencilCraft && a.binary == "stencilcraft-cli"));
    cleanup(&root)
}

/// Runs the real CLI. Skipped, with a note, where StencilCraft is not installed.
#[test]
fn stencilcraft_real_cli_writes_files_and_refuses_a_design_wider_than_the_plotter() -> T {
    let Some(cli) = StencilCraftAdapter.locate() else {
        eprintln!("skipped: stencilcraft-cli is not installed");
        return Ok(());
    };
    let root = scratch("stencil_real")?;
    for (name, width) in [("ok", 1200), ("wide", 1300)] {
        let svg = root.join(format!("{name}.svg"));
        write(
            &svg,
            &format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}mm" height="100mm" viewBox="0 0 {width} 100"><rect x="5" y="5" width="{}" height="80" fill="none" stroke="red"/></svg>"#,
                width - 10
            ),
        )?;
        let made = std::process::Command::new(&cli)
            .arg("import-svg")
            .arg("--in")
            .arg(&svg)
            .arg("--out")
            .arg(root.join(format!("{name}.stencilcraft")))
            .output()
            .map_err(|e| e.to_string())?;
        assert!(made.status.success(), "{made:?}");
    }
    let none = BTreeMap::new();

    let dxf = regenerate_geometry(&root, "ok.stencilcraft", &none, None, true)?;
    assert!(dxf.ok, "{dxf:?}");
    assert!(root.join("dxf/ok.dxf").is_file());

    let plt = regenerate_geometry(&root, "ok.stencilcraft", &none, Some("plt/ok.plt"), true)?;
    assert!(plt.ok, "{plt:?}");
    assert!(root.join("plt/ok.plt").is_file());

    let wide = regenerate_geometry(
        &root,
        "wide.stencilcraft",
        &none,
        Some("plt/wide.plt"),
        true,
    )?;
    assert!(!wide.ok, "{wide:?}");
    assert!(wide.stderr.contains("1270"), "{wide:?}");
    assert!(!root.join("plt/wide.plt").exists());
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

#[test]
fn a_generator_gets_the_packages_it_declares() -> T {
    let root = std::env::temp_dir().join(format!("makercraft-deps-{}", std::process::id()));
    cleanup(&root)?;
    std::fs::create_dir_all(root.join("cad")).map_err(|e| e.to_string())?;
    let put = |file: &str, text: &str| {
        std::fs::write(root.join("cad").join(file), text).map_err(|e| e.to_string())
    };
    let args = || {
        GeneratorScriptAdapter
            .plan_command(&root, "cad/part.py", None, &BTreeMap::new())
            .args
            .join(" ")
    };
    put("part.py", "print(1)\n")?;
    assert_eq!(args(), "run python cad/part.py");
    put("requirements.txt", "ezdxf\n")?;
    assert_eq!(
        args(),
        "run --with-requirements cad/requirements.txt python cad/part.py"
    );
    put(
        "part.py",
        "# /// script\n# dependencies = [\"ezdxf\"]\n# ///\nprint(1)\n",
    )?;
    assert_eq!(args(), "run --script cad/part.py");
    cleanup(&root)
}
