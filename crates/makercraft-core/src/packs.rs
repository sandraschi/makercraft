//! Data packs: city, machine, material, build, recipe, skill, howto, cookbook, reference,
//! workflow and skin content that is loaded, never compiled in as Rust.
//!
//! A pack is a folder with a `pack.toml` manifest. Nothing in a pack is executed. Every byte
//! read from a pack is treated as hostile input: sizes are capped, unknown manifest fields are
//! refused, and file reads cannot leave the pack folder.
//!
//! Layers, later wins: packs embedded in the binary, the user's pack folder, the open project.
//! The app is complete with no pack at all; an empty registry is a valid state.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// File name of a pack manifest.
pub const MANIFEST_NAME: &str = "pack.toml";
/// Largest manifest or fact file accepted, in bytes.
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
/// Largest pack file returned by [`read_pack_file`], in bytes.
pub const MAX_PACK_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// How deep [`scan_dir`] descends below its root.
pub const MAX_SCAN_DEPTH: usize = 5;
/// Upper bound on packs and on listed files, so a hostile folder cannot exhaust memory.
pub const MAX_ENTRIES: usize = 4000;
/// A review older than this many days no longer counts as confirmed.
pub const REVIEW_MAX_AGE_DAYS: i64 = 365;
/// Folders that hold build output or dependencies. They are never listed and never scanned for
/// packs: they can be huge and nothing in them is authored content.
pub const SKIPPED_DIRS: &[&str] = &["target", "node_modules"];
/// Environment variable that replaces the default user pack folder.
pub const USER_DIR_ENV: &str = "MAKERCRAFT_PACKS_DIR";

/// What a pack holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackKind {
    City,
    Machine,
    Material,
    Build,
    Recipe,
    Skill,
    Howto,
    Cookbook,
    Reference,
    Workflow,
    Skin,
}

impl PackKind {
    pub const ALL: &'static [PackKind] = &[
        PackKind::City,
        PackKind::Machine,
        PackKind::Material,
        PackKind::Build,
        PackKind::Recipe,
        PackKind::Skill,
        PackKind::Howto,
        PackKind::Cookbook,
        PackKind::Reference,
        PackKind::Workflow,
        PackKind::Skin,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            PackKind::City => "city",
            PackKind::Machine => "machine",
            PackKind::Material => "material",
            PackKind::Build => "build",
            PackKind::Recipe => "recipe",
            PackKind::Skill => "skill",
            PackKind::Howto => "howto",
            PackKind::Cookbook => "cookbook",
            PackKind::Reference => "reference",
            PackKind::Workflow => "workflow",
            PackKind::Skin => "skin",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<PackKind> {
        PackKind::ALL.iter().copied().find(|k| k.as_str() == text)
    }
}

/// Which layer a pack came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PackOrigin {
    Builtin,
    User,
    Project,
}

impl PackOrigin {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            PackOrigin::Builtin => "builtin",
            PackOrigin::User => "user",
            PackOrigin::Project => "project",
        }
    }
}

/// Everything that can go wrong with a pack. None of these panic.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PackError {
    #[error("{bytes} bytes is over the {limit} byte limit")]
    TooLarge { bytes: u64, limit: u64 },
    #[error("manifest: {0}")]
    Toml(String),
    #[error("bad pack id {0:?}: use 1 to 64 of a-z, 0-9 and '-', not starting or ending with '-'")]
    BadId(String),
    #[error("title is empty")]
    EmptyTitle,
    #[error("reviewed must be a date like 2026-12-13, got {0:?}")]
    BadReviewed(String),
    #[error("requires entry must be kind:id, got {0:?}")]
    BadRequire(String),
    #[error("path {0:?} is not inside the pack")]
    OutsidePack(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("read failed: {0}")]
    Io(String),
    #[error("fact: {0}")]
    BadFact(String),
    #[error("build: {0}")]
    BadBuild(String),
}

/// A reference to another pack, written `kind:id`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PackRef {
    pub kind: PackKind,
    pub id: String,
}

impl std::fmt::Display for PackRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.kind.as_str(), self.id)
    }
}

/// How fresh a pack's review date is today. This is about the date only: a current review can
/// still be a desk review. What the content rests on is in [`FactSummary`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ReviewState {
    /// Reviewed within [`REVIEW_MAX_AGE_DAYS`].
    Current,
    /// Reviewed, but too long ago.
    Stale,
    /// No review date, or one that lies in the future.
    Unreviewed,
}

impl ReviewState {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ReviewState::Current => "current",
            ReviewState::Stale => "stale",
            ReviewState::Unreviewed => "unreviewed",
        }
    }
}

/// A validated `pack.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackManifest {
    pub kind: PackKind,
    pub id: String,
    pub title: String,
    pub version: String,
    pub language: String,
    pub description: String,
    pub requires: Vec<PackRef>,
    pub reviewed: Option<NaiveDate>,
    pub sources: Vec<String>,
}

impl PackManifest {
    #[must_use]
    pub fn pack_ref(&self) -> PackRef {
        PackRef {
            kind: self.kind,
            id: self.id.clone(),
        }
    }

    /// Whether the review date still counts on `today`.
    #[must_use]
    pub fn review_state(&self, today: NaiveDate) -> ReviewState {
        match self.reviewed {
            None => ReviewState::Unreviewed,
            Some(date) if date > today => ReviewState::Unreviewed,
            Some(date) if (today - date).num_days() > REVIEW_MAX_AGE_DAYS => ReviewState::Stale,
            Some(_) => ReviewState::Current,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest {
    kind: PackKind,
    id: String,
    title: String,
    version: String,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    requires: Vec<String>,
    #[serde(default)]
    reviewed: Option<String>,
    #[serde(default)]
    sources: Vec<String>,
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub(crate) fn parse_date(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok()
}

pub(crate) fn check_size(len: usize, limit: usize) -> Result<(), PackError> {
    if len > limit {
        return Err(PackError::TooLarge {
            bytes: len as u64,
            limit: limit as u64,
        });
    }
    Ok(())
}

/// Parse and validate the text of a `pack.toml`.
pub fn parse_manifest(text: &str) -> Result<PackManifest, PackError> {
    check_size(text.len(), MAX_MANIFEST_BYTES)?;
    let raw: RawManifest = toml::from_str(text).map_err(|e| PackError::Toml(e.to_string()))?;
    if !valid_id(&raw.id) {
        return Err(PackError::BadId(raw.id));
    }
    if raw.title.trim().is_empty() {
        return Err(PackError::EmptyTitle);
    }
    let reviewed = match raw.reviewed {
        None => None,
        Some(text) => Some(parse_date(&text).ok_or(PackError::BadReviewed(text))?),
    };
    let mut requires = Vec::with_capacity(raw.requires.len());
    for entry in raw.requires {
        let parsed = entry
            .split_once(':')
            .and_then(|(kind, id)| Some((PackKind::parse(kind)?, id)))
            .filter(|(_, id)| valid_id(id))
            .map(|(kind, id)| PackRef {
                kind,
                id: id.to_string(),
            });
        match parsed {
            Some(r) => requires.push(r),
            None => return Err(PackError::BadRequire(entry)),
        }
    }
    Ok(PackManifest {
        kind: raw.kind,
        id: raw.id,
        title: raw.title.trim().to_string(),
        version: raw.version,
        language: raw
            .language
            .filter(|l| !l.trim().is_empty())
            .unwrap_or_else(|| "en".to_string()),
        description: raw.description.unwrap_or_default(),
        requires,
        reviewed,
        sources: raw.sources,
    })
}

/// How sure a fact is. "No false green" for advice: a page says what it rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Confidence {
    /// Read on a page the source itself published.
    Published,
    /// Seen or done on site by a person.
    OnSite,
    /// Carried over without a checked source. Shown as unconfirmed everywhere.
    Unconfirmed,
}

/// One sourced, dated statement in a pack's fact file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub key: String,
    pub value: String,
    pub source: String,
    pub checked: String,
    pub confidence: Confidence,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A fact file: what it is about, and what is known.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactFile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default)]
    pub fact: Vec<Fact>,
}

/// Parse a fact file. Every fact must name a source, a check date and a confidence.
pub fn parse_facts(text: &str) -> Result<Vec<Fact>, PackError> {
    parse_fact_file(text).map(|file| file.fact)
}

/// Like [`parse_facts`], with the title of the file.
pub fn parse_fact_file(text: &str) -> Result<FactFile, PackError> {
    check_size(text.len(), MAX_MANIFEST_BYTES)?;
    let raw: FactFile = toml::from_str(text).map_err(|e| PackError::BadFact(e.to_string()))?;
    for fact in &raw.fact {
        for (name, value) in [
            ("key", &fact.key),
            ("value", &fact.value),
            ("source", &fact.source),
        ] {
            if value.trim().is_empty() {
                return Err(PackError::BadFact(format!(
                    "{name} is empty in fact {:?}",
                    fact.key
                )));
            }
        }
        if parse_date(&fact.checked).is_none() {
            return Err(PackError::BadFact(format!(
                "checked must be a date like 2026-12-13 in fact {:?}, got {:?}",
                fact.key, fact.checked
            )));
        }
    }
    Ok(raw)
}

/// What the facts of one pack rest on, counted over all its fact files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct FactSummary {
    pub published: usize,
    pub on_site: usize,
    pub unconfirmed: usize,
    /// Fact files that could not be read or did not pass [`parse_facts`].
    pub unreadable_files: usize,
}

/// Whether `rel` is a fact file of `pack`. Every `.toml` file other than the manifest is one,
/// with two exceptions. A build pack's folder also holds the build files and other people's
/// TOML (a firmware crate manifest, say), so there only `facts/*.toml` are fact files. And
/// the typed file of a reference, workflow or skin pack is that pack's content, not facts.
#[must_use]
pub fn is_fact_file(pack: &Pack, rel: &str) -> bool {
    use crate::catalog_kinds::{LINKS_FILE, SKIN_FILE, WORKFLOW_FILE};
    if !rel.ends_with(".toml") || rel == MANIFEST_NAME {
        return false;
    }
    match pack.manifest.kind {
        PackKind::Build => rel.starts_with("facts/"),
        PackKind::Reference => rel != LINKS_FILE,
        PackKind::Workflow => rel != WORKFLOW_FILE,
        PackKind::Skin => rel != SKIN_FILE,
        _ => true,
    }
}

/// Count the facts of a pack by confidence, over its fact files ([`is_fact_file`]).
#[must_use]
pub fn fact_summary(pack: &Pack) -> FactSummary {
    let mut sum = FactSummary::default();
    for rel in pack.files() {
        if !is_fact_file(pack, &rel) {
            continue;
        }
        match read_pack_file(pack, &rel).and_then(|text| parse_facts(&text)) {
            Ok(facts) => {
                for fact in facts {
                    match fact.confidence {
                        Confidence::Published => sum.published += 1,
                        Confidence::OnSite => sum.on_site += 1,
                        Confidence::Unconfirmed => sum.unconfirmed += 1,
                    }
                }
            }
            Err(_) => sum.unreadable_files += 1,
        }
    }
    sum
}

#[derive(Debug, Clone)]
enum PackSource {
    /// Files compiled into the binary, or none for a pack built in memory.
    Embedded(&'static [(&'static str, &'static str)]),
    /// A folder on disk.
    Dir(PathBuf),
}

/// A loaded pack: its manifest, the layer it came from, and where its files are.
#[derive(Debug, Clone)]
pub struct Pack {
    pub manifest: PackManifest,
    pub origin: PackOrigin,
    source: PackSource,
    /// Where the user's sightings about this city are; see [`crate::city_seen`].
    corrections: Option<PathBuf>,
}

impl Pack {
    /// A pack with a manifest and no files. Used for tests and for packs assembled in code.
    #[must_use]
    pub fn in_memory(manifest: PackManifest, origin: PackOrigin) -> Pack {
        Pack {
            manifest,
            origin,
            source: PackSource::Embedded(&[]),
            corrections: None,
        }
    }

    /// The folder of the user's sightings about a city. Only packs of [`load_layers`] have one.
    #[must_use]
    pub fn corrections(&self) -> Option<&Path> {
        self.corrections.as_deref()
    }

    /// The same pack with its sightings in `dir`.
    #[must_use]
    pub fn with_corrections(mut self, dir: PathBuf) -> Pack {
        self.corrections = Some(dir);
        self
    }

    /// The folder of a pack that lives on disk.
    #[must_use]
    pub fn root(&self) -> Option<&Path> {
        match &self.source {
            PackSource::Dir(dir) => Some(dir.as_path()),
            PackSource::Embedded(_) => None,
        }
    }

    /// True when `rel` names a file of this pack. Checked by path, so it is right even when
    /// [`Pack::files`] is capped.
    #[must_use]
    pub fn has_file(&self, rel: &str) -> bool {
        if !is_confined(rel) {
            return false;
        }
        match &self.source {
            PackSource::Embedded(files) => files.iter().any(|(name, _)| *name == rel),
            PackSource::Dir(root) => root.join(rel).is_file(),
        }
    }

    /// True when the folder `dir` of this pack holds at least one file, at any depth.
    #[must_use]
    pub fn has_files_under(&self, dir: &str) -> bool {
        if !is_confined(dir) {
            return false;
        }
        match &self.source {
            PackSource::Embedded(files) => {
                let prefix = format!("{dir}/");
                files.iter().any(|(name, _)| name.starts_with(&prefix))
            }
            PackSource::Dir(root) => {
                let mut found = Vec::new();
                list_files(&root.join(dir), dir, 0, &mut found);
                !found.is_empty()
            }
        }
    }

    /// Like [`Pack::has_files_under`], but the file `dir/except` does not count.
    #[must_use]
    pub fn has_files_under_except(&self, dir: &str, except: &str) -> bool {
        if !is_confined(dir) {
            return false;
        }
        let skip = format!("{dir}/{except}");
        match &self.source {
            PackSource::Embedded(files) => {
                let prefix = format!("{dir}/");
                files
                    .iter()
                    .any(|(name, _)| name.starts_with(&prefix) && *name != skip)
            }
            PackSource::Dir(root) => {
                let mut found = Vec::new();
                list_files(&root.join(dir), dir, 0, &mut found);
                found.iter().any(|f| *f != skip)
            }
        }
    }

    /// Files of this pack, relative, with forward slashes, sorted. Files of a pack nested inside
    /// this one belong to the nested pack and are not listed. Build output folders
    /// ([`SKIPPED_DIRS`]) are left out, and the list is capped at [`MAX_ENTRIES`].
    #[must_use]
    pub fn files(&self) -> Vec<String> {
        let mut out = match &self.source {
            PackSource::Embedded(files) => {
                files.iter().map(|(name, _)| (*name).to_string()).collect()
            }
            PackSource::Dir(root) => {
                let mut found = Vec::new();
                list_files(root, "", 0, &mut found);
                found
            }
        };
        out.sort_unstable();
        out
    }
}

fn sorted_entries(dir: &Path) -> Vec<std::fs::DirEntry> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<std::fs::DirEntry> = read.flatten().take(MAX_ENTRIES).collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    entries
}

fn list_files(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<String>) {
    if depth > MAX_SCAN_DEPTH {
        return;
    }
    for entry in sorted_entries(dir) {
        if out.len() >= MAX_ENTRIES {
            return;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if file_type.is_file() {
            out.push(rel);
        } else if file_type.is_dir()
            && !SKIPPED_DIRS.contains(&entry.file_name().to_string_lossy().as_ref())
            && !entry.path().join(MANIFEST_NAME).is_file()
        {
            list_files(&entry.path(), &rel, depth + 1, out);
        }
    }
}

/// True when `rel` is a plain relative path that cannot leave a folder.
pub(crate) fn is_confined(rel: &str) -> bool {
    !rel.is_empty()
        && !rel.starts_with('/')
        && !rel.contains('\\')
        && !rel.contains(':')
        && rel
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Read one file of a pack as text. The path is relative to the pack and may not leave it.
pub fn read_pack_file(pack: &Pack, rel: &str) -> Result<String, PackError> {
    if !is_confined(rel) {
        return Err(PackError::OutsidePack(rel.to_string()));
    }
    match &pack.source {
        PackSource::Embedded(files) => files
            .iter()
            .find(|(name, _)| *name == rel)
            .map(|(_, text)| (*text).to_string())
            .ok_or_else(|| PackError::NotFound(rel.to_string())),
        PackSource::Dir(root) => {
            let path = root.join(rel);
            let meta =
                std::fs::metadata(&path).map_err(|_| PackError::NotFound(rel.to_string()))?;
            if !meta.is_file() {
                return Err(PackError::NotFound(rel.to_string()));
            }
            if meta.len() > MAX_PACK_FILE_BYTES {
                return Err(PackError::TooLarge {
                    bytes: meta.len(),
                    limit: MAX_PACK_FILE_BYTES,
                });
            }
            // A link inside the pack could still point outside it: compare the real paths.
            let real_root = root
                .canonicalize()
                .map_err(|e| PackError::Io(e.to_string()))?;
            let real_path = path
                .canonicalize()
                .map_err(|e| PackError::Io(e.to_string()))?;
            if !real_path.starts_with(&real_root) {
                return Err(PackError::OutsidePack(rel.to_string()));
            }
            std::fs::read_to_string(&real_path).map_err(|e| PackError::Io(e.to_string()))
        }
    }
}

/// A folder that looked like a pack and could not be loaded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PackProblem {
    pub path: String,
    pub message: String,
}

/// Result of [`scan_dir`]: the packs that loaded and the ones that did not.
#[derive(Debug, Clone, Default)]
pub struct PackScan {
    pub packs: Vec<Pack>,
    pub problems: Vec<PackProblem>,
}

/// A pack in any folder, whatever the folder is called.
pub(crate) fn open_pack_dir(dir: &Path) -> Result<Pack, PackError> {
    let manifest_path = dir.join(MANIFEST_NAME);
    let meta = std::fs::metadata(&manifest_path).map_err(|e| PackError::Io(e.to_string()))?;
    if meta.len() > MAX_MANIFEST_BYTES as u64 {
        return Err(PackError::TooLarge {
            bytes: meta.len(),
            limit: MAX_MANIFEST_BYTES as u64,
        });
    }
    let text = std::fs::read_to_string(&manifest_path).map_err(|e| PackError::Io(e.to_string()))?;
    Ok(Pack {
        manifest: parse_manifest(&text)?,
        origin: PackOrigin::User,
        source: PackSource::Dir(dir.to_path_buf()),
        corrections: None,
    })
}

fn load_pack_dir(dir: &Path, origin: PackOrigin) -> Result<Pack, PackError> {
    let pack = open_pack_dir(dir)?;
    let folder = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    if folder != pack.manifest.id {
        return Err(PackError::Toml(format!(
            "folder is named {folder:?} but the manifest id is {:?}; they must match",
            pack.manifest.id
        )));
    }
    Ok(Pack { origin, ..pack })
}

fn scan_into(dir: &Path, origin: PackOrigin, depth: usize, scan: &mut PackScan) {
    if depth > MAX_SCAN_DEPTH {
        return;
    }
    for entry in sorted_entries(dir) {
        if scan.packs.len() + scan.problems.len() >= MAX_ENTRIES {
            return;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        // Links are not followed: a pack folder is a real folder.
        let name = entry.file_name().to_string_lossy().to_string();
        if !file_type.is_dir() || name.starts_with('.') || SKIPPED_DIRS.contains(&name.as_str()) {
            continue;
        }
        let path = entry.path();
        if path.join(MANIFEST_NAME).is_file() {
            match load_pack_dir(&path, origin) {
                Ok(pack) => scan.packs.push(pack),
                Err(e) => scan.problems.push(PackProblem {
                    path: path.to_string_lossy().replace('\\', "/"),
                    message: e.to_string(),
                }),
            }
        }
        scan_into(&path, origin, depth + 1, scan);
    }
}

/// Find every pack below `root`. A missing folder is an empty result, not an error. A folder
/// with a broken manifest becomes a problem and never hides the packs that are fine.
#[must_use]
pub fn scan_dir(root: &Path, origin: PackOrigin) -> PackScan {
    let mut scan = PackScan::default();
    scan_into(root, origin, 0, &mut scan);
    scan
}

/// The packs of a project folder: the folder itself when it is a pack, and every pack below.
#[must_use]
pub fn scan_project(dir: &Path) -> PackScan {
    let mut scan = scan_dir(dir, PackOrigin::Project);
    // The project folder may itself be the pack (the Project page opens
    // `hardware/pedalboard`, not `hardware`); scan_dir only looks below it.
    if dir.join(MANIFEST_NAME).is_file() {
        match load_pack_dir(dir, PackOrigin::Project) {
            Ok(pack) => scan.packs.push(pack),
            Err(e) => scan.problems.push(PackProblem {
                path: dir.to_string_lossy().replace('\\', "/"),
                message: e.to_string(),
            }),
        }
    }
    scan
}

/// A requirement that no loaded pack satisfies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnmetRequire {
    pub pack: String,
    pub missing: String,
}

/// The packs in effect after layering.
#[derive(Debug, Clone, Default)]
pub struct PackRegistry {
    packs: Vec<Pack>,
    shadowed: Vec<Pack>,
}

impl PackRegistry {
    /// Packs in effect, sorted by kind then id.
    #[must_use]
    pub fn packs(&self) -> &[Pack] {
        &self.packs
    }

    /// Packs that a later layer replaced.
    #[must_use]
    pub fn shadowed(&self) -> &[Pack] {
        &self.shadowed
    }

    #[must_use]
    pub fn get(&self, kind: PackKind, id: &str) -> Option<&Pack> {
        self.packs
            .iter()
            .find(|p| p.manifest.kind == kind && p.manifest.id == id)
    }

    #[must_use]
    pub fn by_kind(&self, kind: PackKind) -> Vec<&Pack> {
        self.packs
            .iter()
            .filter(|p| p.manifest.kind == kind)
            .collect()
    }

    /// Every `requires` entry that points at a pack which is not loaded.
    #[must_use]
    pub fn unmet_requires(&self) -> Vec<UnmetRequire> {
        let mut out = Vec::new();
        for pack in &self.packs {
            for need in &pack.manifest.requires {
                if self.get(need.kind, &need.id).is_none() {
                    out.push(UnmetRequire {
                        pack: pack.manifest.pack_ref().to_string(),
                        missing: need.to_string(),
                    });
                }
            }
        }
        out
    }
}

/// Combine layers. A pack in a later layer replaces one of the same kind and id from an earlier
/// layer; the replaced pack is kept in [`PackRegistry::shadowed`] so the override is visible.
#[must_use]
pub fn resolve(layers: Vec<Vec<Pack>>) -> PackRegistry {
    let mut current: BTreeMap<PackRef, Pack> = BTreeMap::new();
    let mut shadowed = Vec::new();
    for layer in layers {
        for pack in layer {
            if let Some(old) = current.insert(pack.manifest.pack_ref(), pack) {
                shadowed.push(old);
            }
        }
    }
    PackRegistry {
        packs: current.into_values().collect(),
        shadowed,
    }
}

pub(crate) type EmbeddedFiles = &'static [(&'static str, &'static str)];

/// Packs compiled into the binary. The first file of each is its manifest.
const BUILTIN: &[EmbeddedFiles] = &[
    &[
        (
            MANIFEST_NAME,
            include_str!("../../../packs/vienna/pack.toml"),
        ),
        (
            "howto/first-visit.md",
            include_str!("../../../packs/vienna/howto/first-visit.md"),
        ),
        (
            "spaces/happylab.toml",
            include_str!("../../../packs/vienna/spaces/happylab.toml"),
        ),
        (
            "spaces/maker-austria.toml",
            include_str!("../../../packs/vienna/spaces/maker-austria.toml"),
        ),
        (
            "spaces/metalab.toml",
            include_str!("../../../packs/vienna/spaces/metalab.toml"),
        ),
    ],
    &[
        (
            MANIFEST_NAME,
            include_str!("../../../packs/vienna/machines/happylab-laser-trotec/pack.toml"),
        ),
        (
            "machine.toml",
            include_str!("../../../packs/vienna/machines/happylab-laser-trotec/machine.toml"),
        ),
    ],
    &[
        (
            MANIFEST_NAME,
            include_str!("../../../packs/vienna/machines/happylab-cutting-plotter/pack.toml"),
        ),
        (
            "machine.toml",
            include_str!("../../../packs/vienna/machines/happylab-cutting-plotter/machine.toml"),
        ),
    ],
    &[
        (
            MANIFEST_NAME,
            include_str!("../../../packs/vienna/machines/happylab-cnc-mills/pack.toml"),
        ),
        (
            "machine.toml",
            include_str!("../../../packs/vienna/machines/happylab-cnc-mills/machine.toml"),
        ),
    ],
];

/// How many packs are compiled in. [`builtin_packs`] returns exactly this many when every
/// embedded manifest is valid; a test holds the two equal.
#[must_use]
pub fn builtin_pack_count() -> usize {
    BUILTIN.len() + crate::city_builtin::PACKS.len() + crate::catalog_builtin::PACKS.len()
}

/// The packs compiled into the binary.
#[must_use]
pub fn builtin_packs() -> Vec<Pack> {
    BUILTIN
        .iter()
        .chain(crate::city_builtin::PACKS.iter())
        .chain(crate::catalog_builtin::PACKS.iter())
        .filter_map(|files| {
            let (_, manifest_text) = files.first()?;
            let manifest = parse_manifest(manifest_text).ok()?;
            Some(Pack {
                manifest,
                origin: PackOrigin::Builtin,
                source: PackSource::Embedded(files),
                corrections: None,
            })
        })
        .collect()
}

/// The per-user pack folder: `MAKERCRAFT_PACKS_DIR` if set, else `packs` beside `bench.json`.
#[must_use]
pub fn user_packs_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(USER_DIR_ENV) {
        if dir.is_empty() {
            return None;
        }
        return Some(PathBuf::from(dir));
    }
    crate::bench::BenchConfig::default_path()
        .parent()
        .map(|dir| dir.join("packs"))
}

/// Built-in packs, then the user's folder, then `project_dir` if one is given.
#[must_use]
pub fn load_layers(project_dir: Option<&Path>) -> (PackRegistry, Vec<PackProblem>) {
    let mut problems = Vec::new();
    let mut layers = vec![builtin_packs()];
    if let Some(dir) = user_packs_dir() {
        let scan = scan_dir(&dir, PackOrigin::User);
        problems.extend(scan.problems);
        layers.push(scan.packs);
    }
    if let Some(dir) = project_dir {
        let scan = scan_project(dir);
        problems.extend(scan.problems);
        layers.push(scan.packs);
    }
    let mut registry = resolve(layers);
    for pack in &mut registry.packs {
        if pack.manifest.kind == PackKind::City {
            pack.corrections = crate::city_seen::folder(&pack.manifest.id);
        }
    }
    (registry, problems)
}

fn pack_json(pack: &Pack, today: NaiveDate) -> serde_json::Value {
    let m = &pack.manifest;
    serde_json::json!({
        "kind": m.kind.as_str(),
        "id": m.id,
        "title": m.title,
        "version": m.version,
        "language": m.language,
        "description": m.description,
        "origin": pack.origin.as_str(),
        "path": pack.root().map(|p| p.to_string_lossy().replace('\\', "/")),
        "reviewed": m.reviewed.map(|d| d.to_string()),
        "review_state": m.review_state(today).as_str(),
        "requires": m.requires.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "sources": m.sources,
        "facts": fact_summary(pack),
        "files": pack.files(),
    })
}

fn project_dir_arg(dir: &str) -> Option<&Path> {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(Path::new(trimmed))
    }
}

/// `packs.list`: every pack in effect, what it replaced, what failed to load, what is missing.
#[must_use]
pub fn list_json(dir: &str, today: NaiveDate) -> serde_json::Value {
    let (registry, problems) = load_layers(project_dir_arg(dir));
    serde_json::json!({
        "packs": registry.packs().iter().map(|p| pack_json(p, today)).collect::<Vec<_>>(),
        "shadowed": registry.shadowed().iter().map(|p| pack_json(p, today)).collect::<Vec<_>>(),
        "problems": problems,
        "unmet_requires": registry.unmet_requires(),
        "user_dir": user_packs_dir().map(|p| p.to_string_lossy().replace('\\', "/")),
        "kinds": PackKind::ALL.iter().map(|k| k.as_str()).collect::<Vec<_>>(),
    })
}

/// `pack.read`: one file of one pack, as text.
#[must_use]
pub fn read_json(kind: &str, id: &str, file: &str, dir: &str) -> serde_json::Value {
    let Some(kind) = PackKind::parse(kind.trim()) else {
        return serde_json::json!({"error": format!("unknown pack kind: {kind}")});
    };
    let (registry, _) = load_layers(project_dir_arg(dir));
    let Some(pack) = registry.get(kind, id.trim()) else {
        return serde_json::json!({"error": format!("no such pack: {}:{}", kind.as_str(), id.trim())});
    };
    match read_pack_file(pack, file) {
        Ok(content) => serde_json::json!({
            "kind": kind.as_str(),
            "id": pack.manifest.id,
            "origin": pack.origin.as_str(),
            "file": file,
            "content": content,
        }),
        Err(e) => serde_json::json!({"error": e.to_string()}),
    }
}
