//! Build gates (roadmap E1): the checks an assembly must pass, in a fixed order.
//!
//! The rules, all of them enforced here and nowhere else:
//!
//! * A gate passes only through its own tool run. [`run_gate`] is the only code that writes a
//!   record, and it takes no outcome from the caller: it runs the check and writes what the
//!   check found. A gate with no check behind it is refused, never passed.
//! * Every run is kept. Records are appended to `journal/gates.jsonl` and never rewritten, so
//!   a failure stays visible after a later pass.
//! * A record names the SHA-256 of every file it looked at, and the run of every earlier gate
//!   it was made after. A changed file, a changed assembly file or a later run of an earlier
//!   gate makes the record stale. Stale is not pass.
//! * Gates exist per assembly and only where the parts call for them (nothing is "sliced"
//!   when nothing is printed).
//!
//! The history file is plain text a person can edit. The guarantee is that no command, tool or
//! screen of makercraft can write a pass without running the check; a hand-written line is
//! judged by the same hash and chain rules and shows as stale unless it matches the files.

use crate::builds::{Assembly, Build, Process, JOURNAL_DIR};
use crate::device_bench::read_bring_up_records;
use crate::dxf::parse_dxf;
use crate::journal::append_line;
use crate::metrology::{check_batch_readiness, read_measurements};
use crate::packs::{is_confined, Pack};
use crate::plate_slicing::{is_plate_output, plates_for, PLATES_FILE};
use crate::project::mesh_topology;
use crate::slicer::parse_sliced_gcode_meta;
use crate::{find_profile, parse_stl, MachineProfile, MakerEngine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

/// File name of the gate history inside the build's `journal/` folder.
pub const GATES_FILE: &str = "gates.jsonl";

/// Largest history file the tool will read or extend.
const MAX_HISTORY_BYTES: u64 = 8 * 1024 * 1024;
/// Largest single input file the tool will hash or open.
const MAX_INPUT_BYTES: u64 = 256 * 1024 * 1024;

/// The seven gates, in the order they must pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateId {
    /// Every geometry file of the assembly opens and is sound.
    GeometryReady,
    /// Printed parts fit the chosen printer and material.
    Printable,
    /// A slicer produced a plan for the printed parts.
    Sliced,
    /// Milling and laser toolpaths stay inside the machine and the material.
    ToolpathSafe,
    /// The parts exist.
    Fabricated,
    /// The parts fit their mates, measured.
    Fits,
    /// Electronics and firmware do what they should on the bench.
    BringUp,
}

impl GateId {
    /// All gates in the order they must pass.
    pub const ALL: [GateId; 7] = [
        GateId::GeometryReady,
        GateId::Printable,
        GateId::Sliced,
        GateId::ToolpathSafe,
        GateId::Fabricated,
        GateId::Fits,
        GateId::BringUp,
    ];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            GateId::GeometryReady => "geometry_ready",
            GateId::Printable => "printable",
            GateId::Sliced => "sliced",
            GateId::ToolpathSafe => "toolpath_safe",
            GateId::Fabricated => "fabricated",
            GateId::Fits => "fits",
            GateId::BringUp => "bring_up",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<GateId> {
        GateId::ALL.into_iter().find(|g| g.as_str() == text.trim())
    }
}

/// What a run found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GateOutcome {
    Pass,
    Fail,
    /// The tool could not judge some input (no reader for the file type yet). Not a pass.
    Inconclusive,
}

/// Where a gate stands now, from its latest record and the files as they are today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GateState {
    /// Never run.
    Unrun,
    /// The latest run passed and nothing it depended on has changed.
    Pass,
    /// The latest run failed and nothing has changed since.
    Fail,
    /// The latest run could not judge everything.
    Inconclusive,
    /// A record exists, but a file or an earlier gate has changed since.
    Stale,
}

/// One run of one gate, as kept in the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateRecord {
    /// Position in the history file, from 1.
    pub seq: u64,
    /// When the run finished, RFC 3339 UTC.
    pub at: String,
    pub assembly: String,
    pub gate: GateId,
    pub outcome: GateOutcome,
    /// SHA-256 of every file the run looked at, by path relative to the build folder.
    pub inputs: BTreeMap<String, String>,
    /// SHA-256 of generated files the run judged, such as G-code. They are found by the check, so
    /// they are kept apart from `inputs`. A change makes the record stale too.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub judged: BTreeMap<String, String>,
    /// For each earlier gate of the assembly, the `seq` of its latest record at run time.
    #[serde(default)]
    pub upstream: BTreeMap<String, u64>,
    /// Which tool and check version made the record.
    pub checker: String,
    /// What the run saw, one line per file or finding.
    #[serde(default)]
    pub detail: Vec<String>,
}

/// Why a gate could not be run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GateError {
    #[error("{0}")]
    Machine(String),
    #[error("no such assembly: {0}")]
    NoSuchAssembly(String),
    #[error("assembly {assembly} has no {gate} gate: its parts do not call for one")]
    NotApplicable { assembly: String, gate: String },
    #[error("blocked: {0} has to pass first")]
    Blocked(String),
    #[error("{0} has no check behind it yet, so it cannot be passed")]
    NoCheck(String),
    #[error("this build is not in a folder on disk, so it cannot keep a gate history")]
    NotWritable,
    #[error("path leaves the build folder: {0}")]
    Outside(String),
    #[error("{0}")]
    Io(String),
}

/// One gate of one assembly, with its state and latest run.
#[derive(Debug, Clone, Serialize)]
pub struct GateStatus {
    pub gate: GateId,
    pub state: GateState,
    /// How many times it has been run, passes and failures alike.
    pub runs: usize,
    pub last: Option<GateRecord>,
    /// Why the state is what it is, in a sentence. Empty for unrun and clean passes.
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AssemblyGates {
    pub id: String,
    pub title: String,
    pub gates: Vec<GateStatus>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GateReport {
    pub assemblies: Vec<AssemblyGates>,
    /// Damaged or unknown lines in the history. The rest of the history still counts.
    pub problems: Vec<String>,
}

fn is_geometry(process: Process) -> bool {
    matches!(
        process,
        Process::Print | Process::Mill | Process::Laser | Process::Turn | Process::Saw
    )
}

/// Does the assembly have this gate? Decided by what its parts are and where they come from.
#[must_use]
pub fn gate_applies(assembly: &Assembly, gate: GateId) -> bool {
    let any = |f: &dyn Fn(Process, bool) -> bool| {
        assembly
            .parts
            .iter()
            .any(|p| f(p.process, p.source.is_some()))
    };
    match gate {
        GateId::GeometryReady => any(&|p, src| is_geometry(p) && src),
        GateId::Printable | GateId::Sliced => any(&|p, src| p == Process::Print && src),
        GateId::ToolpathSafe => {
            any(&|p, src| matches!(p, Process::Mill | Process::Laser | Process::Turn) && src)
        }
        GateId::Fabricated => any(&|p, _| p != Process::Buy),
        GateId::Fits => true,
        GateId::BringUp => any(&|p, _| matches!(p, Process::Solder | Process::Flash)),
    }
}

fn input_files(assembly: &Assembly, gate: GateId) -> Vec<String> {
    let mut files = BTreeSet::new();
    files.insert(format!("assemblies/{}.toml", assembly.id));
    for part in &assembly.parts {
        let Some(source) = &part.source else { continue };
        let wanted = match gate {
            GateId::GeometryReady => is_geometry(part.process),
            GateId::Printable | GateId::Sliced => part.process == Process::Print,
            GateId::ToolpathSafe => {
                matches!(part.process, Process::Mill | Process::Laser | Process::Turn)
            }
            GateId::BringUp => matches!(part.process, Process::Solder | Process::Flash),
            GateId::Fabricated | GateId::Fits => false,
        };
        if wanted {
            files.insert(source.clone());
        }
    }
    files.into_iter().collect()
}

/// The files a gate depends on, relative to the build folder: the assembly file and the
/// sources of the parts the gate is about. Sorted, without duplicates.
pub fn gate_inputs(build: &Build, assembly: &str, gate: GateId) -> Result<Vec<String>, GateError> {
    let asm = find_assembly(build, assembly)?;
    if !gate_applies(asm, gate) {
        return Err(not_applicable(assembly, gate));
    }
    Ok(input_files(asm, gate))
}

fn find_assembly<'a>(build: &'a Build, id: &str) -> Result<&'a Assembly, GateError> {
    build
        .assemblies
        .iter()
        .find(|a| a.id == id)
        .ok_or_else(|| GateError::NoSuchAssembly(id.to_string()))
}

fn not_applicable(assembly: &str, gate: GateId) -> GateError {
    GateError::NotApplicable {
        assembly: assembly.to_string(),
        gate: gate.as_str().to_string(),
    }
}

/// A file of the build, resolved against the build folder, refusing anything that leaves it
/// (including through a link).
fn confined(root: &Path, rel: &str) -> Result<PathBuf, GateError> {
    if !is_confined(rel) {
        return Err(GateError::Outside(rel.to_string()));
    }
    let real_root = root
        .canonicalize()
        .map_err(|e| GateError::Io(e.to_string()))?;
    let real = root
        .join(rel)
        .canonicalize()
        .map_err(|e| GateError::Io(format!("{rel}: {e}")))?;
    if !real.starts_with(&real_root) {
        return Err(GateError::Outside(rel.to_string()));
    }
    Ok(real)
}

/// SHA-256 of a file, as lower-case hex.
pub fn sha256_file(path: &Path) -> Result<String, GateError> {
    let meta =
        std::fs::metadata(path).map_err(|e| GateError::Io(format!("{}: {e}", path.display())))?;
    if meta.len() > MAX_INPUT_BYTES {
        return Err(GateError::Io(format!(
            "{} is too large to hash",
            path.display()
        )));
    }
    let mut file = std::fs::File::open(path).map_err(|e| GateError::Io(e.to_string()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0_u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| GateError::Io(e.to_string()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn history_path(root: &Path) -> PathBuf {
    root.join(JOURNAL_DIR).join(GATES_FILE)
}

/// Read the history. Lines that cannot be read become problems; the rest are returned.
fn read_history(root: &Path) -> Result<(Vec<GateRecord>, Vec<String>), GateError> {
    let path = history_path(root);
    let Ok(meta) = std::fs::metadata(&path) else {
        return Ok((Vec::new(), Vec::new()));
    };
    if meta.len() > MAX_HISTORY_BYTES {
        return Err(GateError::Io(format!(
            "{JOURNAL_DIR}/{GATES_FILE} is larger than {MAX_HISTORY_BYTES} bytes"
        )));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| GateError::Io(e.to_string()))?;
    let mut records = Vec::new();
    let mut problems = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<GateRecord>(line) {
            Ok(rec) => records.push(rec),
            Err(e) => problems.push(format!("{JOURNAL_DIR}/{GATES_FILE} line {}: {e}", i + 1)),
        }
    }
    Ok((records, problems))
}

/// Why a record no longer matches the files, if it does not.
fn input_drift(root: &Path, rec: &GateRecord, wanted: &[String]) -> Option<String> {
    let recorded: BTreeSet<&str> = rec.inputs.keys().map(String::as_str).collect();
    let current: BTreeSet<&str> = wanted.iter().map(String::as_str).collect();
    if recorded != current {
        return Some("the set of files the gate depends on has changed".to_string());
    }
    for rel in wanted {
        let hash = confined(root, rel).and_then(|p| sha256_file(&p));
        match hash {
            Err(_) => return Some(format!("{rel} is missing or unreadable")),
            Ok(h) if rec.inputs.get(rel) != Some(&h) => return Some(format!("{rel} has changed")),
            Ok(_) => {}
        }
    }
    if rec.gate == GateId::Sliced && rec.outcome == GateOutcome::Pass && rec.judged.is_empty() {
        return Some("recorded before the G-code was kept track of".to_string());
    }
    for (rel, then) in &rec.judged {
        if confined(root, rel)
            .and_then(|p| sha256_file(&p))
            .ok()
            .as_ref()
            != Some(then)
        {
            return Some(format!("{rel} has changed or is missing"));
        }
    }
    None
}

/// Judge every applicable gate of one assembly against the history and the files.
fn evaluate(root: Option<&Path>, assembly: &Assembly, records: &[GateRecord]) -> Vec<GateStatus> {
    let mut out: Vec<GateStatus> = Vec::new();
    // Earlier gates of this assembly: id, state, seq of latest record.
    let mut earlier: Vec<(GateId, GateState, Option<u64>)> = Vec::new();
    for gate in GateId::ALL {
        if !gate_applies(assembly, gate) {
            continue;
        }
        let mine: Vec<&GateRecord> = records
            .iter()
            .filter(|r| r.assembly == assembly.id && r.gate == gate)
            .collect();
        let latest = mine.iter().max_by_key(|r| r.seq).copied();
        let (state, reason) = match (latest, root) {
            (Some(rec), Some(root)) => judge(root, assembly, gate, rec, &earlier),
            _ => (GateState::Unrun, String::new()),
        };
        earlier.push((gate, state, latest.map(|r| r.seq)));
        out.push(GateStatus {
            gate,
            state,
            runs: mine.len(),
            last: latest.cloned(),
            reason,
        });
    }
    out
}

fn judge(
    root: &Path,
    assembly: &Assembly,
    gate: GateId,
    rec: &GateRecord,
    earlier: &[(GateId, GateState, Option<u64>)],
) -> (GateState, String) {
    let wanted = input_files(assembly, gate);
    if let Some(why) = input_drift(root, rec, &wanted) {
        return (GateState::Stale, why);
    }
    for (g, state, seq) in earlier {
        if rec.upstream.get(g.as_str()).copied() != *seq {
            return (
                GateState::Stale,
                format!("{} was run again after this record was made", g.as_str()),
            );
        }
        if *state != GateState::Pass {
            return (GateState::Stale, format!("{} is not passing", g.as_str()));
        }
    }
    let state = match rec.outcome {
        GateOutcome::Pass => GateState::Pass,
        GateOutcome::Fail => GateState::Fail,
        GateOutcome::Inconclusive => GateState::Inconclusive,
    };
    (state, String::new())
}

/// State of every applicable gate of every assembly, in build order. Read only.
pub fn gate_report(pack: &Pack, build: &Build) -> Result<GateReport, GateError> {
    let (records, problems) = match pack.root() {
        Some(root) => read_history(root)?,
        None => (Vec::new(), Vec::new()),
    };
    let assemblies = build
        .assemblies
        .iter()
        .map(|a| AssemblyGates {
            id: a.id.clone(),
            title: a.title.clone(),
            gates: evaluate(pack.root(), a, &records),
        })
        .collect();
    Ok(GateReport {
        assemblies,
        problems,
    })
}

/// Outcome of a check plus what it saw.
struct Finding {
    outcome: GateOutcome,
    detail: Vec<String>,
}

/// `geometry_ready`: every geometry source opens and is sound. STL must be a closed mesh, DXF
/// must hold at least one drawing entity. Other file types have no reader yet and make the
/// run inconclusive.
fn check_geometry(root: &Path, assembly: &Assembly) -> Finding {
    let mut fail = false;
    let mut unknown = false;
    let mut detail = Vec::new();
    let sources: BTreeSet<&str> = assembly
        .parts
        .iter()
        .filter(|p| is_geometry(p.process))
        .filter_map(|p| p.source.as_deref())
        .collect();
    for rel in sources {
        let path = match confined(root, rel) {
            Ok(p) => p,
            Err(e) => {
                fail = true;
                detail.push(format!("{rel}: {e}"));
                continue;
            }
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or(rel);
        match ext.as_str() {
            "stl" => match std::fs::read(&path) {
                Err(e) => {
                    fail = true;
                    detail.push(format!("{rel}: {e}"));
                }
                Ok(bytes) => match parse_stl(name, &bytes) {
                    Err(e) => {
                        fail = true;
                        detail.push(format!("{rel}: {e}"));
                    }
                    Ok(mesh) => {
                        let topo = mesh_topology(&mesh);
                        if topo.closed() {
                            detail.push(format!(
                                "{rel}: {} ({} triangles)",
                                topo.summary(),
                                mesh.triangles.len()
                            ));
                        } else {
                            fail = true;
                            detail.push(format!("{rel}: {}", topo.summary()));
                        }
                    }
                },
            },
            "dxf" => match std::fs::read_to_string(&path) {
                Err(e) => {
                    fail = true;
                    detail.push(format!("{rel}: {e}"));
                }
                Ok(text) => match parse_dxf(name, &text, "") {
                    Err(e) => {
                        fail = true;
                        detail.push(format!("{rel}: {e}"));
                    }
                    Ok(drawing) if drawing.entity_count == 0 => {
                        fail = true;
                        detail.push(format!("{rel}: no drawing entities"));
                    }
                    Ok(drawing) => detail.push(format!(
                        "{rel}: {} entities, {:.1} x {:.1} mm",
                        drawing.entity_count, drawing.width_mm, drawing.height_mm
                    )),
                },
            },
            "gcode" | "nc" | "ngc" | "tap" | "gco" => match std::fs::read_to_string(&path) {
                Err(e) => {
                    fail = true;
                    detail.push(format!("{rel}: {e}"));
                }
                Ok(text) => match MakerEngine::lint_gcode(&text) {
                    Err(e) => {
                        fail = true;
                        detail.push(format!("{rel}: {e}"));
                    }
                    Ok(report) if report.total_lines == 0 => {
                        fail = true;
                        detail.push(format!("{rel}: empty G-code file"));
                    }
                    Ok(report) => detail.push(format!(
                        "{rel}: valid G-code ({} lines, {} segments)",
                        report.total_lines, report.segment_count
                    )),
                },
            },
            other => {
                unknown = true;
                let kind = if other.is_empty() {
                    "this kind of"
                } else {
                    other
                };
                detail.push(format!("{rel}: no reader for {kind} files yet, not judged"));
            }
        }
    }
    let outcome = if fail {
        GateOutcome::Fail
    } else if unknown {
        GateOutcome::Inconclusive
    } else {
        GateOutcome::Pass
    };
    Finding { outcome, detail }
}

/// Minimum dimension (mm) along any axis for an FDM-printable part (one 0.4 mm nozzle line).
const MIN_PRINTABLE_DIM_MM: f64 = 0.4;

/// `printable`: every `Process::Print` STL opens, is a closed manifold mesh, has non-degenerate
/// thickness (>= 0.4 mm on all axes), and fits inside the target printer's build envelope
/// (allowing 90 deg XY rotation). Non-STL sources are inconclusive, never a pass.
fn check_printable(root: &Path, assembly: &Assembly, profile: &MachineProfile) -> Finding {
    let mut fail = false;
    let mut unknown = false;
    let mut detail = Vec::new();
    let sources: BTreeSet<&str> = assembly
        .parts
        .iter()
        .filter(|p| p.process == Process::Print)
        .filter_map(|p| p.source.as_deref())
        .collect();
    for rel in sources {
        let path = match confined(root, rel) {
            Ok(p) => p,
            Err(e) => {
                fail = true;
                detail.push(format!("{rel}: {e}"));
                continue;
            }
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or(rel);
        match ext.as_str() {
            "stl" => match std::fs::read(&path) {
                Err(e) => {
                    fail = true;
                    detail.push(format!("{rel}: {e}"));
                }
                Ok(bytes) => match parse_stl(name, &bytes) {
                    Err(e) => {
                        fail = true;
                        detail.push(format!("{rel}: {e}"));
                    }
                    Ok(mesh) => {
                        let topo = mesh_topology(&mesh);
                        let dx = f64::from(mesh.max[0] - mesh.min[0]).abs();
                        let dy = f64::from(mesh.max[1] - mesh.min[1]).abs();
                        let dz = f64::from(mesh.max[2] - mesh.min[2]).abs();
                        let fits_xy = (dx <= profile.bed_x_mm && dy <= profile.bed_y_mm)
                            || (dy <= profile.bed_x_mm && dx <= profile.bed_y_mm);
                        let fits_z = dz <= profile.max_z_mm;
                        let thick_enough = dx >= MIN_PRINTABLE_DIM_MM
                            && dy >= MIN_PRINTABLE_DIM_MM
                            && dz >= MIN_PRINTABLE_DIM_MM;
                        if !topo.closed() {
                            fail = true;
                            detail.push(format!("{rel}: not watertight ({})", topo.summary()));
                        } else if !thick_enough {
                            fail = true;
                            detail.push(format!(
                                "{rel}: degenerate dimensions {dx:.2} x {dy:.2} x {dz:.2} mm (< {MIN_PRINTABLE_DIM_MM:.1} mm)"
                            ));
                        } else if !(fits_xy && fits_z) {
                            fail = true;
                            detail.push(format!(
                                "{rel}: {dx:.1} x {dy:.1} x {dz:.1} mm exceeds {} ({:.0}x{:.0}x{:.0} mm)",
                                profile.name, profile.bed_x_mm, profile.bed_y_mm, profile.max_z_mm
                            ));
                        } else {
                            detail.push(format!(
                                "{rel}: {dx:.1} x {dy:.1} x {dz:.1} mm, closed mesh, fits {} ({:.0}x{:.0}x{:.0} mm)",
                                profile.name, profile.bed_x_mm, profile.bed_y_mm, profile.max_z_mm
                            ));
                        }
                    }
                },
            },
            other => {
                unknown = true;
                let kind = if other.is_empty() {
                    "this kind of"
                } else {
                    other
                };
                detail.push(format!(
                    "{rel}: printable check only reads STL so far (got {kind}), not judged"
                ));
            }
        }
    }
    let outcome = if fail {
        GateOutcome::Fail
    } else if unknown {
        GateOutcome::Inconclusive
    } else {
        GateOutcome::Pass
    };
    Finding { outcome, detail }
}

/// `toolpath_safe`: every mill/laser/turn G-code source passes [`MakerEngine::lint_gcode_with_profile`]
/// with zero safety errors. Raw geometry sources (DXF, SVG, STEP) without a generated toolpath
/// are inconclusive, never a pass.
fn check_toolpath_safe(root: &Path, assembly: &Assembly, profile: &MachineProfile) -> Finding {
    let mut fail = false;
    let mut unknown = false;
    let mut detail = Vec::new();
    let sources: BTreeSet<&str> = assembly
        .parts
        .iter()
        .filter(|p| matches!(p.process, Process::Mill | Process::Laser | Process::Turn))
        .filter_map(|p| p.source.as_deref())
        .collect();
    for rel in sources {
        let path = match confined(root, rel) {
            Ok(p) => p,
            Err(e) => {
                fail = true;
                detail.push(format!("{rel}: {e}"));
                continue;
            }
        };
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "gcode" | "nc" | "ngc" | "tap" | "gco" => match std::fs::read_to_string(&path) {
                Err(e) => {
                    fail = true;
                    detail.push(format!("{rel}: {e}"));
                }
                Ok(text) => match MakerEngine::lint_gcode_with_profile(&text, profile) {
                    Err(e) => {
                        fail = true;
                        detail.push(format!("{rel}: {e}"));
                    }
                    Ok(report) if report.total_lines == 0 => {
                        fail = true;
                        detail.push(format!("{rel}: empty G-code program"));
                    }
                    Ok(report) if !report.passes_safety || !report.errors.is_empty() => {
                        fail = true;
                        let first = report
                            .errors
                            .first()
                            .map(String::as_str)
                            .unwrap_or("safety violation");
                        detail.push(format!(
                            "{rel}: {} error(s) against {} ({first})",
                            report.errors.len(),
                            profile.name
                        ));
                    }
                    Ok(report) => {
                        detail.push(format!(
                            "{rel}: safe against {} ({} lines, {} warning(s), {:.1} min)",
                            profile.name,
                            report.total_lines,
                            report.warnings.len(),
                            report.estimated_minutes
                        ));
                    }
                },
            },
            other => {
                unknown = true;
                let kind = if other.is_empty() { "non-gcode" } else { other };
                detail.push(format!(
                    "{rel}: source is {kind}, not a toolpath G-code yet; run CAM first"
                ));
            }
        }
    }
    let outcome = if fail {
        GateOutcome::Fail
    } else if unknown {
        GateOutcome::Inconclusive
    } else {
        GateOutcome::Pass
    };
    Finding { outcome, detail }
}

/// `sliced`: every `Process::Print` STL has a corresponding sliced G-code file under
/// `gcode/<stem>.gcode` or `plates/<stem>.gcode` (or `gcode/<assembly>.gcode`), or all its pieces
/// are on the plates recorded by [`crate::plate_slicing`]; every file parses with
/// non-empty lines, and passes [`MakerEngine::lint_gcode_with_profile`]. Missing G-code makes
/// the gate inconclusive, never a pass.
///
/// The second value names the files that were judged.
fn check_sliced(
    root: &Path,
    assembly: &Assembly,
    profile: &MachineProfile,
) -> (Finding, Vec<String>) {
    let mut fail = false;
    let mut unknown = false;
    let mut detail = Vec::new();
    let sources: BTreeSet<&str> = assembly
        .parts
        .iter()
        .filter(|p| p.process == Process::Print)
        .filter_map(|p| p.source.as_deref())
        .collect();
    let mut files: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut by_plates = false;
    for rel in sources {
        let stem = Path::new(rel)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        // The record of `slicer plates` comes first. A part that is on it must be right there.
        let qty = assembly
            .parts
            .iter()
            .filter(|p| p.process == Process::Print && p.source.as_deref() == Some(rel))
            .fold(0_u32, |sum, p| sum.saturating_add(p.qty));
        match plates_for(root, rel, qty) {
            Ok(Some(on)) => {
                detail.push(format!("{rel}: {qty} on {}", on.join(", ")));
                by_plates = true;
                files.extend(on.into_iter().map(|f| {
                    let path = root.join(&f);
                    (f, path)
                }));
                continue;
            }
            Ok(None) => {}
            Err(e) => {
                fail = true;
                detail.push(e);
                continue;
            }
        }
        let candidates = [
            format!("gcode/{stem}.gcode"),
            format!("plates/{stem}.gcode"),
            format!("gcode/{}.gcode", assembly.id),
        ];
        let found = candidates.iter().find_map(|cand| {
            let p = confined(root, cand).ok()?;
            (p.is_file() && !is_plate_output(root, cand)).then_some((cand.clone(), p))
        });
        let Some((gcode_rel, gcode_path)) = found else {
            unknown = true;
            detail.push(format!(
                "{rel}: no sliced G-code found (expected gcode/{stem}.gcode, plates/{stem}.gcode or a run of slicer plates)"
            ));
            continue;
        };
        files.insert(gcode_rel, gcode_path);
    }
    let mut judged: Vec<String> = files.keys().cloned().collect();
    if by_plates {
        judged.push(PLATES_FILE.to_string());
    }
    for (gcode_rel, gcode_path) in files {
        match std::fs::read_to_string(&gcode_path) {
            Err(e) => {
                fail = true;
                detail.push(format!("{gcode_rel}: {e}"));
            }
            Ok(text) => match MakerEngine::lint_gcode_with_profile(&text, profile) {
                Err(e) => {
                    fail = true;
                    detail.push(format!("{gcode_rel}: {e}"));
                }
                Ok(report) if report.total_lines == 0 => {
                    fail = true;
                    detail.push(format!("{gcode_rel}: empty G-code"));
                }
                Ok(report) if !report.passes_safety || !report.errors.is_empty() => {
                    fail = true;
                    let first = report
                        .errors
                        .first()
                        .map(String::as_str)
                        .unwrap_or("safety violation");
                    detail.push(format!("{gcode_rel}: lint failed ({first})"));
                }
                Ok(report) => {
                    let meta = parse_sliced_gcode_meta(&text);
                    let mins = meta.estimated_minutes.unwrap_or(report.estimated_minutes);
                    let g = meta
                        .filament_grams
                        .map(|v| format!(", {v:.1} g"))
                        .unwrap_or_default();
                    detail.push(format!(
                        "{gcode_rel}: safe against {} ({} lines, {:.1} min{g})",
                        profile.name, report.total_lines, mins
                    ));
                }
            },
        }
    }
    let outcome = if fail {
        GateOutcome::Fail
    } else if unknown {
        GateOutcome::Inconclusive
    } else {
        GateOutcome::Pass
    };
    (Finding { outcome, detail }, judged)
}

/// `fits`: enforces the E8 "one before many" rule for printed parts with `qty > 1` and verifies
/// passing metrology records in `journal/metrology.jsonl`.
fn check_fits(root: &Path, assembly: &Assembly) -> Finding {
    let batch = match check_batch_readiness(root, assembly) {
        Ok(b) => b,
        Err(e) => {
            return Finding {
                outcome: GateOutcome::Fail,
                detail: vec![e],
            };
        }
    };
    if !batch.blocked_parts.is_empty() {
        return Finding {
            outcome: GateOutcome::Fail,
            detail: batch.blocked_parts,
        };
    }
    if !batch.cleared_parts.is_empty() {
        return Finding {
            outcome: GateOutcome::Pass,
            detail: batch.cleared_parts,
        };
    }
    // Assembly has no multi-qty printed parts: require at least one recorded fit measurement.
    let recs = match read_measurements(root) {
        Ok(r) => r,
        Err(e) => {
            return Finding {
                outcome: GateOutcome::Fail,
                detail: vec![e],
            };
        }
    };
    let asm_recs: Vec<_> = recs
        .iter()
        .filter(|r| r.assembly.eq_ignore_ascii_case(&assembly.id))
        .collect();
    if asm_recs.is_empty() {
        Finding {
            outcome: GateOutcome::Inconclusive,
            detail: vec![format!(
                "{}: no metrology records in journal/metrology.jsonl yet",
                assembly.id
            )],
        }
    } else if asm_recs.iter().any(|r| r.fits) {
        Finding {
            outcome: GateOutcome::Pass,
            detail: vec![format!(
                "{}: {} metrology record(s), fit verified",
                assembly.id,
                asm_recs.len()
            )],
        }
    } else {
        Finding {
            outcome: GateOutcome::Fail,
            detail: vec![format!(
                "{}: {} metrology record(s), none marked fits=true",
                assembly.id,
                asm_recs.len()
            )],
        }
    }
}

/// `bring_up`: checks the latest record for `assembly` in `journal/bring_up.jsonl`.
fn check_bring_up(root: &Path, assembly: &Assembly) -> Finding {
    let recs = match read_bring_up_records(root) {
        Ok(r) => r,
        Err(e) => {
            return Finding {
                outcome: GateOutcome::Fail,
                detail: vec![e],
            };
        }
    };
    let latest = recs
        .iter()
        .rev()
        .find(|r| r.assembly.eq_ignore_ascii_case(&assembly.id));
    match latest {
        None => Finding {
            outcome: GateOutcome::Inconclusive,
            detail: vec![format!(
                "{}: no bring-up test recorded in journal/bring_up.jsonl yet",
                assembly.id
            )],
        },
        Some(r) if r.ok => Finding {
            outcome: GateOutcome::Pass,
            detail: vec![format!("{} [{}]: {}", r.kind, r.seq, r.detail)],
        },
        Some(r) => Finding {
            outcome: GateOutcome::Fail,
            detail: vec![format!("{} [{}]: {}", r.kind, r.seq, r.detail)],
        },
    }
}

fn has_check(gate: GateId) -> bool {
    matches!(
        gate,
        GateId::GeometryReady
            | GateId::Printable
            | GateId::Sliced
            | GateId::ToolpathSafe
            | GateId::Fits
            | GateId::BringUp
    )
}

fn resolve_gate_profile(
    gate: GateId,
    profile: Option<&str>,
) -> Result<Option<MachineProfile>, GateError> {
    let named = |name: &str| find_profile(name).map_err(|e| GateError::Machine(e.to_string()));
    Ok(match gate {
        GateId::Printable | GateId::Sliced => {
            Some(match profile.map(str::trim).filter(|s| !s.is_empty()) {
                Some(name) => named(name)?,
                None => MachineProfile::default_printer(),
            })
        }
        GateId::ToolpathSafe => Some(match profile.map(str::trim).filter(|s| !s.is_empty()) {
            Some(name) => named(name)?,
            None => MachineProfile::default_cnc(),
        }),
        _ => None,
    })
}

fn checker_name(gate: GateId, profile: Option<&MachineProfile>) -> String {
    match profile {
        Some(p) => format!(
            "makercraft-core {} {}/1 [{}]",
            env!("CARGO_PKG_VERSION"),
            gate.as_str(),
            p.name
        ),
        None => format!(
            "makercraft-core {} {}/1",
            env!("CARGO_PKG_VERSION"),
            gate.as_str()
        ),
    }
}

/// Run one gate with default machine profile: check the files, write the record, return it.
///
/// Refused, with nothing written, when the assembly does not have the gate, when an earlier
/// gate of the assembly is not passing, when no check exists for the gate, or when the build
/// is not in a folder on disk.
pub fn run_gate(
    pack: &Pack,
    build: &Build,
    assembly: &str,
    gate: GateId,
) -> Result<GateRecord, GateError> {
    run_gate_with_profile(pack, build, assembly, gate, None)
}

/// Run one gate against an optional machine profile name (e.g. `prusa_mk4s`, `prusa_xl`,
/// `happylab_cnc`). Ignored for gates that do not depend on a machine envelope.
pub fn run_gate_with_profile(
    pack: &Pack,
    build: &Build,
    assembly: &str,
    gate: GateId,
    profile: Option<&str>,
) -> Result<GateRecord, GateError> {
    let asm = find_assembly(build, assembly)?;
    if !gate_applies(asm, gate) {
        return Err(not_applicable(assembly, gate));
    }
    let root = pack.root().ok_or(GateError::NotWritable)?;
    let (records, _) = read_history(root)?;
    let statuses = evaluate(Some(root), asm, &records);
    let mut upstream = BTreeMap::new();
    for earlier in statuses.iter().take_while(|s| s.gate != gate) {
        if earlier.state != GateState::Pass {
            return Err(GateError::Blocked(earlier.gate.as_str().to_string()));
        }
        if let Some(last) = &earlier.last {
            upstream.insert(earlier.gate.as_str().to_string(), last.seq);
        }
    }
    if !has_check(gate) {
        return Err(GateError::NoCheck(gate.as_str().to_string()));
    }

    let machine = resolve_gate_profile(gate, profile)?;
    let mut judged_files = Vec::new();
    let mut finding = match gate {
        GateId::GeometryReady => check_geometry(root, asm),
        GateId::Printable => {
            let prof = machine
                .as_ref()
                .cloned()
                .unwrap_or_else(MachineProfile::default_printer);
            check_printable(root, asm, &prof)
        }
        GateId::Sliced => {
            let prof = machine
                .as_ref()
                .cloned()
                .unwrap_or_else(MachineProfile::default_printer);
            let (finding, files) = check_sliced(root, asm, &prof);
            judged_files = files;
            finding
        }
        GateId::ToolpathSafe => {
            let prof = machine
                .as_ref()
                .cloned()
                .unwrap_or_else(MachineProfile::default_cnc);
            check_toolpath_safe(root, asm, &prof)
        }
        GateId::Fits => check_fits(root, asm),
        GateId::BringUp => check_bring_up(root, asm),
        _ => return Err(GateError::NoCheck(gate.as_str().to_string())),
    };
    let mut inputs = BTreeMap::new();
    for rel in input_files(asm, gate) {
        match confined(root, &rel).and_then(|p| sha256_file(&p)) {
            Ok(hash) => {
                inputs.insert(rel, hash);
            }
            Err(e) => {
                finding.outcome = GateOutcome::Fail;
                finding.detail.push(format!("{rel}: {e}"));
            }
        }
    }

    let mut judged = BTreeMap::new();
    for rel in judged_files {
        match confined(root, &rel).and_then(|p| sha256_file(&p)) {
            Ok(hash) => {
                judged.insert(rel, hash);
            }
            Err(e) => {
                finding.outcome = GateOutcome::Fail;
                finding.detail.push(format!("{rel}: {e}"));
            }
        }
    }

    let seq = records.iter().map(|r| r.seq).max().unwrap_or(0) + 1;
    let record = GateRecord {
        seq,
        at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        assembly: assembly.to_string(),
        gate,
        outcome: finding.outcome,
        inputs,
        judged,
        upstream,
        checker: checker_name(gate, machine.as_ref()),
        detail: finding.detail,
    };
    append_record(root, &record)?;
    Ok(record)
}

/// The only writer of the history. Private on purpose: callers cannot hand it an outcome.
fn append_record(root: &Path, record: &GateRecord) -> Result<(), GateError> {
    let line = serde_json::to_string(record).map_err(|e| GateError::Io(e.to_string()))?;
    append_line(&history_path(root), &line).map_err(|e| GateError::Io(e.to_string()))
}

/// `build.gates`: gate state of one build.
#[must_use]
pub fn report_json(dir: &str, id: &str) -> serde_json::Value {
    crate::builds::with_build(dir, id, |pack, build| match gate_report(pack, build) {
        Ok(report) => serde_json::json!({
            "id": pack.manifest.id,
            "assemblies": report.assemblies,
            "problems": report.problems,
            "limits": crate::limits_check::check_limits(pack, build),
        }),
        Err(e) => serde_json::json!({"error": e.to_string()}),
    })
}

/// `gate.run`: run one gate of one assembly and return the record it wrote.
#[must_use]
pub fn run_json(
    dir: &str,
    id: &str,
    assembly: &str,
    gate: &str,
    profile: &str,
) -> serde_json::Value {
    let Some(gate_id) = GateId::parse(gate) else {
        let names: Vec<&str> = GateId::ALL.iter().map(|g| g.as_str()).collect();
        return serde_json::json!({
            "error": format!("unknown gate: {}", gate.trim()),
            "gates": names,
        });
    };
    let prof = (!profile.trim().is_empty()).then_some(profile.trim());
    crate::builds::with_build(dir, id, |pack, build| {
        match run_gate_with_profile(pack, build, assembly.trim(), gate_id, prof) {
            Ok(record) => serde_json::to_value(&record)
                .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
            Err(e) => serde_json::json!({"error": e.to_string()}),
        }
    })
}
