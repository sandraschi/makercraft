//! The checks that work on a whole build: its `[limits]` (E15), regenerate and audit (E2), and
//! slicing plate by plate (E3).

use makercraft_core::limits_check::Measured;
use makercraft_core::plate_slicing::{plates_for, slice_plates_with, PlateParams, PLATES_FILE};
use makercraft_core::regen_audit::{compare, snapshot, FileChange, RegenAuditParams};
use makercraft_core::{dispatch, parse_stl, Command, MachineProfile};
use serde_json::Value;
use std::cell::Cell;
use std::path::{Path, PathBuf};

type T = Result<(), String>;

fn scratch(name: &str) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("makercraft-checks-{}-{name}", std::process::id()));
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

/// A closed box with one corner in the origin.
fn box_stl(x: f64, y: f64, z: f64) -> String {
    let v = |i: usize| {
        [
            if i & 1 == 1 { x } else { 0.0 },
            if i & 2 == 2 { y } else { 0.0 },
            if i & 4 == 4 { z } else { 0.0 },
        ]
    };
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut out = String::from("solid box\n");
    for [a, b, c, d] in quads {
        for tri in [[a, b, c], [a, c, d]] {
            out.push_str("facet normal 0 0 0\nouter loop\n");
            for i in tri {
                let p = v(i);
                out.push_str(&format!("vertex {} {} {}\n", p[0], p[1], p[2]));
            }
            out.push_str("endloop\nendfacet\n");
        }
    }
    out + "endsolid box\n"
}

/// One build with one printed bracket (`qty` pieces) and the given `[limits]` lines.
fn build(name: &str, limits: &str, stl: &str, qty: u32) -> Result<PathBuf, String> {
    // The folder of a pack is named after its id.
    let root = scratch(name)?.join("stand");
    write(
        &root.join("pack.toml"),
        "kind = \"build\"\nid = \"stand\"\ntitle = \"stand\"\nversion = \"0.1.0\"\n",
    )?;
    let limits = if limits.is_empty() {
        String::new()
    } else {
        format!("\n[limits]\n{limits}")
    };
    write(
        &root.join("build.toml"),
        &format!("status = \"design\"\nassemblies = [\"frame\"]\n{limits}"),
    )?;
    write(
        &root.join("assemblies/frame.toml"),
        &format!("[[part]]\nname = \"bracket\"\nqty = {qty}\nprocess = \"print\"\nsource = \"stl/bracket.stl\"\n"),
    )?;
    write(&root.join("stl/bracket.stl"), stl)?;
    Ok(root)
}

fn limits(root: &Path, measured: Measured, confirm: bool) -> Value {
    dispatch(Command::BuildLimits {
        dir: root.display().to_string(),
        id: "stand".to_string(),
        measured,
        confirm,
    })
}

fn states(out: &Value) -> Vec<String> {
    out["report"]["limits"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .map(|r| r["state"].as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn only_a_measurement_passes_a_limit_and_a_changed_part_makes_it_stale() -> T {
    let root = build(
        "limits",
        "max_length_mm = 100\nmax_weight_g = 500\nruntime_h = 8\n",
        &box_stl(20.0, 20.0, 5.0),
        2,
    )?;
    let first = limits(&root, Measured::default(), false);
    assert_eq!(states(&first), ["unmeasured"; 3], "{first}");
    assert_eq!(first["report"]["outcome"], "inconclusive");

    let measured = Measured {
        length_mm: Some(98.5),
        weight_g: Some(320.0),
        runtime_h: Some(9.0),
        ..Measured::default()
    };
    // Without confirm nothing is written.
    limits(&root, measured.clone(), false);
    assert!(!root.join("journal/limits.jsonl").exists());
    let done = limits(&root, measured, true);
    assert_eq!(states(&done), ["pass"; 3], "{done}");
    assert_eq!(done["report"]["outcome"], "pass");

    // A second measurement of one value keeps the others. Runtime is a minimum.
    let short = limits(
        &root,
        Measured {
            runtime_h: Some(7.5),
            ..Measured::default()
        },
        true,
    );
    assert_eq!(states(&short), ["pass", "pass", "fail"], "{short}");
    assert_eq!(short["report"]["outcome"], "fail");

    write(&root.join("stl/bracket.stl"), &box_stl(21.0, 20.0, 5.0))?;
    let changed = limits(&root, Measured::default(), false);
    assert_eq!(states(&changed), ["stale"; 3], "{changed}");

    let bad = limits(
        &root,
        Measured {
            weight_g: Some(-1.0),
            ..Measured::default()
        },
        true,
    );
    assert!(bad["error"].as_str().is_some(), "{bad}");
    // The gate report carries the limits too.
    let gates = dispatch(Command::BuildGates {
        dir: root.display().to_string(),
        id: "stand".to_string(),
    });
    assert_eq!(gates["limits"]["outcome"], "inconclusive", "{gates}");
    Ok(())
}

#[test]
fn parts_alone_can_break_a_limit_or_put_it_at_risk() -> T {
    let size = "max_length_mm = 100\nmax_width_mm = 100\nmax_height_mm = 50\n";
    // 160 mm is longer than the diagonal of 100 x 100 x 50 mm.
    let big = build("limits-big", size, &box_stl(160.0, 5.0, 5.0), 1)?;
    assert_eq!(
        states(&limits(&big, Measured::default(), false)),
        ["fail"; 3]
    );
    // 110 mm fits a 100 x 100 x 50 box only at an angle.
    let long = build("limits-long", size, &box_stl(110.0, 5.0, 5.0), 1)?;
    assert_eq!(
        states(&limits(&long, Measured::default(), false)),
        ["at_risk"; 3]
    );
    let heavy = build(
        "limits-heavy",
        "max_weight_g = 100\n",
        &box_stl(50.0, 50.0, 50.0),
        4,
    )?;
    assert_eq!(
        states(&limits(&heavy, Measured::default(), false)),
        ["at_risk"]
    );
    // No limits: said, not judged.
    let none = limits(
        &build("limits-none", "", &box_stl(9.0, 9.0, 9.0), 1)?,
        Measured::default(),
        false,
    );
    assert!(none["report"].is_null(), "{none}");
    Ok(())
}

#[test]
fn a_torn_journal_line_hides_nothing() -> T {
    let root = build(
        "limits-torn",
        "max_weight_g = 300\n",
        &box_stl(9.0, 9.0, 9.0),
        1,
    )?;
    let weigh = |g: f64| {
        limits(
            &root,
            Measured {
                weight_g: Some(g),
                ..Measured::default()
            },
            true,
        )
    };
    assert_eq!(states(&weigh(250.0)), ["pass"]);
    let log = root.join("journal/limits.jsonl");
    let text = std::fs::read_to_string(&log).map_err(|e| e.to_string())?;
    write(&log, &format!("{text}{{\"seq\":2,\"at\":\"20"))?;
    let torn = limits(&root, Measured::default(), false);
    assert_eq!(torn["report"]["outcome"], "inconclusive", "{torn}");
    assert_eq!(states(&weigh(900.0)), ["fail"]);
    Ok(())
}

#[test]
fn compare_names_new_changed_unchanged_and_removed_files() -> T {
    let root = scratch("compare")?;
    let printer = MachineProfile::default_printer();
    for f in ["same", "grows", "goes"] {
        write(
            &root.join(format!("stl/{f}.stl")),
            &box_stl(10.0, 10.0, 10.0),
        )?;
    }
    let before = snapshot(&root, "", &printer);
    write(&root.join("stl/grows.stl"), &box_stl(10.0, 10.0, 20.0))?;
    write(&root.join("stl/too_long.stl"), &box_stl(400.0, 10.0, 10.0))?;
    std::fs::remove_file(root.join("stl/goes.stl")).map_err(|e| e.to_string())?;
    let files = compare(&before, &snapshot(&root, "", &printer));
    let changes: Vec<(&str, FileChange)> =
        files.iter().map(|f| (f.path.as_str(), f.change)).collect();
    assert_eq!(
        changes,
        [
            ("stl/goes.stl", FileChange::Removed),
            ("stl/grows.stl", FileChange::Changed),
            ("stl/same.stl", FileChange::Unchanged),
            ("stl/too_long.stl", FileChange::New),
        ]
    );
    let volumes = files[1]
        .before
        .iter()
        .chain(&files[1].now)
        .map(|c| c.volume_cm3)
        .collect::<Vec<_>>();
    assert_eq!(volumes, [Some(1.0), Some(2.0)]);
    assert_eq!(files[3].now.as_ref().and_then(|c| c.ok), Some(false));
    Ok(())
}

/// Writes `stl/bracket.stl`, a box of `--height` mm.
const GENERATOR: &str = r#"import argparse, itertools
p = argparse.ArgumentParser(); p.add_argument("--height", type=float, default=5.0)
h = p.parse_args().height
v = lambda i: (20.0 * (i & 1), 20.0 * (i >> 1 & 1), h * (i >> 2 & 1))
quads = [(0,2,3,1),(4,5,7,6),(0,1,5,4),(2,6,7,3),(0,4,6,2),(1,3,7,5)]
tris = itertools.chain.from_iterable(((a,b,c),(a,c,d)) for a,b,c,d in quads)
with open("stl/bracket.stl", "w", newline="\n") as f:
    f.write("solid b\n")
    for t in tris:
        f.write("facet normal 0 0 0\nouter loop\n")
        for i in t: f.write("vertex %g %g %g\n" % v(i))
        f.write("endloop\nendfacet\n")
    f.write("endsolid b\n")
"#;

#[test]
fn a_parameter_change_regenerates_and_audits_in_one_command() -> T {
    let root = build("regen", "", &box_stl(20.0, 20.0, 5.0), 1)?;
    write(&root.join("cad/bracket.py"), GENERATOR)?;
    let run = |height: &str, confirm: bool| {
        dispatch(Command::GeometryRegenerateAudit {
            params: Box::new(RegenAuditParams {
                dir: root.display().to_string(),
                script: "cad/bracket.py".to_string(),
                params: [("height".to_string(), height.to_string())].into(),
                confirm,
                ..RegenAuditParams::default()
            }),
        })
    };
    let dry = run("30", false);
    assert_eq!(dry["regenerate"]["executed"], false, "{dry}");
    assert_eq!(dry["changed"], 0);
    assert!(!root.join("journal").exists());

    let tools = dispatch(Command::GeometrySources {
        dir: root.display().to_string(),
    });
    if tools["sources"][0]["tool_available"] != true {
        eprintln!("skipped: uv is not installed, so no generator can run");
        return Ok(());
    }
    let out = run("30", true);
    assert_eq!(out["ok"], true, "{out:#}");
    let file = &out["files"][0];
    assert_eq!(file["change"], "changed");
    assert_eq!(file["before"]["size_mm"][2], 5.0);
    assert_eq!(file["now"]["size_mm"][2], 30.0);
    let gates: Vec<_> = out["gates"]
        .as_array()
        .map(|g| g.iter().map(|g| (&g["gate"], &g["outcome"])).collect())
        .unwrap_or_default();
    assert_eq!(gates.len(), 2, "{out:#}");
    assert!(gates.iter().all(|(_, o)| **o == "pass"));

    // An assembly nobody can read, then a part the generator took away: neither is ok.
    let asm = std::fs::read_to_string(root.join("assemblies/frame.toml"));
    let asm = asm.map_err(|e| e.to_string())?;
    write(
        &root.join("assemblies/frame.toml"),
        "[[part]]\nqty = three\n",
    )?;
    let unread = run("31", true);
    assert_eq!(unread["ok"], false, "{unread:#}");
    write(&root.join("assemblies/frame.toml"), &asm)?;
    write(
        &root.join("cad/bracket.py"),
        "import os\nos.remove('stl/bracket.stl')\nopen('stl/other.stl', 'w').write(open('keep.txt').read())\n",
    )?;
    write(&root.join("keep.txt"), &box_stl(9.0, 9.0, 9.0))?;
    let gone = dispatch(Command::GeometryRegenerateAudit {
        params: Box::new(RegenAuditParams {
            dir: root.display().to_string(),
            script: "cad/bracket.py".to_string(),
            confirm: true,
            ..RegenAuditParams::default()
        }),
    });
    assert_eq!(gone["regenerate"]["ok"], true, "{gone:#}");
    assert_eq!(gone["ok"], false, "{gone:#}");
    assert_eq!(gone["gates"][0]["outcome"], "fail", "{gone:#}");
    // Doing it again changes no file, but the part is still missing.
    write(&root.join("cad/bracket.py"), "print('nothing')\n")?;
    let again = run("31", true);
    assert_eq!(
        (&again["changed"], &again["ok"]),
        (&0.into(), &false.into()),
        "{again:#}"
    );
    write(&root.join("cad/bracket.py"), GENERATOR)?;

    // Taller than the printer: the report and the printable gate both say so.
    let tall = run("900", true);
    assert_eq!(tall["ok"], false);
    assert_eq!(tall["gates"][1]["outcome"], "fail", "{tall:#}");
    let again = run("900", true);
    assert_eq!(again["changed"], 0);
    assert!(again["notes"][0]
        .as_str()
        .is_some_and(|n| n.contains("No output file changed")));
    Ok(())
}

const SAFE: &str = "G21\nG90\nG28\nG1 Z0.2 F300\nG1 X50 Y50 E2 F1200\n\
; estimated printing time (normal mode) = 1h 30m 0s\n; filament used [g] = 12.50\n";

/// Stands in for the slicer: writes `text` to the `--output` file.
fn fake(text: &str, command: &[String], cwd: &Path) -> T {
    let at = command
        .iter()
        .position(|a| a == "--output")
        .ok_or("no --output")?;
    let input = command.last().ok_or("no input")?;
    if !cwd.join(input).is_file() {
        return Err(format!("{input} was not written"));
    }
    write(&cwd.join(&command[at + 1]), text)
}

fn sliced(root: &Path) -> Value {
    for gate in ["geometry_ready", "printable"] {
        let _ = dispatch(Command::GateRun {
            dir: root.display().to_string(),
            id: "stand".to_string(),
            assembly: "frame".to_string(),
            gate: gate.to_string(),
            profile: String::new(),
        });
    }
    dispatch(Command::GateRun {
        dir: root.display().to_string(),
        id: "stand".to_string(),
        assembly: "frame".to_string(),
        gate: "sliced".to_string(),
        profile: String::new(),
    })
}

#[test]
fn a_project_is_sliced_plate_by_plate_and_the_gate_reads_the_record() -> T {
    // 90 x 60 mm on a 220 x 220 bed: ten do not fit on one plate.
    let root = build("plates", "", &box_stl(90.0, 60.0, 10.0), 10)?;
    let mut p = PlateParams {
        dir: root.display().to_string(),
        ..PlateParams::default()
    };
    let never = |_: &[String], _: &Path| Err("a dry run must not slice".to_string());
    let dry = slice_plates_with(&p, "slicer", &never)?;
    assert!(dry.ok && !dry.executed && !root.join("plates").exists());
    assert_eq!(dry.total_parts, 10);

    p.confirm = true;
    let runs = Cell::new(0);
    let rep = slice_plates_with(&p, "slicer", &|c, d| {
        runs.set(runs.get() + 1);
        fake(SAFE, c, d)
    })?;
    assert!(rep.ok, "{rep:#?}");
    assert_eq!(runs.get(), rep.plates.len());
    assert!(rep.plates.len() > 1);
    assert_eq!(rep.quantities_from, "build stand");
    let n = rep.plates.len() as f64;
    assert_eq!(rep.total_hours, Some(1.5 * n));
    assert_eq!(rep.total_filament_g, Some(12.5 * n));
    assert!(rep.plates.iter().all(|p| p.hours_from == "slicer"));
    let command = rep.commands[0].join(" ");
    for want in [
        "--dont-arrange",
        "--bed-shape 0x0,220x0,220x220,0x220",
        "--layer-height 0.20",
    ] {
        assert!(command.contains(want), "{command}");
    }

    // Every plate file holds its pieces, on the bed, apart from each other.
    for plate in &rep.plates {
        let bytes = std::fs::read(root.join(&plate.stl)).map_err(|e| e.to_string())?;
        let mesh = parse_stl("plate", &bytes).map_err(|e| e.to_string())?;
        let pieces: u32 = plate.parts.values().sum();
        assert_eq!(mesh.triangles.len(), 12 * pieces as usize);
        assert!(mesh.min[0] >= 7.9 && mesh.min[1] >= 7.9 && mesh.min[2] == 0.0);
        assert!(mesh.max[0] <= 212.1 && mesh.max[1] <= 212.1);
        assert!(makercraft_core::project::mesh_topology(&mesh).closed());
        let volume = makercraft_core::project::analyze_stl_geometry(&mesh).0;
        assert!((volume - 54.0 * f64::from(pieces)).abs() < 0.1, "{volume}");
    }

    let gate = sliced(&root);
    assert_eq!(gate["outcome"], "pass", "{gate}");
    // More pieces than were sliced, a changed part, a swapped G-code file: no pass.
    assert!(plates_for(&root, "stl/bracket.stl", 11).is_err());
    write(&root.join(&rep.plates[0].gcode), "G28\n")?;
    assert!(plates_for(&root, "stl/bracket.stl", 10).is_err());
    assert_eq!(sliced(&root)["outcome"], "fail");
    Ok(())
}

/// Slices with a stand-in that writes safe G-code.
fn slice(root: &Path) -> Result<makercraft_core::plate_slicing::PlatesReport, String> {
    let p = PlateParams {
        dir: root.display().to_string(),
        confirm: true,
        ..PlateParams::default()
    };
    slice_plates_with(&p, "slicer", &|c, d| fake(SAFE, c, d))
}

/// PrusaSlicer 2.9.8 without a config writes the volume and a weight of 0.
#[test]
fn a_missing_filament_density_does_not_hide_the_weight() -> T {
    let root = build("plates-weight", "", &box_stl(20.0, 20.0, 5.0), 1)?;
    let p = PlateParams {
        dir: root.display().to_string(),
        confirm: true,
        ..PlateParams::default()
    };
    let text = SAFE.replace(
        "; filament used [g] = 12.50",
        "; filament used [cm3] = 100.00\n; total filament used [g] = 0.00",
    );
    let rep = slice_plates_with(&p, "slicer", &|c, d| fake(&text, c, d))?;
    assert_eq!(rep.total_filament_g, Some(124.0));
    assert!(rep.notes.iter().any(|n| n.contains("counted as PLA")));
    Ok(())
}

#[test]
fn nothing_is_sliced_from_a_build_that_cannot_be_read_in_full() -> T {
    let root = build("plates-unread", "", &box_stl(20.0, 20.0, 5.0), 4)?;
    write(
        &root.join("build.toml"),
        "status = \"design\"\nassemblies = [\"frame\", \"arm\"]\n",
    )?;
    write(
        &root.join("assemblies/arm.toml"),
        "[[part]]\nname = \"arm\"\nqty = three\nprocess = \"print\"\nsource = \"stl/arm.stl\"\n",
    )?;
    assert!(slice(&root).is_err_and(|e| e.contains("arm.toml")));
    write(
        &root.join("pack.toml"),
        "kind = \"build\"\nid = \"other\"\n",
    )?;
    assert!(
        slice(&root).is_err(),
        "a broken pack is not an ordinary folder"
    );
    Ok(())
}

#[test]
fn files_of_the_user_are_never_overwritten() -> T {
    let root = build("plates-own", "", &box_stl(20.0, 20.0, 5.0), 1)?;
    write(&root.join("gcode/plate_01.gcode"), "G28 ; mine\n")?;
    assert!(slice(&root).is_err_and(|e| e.contains("gcode/plate_01.gcode")));
    let kept = std::fs::read_to_string(root.join("gcode/plate_01.gcode"));
    assert_eq!(kept.map_err(|e| e.to_string())?, "G28 ; mine\n");
    std::fs::remove_file(root.join("gcode/plate_01.gcode")).map_err(|e| e.to_string())?;
    // Its own files it may replace, as often as wanted.
    assert!(slice(&root)?.ok && slice(&root)?.ok);

    write(
        &root.join("assemblies/frame.toml"),
        "[[part]]\nname = \"p\"\nqty = 1\nprocess = \"print\"\nsource = \"plates/plate_01.stl\"\n",
    )?;
    assert!(slice(&root).is_err_and(|e| e.contains("part of this project")));
    Ok(())
}

#[test]
fn a_run_that_was_cut_off_can_be_repeated_and_extra_plates_go_away() -> T {
    let root = build("plates-cut", "", &box_stl(90.0, 60.0, 10.0), 14)?;
    let record = root.join("plates/plates.json");
    let p = PlateParams {
        dir: root.display().to_string(),
        confirm: true,
        ..PlateParams::default()
    };
    // What is on disk while the second plate is being sliced.
    let seen = std::cell::RefCell::new(String::new());
    let rep = slice_plates_with(&p, "slicer", &|c, d| {
        if c.join(" ").contains("plate_02.gcode") {
            *seen.borrow_mut() = std::fs::read_to_string(&record).map_err(|e| e.to_string())?;
        }
        fake(SAFE, c, d)
    })?;
    assert!(rep.plates.len() == 3 && !seen.borrow().is_empty());
    std::fs::remove_file(root.join("gcode/plate_03.gcode")).map_err(|e| e.to_string())?;
    std::fs::remove_file(root.join("plates/plate_03.stl")).map_err(|e| e.to_string())?;
    write(&record, &seen.borrow())?;
    write(&root.join("gcode/plate_02.gcode"), "G28\nG1 X")?;
    assert!(
        plates_for(&root, "stl/bracket.stl", 14).is_err(),
        "half a run"
    );
    let rep = slice(&root)?;
    assert!(rep.ok && !root.join("plates/plates.json.tmp").exists());
    // Half written or made by hand meanwhile, nobody can tell: it is still there.
    let kept = std::fs::read_dir(root.join("gcode"))
        .map_err(|e| e.to_string())?
        .flatten()
        .find(|f| f.file_name().to_string_lossy().ends_with(".kept"))
        .ok_or("the unclear file is gone")?;
    let text = std::fs::read_to_string(kept.path()).map_err(|e| e.to_string())?;
    assert_eq!(text, "G28\nG1 X");
    assert!(rep.notes.iter().any(|n| n.contains(".kept")));

    let set_qty = |qty: u32| {
        write(
            &root.join("assemblies/frame.toml"),
            &format!("[[part]]\nname = \"b\"\nqty = {qty}\nprocess = \"print\"\nsource = \"stl/bracket.stl\"\n"),
        )
    };
    // Fewer plates: the extra ones go, except one that was changed by hand.
    write(&root.join("gcode/plate_03.gcode"), "G28 ; mine\n")?;
    set_qty(1)?;
    assert!(slice(&root)?.ok);
    assert!(
        !root.join("gcode/plate_02.gcode").exists() && !root.join("plates/plate_03.stl").exists()
    );
    assert!(root.join("gcode/plate_03.gcode").exists());
    set_qty(14)?;
    assert!(slice(&root).is_err_and(|e| e.contains("gcode/plate_03.gcode")));
    std::fs::remove_file(root.join("gcode/plate_03.gcode")).map_err(|e| e.to_string())?;
    assert!(slice(&root)?.ok);
    Ok(())
}

#[test]
fn the_sliced_gate_follows_the_gcode_and_ignores_other_parts_plates() -> T {
    let root = build("plates-gate", "", &box_stl(20.0, 20.0, 5.0), 1)?;
    assert!(slice(&root)?.ok);
    assert_eq!(sliced(&root)["outcome"], "pass");
    let state = || {
        let out = dispatch(Command::BuildGates {
            dir: root.display().to_string(),
            id: "stand".to_string(),
        });
        out["assemblies"][0]["gates"][2]["state"].clone()
    };
    assert_eq!(state(), "pass");
    // A record of an older version does not say which G-code it judged.
    let log = root.join("journal/gates.jsonl");
    let text = std::fs::read_to_string(&log).map_err(|e| e.to_string())?;
    let mut old = String::new();
    for line in text.lines() {
        let mut rec: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        rec.as_object_mut().and_then(|r| r.remove("judged"));
        old += &format!("{rec}\n");
    }
    write(&log, &old)?;
    assert_eq!(state(), "stale");
    write(&log, &text)?;
    write(&root.join("gcode/plate_01.gcode"), "G28\nG1 X900 F1200\n")?;
    assert_eq!(state(), "stale");

    // A part named like a plate file does not get the G-code of that plate.
    assert!(slice(&root).is_err());
    std::fs::remove_file(root.join("gcode/plate_01.gcode")).map_err(|e| e.to_string())?;
    assert!(slice(&root)?.ok);
    write(&root.join("stl/plate_01.stl"), &box_stl(9.0, 9.0, 9.0))?;
    write(
        &root.join("assemblies/frame.toml"),
        "[[part]]\nname = \"p\"\nqty = 1\nprocess = \"print\"\nsource = \"stl/plate_01.stl\"\n",
    )?;
    assert_eq!(sliced(&root)["outcome"], "inconclusive");
    Ok(())
}

#[test]
fn the_parts_list_gives_each_file_its_own_row() -> T {
    let root = scratch("plates-bom")?;
    for f in ["arm", "arm_left", "bracket", "clip"] {
        write(&root.join(format!("stl/{f}.stl")), &box_stl(9.0, 9.0, 9.0))?;
    }
    write(
        &root.join("bom.csv"),
        "kind,part,qty\nprinted,arm_left.stl,2\nprinted,arm.stl,10\nprinted,hook.stl,5\nprinted,wall bracket (bracket),4\nprinted,clip.stl,10 pcs\n",
    )?;
    let rep = slice(&root)?;
    assert!(!rep.ok);
    assert_eq!(rep.left_out.len(), 2, "{:?}", rep.left_out);
    let all = rep
        .plates
        .iter()
        .fold(std::collections::BTreeMap::new(), |mut m, p| {
            for (k, n) in &p.parts {
                *m.entry(k.as_str()).or_insert(0) += n;
            }
            m
        });
    let want = [
        ("stl/arm.stl", 10),
        ("stl/arm_left.stl", 2),
        ("stl/bracket.stl", 4),
    ];
    assert_eq!(all.into_iter().collect::<Vec<_>>(), want);
    Ok(())
}

#[test]
fn unsafe_missing_and_unprintable_results_are_not_ok() -> T {
    let root = build("plates-bad", "", &box_stl(90.0, 60.0, 10.0), 1)?;
    let mut p = PlateParams {
        dir: root.display().to_string(),
        confirm: true,
        ..PlateParams::default()
    };
    let off_bed = slice_plates_with(&p, "slicer", &|c, d| {
        fake("G21\nG90\nG28\nG1 X900 Y10 E1 F1200\n", c, d)
    })?;
    assert!(!off_bed.ok && off_bed.plates[0].safe == Some(false));
    assert!(!off_bed.plates[0].errors.is_empty());
    assert_eq!(off_bed.plates[0].hours_from, "safety_check");

    // A slicer that reports success and writes nothing must not pass with the old file.
    let silent = slice_plates_with(&p, "slicer", &|_, _| Ok(()))?;
    assert!(!silent.ok, "{silent:#?}");
    assert!(root.join(PLATES_FILE).is_file());

    write(&root.join("stl/bracket.stl"), &box_stl(500.0, 60.0, 10.0))?;
    let too_big = slice_plates_with(&p, "slicer", &|c, d| fake(SAFE, c, d));
    assert!(too_big.is_err_and(|e| e.contains("nothing to slice")));
    p.profile = "cnc".to_string();
    let mill = slice_plates_with(&p, "slicer", &|_, _| Ok(()));
    assert!(mill.is_err_and(|e| e.contains("not a printer")));
    p.profile = String::new();
    p.config = "../printer.ini".to_string();
    let outside = slice_plates_with(&p, "slicer", &|_, _| Ok(()));
    assert!(outside.is_err_and(|e| e.contains("no slicer config")));
    Ok(())
}
