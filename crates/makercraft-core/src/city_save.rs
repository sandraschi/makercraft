//! Save a search for makerspaces as a city pack, and update it without losing what people wrote.

use crate::city_find::{entries, Found, FoundSpace, CREDIT, DISPUTED};
use crate::packs::{parse_fact_file, valid_id, Confidence, Fact, FactFile, MANIFEST_NAME};
use std::path::{Path, PathBuf};

const OSM_ENTRY: &str = "https://www.openstreetmap.org/";
const LAB_ENTRY: &str = "https://www.fablabs.io/labs/";

/// Write a file as a whole: a full disk or a crash leaves the old one, never half of the new one.
pub(crate) fn write_whole(path: &Path, text: &str) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut name = path.as_os_str().to_os_string();
    name.push(".new");
    let new = PathBuf::from(name);
    let done = std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, path));
    if done.is_err() {
        // Only the unfinished copy; there may be none.
        let _ = std::fs::remove_file(&new);
    }
    done.map_err(fail)
}

/// File name for a new place, from its first directory entry: `osm-node-260050809`.
fn file_stem(space: &FoundSpace) -> String {
    let url = space.entries().next().unwrap_or_default();
    if let Some(rest) = url.strip_prefix(OSM_ENTRY) {
        return format!("osm-{}", rest.replace('/', "-"));
    }
    let slug = url.strip_prefix(LAB_ENTRY).unwrap_or(url);
    let safe: String = slug
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(60)
        .collect();
    let safe = safe.to_ascii_lowercase();
    if safe == slug {
        return format!("fablabs-{safe}");
    }
    // `fab_lab` and `fab.lab` are two labs, so what was changed goes into a check number (FNV-1a).
    let sum = slug.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    format!("fablabs-{safe}-{sum:08x}")
}

/// Whether a person wrote or confirmed this fact, as opposed to an earlier search.
fn by_a_person(f: &Fact) -> bool {
    let searched = f.source.starts_with(OSM_ENTRY) || f.source.starts_with(LAB_ENTRY);
    f.confidence != Confidence::Unconfirmed || !searched || f.note.is_some()
}

/// The new facts of a place, joined with the ones saved before.
fn update(old: Vec<Fact>, space: &FoundSpace) -> Vec<Fact> {
    let now: Vec<&str> = space.entries().collect();
    // Directory entries missing this time: the directory did not answer, or dropped the place.
    let osm_missing = entries(&old).any(|u| u.starts_with(OSM_ENTRY) && !now.contains(&u));
    let mut facts = space.facts.clone();
    if osm_missing {
        for f in facts.iter_mut().filter(|f| f.key == "status") {
            f.value = DISPUTED.to_string();
        }
    }
    let mut kept = Vec::new();
    for f in old {
        if by_a_person(&f) {
            // An entry address is how the place is found again, so it is never replaced.
            if f.key != "listed_in" {
                facts.retain(|n| n.key != f.key);
            }
            kept.push(f);
        } else if !now.contains(&f.source.as_str())
            && (f.key == "listed_in" || !facts.iter().any(|n| n.key == f.key))
        {
            kept.push(f);
        }
    }
    // A machine fact kept above must not stand beside a person's fact of the same key.
    let theirs: Vec<String> = kept
        .iter()
        .filter(|f| by_a_person(f) && f.key != "listed_in")
        .map(|f| f.key.clone())
        .collect();
    kept.retain(|f| by_a_person(f) || !theirs.contains(&f.key));
    facts.extend(kept);
    facts
}

/// Whether two versions of a place say the same, whatever their dates and order.
fn same_facts(a: &FactFile, b: &FactFile) -> bool {
    let list = |f: &FactFile| {
        let mut all: Vec<_> = f
            .fact
            .iter()
            .map(|f| {
                (
                    f.key.clone(),
                    f.value.clone(),
                    f.source.clone(),
                    f.note.clone(),
                )
            })
            .collect();
        all.sort();
        all
    };
    a.title == b.title && list(a) == list(b)
}

/// Save a search as a city pack below `packs_dir` and return its folder and file count.
///
/// Searching again updates the pack. Facts a person added or confirmed stay, and win over what
/// the directories say; places that are no longer listed stay as they were. When something in a
/// file changes, the version before stays beside it as `<name>.toml.<time>.old`.
///
/// # Errors
/// Nothing was found, a file of the pack is not readable (it is left alone), or writing failed.
pub fn save(found: &Found, packs_dir: &Path) -> Result<(PathBuf, usize), String> {
    if found.spaces.is_empty() {
        return Err("nothing was found, so there is nothing to save".to_string());
    }
    let id = found.place.pack_id();
    if !valid_id(&id) {
        return Err(format!("{id:?} cannot be a pack id"));
    }
    let root = packs_dir.join(&id);
    let dir = root.join("spaces");
    let fail = |p: &Path, e: &dyn std::fmt::Display| format!("{}: {e}", p.display());
    std::fs::create_dir_all(&dir).map_err(|e| fail(&dir, &e))?;

    let mut old: Vec<(PathBuf, String, FactFile)> = Vec::new();
    for item in std::fs::read_dir(&dir).map_err(|e| fail(&dir, &e))? {
        let path = item.map_err(|e| fail(&dir, &e))?.path();
        if path.extension().is_some_and(|e| e == "toml") {
            let text = std::fs::read_to_string(&path).map_err(|e| fail(&path, &e))?;
            let file = parse_fact_file(&text).map_err(|e| fail(&path, &e))?;
            old.push((path, text, file));
        }
    }

    // Everything is put together before the first file is written.
    let now = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let mut backups = Vec::new();
    let mut files = Vec::new();
    for space in &found.spaces {
        let path = dir.join(format!("{}.toml", file_stem(space)));
        let before = old
            .iter()
            .position(|(_, _, f)| entries(&f.fact).any(|u| space.entries().any(|v| v == u)))
            // Its entry address was edited away, but the file is still this place's.
            .or_else(|| old.iter().position(|(p, _, _)| *p == path))
            .map(|i| old.swap_remove(i));
        let Some((path, text, before)) = before else {
            let file = FactFile {
                title: Some(space.title.clone()),
                fact: space.facts.clone(),
            };
            let text = toml::to_string(&file).map_err(|e| fail(&path, &e))?;
            files.push((path, text));
            continue;
        };
        let untouched = toml::to_string(&before).is_ok_and(|t| t == text);
        let file = FactFile {
            title: before.title.clone().or_else(|| Some(space.title.clone())),
            fact: update(before.fact.clone(), space),
        };
        if !untouched || !same_facts(&before, &file) {
            let mut name = path.as_os_str().to_os_string();
            name.push(format!(".{now}.old"));
            backups.push((PathBuf::from(name), text));
        }
        let text = toml::to_string(&file).map_err(|e| fail(&path, &e))?;
        files.push((path, text));
    }
    let manifest = root.join(MANIFEST_NAME);
    if !manifest.exists() {
        let quoted = |t: &str| toml::Value::String(t.to_string()).to_string();
        files.push((
            manifest,
            format!(
                "kind = \"city\"\nid = {}\ntitle = {}\nversion = \"0.1.0\"\nlanguage = \"en\"\ndescription = {}\nsources = [\"https://www.openstreetmap.org/copyright\", \"https://www.fablabs.io/labs\"]\n",
                quoted(&id),
                quoted(&found.place.label()),
                quoted(&format!("Found by a search in public directories: {CREDIT}. Nobody has checked these entries. Ask before you go.")),
            ),
        ));
    }
    for (path, text) in &backups {
        write_whole(path, text)?;
    }
    for (path, text) in &files {
        write_whole(path, text)?;
    }
    Ok((root, files.len()))
}
