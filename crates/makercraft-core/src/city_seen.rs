//! What people saw on site, laid over a city pack.
//!
//! The pack itself is never changed. A sighting goes into `.corrections/<city>/<space>.toml` below
//! the user's pack folder, so a new release and a new search both leave it alone, and taking it
//! back brings the pack's own words back. Places that came with a shared pack are in
//! `.corrections/<city>/shared/`: they are read like places of the pack.

use crate::city_save::write_whole;
use crate::home_city;
use crate::packs::{
    load_layers, parse_date, parse_fact_file, read_pack_file, user_packs_dir, Confidence, Fact,
    FactFile, FactSummary, Pack,
};
use chrono::NaiveDate;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Folder of the sightings, below the pack folder. The pack scan skips names with a dot in front.
pub(crate) const FOLDER: &str = ".corrections";
/// Folder of the places others shared, below the one of the city.
pub(crate) const SHARED: &str = "shared";
/// Source of a fact the user saw.
pub const SEEN: &str = "seen on site";
/// Source of a fact that came with a shared pack.
pub const SEEN_BY_OTHERS: &str = "seen on site by someone who shared this pack";
/// Longest value or note, in characters.
const MAX_TEXT: usize = 1000;

/// A fact in effect that did not come from the pack, and what the pack says instead.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Corrected {
    pub key: String,
    /// Empty when the pack says nothing about it.
    pub pack_says: Vec<Fact>,
}

/// One place with the facts in effect.
#[derive(Debug, Clone, Serialize)]
pub struct Space {
    pub id: String,
    pub file: FactFile,
    pub corrected: Vec<Corrected>,
}

/// The places of a city pack with the sightings laid over them.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CityFacts {
    pub spaces: Vec<Space>,
    /// Files that could not be read. What they say is missing here.
    pub problems: Vec<String>,
}

impl CityFacts {
    /// What the facts in effect rest on.
    #[must_use]
    pub fn summary(&self) -> FactSummary {
        let mut sum = FactSummary {
            unreadable_files: self.problems.len(),
            ..FactSummary::default()
        };
        for fact in self.spaces.iter().flat_map(|s| &s.file.fact) {
            match fact.confidence {
                Confidence::Published => sum.published += 1,
                Confidence::OnSite => sum.on_site += 1,
                Confidence::Unconfirmed => sum.unconfirmed += 1,
            }
        }
        sum
    }
}

pub(crate) fn sightings_file(folder: &Path, space: &str) -> PathBuf {
    folder.join(format!("{space}.toml"))
}

/// Write the names of facts one way, so that `Laser` and `laser` are not two facts.
pub(crate) fn tidy(mut file: FactFile) -> FactFile {
    for f in &mut file.fact {
        if let Ok(key) = clean_key(&f.key) {
            f.key = key;
        }
    }
    file
}

/// Read a sightings file; `None` when there is none.
pub(crate) fn read_sightings(path: &Path) -> Result<Option<FactFile>, String> {
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    match std::fs::read_to_string(path) {
        Ok(text) => parse_fact_file(&text)
            .map(|f| Some(tidy(f)))
            .map_err(|e| fail(&e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(fail(&e)),
    }
}

/// Copy a sightings file to `<name>.<time>.old` when it has something in it that writing it again
/// would lose, such as a comment written by hand, or `always`.
pub(crate) fn keep_copy(path: &Path, always: bool) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(fail(&e)),
    };
    let ours = parse_fact_file(&text)
        .ok()
        .and_then(|f| toml::to_string(&f).ok())
        .is_some_and(|t| t == text);
    if ours && !always {
        return Ok(());
    }
    let mut old = path.as_os_str().to_os_string();
    old.push(
        chrono::Local::now()
            .format(".%Y%m%d-%H%M%S%3f.old")
            .to_string(),
    );
    write_whole(&PathBuf::from(old), &text)
}

/// Write a sightings file, but never one that could not be read again.
pub(crate) fn write_sightings(path: &Path, file: &FactFile) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let text = toml::to_string(file).map_err(|e| fail(&e))?;
    parse_fact_file(&text).map_err(|e| fail(&e))?;
    keep_copy(path, false)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| fail(&e))?;
    }
    write_whole(path, &text)
}

/// Lay sightings over the facts of a place. Only what was seen on site counts here.
fn lay_over(facts: &mut Vec<Fact>, sightings: Vec<Fact>) -> Vec<Corrected> {
    let mut corrected: Vec<Corrected> = Vec::new();
    for seen in sightings {
        if seen.confidence != Confidence::OnSite {
            continue;
        }
        if corrected.iter().any(|c| c.key == seen.key) {
            facts.push(seen);
            continue;
        }
        let at = facts.iter().position(|f| f.key == seen.key);
        let (pack_says, rest) = std::mem::take(facts)
            .into_iter()
            .partition(|f| f.key == seen.key);
        *facts = rest;
        corrected.push(Corrected {
            key: seen.key.clone(),
            pack_says,
        });
        facts.insert(at.unwrap_or(facts.len()), seen);
    }
    corrected
}

/// Names of the fact files directly in `dir`, without the ending, sorted.
fn names_in(dir: &Path) -> Vec<String> {
    let listed = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut names: Vec<String> = listed
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "toml"))
        .filter_map(|p| Some(p.file_stem()?.to_string_lossy().to_string()))
        .collect();
    names.sort();
    names
}

/// The places of a city pack, with what was seen on site laid over what the pack says.
#[must_use]
pub fn facts(pack: &Pack) -> CityFacts {
    let mut out = CityFacts::default();
    let folder = pack.corrections();
    let mut places: Vec<(String, FactFile)> = Vec::new();
    for rel in pack.files() {
        let Some(id) = rel
            .strip_prefix("spaces/")
            .and_then(|r| r.strip_suffix(".toml"))
        else {
            continue;
        };
        match read_pack_file(pack, &rel).and_then(|text| parse_fact_file(&text)) {
            Ok(file) => places.push((id.to_string(), tidy(file))),
            Err(e) => out.problems.push(format!("{rel}: {e}")),
        }
    }
    let in_pack = |id: &str| pack.has_file(&format!("spaces/{id}.toml"));
    if let Some(folder) = folder {
        let shared = folder.join(SHARED);
        for id in names_in(&shared).into_iter().filter(|id| !in_pack(id)) {
            match read_sightings(&sightings_file(&shared, &id)) {
                Ok(file) => places.extend(file.map(|f| (id, f))),
                Err(e) => out.problems.push(e),
            }
        }
        // Something was seen at a place the pack does not have any more.
        for id in names_in(folder).into_iter().filter(|id| !in_pack(id)) {
            if !places.iter().any(|(known, _)| *known == id) {
                places.push((id, FactFile::default()));
            }
        }
    }
    for (id, mut file) in places {
        let mut corrected = Vec::new();
        match folder.map(|f| read_sightings(&sightings_file(f, &id))) {
            Some(Ok(Some(seen))) => {
                file.title = file.title.or(seen.title);
                corrected = lay_over(&mut file.fact, seen.fact);
            }
            Some(Err(e)) => out.problems.push(e),
            _ => {}
        }
        out.spaces.push(Space {
            id,
            file,
            corrected,
        });
    }
    out
}

/// Something a person saw at a place.
#[derive(Debug, Clone, Default, Serialize, serde::Deserialize)]
pub struct Sighting {
    pub space: String,
    pub key: String,
    /// Empty when it is as the pack says.
    pub value: String,
    /// Empty keeps the note that is there when the value stays, and means none when it changes.
    pub note: String,
    /// Day of the visit, like 2026-12-28.
    pub date: String,
}

/// One line, without control characters.
fn plain(text: &str, what: &str) -> Result<String, String> {
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect();
    let text = words.join(" ");
    if text.chars().count() > MAX_TEXT {
        return Err(format!("the {what} is longer than {MAX_TEXT} characters"));
    }
    Ok(text)
}

/// `3D printers` and `3d_printers` are the same key.
pub(crate) fn clean_key(key: &str) -> Result<String, String> {
    let key = key.trim().to_ascii_lowercase().replace([' ', '-'], "_");
    let fine = key
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if key.is_empty() || key.len() > 40 || !fine {
        return Err(format!(
            "{key:?} cannot be the name of a fact: use up to 40 letters a to z, digits and _"
        ));
    }
    if key == "listed_in" {
        return Err(
            "listed_in says which directory a place was found in and cannot be seen on site"
                .to_string(),
        );
    }
    Ok(key)
}

fn folder_of(pack: &Pack) -> Result<&Path, String> {
    pack.corrections()
        .ok_or_else(|| "there is no folder for your own packs".to_string())
}

fn space_of(pack: &Pack, id: &str) -> Result<Space, String> {
    let mut all = facts(pack).spaces;
    match all.iter().position(|s| s.id == id.trim()) {
        Some(i) => Ok(all.swap_remove(i)),
        None => {
            let ids: Vec<&str> = all.iter().map(|s| s.id.as_str()).collect();
            Err(format!(
                "{} has no place {id:?}. It has: {}",
                pack.manifest.id,
                ids.join(", ")
            ))
        }
    }
}

/// The fact a sighting would become, and the place it belongs to. Nothing is written.
///
/// # Errors
/// The place, the key or the date is wrong, or there is nothing to confirm.
pub fn prepare(pack: &Pack, s: &Sighting, today: NaiveDate) -> Result<(Space, Fact), String> {
    let space = space_of(pack, &s.space)?;
    let key = clean_key(&s.key)?;
    let date =
        parse_date(&s.date).ok_or_else(|| format!("{:?} is not a date like 2026-12-28", s.date))?;
    if date > today {
        return Err(format!("{date} is in the future"));
    }
    let mut value = plain(&s.value, "text")?;
    let mut note = Some(plain(&s.note, "note")?).filter(|n| !n.is_empty());
    let known: Vec<&Fact> = space.file.fact.iter().filter(|f| f.key == key).collect();
    if value.is_empty() {
        value = match known.as_slice() {
            [one] => one.value.clone(),
            [] => {
                return Err(format!(
                    "nothing is known about {key} at {}, so say what you saw",
                    space.id
                ))
            }
            _ => {
                return Err(format!(
                    "{} says more than one thing about {key}, so say which is true",
                    space.id
                ))
            }
        };
    }
    if note.is_none() {
        let same = known.iter().find(|f| f.value == value);
        note = same.and_then(|f| f.note.clone());
    }
    let fact = Fact {
        key,
        value,
        source: SEEN.to_string(),
        checked: date.to_string(),
        confidence: Confidence::OnSite,
        note,
    };
    Ok((space, fact))
}

/// Keep a sighting. It replaces an earlier one about the same thing.
///
/// # Errors
/// See [`prepare`]; also when the file is unreadable (it is left alone) or cannot be written.
pub fn record(pack: &Pack, s: &Sighting, today: NaiveDate) -> Result<Fact, String> {
    let (space, fact) = prepare(pack, s, today)?;
    let path = sightings_file(folder_of(pack)?, &space.id);
    let mut file = read_sightings(&path)?.unwrap_or_default();
    if file.title.is_none() {
        file.title = space.file.title;
    }
    let old = file.fact.iter().find(|f| f.key == fact.key);
    if old.is_some_and(|f| f.note.is_some() && f.note != fact.note) {
        keep_copy(&path, true)?;
    }
    file.fact.retain(|f| f.key != fact.key);
    file.fact.push(fact.clone());
    write_sightings(&path, &file)?;
    Ok(fact)
}

/// Take a sighting back, so that the pack's own words count again.
///
/// # Errors
/// There is no such sighting, or the file cannot be read or written.
pub fn take_back(pack: &Pack, space: &str, key: &str) -> Result<Fact, String> {
    let space = space_of(pack, space)?;
    let key = clean_key(key)?;
    let path = sightings_file(folder_of(pack)?, &space.id);
    let mut file = read_sightings(&path)?.unwrap_or_default();
    let at = file
        .fact
        .iter()
        .position(|f| f.key == key && f.confidence == Confidence::OnSite)
        .ok_or_else(|| format!("you have not said anything about {key} at {}", space.id))?;
    let gone = file.fact.remove(at);
    if file.fact.is_empty() {
        keep_copy(&path, false)?;
        std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    } else {
        write_sightings(&path, &file)?;
    }
    Ok(gone)
}

/// `city.seen`: keep or take back what the user saw. Without `confirm` it only says what it would
/// do. An empty `city` is the home city, an empty date is today.
#[must_use]
pub fn seen_json(city: &str, s: &Sighting, undo: bool, confirm: bool) -> serde_json::Value {
    let today = chrono::Local::now().date_naive();
    let mut s = s.clone();
    if s.date.trim().is_empty() {
        s.date = today.to_string();
    }
    let answer = || -> Result<serde_json::Value, String> {
        let registry = load_layers(None).0;
        let pack = home_city::pick(&registry, city, &home_city::saved())?
            .ok_or_else(|| home_city::NO_CITY_NOTE.to_string())?;
        if undo {
            let space = space_of(pack, &s.space)?;
            let key = clean_key(&s.key)?;
            let now = space.corrected.iter().find(|c| c.key == key);
            let pack_says = &now
                .ok_or_else(|| format!("you have not said anything about {key} at {}", space.id))?
                .pack_says;
            if confirm {
                take_back(pack, &s.space, &s.key)?;
            }
            return Ok(serde_json::json!({
                "saved": confirm, "city": pack.manifest.id, "space": space.id, "key": key,
                "taken_back": true, "pack_says": pack_says,
            }));
        }
        let (space, fact) = prepare(pack, &s, today)?;
        let before: Vec<&Fact> = space
            .file
            .fact
            .iter()
            .filter(|f| f.key == fact.key)
            .collect();
        if confirm {
            record(pack, &s, today)?;
        }
        // How the planner understands it, so that a wrong reading is noticed.
        let mut after = space.file.clone();
        lay_over(&mut after.fact, vec![fact.clone()]);
        let can = crate::planner::capabilities(&space.id, &after);
        Ok(serde_json::json!({
            "saved": confirm, "city": pack.manifest.id, "space": space.id,
            "before": before, "now": fact,
            "machines": can.processes, "ask_first": can.ask_first, "shut": can.shut,
        }))
    };
    answer().unwrap_or_else(|e| serde_json::json!({"saved": false, "error": e}))
}

/// Where the sightings of a city go, for the packs of [`load_layers`].
pub(crate) fn folder(city: &str) -> Option<PathBuf> {
    user_packs_dir().map(|dir| dir.join(FOLDER).join(city))
}
