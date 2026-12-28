//! Give a city pack to someone else as a folder of text files, and take one in.

use crate::city_seen::{self, keep_copy, read_sightings, sightings_file, write_sightings, SHARED};
use crate::home_city;
use crate::packs::{
    load_layers, open_pack_dir, parse_date, parse_fact_file, read_pack_file, user_packs_dir,
    Confidence, Fact, FactFile, Pack, PackKind, PackRegistry, MANIFEST_NAME,
};
use chrono::NaiveDate;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Kinds of file that travel. A pack is text; nothing in it is ever run.
const TEXT_FILES: &[&str] = &["toml", "md", "json", "txt", "csv"];
/// Most files and bytes of one shared pack.
const MAX_FILES: usize = 500;
const MAX_BYTES: usize = 20 * 1024 * 1024;

type Files = Vec<(String, String)>;

/// Put a new folder in place as a whole: it is complete, or it is not there.
fn put_folder(parent: &Path, name: &str, files: &Files) -> Result<PathBuf, String> {
    let target = parent.join(name);
    if target.exists() {
        return Err(format!(
            "{} is there already and is left alone",
            target.display()
        ));
    }
    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let part = parent.join(format!(".{name}.{}.part", std::process::id()));
    // A new folder, so that the clean-up below can only remove what was written here.
    std::fs::create_dir(&part).map_err(|e| format!("{}: {e}", part.display()))?;
    let write = || -> std::io::Result<()> {
        for (rel, text) in files {
            let path = part.join(rel);
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(path, text)?;
        }
        std::fs::rename(&part, &target)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_dir_all(&part);
        format!("{}: {e}", target.display())
    })?;
    Ok(target)
}

/// What a pack folder has besides `files`: links, hidden files, packs inside the pack.
fn besides(dir: &Path, prefix: &str, files: &BTreeSet<String>, out: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        if out.len() >= MAX_FILES {
            return;
        }
        let rel = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if files.contains(&rel) {
            continue;
        }
        let below = format!("{rel}/");
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        if is_dir
            && files
                .range(below.clone()..)
                .next()
                .is_some_and(|f| f.starts_with(&below))
        {
            besides(&entry.path(), &below, files, out);
        } else {
            out.push(if is_dir { below } else { rel });
        }
    }
}

/// The text files of a pack, and the names of the ones that stay behind.
fn text_files(pack: &Pack) -> Result<(Files, Vec<String>), String> {
    let (mut files, mut left) = (Vec::new(), Vec::new());
    let mut bytes = 0;
    let listed = pack.files();
    if let Some(root) = pack.root() {
        besides(root, "", &listed.iter().cloned().collect(), &mut left);
    }
    for rel in listed {
        let travels = rel
            .rsplit_once('.')
            .is_some_and(|(_, ext)| TEXT_FILES.contains(&ext));
        if !travels {
            left.push(rel);
            continue;
        }
        let text = read_pack_file(pack, &rel).map_err(|e| format!("{rel}: {e}"))?;
        bytes += text.len();
        files.push((rel, text));
        if files.len() > MAX_FILES || bytes > MAX_BYTES {
            return Err(format!(
                "the pack is larger than {MAX_FILES} files or {} MB",
                MAX_BYTES / 1024 / 1024
            ));
        }
    }
    left.sort();
    Ok((files, left))
}

/// What sharing a city writes.
#[derive(Debug, Clone, Serialize)]
pub struct Parcel {
    pub folder: PathBuf,
    pub files: Vec<String>,
    /// Files of the pack that do not travel: backups, links and anything that is not text.
    pub left_out: Vec<String>,
    /// Facts seen on site that travel with it, notes included.
    pub seen_on_site: usize,
}

/// Write a city pack with everything seen on site as a new folder below `out`.
///
/// # Errors
/// A file of the pack is unreadable, the folder exists already, or writing failed.
pub fn export(pack: &Pack, out: &Path, confirm: bool) -> Result<Parcel, String> {
    let city = city_seen::facts(pack);
    if let Some(problem) = city.problems.first() {
        return Err(problem.clone());
    }
    let (mut files, left_out) = text_files(pack)?;
    for space in &city.spaces {
        if space.corrected.is_empty() && pack.has_file(&format!("spaces/{}.toml", space.id)) {
            continue;
        }
        let rel = format!("spaces/{}.toml", space.id);
        let text = toml::to_string(&space.file).map_err(|e| format!("{rel}: {e}"))?;
        parse_fact_file(&text).map_err(|e| format!("{rel}: {e}"))?;
        files.retain(|(name, _)| *name != rel);
        files.push((rel, text));
    }
    let name = &pack.manifest.id;
    let folder = out.join(name);
    if folder.exists() {
        return Err(format!(
            "{} is there already and is left alone",
            folder.display()
        ));
    }
    if confirm {
        put_folder(out, name, &files)?;
    }
    Ok(Parcel {
        folder,
        files: files.into_iter().map(|(rel, _)| rel).collect(),
        left_out,
        seen_on_site: city.summary().on_site,
    })
}

/// A fact of a shared pack about a place the user has too.
#[derive(Debug, Clone, Serialize)]
pub struct Offered {
    pub space: String,
    pub fact: Fact,
    /// What counts here now.
    pub here: Vec<Fact>,
}

/// What a shared pack brings.
#[derive(Debug, Clone, Serialize)]
pub struct Arrival {
    pub id: String,
    pub title: String,
    /// The whole pack is new here.
    pub new_city: bool,
    /// Titles of the places that are new here.
    pub new_spaces: Vec<String>,
    /// Seen on site by others, where the user has not seen anything.
    pub taken: Vec<Offered>,
    /// Left out, because the user saw it, or has a later word from someone else.
    pub yours_stay: Vec<Offered>,
    /// Files and facts of the shared pack that are not taken.
    pub left_out: Vec<String>,
}

impl Arrival {
    /// Whether there is nothing in it that is new here.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.new_city && self.new_spaces.is_empty() && self.taken.is_empty()
    }
}

/// Make the facts of a pack from someone else say so. "Seen on site" is what the user saw; here it
/// was someone else, whatever the file says. A day that has not come yet proves nothing.
fn from_others(file: &mut FactFile, today: NaiveDate) {
    *file = city_seen::tidy(std::mem::take(file));
    for f in &mut file.fact {
        let claims_you = f.source.trim().eq_ignore_ascii_case(city_seen::SEEN);
        if f.confidence == Confidence::OnSite {
            if !claims_you && f.source != city_seen::SEEN_BY_OTHERS {
                let own = f.note.take().map(|n| format!(". {n}")).unwrap_or_default();
                f.note = Some(format!("{}{own}", f.source));
            }
            f.source = city_seen::SEEN_BY_OTHERS.to_string();
            let odd_key = city_seen::clean_key(&f.key).is_err();
            if odd_key || parse_date(&f.checked).is_none_or(|day| day > today) {
                f.confidence = Confidence::Unconfirmed;
            }
        } else if claims_you {
            f.source = city_seen::SEEN_BY_OTHERS.to_string();
            f.confidence = Confidence::Unconfirmed;
        }
    }
}

/// Whether a place of someone else's pack may give its name to a file here. `Metalab` and
/// `metalab` are one file on Windows, so only small letters pass.
fn safe_name(id: &str) -> bool {
    const DEVICES: &[&str] = &["con", "prn", "aux", "nul"];
    !id.is_empty()
        && id.len() <= 100
        && !DEVICES.contains(&id)
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Add the new folder of a city nobody has here yet.
fn take_city(pack: &Pack, dir: &Path, today: NaiveDate, confirm: bool) -> Result<Arrival, String> {
    let (mut files, left_out) = text_files(pack)?;
    let mut new_spaces = Vec::new();
    for (rel, text) in &mut files {
        if !rel.starts_with("spaces/") || !rel.ends_with(".toml") {
            continue;
        }
        let mut file = parse_fact_file(text).map_err(|e| format!("{rel}: {e}"))?;
        new_spaces.push(file.title.clone().unwrap_or_else(|| rel.clone()));
        let before = file.clone();
        from_others(&mut file, today);
        if file != before {
            *text = toml::to_string(&file).map_err(|e| format!("{rel}: {e}"))?;
        }
    }
    let id = pack.manifest.id.clone();
    if dir.join(&id).exists() {
        return Err(format!(
            "{} is there already, but it is no city pack that can be read. It is left alone",
            dir.join(&id).display()
        ));
    }
    if confirm {
        put_folder(dir, &id, &files)?;
    }
    Ok(Arrival {
        id,
        title: pack.manifest.title.clone(),
        new_city: true,
        new_spaces,
        taken: Vec::new(),
        yours_stay: Vec::new(),
        left_out,
    })
}

/// Take from a shared pack what is new about a city the user has: places, and what was seen.
fn take_news(
    theirs: &Pack,
    mine: &Pack,
    today: NaiveDate,
    confirm: bool,
) -> Result<Arrival, String> {
    // First, because it refuses a pack that is too large.
    let (files, left_out) = text_files(theirs)?;
    let shared = city_seen::facts(theirs);
    let here = city_seen::facts(mine);
    if let Some(problem) = shared.problems.iter().chain(&here.problems).next() {
        return Err(problem.clone());
    }
    let mut arrival = Arrival {
        id: mine.manifest.id.clone(),
        title: mine.manifest.title.clone(),
        new_city: false,
        new_spaces: Vec::new(),
        taken: Vec::new(),
        yours_stay: Vec::new(),
        left_out,
    };
    let folder = mine
        .corrections()
        .ok_or("there is no folder for your own packs")?;
    for (rel, text) in &files {
        let is_place = rel.starts_with("spaces/") && rel.ends_with(".toml");
        let known = ["pack.toml", "search.json"].contains(&rel.as_str())
            || read_pack_file(mine, rel).is_ok_and(|t| t == *text);
        if !is_place && !known {
            arrival.left_out.push(rel.clone());
        }
    }
    let mut writes: Vec<(PathBuf, FactFile)> = Vec::new();
    for mut space in shared.spaces {
        from_others(&mut space.file, today);
        let path = sightings_file(folder, &space.id);
        let Some(own) = here.spaces.iter().find(|s| s.id == space.id) else {
            if !safe_name(&space.id) {
                arrival.left_out.push(format!("spaces/{}.toml", space.id));
                continue;
            }
            let title = space.file.title.get_or_insert_with(|| space.id.clone());
            arrival.new_spaces.push(title.clone());
            writes.push((sightings_file(&folder.join(SHARED), &space.id), space.file));
            continue;
        };
        let mut file = read_sightings(&path)?.unwrap_or_default();
        let mut news = Vec::new();
        for fact in space.file.fact {
            let day = parse_date(&fact.checked);
            let now: Vec<Fact> = own
                .file
                .fact
                .iter()
                .filter(|f| f.key == fact.key)
                .cloned()
                .collect();
            if fact.confidence != Confidence::OnSite {
                if !now.iter().any(|f| f.value == fact.value) {
                    let line = format!("{}, {}: {}", space.id, fact.key, fact.value);
                    arrival.left_out.push(line);
                }
                continue;
            }
            let stays = now
                .iter()
                .filter(|f| f.confidence == Confidence::OnSite)
                .any(|f| f.source == city_seen::SEEN || parse_date(&f.checked) >= day);
            let same = now
                .iter()
                .any(|f| f.value == fact.value && f.note == fact.note);
            let offered = Offered {
                space: space.id.clone(),
                fact: fact.clone(),
                here: now,
            };
            if !stays {
                news.push(fact);
                arrival.taken.push(offered);
            } else if !same {
                arrival.yours_stay.push(offered);
            }
        }
        if news.is_empty() {
            continue;
        }
        if file.title.is_none() {
            file.title.clone_from(&own.file.title);
        }
        file.fact.retain(|f| !news.iter().any(|n| n.key == f.key));
        file.fact.extend(news);
        writes.push((path, file));
    }
    if confirm {
        for (path, file) in &writes {
            // What the user wrote before stays beside the file.
            keep_copy(path, true)?;
            write_sightings(path, file)?;
        }
    }
    Ok(arrival)
}

/// Take in a city pack from the folder `from`. A city that is new here is copied to `packs_dir`.
/// Of one the user has, only new places and what others saw on site are taken.
///
/// # Errors
/// The folder is no readable city pack, or writing failed.
pub fn import(
    from: &Path,
    registry: &PackRegistry,
    packs_dir: &Path,
    today: NaiveDate,
    confirm: bool,
) -> Result<Arrival, String> {
    let shared =
        open_pack_dir(from).map_err(|e| format!("{}: {e}", from.join(MANIFEST_NAME).display()))?;
    if shared.manifest.kind != PackKind::City {
        return Err(format!(
            "this is a pack of the kind {}, not a city",
            shared.manifest.kind.as_str()
        ));
    }
    match registry.get(PackKind::City, &shared.manifest.id) {
        Some(mine) => take_news(&shared, mine, today, confirm),
        None => take_city(&shared, packs_dir, today, confirm),
    }
}

/// `city.export`: write a city pack for someone else. An empty id is the home city.
#[must_use]
pub fn export_json(id: &str, out_dir: &str, confirm: bool) -> serde_json::Value {
    let answer = || -> Result<serde_json::Value, String> {
        if out_dir.trim().is_empty() {
            return Err("say which folder to write to".to_string());
        }
        let registry = load_layers(None).0;
        let pack = home_city::pick(&registry, id, &home_city::saved())?
            .ok_or_else(|| home_city::NO_CITY_NOTE.to_string())?;
        let parcel = export(pack, Path::new(out_dir.trim()), confirm)?;
        Ok(serde_json::json!({
            "saved": confirm, "city": pack.manifest.id,
            "folder": parcel.folder.to_string_lossy().replace('\\', "/"),
            "files": parcel.files, "left_out": parcel.left_out,
            "seen_on_site": parcel.seen_on_site,
        }))
    };
    answer().unwrap_or_else(|e| serde_json::json!({"saved": false, "error": e}))
}

/// `city.import`: take in a city pack someone shared.
#[must_use]
pub fn import_json(path: &str, confirm: bool) -> serde_json::Value {
    let answer = || -> Result<serde_json::Value, String> {
        if path.trim().is_empty() {
            return Err("say which folder the shared pack is in".to_string());
        }
        let dir = user_packs_dir().ok_or("there is no folder for your own packs")?;
        let today = chrono::Local::now().date_naive();
        let arrival = import(
            Path::new(path.trim()),
            &load_layers(None).0,
            &dir,
            today,
            confirm,
        )?;
        let mut answer = serde_json::to_value(&arrival).map_err(|e| e.to_string())?;
        answer["saved"] = (confirm && !arrival.is_empty()).into();
        Ok(answer)
    };
    answer().unwrap_or_else(|e| serde_json::json!({"saved": false, "error": e}))
}
