//! Build manifests (roadmap E0 slice 2, section 12.2): a build pack is one physical thing,
//! divided into assemblies, each part naming its process.

use makercraft_core::builds::{load_build, parse_assembly, parse_build, BuildStatus, Process};
use makercraft_core::packs::{fact_summary, scan_dir, Pack, PackError, PackKind, PackOrigin};
use makercraft_core::{dispatch, Command};
use std::path::{Path, PathBuf};

type T = Result<(), String>;

fn scratch(name: &str) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("makercraft-builds-{}-{name}", std::process::id()));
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

fn pack_toml(id: &str) -> String {
    format!("kind = \"build\"\nid = \"{id}\"\ntitle = \"{id}\"\nversion = \"0.1.0\"\n")
}

const BUILD: &str = "status = \"design\"\nsummary = \"A small shelf with a lamp.\"\nassemblies = [\"frame\", \"lamp\"]\n";

const FRAME: &str = "title = \"Frame\"\n\n[[part]]\nname = \"side panel\"\nqty = 2\nprocess = \"laser\"\nsource = \"drawings/side.dxf\"\nmaterial = \"birch plywood 4 mm\"\n\n[[part]]\nname = \"corner bracket\"\nqty = 4\nprocess = \"print\"\nsource = \"stl/bracket.stl\"\n\n[[part]]\nname = \"wood screw 3 x 12\"\nqty = 16\nprocess = \"buy\"\n";

const LAMP: &str = "title = \"Lamp\"\n\n[[part]]\nname = \"led board\"\nqty = 1\nprocess = \"solder\"\n\n[[part]]\nname = \"lamp firmware\"\nqty = 1\nprocess = \"flash\"\noptional = true\n";

/// A complete, valid build on disk. Returns the folder that holds the build folder.
fn shelf(name: &str) -> Result<PathBuf, String> {
    let root = scratch(name)?;
    let b = root.join("shelf");
    write(&b.join("pack.toml"), &pack_toml("shelf"))?;
    write(&b.join("build.toml"), BUILD)?;
    write(&b.join("assemblies/frame.toml"), FRAME)?;
    write(&b.join("assemblies/lamp.toml"), LAMP)?;
    write(&b.join("drawings/side.dxf"), "0\nEOF\n")?;
    write(
        &b.join("stl/bracket.stl"),
        "solid bracket\nendsolid bracket\n",
    )?;
    Ok(root)
}

fn only_pack(root: &Path) -> Result<Pack, String> {
    let scan = scan_dir(root, PackOrigin::Project);
    if !scan.problems.is_empty() {
        return Err(format!("scan problems: {:?}", scan.problems));
    }
    scan.packs
        .into_iter()
        .next()
        .ok_or_else(|| "no pack found".to_string())
}

fn cleanup(root: &Path) -> T {
    std::fs::remove_dir_all(root).map_err(|e| e.to_string())
}

#[test]
fn a_build_file_names_its_status_and_its_assemblies_in_order() -> T {
    let spec = parse_build(BUILD).map_err(|e| e.to_string())?;
    assert_eq!(spec.status, BuildStatus::Design);
    assert_eq!(spec.assemblies, ["frame", "lamp"]);
    assert_eq!(spec.summary, "A small shelf with a lamp.");
    Ok(())
}

#[test]
fn the_three_statuses_are_design_first_article_and_built() {
    for (text, want) in [
        ("design", BuildStatus::Design),
        ("first-article", BuildStatus::FirstArticle),
        ("built", BuildStatus::Built),
    ] {
        let spec = parse_build(&format!("status = \"{text}\"\nassemblies = [\"a\"]\n"));
        assert_eq!(spec.map(|s| s.status).ok(), Some(want), "{text}");
        assert_eq!(want.as_str(), text);
    }
    assert!(parse_build("status = \"done\"\nassemblies = [\"a\"]\n").is_err());
}

#[test]
fn a_build_without_a_status_is_rejected() {
    assert!(parse_build("assemblies = [\"a\"]\n").is_err());
}

#[test]
fn a_build_with_no_assemblies_is_rejected() {
    let res = parse_build("status = \"design\"\nassemblies = []\n");
    assert!(matches!(res, Err(PackError::BadBuild(_))), "got {res:?}");
}

#[test]
fn an_assembly_listed_twice_is_rejected() {
    let res = parse_build("status = \"design\"\nassemblies = [\"frame\", \"frame\"]\n");
    assert!(matches!(res, Err(PackError::BadBuild(_))), "got {res:?}");
}

#[test]
fn an_assembly_name_must_be_a_plain_id_so_it_cannot_point_outside_the_folder() {
    for bad in ["../x", "Frame", "a/b", ""] {
        let res = parse_build(&format!("status = \"design\"\nassemblies = [\"{bad}\"]\n"));
        assert!(
            matches!(res, Err(PackError::BadBuild(_))),
            "{bad:?}: got {res:?}"
        );
    }
}

#[test]
fn an_unknown_field_in_a_build_file_is_rejected() {
    let res = parse_build("status = \"design\"\nassemblies = [\"a\"]\nstauts = \"built\"\n");
    assert!(res.is_err());
}

#[test]
fn an_assembly_lists_parts_with_quantity_and_process() -> T {
    let a = parse_assembly("frame", FRAME).map_err(|e| e.to_string())?;
    assert_eq!(a.id, "frame");
    assert_eq!(a.title, "Frame");
    assert_eq!(a.parts.len(), 3);
    assert_eq!(a.parts[0].name, "side panel");
    assert_eq!(a.parts[0].qty, 2);
    assert_eq!(a.parts[0].process, Process::Laser);
    assert_eq!(a.parts[0].source.as_deref(), Some("drawings/side.dxf"));
    assert!(!a.parts[0].optional);
    Ok(())
}

#[test]
fn every_process_from_the_roadmap_is_accepted() {
    for p in [
        "print", "mill", "laser", "saw", "turn", "buy", "solder", "flash",
    ] {
        let text = format!("[[part]]\nname = \"x\"\nqty = 1\nprocess = \"{p}\"\n");
        let a = parse_assembly("a", &text);
        assert_eq!(a.map(|a| a.parts[0].process.as_str()).ok(), Some(p));
    }
    let bad = parse_assembly("a", "[[part]]\nname = \"x\"\nqty = 1\nprocess = \"glue\"\n");
    assert!(bad.is_err());
}

#[test]
fn a_part_with_quantity_zero_is_rejected() {
    let res = parse_assembly("a", "[[part]]\nname = \"x\"\nqty = 0\nprocess = \"buy\"\n");
    assert!(matches!(res, Err(PackError::BadBuild(_))), "got {res:?}");
}

#[test]
fn a_part_without_a_name_is_rejected() {
    let res = parse_assembly("a", "[[part]]\nname = \" \"\nqty = 1\nprocess = \"buy\"\n");
    assert!(matches!(res, Err(PackError::BadBuild(_))), "got {res:?}");
}

#[test]
fn a_part_source_cannot_leave_the_build_folder() {
    for bad in ["../other/part.stl", "/abs/part.stl", "C:\\part.stl"] {
        let text =
            format!("[[part]]\nname = \"x\"\nqty = 1\nprocess = \"print\"\nsource = '{bad}'\n");
        let res = parse_assembly("a", &text);
        assert!(
            matches!(res, Err(PackError::OutsidePack(_))),
            "{bad:?}: got {res:?}"
        );
    }
}

#[test]
fn an_assembly_with_no_parts_is_rejected() {
    let res = parse_assembly("a", "title = \"Empty\"\n");
    assert!(matches!(res, Err(PackError::BadBuild(_))), "got {res:?}");
}

#[test]
fn a_valid_build_loads_with_all_assemblies_and_no_problems() -> T {
    let root = shelf("valid")?;
    let pack = only_pack(&root)?;
    assert_eq!(pack.manifest.kind, PackKind::Build);
    let build = load_build(&pack).map_err(|e| e.to_string())?;
    assert_eq!(build.assemblies.len(), 2);
    assert_eq!(build.assemblies[0].id, "frame");
    assert_eq!(build.assemblies[1].id, "lamp");
    assert!(build.problems.is_empty(), "{:?}", build.problems);
    cleanup(&root)
}

#[test]
fn totals_count_part_lines_and_pieces_per_process() -> T {
    let root = shelf("totals")?;
    let build = load_build(&only_pack(&root)?).map_err(|e| e.to_string())?;
    let totals = build.totals();
    let get = |p: Process| {
        totals
            .iter()
            .find(|t| t.process == p)
            .map(|t| (t.lines, t.pieces))
    };
    assert_eq!(get(Process::Laser), Some((1, 2)));
    assert_eq!(get(Process::Print), Some((1, 4)));
    assert_eq!(get(Process::Buy), Some((1, 16)));
    assert_eq!(get(Process::Solder), Some((1, 1)));
    assert_eq!(get(Process::Flash), Some((1, 1)));
    assert_eq!(get(Process::Mill), None);
    assert_eq!(build.pieces(), 24);
    cleanup(&root)
}

#[test]
fn loading_a_pack_that_is_not_a_build_is_an_error() -> T {
    let root = scratch("notbuild")?;
    write(
        &root.join("graz/pack.toml"),
        "kind = \"city\"\nid = \"graz\"\ntitle = \"Graz\"\nversion = \"0.1.0\"\n",
    )?;
    let res = load_build(&only_pack(&root)?);
    assert!(matches!(res, Err(PackError::BadBuild(_))), "got {res:?}");
    cleanup(&root)
}

#[test]
fn a_build_pack_without_build_toml_is_an_error() -> T {
    let root = scratch("nobuildfile")?;
    write(&root.join("shelf/pack.toml"), &pack_toml("shelf"))?;
    let res = load_build(&only_pack(&root)?);
    assert!(matches!(res, Err(PackError::NotFound(_))), "got {res:?}");
    cleanup(&root)
}

#[test]
fn a_missing_assembly_file_is_a_problem_and_the_other_assemblies_still_load() -> T {
    let root = shelf("missingasm")?;
    std::fs::remove_file(root.join("shelf/assemblies/lamp.toml")).map_err(|e| e.to_string())?;
    let build = load_build(&only_pack(&root)?).map_err(|e| e.to_string())?;
    assert_eq!(build.assemblies.len(), 1);
    assert_eq!(build.problems.len(), 1, "{:?}", build.problems);
    assert!(build.problems[0].contains("lamp"));
    cleanup(&root)
}

#[test]
fn a_part_whose_source_file_does_not_exist_is_a_problem() -> T {
    let root = shelf("missingsrc")?;
    std::fs::remove_file(root.join("shelf/stl/bracket.stl")).map_err(|e| e.to_string())?;
    let build = load_build(&only_pack(&root)?).map_err(|e| e.to_string())?;
    assert_eq!(build.problems.len(), 1, "{:?}", build.problems);
    assert!(build.problems[0].contains("corner bracket"));
    assert!(build.problems[0].contains("stl/bracket.stl"));
    cleanup(&root)
}

#[test]
fn the_same_part_name_in_two_assemblies_is_a_problem() -> T {
    let root = shelf("dup")?;
    let lamp =
        format!("{LAMP}\n[[part]]\nname = \"corner bracket\"\nqty = 1\nprocess = \"print\"\n");
    write(&root.join("shelf/assemblies/lamp.toml"), &lamp)?;
    let build = load_build(&only_pack(&root)?).map_err(|e| e.to_string())?;
    assert_eq!(build.problems.len(), 1, "{:?}", build.problems);
    assert!(build.problems[0].contains("corner bracket"));
    cleanup(&root)
}

#[test]
fn a_status_beyond_design_with_an_empty_journal_is_a_problem() -> T {
    let root = shelf("nojournal")?;
    write(
        &root.join("shelf/build.toml"),
        &BUILD.replace("design", "built"),
    )?;
    let build = load_build(&only_pack(&root)?).map_err(|e| e.to_string())?;
    assert_eq!(build.problems.len(), 1, "{:?}", build.problems);
    assert!(build.problems[0].contains("journal"));

    write(
        &root.join("shelf/journal/2026-12-14-first-shelf.md"),
        "Built one. It holds.\n",
    )?;
    let again = load_build(&only_pack(&root)?).map_err(|e| e.to_string())?;
    assert!(again.problems.is_empty(), "{:?}", again.problems);
    cleanup(&root)
}

#[test]
fn the_gate_history_does_not_back_a_claim_that_something_was_made() -> T {
    let root = shelf("gatesnotproof")?;
    write(
        &root.join("shelf/build.toml"),
        &BUILD.replace("design", "built"),
    )?;
    // Running a gate writes this file. It records a check of files, not a made or measured
    // thing, so it must not satisfy the journal rule.
    write(&root.join("shelf/journal/gates.jsonl"), "{}\n")?;
    let build = load_build(&only_pack(&root)?).map_err(|e| e.to_string())?;
    assert_eq!(build.problems.len(), 1, "{:?}", build.problems);
    assert!(build.problems[0].contains("journal"));
    cleanup(&root)
}

#[test]
fn toml_files_of_a_build_are_not_counted_as_broken_fact_files() -> T {
    let root = shelf("facts")?;
    // A build folder holds other people's TOML too, such as a firmware crate manifest.
    write(
        &root.join("shelf/firmware/Cargo.toml"),
        "[package]\nname = \"lamp\"\nversion = \"0.1.0\"\n",
    )?;
    let sum = fact_summary(&only_pack(&root)?);
    assert_eq!(sum.unreadable_files, 0, "{sum:?}");
    assert_eq!(sum.published + sum.on_site + sum.unconfirmed, 0);
    cleanup(&root)
}

#[test]
fn a_build_can_still_carry_sourced_facts_under_facts() -> T {
    let root = shelf("buildfacts")?;
    write(
        &root.join("shelf/facts/standards.toml"),
        "[[fact]]\nkey = \"shelf_depth\"\nvalue = \"200 mm\"\nsource = \"measured\"\nchecked = \"2026-12-14\"\nconfidence = \"on-site\"\n",
    )?;
    let sum = fact_summary(&only_pack(&root)?);
    assert_eq!(sum.on_site, 1, "{sum:?}");
    assert_eq!(sum.unreadable_files, 0);
    cleanup(&root)
}

#[test]
fn build_output_folders_are_neither_listed_nor_scanned_for_packs() -> T {
    let root = shelf("target")?;
    write(&root.join("shelf/firmware/target/debug/junk.txt"), "x")?;
    write(
        &root.join("shelf/firmware/target/stray/pack.toml"),
        "not a manifest",
    )?;
    write(
        &root.join("shelf/web/node_modules/dep/pack.toml"),
        "not a manifest",
    )?;

    let scan = scan_dir(&root, PackOrigin::Project);
    assert!(scan.problems.is_empty(), "{:?}", scan.problems);
    assert_eq!(scan.packs.len(), 1);
    let files = scan.packs[0].files();
    assert!(
        !files
            .iter()
            .any(|f| f.contains("/target/") || f.contains("/node_modules/")),
        "{files:?}"
    );
    cleanup(&root)
}

#[test]
fn a_part_source_is_found_by_its_path_not_by_a_capped_file_listing() -> T {
    let root = shelf("hasfile")?;
    let pack = only_pack(&root)?;
    assert!(pack.has_file("stl/bracket.stl"));
    assert!(!pack.has_file("stl/missing.stl"));
    assert!(!pack.has_file("../shelf/stl/bracket.stl"));
    assert!(!pack.has_file("stl"));
    cleanup(&root)
}

#[test]
fn build_show_returns_assemblies_totals_and_problems() -> T {
    let root = shelf("show")?;
    let out = dispatch(Command::BuildShow {
        dir: root.to_string_lossy().to_string(),
        id: "shelf".to_string(),
    });
    assert_eq!(out["id"], "shelf");
    assert_eq!(out["status"], "design");
    assert_eq!(out["assemblies"].as_array().map(Vec::len), Some(2));
    assert_eq!(out["assemblies"][0]["parts"][0]["name"], "side panel");
    assert_eq!(out["pieces"], 24);
    assert_eq!(out["problems"].as_array().map(Vec::len), Some(0));
    let print = out["totals"]
        .as_array()
        .and_then(|t| t.iter().find(|x| x["process"] == "print"))
        .ok_or("no print total")?;
    assert_eq!(print["pieces"], 4);
    cleanup(&root)
}

#[test]
fn build_show_without_an_id_picks_the_build_when_there_is_exactly_one() -> T {
    let root = shelf("single")?;
    let out = dispatch(Command::BuildShow {
        dir: root.to_string_lossy().to_string(),
        id: String::new(),
    });
    assert_eq!(out["id"], "shelf");
    cleanup(&root)
}

#[test]
fn build_show_without_an_id_lists_the_choices_when_there_are_several() -> T {
    let root = shelf("several")?;
    let b = root.join("stand");
    write(&b.join("pack.toml"), &pack_toml("stand"))?;
    write(
        &b.join("build.toml"),
        "status = \"design\"\nassemblies = [\"base\"]\n",
    )?;
    write(
        &b.join("assemblies/base.toml"),
        "[[part]]\nname = \"foot\"\nqty = 4\nprocess = \"print\"\n",
    )?;
    let out = dispatch(Command::BuildShow {
        dir: root.to_string_lossy().to_string(),
        id: String::new(),
    });
    assert!(out["error"].is_string());
    let builds: Vec<&str> = out["builds"]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    assert_eq!(builds, ["shelf", "stand"]);
    cleanup(&root)
}

#[test]
fn build_show_for_an_unknown_id_is_an_error_not_an_empty_build() -> T {
    let root = shelf("unknown")?;
    let out = dispatch(Command::BuildShow {
        dir: root.to_string_lossy().to_string(),
        id: "nope".to_string(),
    });
    assert!(out["error"].is_string());
    assert!(out["assemblies"].is_null());
    cleanup(&root)
}
