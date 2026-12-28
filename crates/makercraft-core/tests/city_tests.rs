//! Home city and "find my city", with answers cut down from what the three servers really send.
#![allow(clippy::expect_used)]

use makercraft_core::city_find::{
    find_json, places, prepared, save, search, Found, Place, SpaceState, FABLABS_URL, OSM_URL,
    PLACES_URL,
};
use makercraft_core::home_city::{pick, view};
use makercraft_core::packs::{
    builtin_packs, parse_fact_file, resolve, scan_dir, Confidence, FactFile, PackKind, PackOrigin,
};
use makercraft_core::planner::capabilities;
use std::path::PathBuf;

const DAY: &str = "2026-12-28";

const PLACES: &str = r#"{"type":"FeatureCollection","features":[
{"properties":{"osm_type":"R","osm_id":62422,"osm_value":"city","name":"Berlin","country":"Germany","extent":[13.088345,52.6755087,13.7611609,52.3382448]},"geometry":{"coordinates":[13.3951309,52.5173885]}},
{"properties":{"osm_type":"N","osm_id":240109189,"osm_value":"city","name":"Berlin","country":"Germany"},"geometry":{"coordinates":[13.39,52.51]}},
{"properties":{"osm_type":"R","osm_id":170184,"osm_value":"city","name":"Berlin","state":"New Hampshire","country":"United States"},"geometry":{"coordinates":[-71.1810703,44.4696602]}},
{"properties":{"osm_type":"W","osm_id":5,"osm_value":"islet","name":"Berlin Rock","country":"Nowhere"},"geometry":{"coordinates":[1.0,2.0]}}]}"#;

const OSM: &str = r#"{"elements":[
{"type":"node","id":260050809,"lat":52.5129735,"lon":13.4201313,"tags":{"name":"c-base","addr:street":"Rungestraße","addr:housenumber":"20","addr:postcode":"10179","addr:city":"Berlin","contact:website":"https://www.c-base.org/","opening_hours":"Open at events."}},
{"type":"way","id":7,"center":{"lat":52.49,"lon":13.45},"tags":{"name":"Happylab","website":"www.happylab.de"}},
{"type":"node","id":8,"lat":52.5,"lon":13.41,"tags":{"name":"Old Lab Berlin"}},
{"type":"node","id":9,"lat":52.5,"lon":13.4,"tags":{"leisure":"hackerspace"}}]}"#;

const LABS: &str = r#"[
{"name":"Happylab Berlin","slug":"happylabberlin","latitude":52.4901,"longitude":13.4502,"address_1":"Somewhere 1","city":"Berlin","activity_status":"active","email":"someone@example.org","phone":"123","capabilities":["three_d_printing","laser","cnc_milling"],"links":[{"url":"https://facebook.com/happylab"},{"url":"https://www.happylab.de/berlin"}]},
{"name":"Fab Lab Berlin","slug":"fablabberlin","latitude":52.5295075,"longitude":13.4176466,"activity_status":"closed","capabilities":["laser"],"links":[]},
{"name":"Old Lab Berlin","slug":"old","latitude":52.5001,"longitude":13.4101,"activity_status":"closed","capabilities":[],"links":null},
{"name":"Dream Lab","slug":"dream","latitude":52.51,"longitude":13.3,"activity_status":"planned","capabilities":["laser"]},
{"name":"Fab Lab Paris","slug":"paris","latitude":48.85,"longitude":2.35,"activity_status":"active"},
{"name":"No position","slug":"nopos","latitude":null,"longitude":null,"city":"Berlin"},
{"name":"Bad slug","slug":"../../x","latitude":52.5,"longitude":13.4}]"#;

fn server(url: &str, _: &[(&str, &str)], _: bool) -> Result<String, String> {
    Ok(match url {
        PLACES_URL => PLACES,
        OSM_URL => OSM,
        FABLABS_URL => LABS,
        _ => return Err("unknown server".to_string()),
    }
    .to_string())
}

fn berlin() -> Place {
    places("Berlin", &server).expect("places").remove(0)
}

fn found() -> Found {
    search(&berlin(), DAY, &server).expect("search")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("makercraft-city-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch");
    dir
}

#[test]
fn a_name_can_mean_several_places() {
    let got = places("Berlin", &server).expect("places");
    let labels: Vec<String> = got.iter().map(Place::label).collect();
    assert_eq!(
        labels,
        ["Berlin, Germany", "Berlin, New Hampshire, United States"]
    );
    assert_ne!(got[0].pack_id(), got[1].pack_id());
    // A place without an extent is still searched around its middle.
    let [s, w, n, e] = got[1].area;
    assert!(s < 44.4 && n > 44.53 && w < -71.27 && e > -71.09);
    assert!(places("  ", &server).is_err());
}

#[test]
fn a_huge_or_odd_extent_stays_a_day_trip() {
    let tokyo = r#"{"features":[{"properties":{"osm_type":"R","osm_id":1543125,"osm_value":"province","name":"東京都","country":"Japan","extent":[135.8536855,35.8984245,154.205541,20.2145811]},"geometry":{"coordinates":[139.7638947,35.6768601]}}]}"#;
    let ask = |_: &str, _: &[(&str, &str)], _: bool| Ok(tokyo.to_string());
    let p = places("Tokyo", &ask).expect("places").remove(0);
    let [s, w, n, e] = p.area;
    assert!(n - s < 0.6 && e - w < 0.7, "{:?}", p.area);
    assert_eq!(p.pack_id(), "found-place-r1543125");
}

#[test]
fn both_directories_become_one_list() {
    let got = found();
    assert_eq!(got.problems, Vec::<String>::new());
    let seen: Vec<(&str, SpaceState)> = got
        .spaces
        .iter()
        .map(|s| (s.title.as_str(), s.state))
        .collect();
    assert_eq!(
        seen,
        [
            ("Happylab", SpaceState::Listed),
            ("c-base", SpaceState::Listed),
            ("Old Lab Berlin", SpaceState::Disputed),
            ("Dream Lab", SpaceState::Planned),
            ("Fab Lab Berlin", SpaceState::Closed),
        ]
    );
    let happylab = &got.spaces[0];
    assert_eq!(happylab.fact("website"), Some("https://www.happylab.de"));
    assert!(happylab.fact("laser").is_some());
    assert_eq!(
        got.spaces[1].fact("address"),
        Some("Rungestraße 20, 10179 Berlin")
    );
    for fact in got.spaces.iter().flat_map(|s| &s.facts) {
        assert_eq!(fact.confidence, Confidence::Unconfirmed);
        assert_eq!(fact.checked, DAY);
        assert!(fact.source.starts_with("https://"), "{}", fact.source);
        assert!(!fact.value.contains("someone@") && fact.value != "123");
    }
}

#[test]
fn one_silent_server_is_named_and_two_are_an_error() {
    let no_osm = |url: &str, f: &[(&str, &str)], p: bool| match url {
        OSM_URL => Ok("<html>busy</html>".to_string()),
        _ => server(url, f, p),
    };
    let got = search(&berlin(), DAY, &no_osm).expect("half an answer");
    assert_eq!(got.problems.len(), 1, "{:?}", got.problems);
    assert!(got.problems[0].starts_with("OpenStreetMap"));
    assert!(!got.spaces.is_empty());

    // Overpass answers 200 with an empty list when it ran out of time.
    let cut = |url: &str, f: &[(&str, &str)], p: bool| match url {
        OSM_URL => Ok(r#"{"elements":[],"remark":"runtime error: Query timed out"}"#.to_string()),
        _ => server(url, f, p),
    };
    assert_eq!(
        search(&berlin(), DAY, &cut).expect("half").problems.len(),
        1
    );

    let none = |_: &str, _: &[(&str, &str)], _: bool| Err("no network".to_string());
    assert!(search(&berlin(), DAY, &none).is_err());
}

#[test]
fn text_from_strangers_is_cut_and_cleaned() {
    let long = "x".repeat(5000);
    let osm = serde_json::json!({"elements": [
        {"type": "node", "id": 1, "lat": 52.5, "lon": 13.4, "tags": {
            "name": format!("Evil\u{202e}\n\"]\n[[fact]]\nkey = \"a {long}"),
            "website": "javascript:alert(1)", "opening_hours": "Mo\tFr\u{7}"}},
        {"type": "node/../..", "id": 2, "lat": 52.5, "lon": 13.4, "tags": {"name": "Path"}},
        {"type": "node", "id": 3, "lat": 52.5, "lon": 13.4, "tags": {"name": "Login",
            "website": "https://bank.example@evil.example/"}}
    ]})
    .to_string();
    let ask = |url: &str, f: &[(&str, &str)], p: bool| match url {
        OSM_URL => Ok(osm.clone()),
        FABLABS_URL => Ok("[]".to_string()),
        _ => server(url, f, p),
    };
    let got = search(&berlin(), DAY, &ask).expect("search");
    assert_eq!(got.spaces.len(), 2);
    for s in &got.spaces {
        assert_eq!(s.fact("website"), None);
        assert!(s.title.chars().count() <= 200);
        assert!(!s.title.contains(['\n', '\u{202e}']));
    }
    let dir = scratch("evil");
    let (root, _) = save(&got, &dir).expect("save");
    let scan = scan_dir(&dir, PackOrigin::User);
    assert!(scan.problems.is_empty(), "{:?}", scan.problems);
    let v = view(&scan.packs[0]);
    assert_eq!(v.spaces.len(), 2);
    assert_eq!(v.fact_summary.unreadable_files, 0);
    assert!(root.starts_with(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn searching_again_keeps_what_a_person_wrote() {
    let dir = scratch("again");
    let (root, files) = save(&found(), &dir).expect("save");
    assert_eq!(files, 5);
    let path = root.join("spaces/osm-way-7.toml");
    let mut file = parse_fact_file(&std::fs::read_to_string(&path).expect("read")).expect("facts");
    file.title = Some("Happylab (visited)".to_string());
    for f in &mut file.fact {
        if f.key == "laser" {
            f.value = "Two Trotec lasers".to_string();
            f.confidence = Confidence::OnSite;
        }
    }
    std::fs::write(&path, toml::to_string(&file).expect("toml")).expect("write");
    std::fs::write(
        root.join("spaces/mine.toml"),
        "title = \"My shed\"\n[[fact]]\nkey = \"wood_shop\"\nvalue = \"Bandsaw\"\nsource = \"me\"\nchecked = \"2026-12-28\"\nconfidence = \"on-site\"\n",
    )
    .expect("write");

    save(&found(), &dir).expect("save again");
    let again: FactFile =
        parse_fact_file(&std::fs::read_to_string(&path).expect("read")).expect("facts");
    assert_eq!(again.title.as_deref(), Some("Happylab (visited)"));
    let lasers: Vec<_> = again.fact.iter().filter(|f| f.key == "laser").collect();
    assert_eq!(lasers.len(), 1);
    assert_eq!(lasers[0].value, "Two Trotec lasers");
    assert_eq!(again.fact.len(), file.fact.len());
    assert!(root.join("spaces/mine.toml").is_file());

    // A file with a typo is reported, and nothing is written over.
    std::fs::write(root.join("spaces/mine.toml"), "title = ").expect("write");
    assert!(save(&found(), &dir).is_err());
    assert_eq!(
        std::fs::read_to_string(root.join("spaces/mine.toml")).expect("read"),
        "title = "
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_found_place_is_ask_first_and_a_closed_one_is_out() {
    let dir = scratch("plan");
    save(&found(), &dir).expect("save");
    let scan = scan_dir(&dir, PackOrigin::User);
    let v = view(&scan.packs[0]);
    assert_eq!(v.title, "Berlin, Germany");
    let shut: Vec<bool> = v.spaces.iter().map(|s| s.can.shut).collect();
    assert_eq!(
        shut,
        [false, false, false, true, true],
        "closed ones come last"
    );
    let space = |t: &str| {
        v.spaces
            .iter()
            .find(|s| s.can.title == t)
            .expect("space")
            .can
            .clone()
    };
    let happylab = space("Happylab");
    assert_eq!(happylab.processes.len(), 3);
    assert_eq!(happylab.ask_first, happylab.processes);
    assert!(!happylab.shut);
    assert!(space("Fab Lab Berlin").shut);
    assert!(space("Dream Lab").shut);
    assert!(!space("Old Lab Berlin").shut);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_street_name_is_no_machine() {
    let file = parse_fact_file(
        "title = \"X\"\n[[fact]]\nkey = \"address\"\nvalue = \"Laser Street 1\"\nsource = \"s\"\nchecked = \"2026-12-28\"\nconfidence = \"published\"\n[[fact]]\nkey = \"website\"\nvalue = \"https://cnc.example\"\nsource = \"s\"\nchecked = \"2026-12-28\"\nconfidence = \"published\"\n",
    )
    .expect("facts");
    assert!(capabilities("x", &file).processes.is_empty());
}

#[test]
fn no_city_is_never_replaced_by_vienna() {
    let registry = resolve(vec![builtin_packs()]);
    assert!(registry.get(PackKind::City, "vienna").is_some());
    let id = |asked: &str, home: &str| {
        pick(&registry, asked, home).map(|p| p.map(|p| p.manifest.id.clone()))
    };
    assert_eq!(id("", ""), Ok(None));
    assert_eq!(id("", "none"), Ok(None));
    assert_eq!(id("none", "vienna"), Ok(None));
    assert_eq!(id("", "vienna"), Ok(Some("vienna".to_string())));
    assert_eq!(id("Vienna", ""), Ok(Some("vienna".to_string())));
    assert!(id("lyon", "vienna").is_err());
    assert!(id("", "found-lyon-r1").is_err());
}

#[test]
fn the_command_lists_places_first_and_saves_only_when_told() {
    let first = find_json("Berlin", 0, true, &server);
    assert_eq!(first["places"].as_array().map(Vec::len), Some(2));
    assert!(first["saved"].is_null());
    let second = find_json("Berlin", 1, false, &server);
    assert_eq!(second["saved"], false);
    assert_eq!(second["spaces"].as_array().map(Vec::len), Some(5));
    assert!(find_json("Berlin", 9, true, &server)["error"].is_string());
}

fn read(path: &std::path::Path) -> FactFile {
    parse_fact_file(&std::fs::read_to_string(path).expect("read")).expect("facts")
}

fn value<'a>(file: &'a FactFile, key: &str) -> Option<&'a str> {
    file.fact
        .iter()
        .find(|f| f.key == key)
        .map(|f| f.value.as_str())
}

#[test]
fn an_edited_file_survives_even_without_its_entry_address() {
    let dir = scratch("edited");
    let (root, _) = save(&found(), &dir).expect("save");
    let path = root.join("spaces/osm-way-7.toml");
    let mut file = read(&path);
    file.fact.retain(|f| f.key != "listed_in");
    for f in &mut file.fact {
        if f.key == "laser" {
            f.value = "Broken until May".to_string();
            f.note = Some("told by phone".to_string());
        }
    }
    let edited = format!("# mine\n{}", toml::to_string(&file).expect("toml"));
    std::fs::write(&path, &edited).expect("write");
    save(&found(), &dir).expect("save again");
    assert_eq!(value(&read(&path), "laser"), Some("Broken until May"));
    let old: Vec<String> = std::fs::read_dir(root.join("spaces"))
        .expect("dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "old"))
        .map(|p| std::fs::read_to_string(p).expect("read"))
        .collect();
    assert_eq!(old, [edited], "the version with the comment is kept");
    // Nothing changed since, so no further copy.
    save(&found(), &dir).expect("third save");
    let count = std::fs::read_dir(root.join("spaces")).expect("dir").count();
    assert_eq!(count, 6);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_silent_directory_takes_nothing_away() {
    let dir = scratch("silent");
    let (root, _) = save(&found(), &dir).expect("save");
    let no_osm = |url: &str, f: &[(&str, &str)], p: bool| match url {
        OSM_URL => Err("busy".to_string()),
        _ => server(url, f, p),
    };
    let no_labs = |url: &str, f: &[(&str, &str)], p: bool| match url {
        FABLABS_URL => Err("busy".to_string()),
        _ => server(url, f, p),
    };
    let half = [
        search(&berlin(), DAY, &no_osm).expect("labs only"),
        search(&berlin(), DAY, &no_labs).expect("osm only"),
    ];
    for got in half {
        save(&got, &dir).expect("save half");
        let happylab = read(&root.join("spaces/osm-way-7.toml"));
        assert!(value(&happylab, "laser").is_some());
        let entries = happylab.fact.iter().filter(|f| f.key == "listed_in");
        assert_eq!(entries.count(), 2);
        let old_lab = read(&root.join("spaces/osm-node-8.toml"));
        let status = value(&old_lab, "status").expect("status");
        assert!(status.starts_with("disputed"), "{status}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn neighbours_stay_two_places() {
    let labs = r#"[
{"name":"FabLab","slug":"fab_lab","latitude":52.500,"longitude":13.400,"links":[{"url":"https://tu.example/fablab"}]},
{"name":"FabLab","slug":"fab-lab","latitude":52.501,"longitude":13.401,"links":[{"url":"https://linktr.ee/a"}]},
{"name":"Werk","slug":"fab.lab","latitude":52.501,"longitude":13.402}]"#;
    let osm = r#"{"elements":[
{"type":"node","id":1,"lat":52.5005,"lon":13.4005,"tags":{"name":"Hackerspace TU","website":"https://tu.example/hackerspace"}},
{"type":"node","id":2,"lat":52.51,"lon":13.41,"tags":{"name":"FabLab"}},
{"type":"node","id":3,"lat":52.501,"lon":13.401,"tags":{"name":"Other","website":"https://linktr.ee/b"}}]}"#;
    let ask = |url: &str, f: &[(&str, &str)], p: bool| match url {
        OSM_URL => Ok(osm.to_string()),
        FABLABS_URL => Ok(labs.to_string()),
        _ => server(url, f, p),
    };
    let got = search(&berlin(), DAY, &ask).expect("search");
    assert_eq!(got.spaces.len(), 6);
    let dir = scratch("neighbours");
    let (root, _) = save(&got, &dir).expect("save");
    let files = std::fs::read_dir(root.join("spaces")).expect("dir").count();
    assert_eq!(files, 6, "every place has its own file");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn villages_of_the_same_name_can_be_told_apart() {
    let two = r#"{"features":[
{"properties":{"osm_type":"N","osm_id":1,"osm_value":"village","name":"Neukirchen","county":"Landkreis A","state":"Bavaria","country":"Germany"},"geometry":{"coordinates":[12.0,49.0]}},
{"properties":{"osm_type":"N","osm_id":2,"osm_value":"village","name":"Neukirchen","state":"Bavaria","country":"Germany"},"geometry":{"coordinates":[11.0,48.0]}}]}"#;
    let ask = |_: &str, _: &[(&str, &str)], _: bool| Ok(two.to_string());
    let labels: Vec<String> = places("Neukirchen", &ask)
        .expect("places")
        .iter()
        .map(Place::label)
        .collect();
    assert_eq!(
        labels,
        [
            "Neukirchen, Landkreis A, Bavaria, Germany",
            "Neukirchen, 48.00 11.00, Bavaria, Germany"
        ]
    );
}

#[test]
fn a_town_at_the_date_line_is_searched_on_both_sides() {
    let town = r#"{"features":[{"properties":{"osm_type":"N","osm_id":1,"osm_value":"town","name":"Edge","country":"Fiji"},"geometry":{"coordinates":[179.99,-16.8]}}]}"#;
    let labs = r#"[{"name":"East","slug":"e","latitude":-16.8,"longitude":-179.99},{"name":"West","slug":"w","latitude":-16.8,"longitude":179.98},{"name":"Far","slug":"f","latitude":-16.8,"longitude":0.0}]"#;
    let ask = |url: &str, _: &[(&str, &str)], _: bool| {
        Ok(match url {
            PLACES_URL => town,
            OSM_URL => r#"{"elements":[]}"#,
            _ => labs,
        }
        .to_string())
    };
    let edge = places("Edge", &ask).expect("places").remove(0);
    assert_eq!(search(&edge, DAY, &ask).expect("search").spaces.len(), 2);
}

#[test]
fn a_denied_machine_is_not_offered() {
    let space = |facts: &[(&str, &str, &str)]| {
        let mut text = "title = \"X\"\n".to_string();
        for (key, value, sure) in facts {
            text += &format!("[[fact]]\nkey = \"{key}\"\nvalue = \"{value}\"\nsource = \"s\"\nchecked = \"2026-12-28\"\nconfidence = \"{sure}\"\n");
        }
        capabilities("x", &parse_fact_file(&text).expect("facts"))
    };
    assert!(space(&[("laser", "No laser any more", "on-site")])
        .processes
        .is_empty());
    let one = space(&[("focus", "3D printing, no CNC, laser cutters", "published")]);
    assert_eq!(one.processes.len(), 2, "{:?}", one.processes);
    // Seen to be gone outweighs what a directory says.
    let gone = space(&[
        ("laser", "Not there any more", "on-site"),
        ("focus", "Laser cutting", "unconfirmed"),
    ]);
    assert!(gone.processes.is_empty(), "{:?}", gone.processes);
    let status = |s: &str| space(&[("status", s, "on-site")]).shut;
    assert!(status("Permanently closed") && status("not open yet") && status("closed"));
    assert!(!status("open") && !status("disputed: one list says it is closed"));
}

#[test]
fn a_prepared_pack_is_known_by_its_websites_not_its_name() {
    let registry = resolve(vec![builtin_packs()]);
    let mut got = found();
    got.place.name = "Vienna".to_string();
    assert!(prepared(&registry, &got).is_none());
    for (space, site) in got
        .spaces
        .iter_mut()
        .zip(["https://metalab.at/", "https://www.happylab.at/en_vie"])
    {
        space.facts.retain(|f| f.key != "website");
        let mut fact = space.facts[0].clone();
        fact.key = "website".to_string();
        fact.value = site.to_string();
        space.facts.push(fact);
    }
    let id = prepared(&registry, &got).map(|p| p.manifest.id.as_str());
    assert_eq!(id, Some("vienna"));
}

#[test]
fn settings_that_cannot_be_read_are_not_written_over() {
    let dir = scratch("settings");
    let path = dir.join("bench.json");
    std::fs::write(&path, "{ \"printer_url\": ").expect("write");
    let config = makercraft_core::bench::BenchConfig::default();
    assert!(config.save(&path).is_err());
    assert!(makercraft_core::home_city::save("vienna", &path).is_err());
    assert_eq!(
        std::fs::read_to_string(&path).expect("read"),
        "{ \"printer_url\": "
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_prepared_cities_say_where_each_fact_is_from() {
    let registry = resolve(vec![builtin_packs()]);
    for (id, spaces) in [("london", 4), ("paris", 5), ("new-york", 5)] {
        let pack = registry.get(PackKind::City, id).expect(id);
        let v = view(pack);
        assert_eq!(v.spaces.len(), spaces, "{id}");
        assert_eq!(v.fact_summary.unreadable_files, 0, "{id}");
        for s in &v.spaces {
            assert!(s.can.address.is_some(), "{}", s.can.title);
            for f in &s.facts {
                assert_eq!(f.confidence, Confidence::Published);
                assert!(f.source.starts_with("https://"), "{}", f.source);
            }
        }
    }
    let can = |city: &str, space: &str| {
        let pack = registry.get(PackKind::City, city).expect(city);
        view(pack)
            .spaces
            .iter()
            .find(|s| s.can.space_id == space)
            .map(|s| s.can.processes.clone())
            .expect(space)
    };
    use makercraft_core::builds::Process;
    // A workshop without a laser is not sent laser parts, and wood lathes turn no metal.
    for (city, space) in [
        ("london", "blackhorse-workshop"),
        ("paris", "l-etablisienne"),
    ] {
        assert_eq!(can(city, space), [Process::Saw], "{space}");
    }
    assert!(!can("paris", "cite-des-sciences-fab-lab").contains(&Process::Mill));
    assert!(!can("new-york", "hack-manhattan").contains(&Process::Mill));
    assert!(can("london", "london-hackspace").contains(&Process::Turn));
}

#[test]
fn a_place_that_splits_in_two_gets_two_files() {
    let dir = scratch("split");
    let (root, _) = save(&found(), &dir).expect("save");
    let path = root.join("spaces/osm-way-7.toml");
    let mut file = read(&path);
    file.fact[0].note = Some("mine".to_string());
    std::fs::write(&path, toml::to_string(&file).expect("toml")).expect("write");
    // The lab moves across town, so the two entries no longer match.
    let moved = LABS.replace("52.4901", "52.5901");
    let ask = |url: &str, f: &[(&str, &str)], p: bool| match url {
        FABLABS_URL => Ok(moved.clone()),
        _ => server(url, f, p),
    };
    let got = search(&berlin(), DAY, &ask).expect("search");
    assert_eq!(got.spaces.len(), 6);
    save(&got, &dir).expect("save");
    let osm = read(&path);
    assert!(osm.fact.iter().any(|f| f.note.as_deref() == Some("mine")));
    assert!(value(&osm, "laser").is_none(), "that was the lab's");
    let lab = read(&root.join("spaces/fablabs-happylabberlin.toml"));
    assert!(value(&lab, "laser").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_changed_value_counts_as_a_persons() {
    let dir = scratch("value");
    let (root, _) = save(&found(), &dir).expect("save");
    let path = root.join("spaces/osm-node-260050809.toml");
    let text = std::fs::read_to_string(&path).expect("read");
    std::fs::write(&path, text.replace("Open at events.", "Thursdays")).expect("write");
    save(&found(), &dir).expect("save");
    assert_eq!(value(&read(&path), "opening_hours"), Some("Thursdays"));
    // What nobody touched still follows the directory.
    let shut = OSM.replace("Rungestraße", "Neue Straße");
    let ask = |url: &str, f: &[(&str, &str)], p: bool| match url {
        OSM_URL => Ok(shut.clone()),
        _ => server(url, f, p),
    };
    save(&search(&berlin(), DAY, &ask).expect("search"), &dir).expect("save");
    let file = read(&path);
    assert_eq!(
        value(&file, "address"),
        Some("Neue Straße 20, 10179 Berlin")
    );
    assert_eq!(value(&file, "opening_hours"), Some("Thursdays"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_place_saved_twice_becomes_one_again() {
    let dir = scratch("twice");
    let only = |silent: &'static str| {
        move |url: &str, f: &[(&str, &str)], p: bool| {
            if url == silent {
                Err("busy".to_string())
            } else {
                server(url, f, p)
            }
        }
    };
    for silent in [OSM_URL, FABLABS_URL] {
        let got = search(&berlin(), DAY, &only(silent)).expect("half");
        save(&got, &dir).expect("save");
    }
    let (root, _) = save(&found(), &dir).expect("save");
    let names: Vec<String> = std::fs::read_dir(root.join("spaces"))
        .expect("dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".toml"))
        .collect();
    assert_eq!(names.len(), 5, "{names:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unclear_words_mean_ask_and_only_a_plain_no_means_no() {
    use makercraft_core::builds::Process::{Laser, Mill, Print};
    let space = |key: &str, value: &str| {
        let text = format!("title = \"X\"\n[[fact]]\nkey = \"{key}\"\nvalue = \"{value}\"\nsource = \"s\"\nchecked = \"2026-12-28\"\nconfidence = \"on-site\"\n[[fact]]\nkey = \"focus\"\nvalue = \"laser\"\nsource = \"s\"\nchecked = \"2026-12-28\"\nconfidence = \"unconfirmed\"\n");
        capabilities("x", &parse_fact_file(&text).expect("facts"))
    };
    for text in [
        "We don't have a laser",
        "Laser was sold",
        "Laser ohne Einschulung nutzbar",
    ] {
        assert_eq!(space("machines", text).ask_first, [Laser], "{text}");
    }
    assert!(space("Laser", "None any more").processes.is_empty());
    let mixed = space("machines", "3D printers and a laser cutter but no CNC");
    assert_eq!(mixed.ask_first, []);
    assert!(mixed.processes.contains(&Print) && mixed.processes.contains(&Laser));
    assert!(!mixed.processes.contains(&Mill));
    let shut = |s: &str| space("status", s).shut;
    for s in [
        "Currently closed",
        "Shut down",
        "geplant",
        "closed",
        "planned, may not exist yet",
    ] {
        assert!(shut(s), "{s}");
    }
    for s in [
        "Closed on Mondays",
        "Sonntags geschlossen",
        "Planned maintenance in May",
    ] {
        assert!(!shut(s), "{s}");
    }
}

#[test]
fn settings_in_another_encoding_are_left_alone() {
    let dir = scratch("latin");
    let path = dir.join("bench.json");
    std::fs::write(&path, [0x7b, 0xfc, 0x7d]).expect("write");
    let config = makercraft_core::bench::BenchConfig::default();
    assert!(config.save(&path).is_err());
    assert_eq!(std::fs::read(&path).expect("read"), [0x7b, 0xfc, 0x7d]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn doubtful_words_anywhere_in_a_fact_mean_ask_first() {
    use makercraft_core::builds::Process::{Laser, Saw};
    let space = |key: &str, value: &str| {
        let text = format!("title = \"X\"\n[[fact]]\nkey = \"{key}\"\nvalue = \"{value}\"\nsource = \"s\"\nchecked = \"2026-12-28\"\nconfidence = \"on-site\"\n");
        capabilities("x", &parse_fact_file(&text).expect("facts"))
    };
    for text in [
        "Trotec Speedy 300, broken",
        "Trotec Speedy 300. Sold in May",
        "Laser cutter (removed)",
        "Out of order since May",
        "Under repair",
        "No induction needed, Trotec Speedy 300",
        "No induction needed",
    ] {
        assert_eq!(space("laser", text).ask_first, [Laser], "{text}");
    }
    for text in ["No laser, CNC machine or 3D printer", "None"] {
        assert!(space("machines", text).processes.is_empty(), "{text}");
    }
    assert!(space("laser", "Not working, says the wiki")
        .processes
        .is_empty());
    let plain = space("laser", "Trotec Speedy 300, 60 W. An induction is needed.");
    assert!(plain.processes == [Laser] && plain.ask_first.is_empty());
    assert_eq!(space("tools", "Wood shop and hand tools").processes, [Saw]);
    let shut = |s: &str| space("status", s).shut;
    for s in [
        "Closed until further notice",
        "Closed for renovation",
        "Closed in 2025",
    ] {
        assert!(shut(s), "{s}");
    }
    assert!(!shut("Closed Mondays"));
}

#[test]
fn a_dispute_ends_when_the_directories_agree() {
    let dir = scratch("dispute");
    let (root, _) = save(&found(), &dir).expect("save");
    let path = root.join("spaces/osm-way-7.toml");
    let closed = LABS.replacen("\"active\"", "\"closed\"", 1);
    let half = |url: &str, f: &[(&str, &str)], p: bool| match url {
        OSM_URL => Err("busy".to_string()),
        FABLABS_URL => Ok(closed.clone()),
        _ => server(url, f, p),
    };
    save(&search(&berlin(), DAY, &half).expect("half"), &dir).expect("save");
    assert!(value(&read(&path), "status").is_some_and(|s| s.starts_with("disputed")));
    save(&found(), &dir).expect("save");
    assert_eq!(value(&read(&path), "status"), None);
    let _ = std::fs::remove_dir_all(&dir);
}
