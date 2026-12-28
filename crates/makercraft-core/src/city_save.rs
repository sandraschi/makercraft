//! Save a search for makerspaces as a city pack, and update it without losing what people wrote.

use crate::city_find::{entries, Found, FoundSpace, CREDIT, DISPUTED};
use crate::packs::{parse_fact_file, valid_id, Confidence, Fact, FactFile, MANIFEST_NAME};
use std::collections::BTreeSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};

const OSM_ENTRY: &str = "https://www.openstreetmap.org/";
const LAB_ENTRY: &str = "https://www.fablabs.io/labs/";
/// What the searches wrote, so that a value changed by a person can be told from an old answer.
const WRITTEN: &str = "search.json";

/// Write a file as a whole: a full disk or a crash leaves the old one, never half of the new one.
pub(crate) fn write_whole(path: &Path, text: &str) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut name = path.as_os_str().to_os_string();
    name.push(".new");
    let new = PathBuf::from(name);
    let done = std::fs::File::create(&new)
        .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()))
        .and_then(|()| std::fs::rename(&new, path));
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

/// One line of [`WRITTEN`].
fn mark(f: &Fact) -> String {
    format!("{} {} {}", f.source, f.key, f.value)
}

/// What the searches before wrote; `None` when the list is missing.
type Written = Option<BTreeSet<String>>;

/// Whether a person wrote, changed or confirmed this fact, as opposed to an earlier search.
fn by_a_person(f: &Fact, written: &Written) -> bool {
    let searched = f.source.starts_with(OSM_ENTRY) || f.source.starts_with(LAB_ENTRY);
    f.confidence != Confidence::Unconfirmed
        || !searched
        || f.note.is_some()
        || written.as_ref().is_some_and(|w| !w.contains(&mark(f)))
}

/// The new facts of a place, joined with the ones saved before. `elsewhere` has the entries of the
/// other places of this search, `complete` says whether both directories answered.
fn update(
    old: Vec<Fact>,
    space: &FoundSpace,
    elsewhere: &BTreeSet<&str>,
    complete: bool,
    written: &Written,
) -> Vec<Fact> {
    let now: Vec<&str> = space.entries().collect();
    let (theirs, searched): (Vec<Fact>, Vec<Fact>) =
        old.into_iter().partition(|f| by_a_person(f, written));
    let mut facts = space.facts.clone();
    // A directory that did not answer has not changed its mind.
    let silent: Vec<Fact> = searched
        .into_iter()
        .filter(|f| {
            let source = f.source.as_str();
            !complete && !now.contains(&source) && !elsewhere.contains(source)
        })
        .collect();
    if silent.iter().any(|f| f.source.starts_with(OSM_ENTRY)) {
        for f in facts.iter_mut().filter(|f| f.key == "status") {
            f.value = DISPUTED.to_string();
        }
    }
    for f in silent {
        // OpenStreetMap's address and website go before the lab list's, as in a full search.
        if f.key != "listed_in" && f.source.starts_with(OSM_ENTRY) {
            facts.retain(|n| n.key != f.key);
        }
        if f.key == "listed_in" || !facts.iter().any(|n| n.key == f.key) {
            facts.push(f);
        }
    }
    // An entry address is how the place is found again, so it is never replaced.
    facts.retain(|n| n.key == "listed_in" || !theirs.iter().any(|t| t.key == n.key));
    facts.extend(theirs);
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

    let list = root.join(WRITTEN);
    let mut written: Written = match std::fs::read_to_string(&list) {
        Ok(text) => Some(serde_json::from_str(&text).map_err(|e| fail(&list, &e))?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(fail(&list, &e)),
    };

    // Which file belongs to which place. A place's own file name goes first: a file with two
    // entries must not go to the one place while the other writes to the same name.
    let own: Vec<PathBuf> = found
        .spaces
        .iter()
        .map(|s| dir.join(format!("{}.toml", file_stem(s))))
        .collect();
    let mut claimed: Vec<Vec<(PathBuf, String, FactFile)>> = own
        .iter()
        .map(|path| {
            let at = old.iter().position(|(p, _, _)| p == path);
            at.map(|i| old.swap_remove(i)).into_iter().collect()
        })
        .collect();
    for (space, files) in found.spaces.iter().zip(&mut claimed) {
        // More than one when each directory was silent once and the place was saved twice.
        while let Some(i) = old
            .iter()
            .position(|(_, _, f)| entries(&f.fact).any(|u| space.entries().any(|v| v == u)))
        {
            files.push(old.swap_remove(i));
        }
    }

    // Everything is put together before the first file is written.
    let complete = found.problems.is_empty();
    let now = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let backup = |path: &Path| {
        let mut name = path.as_os_str().to_os_string();
        name.push(format!(".{now}.old"));
        PathBuf::from(name)
    };
    let mut backups = Vec::new();
    let mut doubles = Vec::new();
    let mut files = Vec::new();
    for ((space, path), claimed) in found.spaces.iter().zip(own).zip(claimed) {
        let mut claimed = claimed.into_iter();
        let Some((path, text, before)) = claimed.next() else {
            let file = FactFile {
                title: Some(space.title.clone()),
                fact: space.facts.clone(),
            };
            let text = toml::to_string(&file).map_err(|e| fail(&path, &e))?;
            files.push((path, text));
            continue;
        };
        let mut facts = before.fact.clone();
        for (double, text, file) in claimed {
            for f in file.fact {
                if !facts.contains(&f) {
                    facts.push(f);
                }
            }
            backups.push((backup(&double), text));
            doubles.push(double);
        }
        let elsewhere = found
            .spaces
            .iter()
            .filter(|s| !std::ptr::eq(*s, space))
            .flat_map(FoundSpace::entries)
            .collect();
        let untouched = toml::to_string(&before).is_ok_and(|t| t == text);
        let file = FactFile {
            title: before.title.clone().or_else(|| Some(space.title.clone())),
            fact: update(facts, space, &elsewhere, complete, &written),
        };
        if !untouched || !same_facts(&before, &file) {
            backups.push((backup(&path), text));
        }
        let text = toml::to_string(&file).map_err(|e| fail(&path, &e))?;
        files.push((path, text));
    }
    let answers = found.spaces.iter().flat_map(|s| &s.facts).map(mark);
    // `update` can turn a status into this one.
    let disputed = found.spaces.iter().flat_map(|s| &s.facts);
    let disputed = disputed.filter(|f| f.key == "status").map(|f| {
        mark(&Fact {
            value: DISPUTED.to_string(),
            ..f.clone()
        })
    });
    written
        .get_or_insert_default()
        .extend(answers.chain(disputed));
    let count = files.len();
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
    // The list goes first: a value it knows can be replaced later, one it lacks counts as a person's.
    let text = serde_json::to_string_pretty(&written).map_err(|e| fail(&list, &e))?;
    write_whole(&list, &text)?;
    for (path, text) in &files {
        write_whole(path, text)?;
    }
    for path in &doubles {
        std::fs::remove_file(path).map_err(|e| fail(path, &e))?;
    }
    Ok((root, count))
}
