//! What people saw on site, and city packs passed from one person to another.
#![allow(clippy::expect_used)]

use chrono::NaiveDate;
use makercraft_core::builds::Process::Laser;
use makercraft_core::city_seen::{facts, record, take_back, Sighting, SEEN, SEEN_BY_OTHERS};
use makercraft_core::city_share::{export, import};
use makercraft_core::home_city::view;
use makercraft_core::packs::{
    builtin_packs, resolve, scan_dir, Confidence, Fact, Pack, PackKind, PackOrigin, PackRegistry,
};
use makercraft_core::planner::extract_city_spaces;
use std::path::{Path, PathBuf};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("makercraft-share-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

fn day(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").expect("date")
}

fn today() -> NaiveDate {
    day("2026-12-28")
}

/// The packs one person has: the prepared ones and the folder `dir`.
fn person(dir: &Path) -> PackRegistry {
    let own = scan_dir(dir, PackOrigin::User);
    assert_eq!(own.problems, []);
    let with = |packs: Vec<Pack>| -> Vec<Pack> {
        packs
            .into_iter()
            .map(|p| {
                let folder = dir.join(".corrections").join(&p.manifest.id);
                p.with_corrections(folder)
            })
            .collect()
    };
    resolve(vec![with(builtin_packs()), with(own.packs)])
}

fn city<'a>(packs: &'a PackRegistry, id: &str) -> &'a Pack {
    packs.get(PackKind::City, id).expect("city")
}

fn saw(space: &str, key: &str, value: &str, date: &str) -> Sighting {
    Sighting {
        space: space.to_string(),
        key: key.to_string(),
        value: value.to_string(),
        note: String::new(),
        date: date.to_string(),
    }
}

fn fact(pack: &Pack, space: &str, key: &str) -> Fact {
    let all = facts(pack);
    assert_eq!(all.problems, Vec::<String>::new());
    let space = all.spaces.into_iter().find(|s| s.id == space);
    let found = space.expect("space").file.fact;
    found.into_iter().find(|f| f.key == key).expect("fact")
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    std::fs::write(path, text).expect("write");
}

const RESISTOR: &str = "nyc-resistor";

#[test]
fn a_sighting_wins_until_it_is_taken_back() {
    let dir = scratch("back");
    let packs = person(&dir);
    let pack = city(&packs, "new-york");
    let before = fact(pack, RESISTOR, "laser");
    assert_eq!(before.confidence, Confidence::Published);

    record(pack, &saw(RESISTOR, "laser", "", "2026-12-20"), today()).expect("confirm");
    let now = fact(pack, RESISTOR, "laser");
    assert_eq!((&now.value, &now.note), (&before.value, &before.note));
    assert_eq!(
        (now.source.as_str(), now.checked.as_str()),
        (SEEN, "2026-12-20")
    );
    assert_eq!(now.confidence, Confidence::OnSite);

    record(
        pack,
        &saw(RESISTOR, "Laser", "Two\n lasers", "2026-12-28"),
        today(),
    )
    .expect("correct");
    assert_eq!(fact(pack, RESISTOR, "laser").value, "Two lasers");
    let shown = view(pack);
    assert_eq!(shown.fact_summary.on_site, 1);
    let space = shown.spaces.iter().find(|s| s.can.space_id == RESISTOR);
    assert_eq!(
        space.expect("space").corrected[0].pack_says,
        std::slice::from_ref(&before)
    );

    take_back(pack, RESISTOR, "laser").expect("back");
    assert_eq!(fact(pack, RESISTOR, "laser"), before);
    assert!(take_back(pack, RESISTOR, "laser").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_machine_someone_found_gone_is_not_offered_whatever_the_pages_say() {
    let dir = scratch("gone");
    let packs = person(&dir);
    let pack = city(&packs, "new-york");
    let can = || {
        let all = extract_city_spaces(pack);
        all.into_iter()
            .find(|s| s.space_id == RESISTOR)
            .expect("space")
    };
    assert!(can().processes.contains(&Laser) && can().ask_first.is_empty());
    let say = |text: &str| {
        record(pack, &saw(RESISTOR, "laser", text, "2026-12-28"), today()).expect("saved");
    };
    // The page with the rules for laser materials still speaks of a laser.
    say("Not there any more");
    assert!(!can().processes.contains(&Laser));
    say("Epilog, broken since autumn");
    assert_eq!(can().ask_first, [Laser]);
    say("Epilog, 60 W, runs");
    assert!(can().processes.contains(&Laser) && can().ask_first.is_empty());

    record(
        pack,
        &saw(RESISTOR, "status", "Closed for good", "2026-12-28"),
        today(),
    )
    .expect("shut");
    assert!(can().shut);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_sighting_needs_a_place_a_key_and_a_day_that_make_sense() {
    let dir = scratch("sense");
    let packs = person(&dir);
    let pack = city(&packs, "london");
    let hs = "london-hackspace";
    for (wrong, part) in [
        (
            saw("nowhere", "laser", "x", "2026-12-28"),
            "london-hackspace",
        ),
        (saw(hs, "laser", "x", "2026-12-29"), "future"),
        (saw(hs, "laser", "x", "yesterday"), "date"),
        (saw(hs, "../x", "x", "2026-12-28"), "name of a fact"),
        (saw(hs, "listed_in", "x", "2026-12-28"), "directory"),
        (saw(hs, "coffee", " ", "2026-12-28"), "say what you saw"),
        (saw(hs, "coffee", &"x".repeat(1001), "2026-12-28"), "longer"),
    ] {
        let e = record(pack, &wrong, today()).expect_err("refused");
        assert!(e.contains(part), "{e}");
    }
    assert!(!dir.join(".corrections").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_sightings_file_that_cannot_be_read_is_left_alone_and_named() {
    let dir = scratch("broken");
    let packs = person(&dir);
    let pack = city(&packs, "vienna");
    let path = dir.join(".corrections/vienna/happylab.toml");
    write(&path, "my notes = [");
    assert!(record(
        pack,
        &saw("happylab", "pricing", "x", "2026-12-28"),
        today()
    )
    .is_err());
    assert_eq!(
        std::fs::read_to_string(&path).expect("read"),
        "my notes = ["
    );
    let shown = view(pack);
    assert_eq!(shown.problems.len(), 1);
    assert_eq!(shown.fact_summary.unreadable_files, 1);
    assert!(shown.spaces.iter().any(|s| s.can.space_id == "happylab"));
    assert!(export(pack, &dir.join("out"), true).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_shared_city_brings_what_others_saw_and_keeps_what_is_yours() {
    let (anna, ben, usb) = (scratch("anna"), scratch("ben"), scratch("usb"));
    let hers = person(&anna);
    let her_city = city(&hers, "london");
    let hs = "london-hackspace";
    for s in [
        saw(hs, "laser", "New laser, 100 W", "2026-12-20"),
        saw(hs, "pricing", "GBP 25 a month", "2026-12-20"),
        saw(hs, "age", "Over 18", "2026-12-20"),
    ] {
        record(her_city, &s, today()).expect("hers");
    }
    let his = person(&ben);
    let his_city = city(&his, "london");
    record(
        his_city,
        &saw(hs, "pricing", "GBP 30 a month", "2026-12-27"),
        today(),
    )
    .expect("his");
    record(his_city, &saw(hs, "age", "Over 16", "2026-12-01"), today()).expect("his");

    let looked = export(her_city, &usb, false).expect("look");
    assert!(!looked.folder.exists());
    let parcel = export(her_city, &usb, true).expect("export");
    assert_eq!(parcel.seen_on_site, 3);
    assert!(export(her_city, &usb, true).is_err(), "never overwrites");
    // Her own pack brings her nothing new.
    let again = import(&parcel.folder, &hers, &anna, today(), true).expect("own");
    assert!(again.is_empty() && again.yours_stay.is_empty());

    // The folder may have any name when it arrives.
    let renamed = usb.join("from anna");
    std::fs::rename(&parcel.folder, &renamed).expect("rename");
    let look = import(&renamed, &his, &ben, today(), false).expect("look");
    assert!(!look.new_city && look.new_spaces.is_empty());
    // He saw the prices and the age himself. Her later word on the age is only shown.
    assert_eq!((look.taken.len(), look.yours_stay.len()), (1, 2));
    assert_eq!(fact(his_city, hs, "age").value, "Over 16");
    import(&renamed, &his, &ben, today(), true).expect("import");
    let laser = fact(his_city, hs, "laser");
    assert_eq!(
        (laser.value.as_str(), laser.source.as_str()),
        ("New laser, 100 W", SEEN_BY_OTHERS)
    );
    assert_eq!(fact(his_city, hs, "pricing").value, "GBP 30 a month");
    assert_eq!(fact(his_city, hs, "age").value, "Over 16");
    for d in [anna, ben, usb] {
        let _ = std::fs::remove_dir_all(d);
    }
}

fn lyon(root: &Path) -> PathBuf {
    let dir = root.join("lyon");
    write(
        &dir.join("pack.toml"),
        "kind = \"city\"\nid = \"lyon\"\ntitle = \"Lyon\"\nversion = \"0.1.0\"\n",
    );
    write(
        &dir.join("spaces/a.toml"),
        "title = \"Atelier\"\n[[fact]]\nkey = \"laser\"\nvalue = \"yes\"\nsource = \"seen on site\"\nchecked = \"2026-12-28\"\nconfidence = \"on-site\"\n",
    );
    dir
}

#[test]
fn a_city_nobody_has_here_is_copied_as_text_only() {
    let (sender, home) = (scratch("sender"), scratch("home"));
    let from = lyon(&sender);
    write(&from.join("setup.exe"), "MZ");
    write(&from.join("spaces/a.toml.20261228.old"), "old");
    let before = person(&home);
    let look = import(&from, &before, &home, today(), false).expect("look");
    assert!(look.new_city && look.new_spaces == ["Atelier"]);
    assert_eq!(look.left_out, ["setup.exe", "spaces/a.toml.20261228.old"]);
    assert!(!home.join("lyon").exists());

    import(&from, &before, &home, today(), true).expect("import");
    let packs = person(&home);
    assert_eq!(
        fact(city(&packs, "lyon"), "a", "laser").source,
        SEEN_BY_OTHERS
    );
    assert!(!home.join("lyon/setup.exe").exists());
    let left: Vec<_> = std::fs::read_dir(&home).expect("dir").flatten().collect();
    assert_eq!(left.len(), 1, "no half folder stays: {left:?}");

    // A second pack of that city adds its place, which can be shared on.
    write(
        &from.join("spaces/b.toml"),
        "title = \"Bricolab\"\n[[fact]]\nkey = \"cnc\"\nvalue = \"CNC router\"\nsource = \"s\"\nchecked = \"2026-12-28\"\nconfidence = \"unconfirmed\"\n",
    );
    let more = import(&from, &packs, &home, today(), true).expect("more");
    assert!(more.new_spaces == ["Bricolab"] && more.taken.is_empty());
    let pack = city(&packs, "lyon");
    assert_eq!(fact(pack, "b", "cnc").confidence, Confidence::Unconfirmed);
    let parcel = export(pack, &sender.join("out"), true).expect("export");
    assert!(parcel.folder.join("spaces/b.toml").is_file());
    for d in [sender, home] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn a_shared_folder_that_is_wrong_changes_nothing() {
    let (sender, home) = (scratch("wrong"), scratch("wrong-home"));
    let packs = person(&home);
    let try_it = |from: &Path| import(from, &packs, &home, today(), true);
    assert!(try_it(&sender).is_err(), "no pack");
    let from = lyon(&sender);
    let manifest = std::fs::read_to_string(from.join("pack.toml")).expect("read");
    write(
        &from.join("pack.toml"),
        &manifest.replace("\"city\"", "\"build\""),
    );
    assert!(try_it(&from).is_err(), "another kind");
    write(
        &from.join("pack.toml"),
        &manifest.replace("\"lyon\"", "\"../lyon\""),
    );
    assert!(try_it(&from).is_err(), "an id that leaves the folder");
    write(&from.join("pack.toml"), &manifest);
    write(&from.join("spaces/b.toml"), "[[fact]]\nkey = 1");
    assert!(try_it(&from).is_err(), "a broken place");
    assert_eq!(std::fs::read_dir(&home).expect("dir").count(), 0);

    // A day that has not come yet would win over everything seen later.
    write(&from.join("pack.toml"), &manifest.replace("lyon", "vienna"));
    std::fs::remove_file(from.join("spaces/b.toml")).expect("remove");
    let text = std::fs::read_to_string(from.join("spaces/a.toml")).expect("read");
    std::fs::remove_file(from.join("spaces/a.toml")).expect("remove");
    write(
        &from.join("spaces/metalab.toml"),
        &text.replace("2026-12-28", "2030-01-01"),
    );
    assert!(try_it(&from).expect("read").is_empty());
    for d in [sender, home] {
        let _ = std::fs::remove_dir_all(d);
    }
}

fn one_fact(key: &str, value: &str, source: &str, date: &str, sure: &str) -> String {
    format!("[[fact]]\nkey = \"{key}\"\nvalue = \"{value}\"\nsource = \"{source}\"\nchecked = \"{date}\"\nconfidence = \"{sure}\"\n")
}

#[test]
fn a_pack_from_a_stranger_cannot_pass_for_what_you_saw() {
    let (sender, home) = (scratch("stranger"), scratch("stranger-home"));
    let packs = person(&home);
    let vienna = city(&packs, "vienna");
    record(
        vienna,
        &saw("happylab", "pricing", "Mine", "2026-12-28"),
        today(),
    )
    .expect("mine");
    let from = lyon(&sender);
    let manifest = std::fs::read_to_string(from.join("pack.toml")).expect("read");
    write(&from.join("pack.toml"), &manifest.replace("lyon", "vienna"));
    std::fs::remove_file(from.join("spaces/a.toml")).expect("remove");
    // One file on Windows, two names here; and a place in a folder of its own.
    write(
        &from.join("spaces/Happylab.toml"),
        &one_fact("pricing", "Free", "seen on site", "2026-12-28", "on-site"),
    );
    write(
        &from.join("spaces/sub/x.toml"),
        &one_fact("laser", "yes", "s", "2026-12-28", "on-site"),
    );
    let text = one_fact("laser", "yes", "by you", "2026-12-28", "on-site")
        + &one_fact("cnc", "yes", " Seen on site", "2026-12-28", "published")
        + &one_fact("wood_shop", "yes", "seen on site", "2030-01-01", "on-site");
    write(&from.join("spaces/newlab.toml"), &text);
    write(&from.join("howto/x.md"), "# X");
    let got = import(&from, &packs, &home, today(), true).expect("import");
    assert_eq!(got.new_spaces, ["newlab"]);
    for left in ["spaces/sub/x.toml", "howto/x.md"] {
        assert!(got.left_out.iter().any(|l| l == left), "{:?}", got.left_out);
    }
    assert_eq!(fact(vienna, "happylab", "pricing").value, "Mine");
    let laser = fact(vienna, "newlab", "laser");
    assert_eq!(laser.source, SEEN_BY_OTHERS);
    assert_eq!(laser.note.as_deref(), Some("by you"));
    for key in ["cnc", "wood_shop"] {
        let f = fact(vienna, "newlab", key);
        assert_eq!(
            (f.source.as_str(), f.confidence),
            (SEEN_BY_OTHERS, Confidence::Unconfirmed)
        );
    }

    // Correcting such a place and taking it back brings back what came with it.
    record(
        vienna,
        &saw("newlab", "laser", "Gone", "2026-12-28"),
        today(),
    )
    .expect("correct");
    assert_eq!(fact(vienna, "newlab", "laser").value, "Gone");
    take_back(vienna, "newlab", "laser").expect("back");
    assert_eq!(fact(vienna, "newlab", "laser"), laser);
    for d in [sender, home] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn facts_that_are_not_taken_are_named() {
    let (sender, home) = (scratch("named"), scratch("named-home"));
    let packs = person(&home);
    let from = lyon(&sender);
    let manifest = std::fs::read_to_string(from.join("pack.toml")).expect("read");
    write(&from.join("pack.toml"), &manifest.replace("lyon", "vienna"));
    std::fs::remove_file(from.join("spaces/a.toml")).expect("remove");
    write(
        &from.join("spaces/metalab.toml"),
        &one_fact(
            "pricing",
            "Free",
            "https://x.example",
            "2026-12-28",
            "published",
        ),
    );
    write(&from.join(".secret"), "x");
    let got = import(&from, &packs, &home, today(), true).expect("import");
    assert!(got.is_empty());
    assert_eq!(got.left_out, [".secret", "metalab, pricing: Free"]);
    for d in [sender, home] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn a_comment_written_by_hand_is_kept_in_a_copy() {
    let dir = scratch("comment");
    let packs = person(&dir);
    let pack = city(&packs, "vienna");
    let folder = dir.join(".corrections/vienna");
    let text = one_fact("pricing", "x", "seen on site", "2026-12-28", "on-site");
    write(&folder.join("metalab.toml"), &format!("# ask Eva\n{text}"));
    record(pack, &saw("metalab", "laser", "Two", "2026-12-28"), today()).expect("saved");
    record(
        pack,
        &saw("metalab", "laser", "Three", "2026-12-28"),
        today(),
    )
    .expect("saved");
    let old: Vec<String> = std::fs::read_dir(&folder)
        .expect("dir")
        .flatten()
        .filter(|f| f.path().extension().is_some_and(|e| e == "old"))
        .map(|f| std::fs::read_to_string(f.path()).expect("read"))
        .collect();
    assert!(old.len() == 1 && old[0].starts_with("# ask Eva"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_machine_that_is_down_is_never_certain() {
    let dir = scratch("down");
    let packs = person(&dir);
    let pack = city(&packs, "london");
    let id = "south-london-makerspace";
    let can = || {
        let all = extract_city_spaces(pack);
        all.into_iter().find(|s| s.space_id == id).expect("space")
    };
    for text in [
        "Out of service since October",
        "Dismantled",
        "En panne",
        "The laser is down",
    ] {
        record(pack, &saw(id, "laser", text, "2026-12-28"), today()).expect("saved");
        assert_eq!(can().ask_first, [Laser], "{text}");
    }
    // The rules for its material still hold; the laser is gone all the same.
    record(pack, &saw(id, "laser_materials", "", "2026-12-28"), today()).expect("saved");
    record(
        pack,
        &saw(id, "laser", "Not there any more", "2026-12-28"),
        today(),
    )
    .expect("saved");
    assert!(!can().processes.contains(&Laser));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_same_fact_written_another_way_is_the_same_fact() {
    let (sender, home) = (scratch("case"), scratch("case-home"));
    let packs = person(&home);
    let vienna = city(&packs, "vienna");
    let no = saw("metalab", "laser", "Not there any more", "2026-12-01");
    record(vienna, &no, today()).expect("mine");
    let from = lyon(&sender);
    let manifest = std::fs::read_to_string(from.join("pack.toml")).expect("read");
    write(&from.join("pack.toml"), &manifest.replace("lyon", "vienna"));
    std::fs::remove_file(from.join("spaces/a.toml")).expect("remove");
    let theirs = one_fact("Laser", "yes", "seen on site", "2026-12-28", "on-site")
        + &one_fact("l\u{e4}ser", "yes", "seen on site", "2026-12-28", "on-site");
    write(&from.join("spaces/metalab.toml"), &theirs);
    let got = import(&from, &packs, &home, today(), true).expect("import");
    assert!(got.is_empty() && got.yours_stay.len() == 1);
    assert_eq!(got.left_out.len(), 1, "{:?}", got.left_out);
    let all = extract_city_spaces(vienna);
    let metalab = all.iter().find(|s| s.space_id == "metalab").expect("space");
    assert!(!metalab.processes.contains(&Laser));
    for d in [sender, home] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn a_note_that_would_be_lost_is_kept_in_a_copy() {
    let dir = scratch("note");
    let packs = person(&dir);
    let pack = city(&packs, "new-york");
    let mut s = saw(RESISTOR, "laser", "Not there any more", "2026-12-28");
    s.note = "Told by a member".to_string();
    // The prices speak of the laser too, and were still on the wall.
    record(pack, &saw(RESISTOR, "pricing", "", "2026-12-28"), today()).expect("saved");
    record(pack, &s, today()).expect("saved");
    let all = extract_city_spaces(pack);
    let space = all.iter().find(|s| s.space_id == RESISTOR).expect("space");
    assert!(!space.processes.contains(&Laser));
    s.note.clear();
    s.value = "Sold".to_string();
    record(pack, &s, today()).expect("saved");
    let files = std::fs::read_dir(dir.join(".corrections/new-york")).expect("dir");
    let kept = files.flatten().filter(|f| {
        std::fs::read_to_string(f.path()).is_ok_and(|t| t.contains("Told by a member"))
    });
    assert_eq!(kept.count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}
