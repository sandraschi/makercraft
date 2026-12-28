//! Build manifests: one physical thing, divided into assemblies, each part naming its process.
//!
//! A build is a pack of kind `build`. Next to its `pack.toml` it has a `build.toml` (status and
//! the ordered list of assemblies) and one `assemblies/<id>.toml` per assembly. Part sources
//! point at files that already exist in the folder (STL, DXF, a firmware crate); the manifest
//! adds the grouping and moves nothing.
//!
//! Loading reports problems instead of hiding them: a missing assembly file, a part whose
//! source is not there, a part named in two assemblies, and a status beyond `design` with no
//! record in `journal/`.

use crate::packs::{
    check_size, is_confined, load_layers, read_pack_file, valid_id, Pack, PackError, PackKind,
    MAX_MANIFEST_BYTES,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// File name of the build file inside a build pack.
pub const BUILD_FILE: &str = "build.toml";
/// Folder that holds one file per assembly.
pub const ASSEMBLIES_DIR: &str = "assemblies";
/// Folder that holds first-article measurements, job outcomes and photos.
pub const JOURNAL_DIR: &str = "journal";

/// How far the physical thing has come. Claimed by the author; anything beyond `Design` needs
/// a journal record or it is reported as a problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BuildStatus {
    /// Drawn and checked in software. Nothing made yet.
    Design,
    /// One of each critical part made and checked against its mate.
    FirstArticle,
    /// Built and working.
    Built,
}

impl BuildStatus {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            BuildStatus::Design => "design",
            BuildStatus::FirstArticle => "first-article",
            BuildStatus::Built => "built",
        }
    }
}

/// How a part comes into being.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Process {
    Print,
    Mill,
    Laser,
    Saw,
    Turn,
    Buy,
    Solder,
    Flash,
}

impl Process {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Process::Print => "print",
            Process::Mill => "mill",
            Process::Laser => "laser",
            Process::Saw => "saw",
            Process::Turn => "turn",
            Process::Buy => "buy",
            Process::Solder => "solder",
            Process::Flash => "flash",
        }
    }
}

/// The validated content of `build.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildSpec {
    pub status: BuildStatus,
    pub summary: String,
    /// Assembly ids in build order. Each has a file `assemblies/<id>.toml`.
    pub assemblies: Vec<String>,
    /// What the finished thing must stay within. Judged by [`crate::limits_check`].
    pub limits: Limits,
}

/// Optional `[limits]` table of `build.toml`: the outer size, weight and battery runtime
/// the finished thing is meant to stay within. Every value is a target set by the author.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length_mm: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width_mm: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_height_mm: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_weight_g: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_h: Option<u32>,
}

impl Limits {
    /// True when no limit is set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBuild {
    status: BuildStatus,
    #[serde(default)]
    summary: Option<String>,
    assemblies: Vec<String>,
    #[serde(default)]
    limits: Limits,
}

/// Parse and validate the text of a `build.toml`.
pub fn parse_build(text: &str) -> Result<BuildSpec, PackError> {
    check_size(text.len(), MAX_MANIFEST_BYTES)?;
    let raw: RawBuild = toml::from_str(text).map_err(|e| PackError::BadBuild(e.to_string()))?;
    if raw.assemblies.is_empty() {
        return Err(PackError::BadBuild(
            "a build needs at least one assembly".to_string(),
        ));
    }
    for (i, id) in raw.assemblies.iter().enumerate() {
        if !valid_id(id) {
            return Err(PackError::BadBuild(format!(
                "assembly name {id:?} must be 1 to 64 of a-z, 0-9 and '-'"
            )));
        }
        if raw.assemblies[..i].contains(id) {
            return Err(PackError::BadBuild(format!(
                "assembly {id:?} is listed twice"
            )));
        }
    }
    Ok(BuildSpec {
        status: raw.status,
        summary: raw.summary.unwrap_or_default().trim().to_string(),
        assemblies: raw.assemblies,
        limits: raw.limits,
    })
}

/// One line of an assembly: a part, how many, and how it is made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub name: String,
    pub qty: u32,
    pub process: Process,
    /// File in the build folder this part is made from (STL, DXF, firmware crate manifest).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    /// Where the author intends it to be made: home, a makerspace, a supplier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// True for parts the build works without.
    #[serde(default)]
    pub optional: bool,
}

/// A group of parts that is made and checked together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Assembly {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub parts: Vec<Part>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAssembly {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    part: Vec<Part>,
}

/// Parse and validate the text of `assemblies/<id>.toml`.
pub fn parse_assembly(id: &str, text: &str) -> Result<Assembly, PackError> {
    check_size(text.len(), MAX_MANIFEST_BYTES)?;
    let raw: RawAssembly = toml::from_str(text).map_err(|e| PackError::BadBuild(e.to_string()))?;
    if raw.part.is_empty() {
        return Err(PackError::BadBuild(format!("assembly {id:?} has no parts")));
    }
    for part in &raw.part {
        if part.name.trim().is_empty() {
            return Err(PackError::BadBuild(format!(
                "assembly {id:?} has a part without a name"
            )));
        }
        if part.qty == 0 {
            return Err(PackError::BadBuild(format!(
                "part {:?} in assembly {id:?} has quantity 0",
                part.name
            )));
        }
        if let Some(source) = &part.source {
            if !is_confined(source) {
                return Err(PackError::OutsidePack(source.clone()));
            }
        }
    }
    Ok(Assembly {
        id: id.to_string(),
        title: raw
            .title
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| id.to_string()),
        summary: raw.summary.unwrap_or_default().trim().to_string(),
        parts: raw.part,
    })
}

/// Part lines and pieces for one process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ProcessTotal {
    pub process: Process,
    /// Number of part lines.
    pub lines: usize,
    /// Sum of quantities.
    pub pieces: u64,
}

/// A loaded build: what the files say, and what is wrong with them.
#[derive(Debug, Clone)]
pub struct Build {
    pub spec: BuildSpec,
    pub assemblies: Vec<Assembly>,
    /// Things a reader must know before trusting the manifest. Empty when there are none.
    pub problems: Vec<String>,
}

impl Build {
    /// An error when an assembly file could not be read, for anything that has to know every part.
    pub fn all_assemblies(&self) -> Result<(), String> {
        if self.assemblies.len() == self.spec.assemblies.len() {
            return Ok(());
        }
        let unread: Vec<&str> = self
            .problems
            .iter()
            .filter(|p| p.starts_with("assembly "))
            .map(String::as_str)
            .collect();
        Err(unread.join("; "))
    }

    /// Totals per process, only for processes that occur, in a fixed order.
    #[must_use]
    pub fn totals(&self) -> Vec<ProcessTotal> {
        let mut map: BTreeMap<Process, (usize, u64)> = BTreeMap::new();
        for part in self.assemblies.iter().flat_map(|a| &a.parts) {
            let entry = map.entry(part.process).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += u64::from(part.qty);
        }
        map.into_iter()
            .map(|(process, (lines, pieces))| ProcessTotal {
                process,
                lines,
                pieces,
            })
            .collect()
    }

    /// All pieces of all parts.
    #[must_use]
    pub fn pieces(&self) -> u64 {
        self.assemblies
            .iter()
            .flat_map(|a| &a.parts)
            .map(|p| u64::from(p.qty))
            .sum()
    }
}

/// Load the build described by a pack of kind `build`.
///
/// A missing or invalid `build.toml` is an error. Everything below that level becomes an entry
/// in [`Build::problems`], so one bad assembly never hides the rest.
pub fn load_build(pack: &Pack) -> Result<Build, PackError> {
    if pack.manifest.kind != PackKind::Build {
        return Err(PackError::BadBuild(format!(
            "{} is a {} pack, not a build",
            pack.manifest.id,
            pack.manifest.kind.as_str()
        )));
    }
    let spec = parse_build(&read_pack_file(pack, BUILD_FILE)?)?;
    let mut assemblies = Vec::with_capacity(spec.assemblies.len());
    let mut problems = Vec::new();

    for id in &spec.assemblies {
        let rel = format!("{ASSEMBLIES_DIR}/{id}.toml");
        match read_pack_file(pack, &rel).and_then(|text| parse_assembly(id, &text)) {
            Ok(assembly) => assemblies.push(assembly),
            Err(e) => problems.push(format!("assembly {id}: {rel}: {e}")),
        }
    }

    let mut seen: BTreeMap<&str, &str> = BTreeMap::new();
    for assembly in &assemblies {
        for part in &assembly.parts {
            if let Some(source) = &part.source {
                if !pack.has_file(source) {
                    problems.push(format!(
                        "part {:?} in {}: source file {source} is not in the build folder",
                        part.name, assembly.id
                    ));
                }
            }
            if let Some(first) = seen.insert(part.name.as_str(), assembly.id.as_str()) {
                problems.push(format!(
                    "part {:?} is listed in both {first} and {}; a part belongs to one assembly",
                    part.name, assembly.id
                ));
            }
        }
    }

    // The gate history lives in journal/ too, but it records checks of files, not anything
    // made or measured, so it does not count as a record here.
    if spec.status != BuildStatus::Design
        && !pack.has_files_under_except(JOURNAL_DIR, crate::gates::GATES_FILE)
    {
        problems.push(format!(
            "status is {} but {JOURNAL_DIR}/ holds no record of anything made or measured",
            spec.status.as_str()
        ));
    }

    Ok(Build {
        spec,
        assemblies,
        problems,
    })
}

/// Pick one build from the layers (with `dir` on top) and hand it, loaded, to `f`.
///
/// With an empty `id` the build is chosen if exactly one is loaded; otherwise the ids are
/// listed in an error value. Shared by every command that works on one build.
pub(crate) fn with_build<F>(dir: &str, id: &str, f: F) -> serde_json::Value
where
    F: FnOnce(&Pack, &Build) -> serde_json::Value,
{
    let trimmed_dir = dir.trim();
    let project = if trimmed_dir.is_empty() {
        None
    } else {
        Some(Path::new(trimmed_dir))
    };
    let (registry, _) = load_layers(project);
    let builds = registry.by_kind(PackKind::Build);
    let ids: Vec<&str> = builds.iter().map(|p| p.manifest.id.as_str()).collect();

    let wanted = id.trim();
    let pack = if wanted.is_empty() {
        match builds.as_slice() {
            [only] => *only,
            [] => return serde_json::json!({"error": "no build pack found", "builds": ids}),
            _ => {
                return serde_json::json!({
                    "error": "several builds found; pass the id of one",
                    "builds": ids,
                })
            }
        }
    } else {
        match builds.iter().find(|p| p.manifest.id == wanted) {
            Some(found) => *found,
            None => {
                return serde_json::json!({
                    "error": format!("no such build: {wanted}"),
                    "builds": ids,
                })
            }
        }
    };

    match load_build(pack) {
        Ok(build) => f(pack, &build),
        Err(e) => serde_json::json!({
            "error": format!("build {}: {e}", pack.manifest.id),
            "builds": ids,
        }),
    }
}

/// The folder of the build a command would work on, chosen as `with_build` does. `None` when no
/// build fits or it is not on disk, so nothing can be written.
#[must_use]
pub fn build_folder(dir: &str, id: &str) -> Option<std::path::PathBuf> {
    let mut folder = None;
    with_build(dir, id, |pack, _| {
        folder = pack.root().map(Path::to_path_buf);
        serde_json::Value::Null
    });
    folder
}

/// `build.show`: one build with its assemblies, totals and problems.
///
/// With an empty `id` the build is chosen if exactly one is loaded; otherwise the ids are
/// listed. Builds come from the same layers as every other pack, with `dir` on top.
#[must_use]
pub fn show_json(dir: &str, id: &str) -> serde_json::Value {
    with_build(dir, id, |pack, build| {
        serde_json::json!({
            "id": pack.manifest.id,
            "title": pack.manifest.title,
            "version": pack.manifest.version,
            "origin": pack.origin.as_str(),
            "path": pack.root().map(|p| p.to_string_lossy().replace('\\', "/")),
            "status": build.spec.status.as_str(),
            "summary": build.spec.summary,
            "assemblies": build.assemblies,
            "totals": build.totals(),
            "pieces": build.pieces(),
            "problems": build.problems,
        })
    })
}
