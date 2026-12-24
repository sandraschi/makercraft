//! Pack system (roadmap E0): manifests, validation, scanning, layering, built-in packs.
//!
//! Packs are data, never code. Every test here names the behaviour it pins down.

use chrono::NaiveDate;
use makercraft_core::packs::{
    builtin_pack_count, builtin_packs, parse_facts, parse_manifest, read_pack_file, resolve,
    scan_dir, Pack, PackError, PackKind, PackOrigin, ReviewState,
};
use makercraft_core::{dispatch, Command};
use std::path::{Path, PathBuf};

type T = Result<(), String>;

const MINIMAL: &str = "kind = \"city\"\nid = \"graz\"\ntitle = \"Graz\"\nversion = \"0.1.0\"\n";

fn day(y: i32, m: u32, d: u32) -> Result<NaiveDate, String> {
    NaiveDate::from_ymd_opt(y, m, d).ok_or_else(|| format!("bad test date {y}-{m}-{d}"))
}

/// A fresh, empty folder under the system temp dir, unique per test.
fn scratch(name: &str) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!("makercraft-packs-{}-{name}", std::process::id()));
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

fn manifest(kind: &str, id: &str, extra: &str) -> String {
    format!("kind = \"{kind}\"\nid = \"{id}\"\ntitle = \"{id}\"\nversion = \"0.1.0\"\n{extra}")
}

fn pack(kind: &str, id: &str, extra: &str, origin: PackOrigin) -> Result<Pack, String> {
    let m = parse_manifest(&manifest(kind, id, extra)).map_err(|e| e.to_string())?;
    Ok(Pack::in_memory(m, origin))
}

#[test]
fn minimal_manifest_parses_and_language_defaults_to_english() -> T {
    let m = parse_manifest(MINIMAL).map_err(|e| e.to_string())?;
    assert_eq!(m.kind, PackKind::City);
    assert_eq!(m.id, "graz");
    assert_eq!(m.title, "Graz");
    assert_eq!(m.language, "en");
    assert!(m.requires.is_empty());
    assert!(m.reviewed.is_none());
    Ok(())
}

#[test]
fn every_planned_kind_is_accepted() -> T {
    for kind in [
        "city",
        "machine",
        "material",
        "build",
        "recipe",
        "skill",
        "howto",
        "cookbook",
        "reference",
        "workflow",
        "skin",
    ] {
        let m = parse_manifest(&manifest(kind, "x", "")).map_err(|e| format!("{kind}: {e}"))?;
        assert_eq!(m.kind.as_str(), kind);
    }
    Ok(())
}

#[test]
fn unknown_kind_is_rejected() {
    assert!(parse_manifest(&manifest("plugin", "x", "")).is_err());
}

#[test]
fn id_must_be_lowercase_alphanumeric_with_dashes() {
    for bad in ["Graz", "a/b", "..", "a b", "", "a.b", "-lead", "trail-"] {
        let res = parse_manifest(&manifest("city", bad, ""));
        assert!(
            matches!(res, Err(PackError::BadId(_))),
            "id {bad:?} must be rejected as BadId, got {res:?}"
        );
    }
}

#[test]
fn unknown_manifest_field_is_rejected_so_typos_do_not_pass_silently() {
    let res = parse_manifest(&manifest("city", "graz", "reviwed = \"2026-12-01\"\n"));
    assert!(matches!(res, Err(PackError::Toml(_))), "got {res:?}");
}

#[test]
fn empty_title_is_rejected() {
    let text = "kind = \"city\"\nid = \"graz\"\ntitle = \"  \"\nversion = \"0.1.0\"\n";
    assert!(matches!(parse_manifest(text), Err(PackError::EmptyTitle)));
}

#[test]
fn oversized_manifest_is_rejected_before_parsing() {
    let huge = format!("{MINIMAL}# {}\n", "x".repeat(70 * 1024));
    assert!(matches!(
        parse_manifest(&huge),
        Err(PackError::TooLarge { .. })
    ));
}

#[test]
fn reviewed_must_be_an_iso_date() {
    let res = parse_manifest(&manifest("city", "graz", "reviewed = \"last week\"\n"));
    assert!(matches!(res, Err(PackError::BadReviewed(_))), "got {res:?}");
}

#[test]
fn requires_must_be_kind_colon_id() {
    let ok = parse_manifest(&manifest(
        "machine",
        "laser-a",
        "requires = [\"city:graz\"]\n",
    ));
    assert!(ok.is_ok(), "got {ok:?}");
    let bad = parse_manifest(&manifest("machine", "laser-a", "requires = [\"graz\"]\n"));
    assert!(matches!(bad, Err(PackError::BadRequire(_))), "got {bad:?}");
}

#[test]
fn a_pack_without_a_review_date_is_unreviewed() -> T {
    let m = parse_manifest(MINIMAL).map_err(|e| e.to_string())?;
    assert_eq!(m.review_state(day(2026, 12, 13)?), ReviewState::Unreviewed);
    Ok(())
}

#[test]
fn a_review_older_than_twelve_months_is_stale() -> T {
    let m = parse_manifest(&manifest("city", "graz", "reviewed = \"2025-12-12\"\n"))
        .map_err(|e| e.to_string())?;
    assert_eq!(m.review_state(day(2026, 12, 13)?), ReviewState::Stale);
    Ok(())
}

#[test]
fn a_review_within_twelve_months_is_current_which_says_nothing_about_on_site_checks() -> T {
    let m = parse_manifest(&manifest("city", "graz", "reviewed = \"2026-01-10\"\n"))
        .map_err(|e| e.to_string())?;
    assert_eq!(m.review_state(day(2026, 12, 13)?), ReviewState::Current);
    assert_eq!(ReviewState::Current.as_str(), "current");
    Ok(())
}

#[test]
fn a_review_date_in_the_future_is_not_trusted() -> T {
    let m = parse_manifest(&manifest("city", "graz", "reviewed = \"2027-06-01\"\n"))
        .map_err(|e| e.to_string())?;
    assert_eq!(m.review_state(day(2026, 12, 13)?), ReviewState::Unreviewed);
    Ok(())
}

#[test]
fn scan_finds_packs_and_reports_a_broken_one_without_dropping_the_good_ones() -> T {
    let root = scratch("scan")?;
    write(&root.join("graz/pack.toml"), &manifest("city", "graz", ""))?;
    write(&root.join("linz/pack.toml"), &manifest("city", "linz", ""))?;
    write(&root.join("broken/pack.toml"), "kind = \"city\"\nid = ")?;
    write(&root.join("not-a-pack/readme.txt"), "no manifest here")?;

    let scan = scan_dir(&root, PackOrigin::User);
    let mut ids: Vec<&str> = scan.packs.iter().map(|p| p.manifest.id.as_str()).collect();
    ids.sort_unstable();
    assert_eq!(ids, ["graz", "linz"]);
    assert_eq!(scan.problems.len(), 1, "problems: {:?}", scan.problems);
    assert!(scan.problems[0].path.contains("broken"));
    assert!(scan.packs.iter().all(|p| p.origin == PackOrigin::User));

    std::fs::remove_dir_all(&root).map_err(|e| e.to_string())
}

#[test]
fn scan_finds_a_machine_pack_nested_inside_a_city_pack() -> T {
    let root = scratch("nested")?;
    write(&root.join("graz/pack.toml"), &manifest("city", "graz", ""))?;
    write(
        &root.join("graz/machines/laser-a/pack.toml"),
        &manifest("machine", "laser-a", "requires = [\"city:graz\"]\n"),
    )?;

    let scan = scan_dir(&root, PackOrigin::Project);
    assert!(scan.problems.is_empty(), "problems: {:?}", scan.problems);
    assert!(scan
        .packs
        .iter()
        .any(|p| p.manifest.kind == PackKind::Machine && p.manifest.id == "laser-a"));
    assert_eq!(scan.packs.len(), 2);

    std::fs::remove_dir_all(&root).map_err(|e| e.to_string())
}

#[test]
fn scan_of_a_missing_folder_is_empty_not_an_error() {
    let scan = scan_dir(Path::new("this/folder/does/not/exist"), PackOrigin::User);
    assert!(scan.packs.is_empty());
    assert!(scan.problems.is_empty());
}

#[test]
fn folder_name_must_match_the_pack_id() -> T {
    let root = scratch("mismatch")?;
    write(&root.join("graz/pack.toml"), &manifest("city", "linz", ""))?;
    let scan = scan_dir(&root, PackOrigin::User);
    assert!(scan.packs.is_empty());
    assert_eq!(scan.problems.len(), 1);
    std::fs::remove_dir_all(&root).map_err(|e| e.to_string())
}

#[test]
fn a_later_layer_overrides_an_earlier_one_and_the_override_is_recorded() -> T {
    let base = parse_manifest(
        "kind = \"city\"\nid = \"graz\"\ntitle = \"Graz built-in\"\nversion = \"0.1.0\"\n",
    )
    .map_err(|e| e.to_string())?;
    let mine = parse_manifest(
        "kind = \"city\"\nid = \"graz\"\ntitle = \"Graz mine\"\nversion = \"0.2.0\"\n",
    )
    .map_err(|e| e.to_string())?;
    let reg = resolve(vec![
        vec![Pack::in_memory(base, PackOrigin::Builtin)],
        vec![Pack::in_memory(mine, PackOrigin::User)],
    ]);

    let got = reg.get(PackKind::City, "graz").ok_or("graz missing")?;
    assert_eq!(got.manifest.title, "Graz mine");
    assert_eq!(got.origin, PackOrigin::User);
    assert_eq!(reg.packs().len(), 1);
    assert_eq!(reg.shadowed().len(), 1);
    assert_eq!(reg.shadowed()[0].origin, PackOrigin::Builtin);
    Ok(())
}

#[test]
fn same_id_under_different_kinds_does_not_collide() -> T {
    let reg = resolve(vec![vec![
        pack("city", "happylab", "", PackOrigin::User)?,
        pack("machine", "happylab", "", PackOrigin::User)?,
    ]]);
    assert_eq!(reg.packs().len(), 2);
    assert!(reg.shadowed().is_empty());
    Ok(())
}

#[test]
fn an_unmet_requirement_is_reported() -> T {
    let reg = resolve(vec![vec![pack(
        "machine",
        "laser-a",
        "requires = [\"city:graz\"]\n",
        PackOrigin::User,
    )?]]);
    let unmet = reg.unmet_requires();
    assert_eq!(unmet.len(), 1);
    assert_eq!(unmet[0].pack, "machine:laser-a");
    assert_eq!(unmet[0].missing, "city:graz");
    Ok(())
}

#[test]
fn a_met_requirement_is_not_reported() -> T {
    let reg = resolve(vec![vec![
        pack("city", "graz", "", PackOrigin::User)?,
        pack(
            "machine",
            "laser-a",
            "requires = [\"city:graz\"]\n",
            PackOrigin::User,
        )?,
    ]]);
    assert!(reg.unmet_requires().is_empty());
    Ok(())
}

#[test]
fn an_empty_registry_is_valid_so_the_app_works_with_no_pack_at_all() {
    let reg = resolve(Vec::new());
    assert!(reg.packs().is_empty());
    assert!(reg.unmet_requires().is_empty());
    assert!(reg.by_kind(PackKind::City).is_empty());
}

#[test]
fn reading_a_pack_file_refuses_to_leave_the_pack_folder() -> T {
    let root = scratch("confine")?;
    write(&root.join("secret.txt"), "outside")?;
    write(&root.join("graz/pack.toml"), &manifest("city", "graz", ""))?;
    write(&root.join("graz/howto/first-visit.md"), "# First visit\n")?;

    let scan = scan_dir(&root, PackOrigin::User);
    let graz = scan.packs.first().ok_or("graz not found")?;

    let ok = read_pack_file(graz, "howto/first-visit.md").map_err(|e| e.to_string())?;
    assert!(ok.starts_with("# First visit"));

    for bad in [
        "../secret.txt",
        "howto/../../secret.txt",
        "/etc/passwd",
        "C:\\Windows\\win.ini",
        "howto\\..\\..\\secret.txt",
    ] {
        let res = read_pack_file(graz, bad);
        assert!(
            matches!(res, Err(PackError::OutsidePack(_))),
            "{bad:?} must be refused, got {res:?}"
        );
    }
    std::fs::remove_dir_all(&root).map_err(|e| e.to_string())
}

#[test]
fn reading_a_missing_pack_file_is_a_clean_error() -> T {
    let p = pack("city", "graz", "", PackOrigin::Builtin)?;
    assert!(matches!(
        read_pack_file(&p, "nope.md"),
        Err(PackError::NotFound(_))
    ));
    Ok(())
}

#[test]
fn a_fact_needs_a_source_a_check_date_and_a_known_confidence() {
    let good = "[[fact]]\nkey = \"address\"\nvalue = \"Somewhere 1\"\nsource = \"https://example.org\"\nchecked = \"2026-12-13\"\nconfidence = \"published\"\n";
    let facts = parse_facts(good);
    assert!(facts.is_ok(), "got {facts:?}");
    assert_eq!(facts.map(|f| f.len()).unwrap_or(0), 1);

    let no_source = "[[fact]]\nkey = \"address\"\nvalue = \"Somewhere 1\"\nchecked = \"2026-12-13\"\nconfidence = \"published\"\n";
    assert!(parse_facts(no_source).is_err());

    let empty_source = good.replace("https://example.org", " ");
    assert!(parse_facts(&empty_source).is_err());

    let bad_conf = good.replace("published", "trust-me");
    assert!(parse_facts(&bad_conf).is_err());

    let bad_date = good.replace("2026-12-13", "yesterday");
    assert!(parse_facts(&bad_date).is_err());
}

#[test]
fn the_three_confidence_levels_are_published_on_site_and_unconfirmed() {
    for level in ["published", "on-site", "unconfirmed"] {
        let text = format!("[[fact]]\nkey = \"k\"\nvalue = \"v\"\nsource = \"s\"\nchecked = \"2026-12-13\"\nconfidence = \"{level}\"\n");
        assert!(parse_facts(&text).is_ok(), "{level} must be accepted");
    }
}

#[test]
fn builtin_packs_all_resolve_with_no_unmet_requirement() {
    let reg = resolve(vec![builtin_packs()]);
    assert!(!reg.packs().is_empty(), "at least one built-in pack ships");
    assert!(
        reg.unmet_requires().is_empty(),
        "{:?}",
        reg.unmet_requires()
    );
    assert!(reg.packs().iter().all(|p| p.origin == PackOrigin::Builtin));
}

#[test]
fn every_embedded_manifest_is_valid_so_none_is_dropped_silently() {
    assert_eq!(builtin_packs().len(), builtin_pack_count());
}

#[test]
fn the_vienna_city_pack_ships_with_a_review_date_and_sources() -> T {
    let reg = resolve(vec![builtin_packs()]);
    let vienna = reg
        .get(PackKind::City, "vienna")
        .ok_or("city:vienna not built in")?;
    assert!(
        vienna.manifest.reviewed.is_some(),
        "Vienna pack must carry its review date"
    );
    assert!(
        !vienna.manifest.sources.is_empty(),
        "Vienna pack must name its sources"
    );
    Ok(())
}

#[test]
fn every_fact_file_in_every_builtin_pack_is_sourced_and_dated() -> T {
    let mut fact_files = 0usize;
    for p in builtin_packs() {
        for rel in p.files() {
            if makercraft_core::packs::is_fact_file(&p, &rel) {
                let text = read_pack_file(&p, &rel).map_err(|e| format!("{rel}: {e}"))?;
                let facts =
                    parse_facts(&text).map_err(|e| format!("{}/{rel}: {e}", p.manifest.id))?;
                assert!(!facts.is_empty(), "{}/{rel} has no facts", p.manifest.id);
                fact_files += 1;
            }
        }
    }
    assert!(
        fact_files >= 3,
        "expected the Vienna spaces as fact files, found {fact_files}"
    );
    Ok(())
}

#[test]
fn builtin_pack_text_is_lf_only() -> T {
    for p in builtin_packs() {
        for rel in p.files() {
            let text = read_pack_file(&p, &rel).map_err(|e| format!("{rel}: {e}"))?;
            assert!(!text.contains('\r'), "{}/{rel} contains CR", p.manifest.id);
        }
    }
    Ok(())
}

#[test]
fn packs_list_command_reports_builtin_packs_with_their_review_state() -> T {
    let out = dispatch(Command::PacksList { dir: String::new() });
    let packs = out["packs"].as_array().ok_or("no packs array")?;
    let vienna = packs
        .iter()
        .find(|p| p["kind"] == "city" && p["id"] == "vienna")
        .ok_or("vienna not listed")?;
    assert_eq!(vienna["origin"], "builtin");
    assert!(vienna["review_state"].is_string());
    // The list must show how much of a pack rests on what, so a current date cannot pass for
    // an on-site check. Today nothing in the Vienna pack has been seen on site.
    let facts = &vienna["facts"];
    assert!(facts["published"].as_u64().unwrap_or(0) > 0, "{facts}");
    assert!(facts["unconfirmed"].as_u64().unwrap_or(0) > 0, "{facts}");
    assert_eq!(facts["on_site"].as_u64(), Some(0), "{facts}");
    assert_eq!(facts["unreadable_files"].as_u64(), Some(0), "{facts}");
    assert!(out["problems"].is_array());
    assert!(out["unmet_requires"].is_array());
    Ok(())
}

#[test]
fn packs_list_command_layers_a_folder_over_the_builtin_packs() -> T {
    let root = scratch("cmd")?;
    write(&root.join("graz/pack.toml"), &manifest("city", "graz", ""))?;
    let out = dispatch(Command::PacksList {
        dir: root.to_string_lossy().to_string(),
    });
    let packs = out["packs"].as_array().ok_or("no packs array")?;
    assert!(packs
        .iter()
        .any(|p| p["id"] == "graz" && p["origin"] == "project"));
    assert!(packs.iter().any(|p| p["id"] == "vienna"));
    std::fs::remove_dir_all(&root).map_err(|e| e.to_string())
}

#[test]
fn pack_read_command_returns_a_file_and_refuses_traversal() -> T {
    let ok = dispatch(Command::PackRead {
        kind: "city".to_string(),
        id: "vienna".to_string(),
        file: "pack.toml".to_string(),
        dir: String::new(),
    });
    assert!(ok["content"]
        .as_str()
        .ok_or("no content")?
        .contains("vienna"));

    let bad = dispatch(Command::PackRead {
        kind: "city".to_string(),
        id: "vienna".to_string(),
        file: "../../Cargo.toml".to_string(),
        dir: String::new(),
    });
    assert!(bad["error"].is_string());
    assert!(bad["content"].is_null());
    Ok(())
}
