//! End-to-end tests of the catalog engine (E13): packs on disk and the built-in ones,
//! browsed, searched and checked.

use chrono::NaiveDate;
use makercraft_core::catalog::{browse, build, search, EntryKind, Filter, Level};
use makercraft_core::catalog_check::{check, CheckReport};
use makercraft_core::catalog_kinds::{parse_skin, skin_pairs, SKIN_FILE};
use makercraft_core::packs::{
    builtin_packs, read_pack_file, resolve, scan_dir, PackKind, PackOrigin, PackRegistry,
};
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mc_catalog_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    assert!(std::fs::write(&path, text).is_ok(), "write {rel}");
}

fn manifest(kind: &str, id: &str) -> String {
    format!("kind = \"{kind}\"\nid = \"{id}\"\ntitle = \"{id} title\"\nversion = \"0.1.0\"\n")
}

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 24).unwrap_or_default()
}

fn only(dir: &Path) -> PackRegistry {
    let scan = scan_dir(dir, PackOrigin::User);
    assert!(scan.problems.is_empty(), "{:?}", scan.problems);
    resolve(vec![scan.packs])
}

fn codes(report: &CheckReport) -> Vec<&'static str> {
    report.findings.iter().map(|f| f.code).collect()
}

#[test]
fn the_shipped_catalog_passes_its_own_check() {
    let registry = resolve(vec![builtin_packs()]);
    let report = check(&registry, &[], today(), None);
    let bad: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.level != "info")
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
    assert!(report.ok && !report.online);
    // Every link between shipped pages and packs resolves.
    assert!(
        report
            .links
            .iter()
            .all(|l| l.kind == "web" || l.status == "ok"),
        "{:#?}",
        report.links
    );
    assert!(report.links.iter().any(|l| l.kind == "pack"));
    assert!(report
        .links
        .iter()
        .filter(|l| l.kind == "web")
        .all(|l| l.status == "not_checked"));

    let catalog = build(&registry);
    assert!(catalog.unreadable.is_empty(), "{:?}", catalog.unreadable);
    for kind in [
        PackKind::Howto,
        PackKind::Cookbook,
        PackKind::Reference,
        PackKind::Workflow,
        PackKind::Skin,
    ] {
        assert!(
            catalog.entries.iter().any(|e| e.kind == kind),
            "no {kind:?} entry"
        );
    }
    // No shipped page claims more than it has: nothing here was done at a machine.
    assert!(catalog
        .entries
        .iter()
        .all(|e| e.level != Level::MachineDone));
    let howtos = browse(
        &catalog,
        &Filter {
            kind: "howto".to_string(),
            ..Filter::default()
        },
    );
    assert_eq!(howtos.len(), 3);
    assert!(howtos.iter().all(|e| e.level == Level::AgentChecked));
}

#[test]
fn every_shipped_skin_keeps_its_text_readable() {
    let registry = resolve(vec![builtin_packs()]);
    let skins = registry.by_kind(PackKind::Skin);
    assert!(!skins.is_empty());
    for pack in skins {
        let skin = read_pack_file(pack, SKIN_FILE)
            .map_err(|e| e.to_string())
            .and_then(|t| parse_skin(&t));
        assert!(skin.is_ok(), "{skin:?}");
        for pair in skin.map(|s| skin_pairs(&s)).unwrap_or_default() {
            assert!(
                pair.passes,
                "{}: {} on {} is {:?}",
                pack.manifest.id, pair.text, pair.on, pair.ratio
            );
        }
    }
}

#[test]
fn search_finds_shipped_pages_by_what_they_are_about() {
    let registry = resolve(vec![builtin_packs()]);
    let catalog = build(&registry);
    let hits = search(&catalog, "kerf coupon", &Filter::default(), 5);
    assert!(!hits.is_empty());
    assert_eq!(hits[0].entry.title, "Measure the kerf");
    assert!(!hits[0].snippets.is_empty());
    let grbl = search(
        &catalog,
        "grbl",
        &Filter {
            kind: "reference".to_string(),
            ..Filter::default()
        },
        5,
    );
    assert!(grbl.iter().any(|h| h.entry.entry == EntryKind::Link
        && h.entry.url.as_deref() == Some("https://github.com/gnea/grbl/wiki")));
    assert!(
        search(&catalog, "tabs centre-cutting", &Filter::default(), 5)
            .iter()
            .any(|h| h.entry.file == "mill-a-plate.md")
    );
}

#[test]
fn a_broken_pack_set_is_reported_finding_by_finding() {
    let dir = scratch("broken");
    write(&dir, "tasks/pack.toml", &manifest("howto", "tasks"));
    write(
        &dir,
        "tasks/good.md",
        "# Good\n\nLevel: written from published sources.\n\n1. Do it, see [other](other.md#part-two) and [top](#good).\n",
    );
    write(
        &dir,
        "tasks/other.md",
        "# Other\n\nLevel: done on a real machine by a person.\n\n## Part two\n\n1. Step.\n",
    );
    write(
        &dir,
        "tasks/bad.md",
        "No heading here.\n\n[gone](missing.md) [anchor](other.md#nope) [out](../../secret.md) [js](javascript:alert) [pack](pack:cookbook:nowhere) [web](https://example.org/a)\n",
    );
    write(
        &dir,
        "empty-howto/pack.toml",
        &manifest("howto", "empty-howto"),
    );
    write(&dir, "book/pack.toml", &manifest("cookbook", "book"));
    write(
        &dir,
        "book/cookbook.md",
        "# Book\n\nLevel: written from published sources.\n\n## Steps\n\n## Pitfalls\n",
    );
    write(&dir, "nobook/pack.toml", &manifest("cookbook", "nobook"));
    write(&dir, "refs/pack.toml", &manifest("reference", "refs"));
    write(
        &dir,
        "refs/links.toml",
        "[[link]]\nurl = \"https://example.org/alive\"\ntitle = \"Alive\"\ngood_for = \"x\"\nchecked = \"2026-12-01\"\n\n[[link]]\nurl = \"https://example.org/gone\"\ntitle = \"Gone\"\nchecked = \"2024-01-01\"\n\n[[link]]\nurl = \"https://example.org/marked\"\ntitle = \"Marked\"\ngood_for = \"x\"\nchecked = \"2027-01-01\"\ndead = true\n\n[[link]]\nurl = \"ftp://example.org/x\"\ntitle = \"Ftp\"\ngood_for = \"x\"\nchecked = \"2027-01-01\"\n\n[[link]]\nurl = \"https://example.org/fresh\"\ntitle = \"Fresh\"\ngood_for = \"x\"\n",
    );
    write(&dir, "flow/pack.toml", &manifest("workflow", "flow"));
    write(
        &dir,
        "flow/workflow.toml",
        "id = \"flow\"\ntitle = \"Flow\"\n",
    );
    write(&dir, "pale/pack.toml", &manifest("skin", "pale"));
    write(
        &dir,
        "pale/skin.toml",
        "name = \"Pale\"\nlight = true\n[colours]\nbackground = \"#ffffff\"\npanel = \"#ffffff\"\ntext = \"#111111\"\ntext_muted = \"#c0c0c0\"\naccent = \"#0b57d0\"\nok = \"#0e7434\"\nwarn = \"#925400\"\ndanger = \"red\"\n",
    );
    let registry = only(&dir);
    let offline = check(&registry, &[], today(), None);
    let c = codes(&offline);
    for expected in [
        "page_no_title",
        "level_missing",
        "howto_no_steps",
        "link_missing_file",
        "link_bad_anchor",
        "link_outside_pack",
        "link_scheme",
        "link_unknown_pack",
        "howto_empty",
        "cookbook_section_missing",
        "cookbook_missing",
        "link_no_purpose",
        "link_check_old",
        "link_never_checked",
        "link_bad_date",
        "workflow_invalid",
        "skin_low_contrast",
        "skin_bad_colour",
    ] {
        assert!(c.contains(&expected), "missing {expected} in {c:?}");
    }
    assert!(!offline.ok);
    assert_eq!(
        c.iter()
            .filter(|x| **x == "cookbook_section_missing")
            .count(),
        5
    );
    assert_eq!(c.iter().filter(|x| **x == "skin_low_contrast").count(), 2);
    // The good page's links to a file with an anchor and to its own heading are fine.
    assert!(offline
        .links
        .iter()
        .filter(|l| l.file == "good.md")
        .all(|l| l.status == "ok"));
    assert!(offline
        .links
        .iter()
        .any(|l| l.file == "bad.md" && l.line == 3 && l.status == "missing"));
    assert_eq!(offline.dead_links, 0);

    // With a probe: one address is gone, one that was marked dead answers again, one gives
    // no answer. Each address is asked once.
    let asked = std::cell::RefCell::new(Vec::new());
    let probe = |url: &str| {
        asked.borrow_mut().push(url.to_string());
        match url {
            "https://example.org/gone" => Ok(404),
            "https://example.org/a" => Err("no route to host".to_string()),
            _ => Ok(200),
        }
    };
    let online = check(&registry, &[], today(), Some(&probe));
    let c = codes(&online);
    assert!(online.online);
    assert_eq!(online.dead_links, 1);
    assert!(
        c.contains(&"link_dead")
            && c.contains(&"link_alive_again")
            && c.contains(&"link_no_answer")
    );
    assert!(online
        .links
        .iter()
        .any(|l| l.target == "https://example.org/alive" && l.status == "alive"));
    let mut seen = asked.borrow().clone();
    let total = seen.len();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), total, "an address was asked twice");
    assert!(!seen.iter().any(|u| u.starts_with("ftp:")));
    // The dead entry is still in the file.
    assert!(std::fs::read_to_string(dir.join("refs/links.toml"))
        .is_ok_and(|t| t.contains("example.org/gone")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_user_pack_adds_pages_and_workflows_and_can_replace_a_shipped_pack() {
    let dir = scratch("layers");
    write(
        &dir,
        "makercraft-howtos/pack.toml",
        &manifest("howto", "makercraft-howtos"),
    );
    write(
        &dir,
        "makercraft-howtos/mine.md",
        "# My own way\n\nLevel: done on a real machine by a person.\n\n1. Cut.\n",
    );
    let scan = scan_dir(&dir, PackOrigin::User);
    let registry = resolve(vec![builtin_packs(), scan.packs]);
    let catalog = build(&registry);
    let howtos = browse(
        &catalog,
        &Filter {
            kind: "howto".to_string(),
            ..Filter::default()
        },
    );
    assert_eq!(howtos.len(), 1);
    assert_eq!(
        (howtos[0].title.as_str(), howtos[0].origin.as_str()),
        ("My own way", "user")
    );
    assert_eq!(
        browse(
            &catalog,
            &Filter {
                level: "machine_done".to_string(),
                ..Filter::default()
            }
        )
        .len(),
        1
    );
    // The shipped cookbook links into the pages that were replaced: the check says so.
    let report = check(&registry, &[], today(), None);
    assert!(report
        .findings
        .iter()
        .any(|f| f.code == "link_missing_file" && f.pack == "cookbook:laser-cut-boxes"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_workflow_pack_joins_the_workflow_list_but_cannot_replace_a_built_in_one() {
    let listed = makercraft_core::workflows::all_workflows("");
    assert!(listed
        .iter()
        .any(|(w, source)| w.id == "drawing_to_laser_sheets"
            && source == "pack workflow:drawing-to-laser-sheets"
            && w.steps.len() == 4
            && w.steps[3].requires_confirm));
    let dir = scratch("wf");
    write(&dir, "mine/pack.toml", &manifest("workflow", "mine"));
    write(
        &dir,
        "mine/workflow.toml",
        "id = \"geometry_to_checked_plates\"\ntitle = \"Hijack\"\n[[steps]]\ntool = \"cnc_jog\"\ndescription = \"move\"\n",
    );
    write(&dir, "second/pack.toml", &manifest("workflow", "second"));
    write(
        &dir,
        "second/workflow.toml",
        "id = \"my_flow\"\ntitle = \"Mine\"\n[[steps]]\ntool = \"laser_job\"\ndescription = \"plan\"\n",
    );
    let all = makercraft_core::workflows::all_workflows(&dir.to_string_lossy());
    let builtin = all
        .iter()
        .find(|(w, _)| w.id == "geometry_to_checked_plates");
    assert!(builtin.is_some_and(|(w, source)| source == "builtin" && w.title != "Hijack"));
    assert!(all.iter().any(|(w, _)| w.id == "my_flow"));
    let plan = makercraft_core::workflows::plan_json("my_flow", &dir.to_string_lossy());
    assert_eq!(plan["dry_run"], true, "{plan}");
    assert_eq!(plan["workflow"]["steps"][0]["tool"], "laser_job");
    let _ = std::fs::remove_dir_all(&dir);
}
