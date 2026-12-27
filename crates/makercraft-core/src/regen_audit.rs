//! Regenerate geometry and check the result in one command (roadmap E2).
//!
//! Every output file is hashed before and after the generator runs, so the report says which
//! files the parameter change really touched, how their size and volume moved, and whether they
//! are still sound. When the folder holds a build, the geometry gates of the assemblies that
//! use a changed file are run again and recorded.

use crate::builds::{load_build, Process};
use crate::gates::{gate_applies, run_gate_with_profile, sha256_file, GateId, GateOutcome};
use crate::geometry_source::{
    collect_files, is_output_ext, regenerate_geometry, RegenerateReport, OUTPUT_DIRS,
};
use crate::packs::{scan_project, PackKind};
use crate::project::{audit_stl_file, StlPartAudit};
use crate::{find_profile, FilamentMaterial, MachineProfile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RegenAuditParams {
    pub dir: String,
    pub script: String,
    /// Parameter overrides handed to the generator.
    pub params: BTreeMap<String, String>,
    pub out_dir: String,
    /// Printer the parts are checked against; empty means the default printer.
    pub profile: String,
    pub confirm: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileChange {
    New,
    Changed,
    Unchanged,
    Removed,
}

/// What a reader found in one output file.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileCheck {
    /// `None` when there is no reader for the file type, so nothing was judged.
    pub ok: Option<bool>,
    pub detail: String,
    pub size_mm: Option<Vec<f64>>,
    pub volume_cm3: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutputAudit {
    pub path: String,
    pub change: FileChange,
    pub before: Option<FileCheck>,
    /// `None` when the file is gone.
    pub now: Option<FileCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GateRerun {
    pub assembly: String,
    pub gate: GateId,
    pub outcome: Option<GateOutcome>,
    pub detail: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RegenAuditReport {
    /// The generator ran, and every output it left behind that can be judged is sound.
    pub ok: bool,
    pub printer: String,
    pub regenerate: RegenerateReport,
    pub changed: usize,
    pub files: Vec<OutputAudit>,
    pub gates: Vec<GateRerun>,
    pub notes: Vec<String>,
}

/// Hash and check of one output file.
pub type Snapshot = BTreeMap<String, (String, FileCheck)>;

/// Hash and check every generated file of the project.
#[must_use]
pub fn snapshot(root: &Path, out_dir: &str, printer: &MachineProfile) -> Snapshot {
    let mut dirs: Vec<&str> = OUTPUT_DIRS.to_vec();
    let out = out_dir.trim().trim_end_matches(['/', '\\']);
    if !out.is_empty() && !dirs.contains(&out) {
        dirs.push(out);
    }
    collect_files(root, &dirs, &is_output_ext)
        .into_iter()
        .map(|(rel, path)| {
            let hash = sha256_file(&path).unwrap_or_default();
            (rel, (hash, check_file(&path, printer)))
        })
        .collect()
}

fn check_file(path: &Path, printer: &MachineProfile) -> FileCheck {
    let failed = |detail: String| FileCheck {
        ok: Some(false),
        detail,
        size_mm: None,
        volume_cm3: None,
    };
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "stl" => match audit_stl_file(path, 1, printer, FilamentMaterial::Pla) {
            Ok(a) => stl_check(&a),
            Err(e) => failed(e.to_string()),
        },
        "dxf" => match std::fs::read_to_string(path)
            .map_err(|e| e.to_string())
            .and_then(|t| crate::dxf::parse_dxf("", &t, "").map_err(|e| e.to_string()))
        {
            Ok(d) if d.entity_count == 0 => failed("no drawing entities".to_string()),
            Ok(d) => FileCheck {
                ok: Some(true),
                detail: format!("{} entities", d.entity_count),
                size_mm: Some(vec![d.width_mm, d.height_mm]),
                volume_cm3: None,
            },
            Err(e) => failed(e),
        },
        other => FileCheck {
            ok: None,
            detail: format!("no reader for {other} files yet, not judged"),
            size_mm: None,
            volume_cm3: None,
        },
    }
}

fn stl_check(a: &StlPartAudit) -> FileCheck {
    let mesh = if a.watertight {
        "closed mesh".to_string()
    } else {
        format!("not watertight ({})", a.topology.summary())
    };
    FileCheck {
        ok: Some(a.watertight && a.fits_bed),
        detail: format!("{mesh}, {}", a.fit_note),
        size_mm: Some(a.size_mm.to_vec()),
        volume_cm3: Some(a.volume_cm3_each),
    }
}

/// Compare two snapshots, file by file.
#[must_use]
pub fn compare(before: &Snapshot, after: &Snapshot) -> Vec<OutputAudit> {
    let mut paths: Vec<&String> = before.keys().chain(after.keys()).collect();
    paths.sort();
    paths.dedup();
    paths
        .into_iter()
        .map(|path| {
            let (old, new) = (before.get(path), after.get(path));
            let change = match (old, new) {
                (None, _) => FileChange::New,
                (Some(_), None) => FileChange::Removed,
                (Some(a), Some(b)) if a.0 == b.0 => FileChange::Unchanged,
                _ => FileChange::Changed,
            };
            OutputAudit {
                path: path.clone(),
                change,
                before: old
                    .filter(|_| change != FileChange::Unchanged)
                    .map(|(_, c)| c.clone()),
                now: new.map(|(_, c)| c.clone()),
            }
        })
        .collect()
}

/// Regenerate, compare, audit, and run the geometry gates again where a part changed.
pub fn regenerate_and_audit(p: &RegenAuditParams) -> Result<RegenAuditReport, String> {
    let dir = p.dir.trim();
    if dir.is_empty() {
        return Err("dir is required".to_string());
    }
    let root = Path::new(dir);
    let printer = if p.profile.trim().is_empty() {
        MachineProfile::default_printer()
    } else {
        find_profile(&p.profile).map_err(|e| e.to_string())?
    };
    let out_dir = p.out_dir.trim();
    let out = (!out_dir.is_empty()).then_some(out_dir);
    // The plan comes first: it refuses bad paths and parameters before any file is read.
    let plan = regenerate_geometry(root, &p.script, &p.params, out, false)?;
    let before = snapshot(root, out_dir, &printer);
    let regenerate = if p.confirm {
        regenerate_geometry(root, &p.script, &p.params, out, true)?
    } else {
        plan
    };
    let after = if p.confirm {
        snapshot(root, out_dir, &printer)
    } else {
        before.clone()
    };
    let files = compare(&before, &after);
    let changed: Vec<&str> = files
        .iter()
        .filter(|f| f.change != FileChange::Unchanged)
        .map(|f| f.path.as_str())
        .collect();

    let mut notes = Vec::new();
    let mut gates = Vec::new();
    let mut all_read = true;
    if !p.confirm {
        notes.push(
            "Dry run: the files listed are the outputs as they are now. Run again with confirm to regenerate and compare.".to_string(),
        );
    } else if !regenerate.ok {
        notes.push(format!(
            "The generator failed; the files may be half written. {}",
            regenerate.note
        ));
    } else {
        let known = notes.len();
        gates = rerun_gates(root, &changed, &p.profile, &mut notes);
        all_read = notes.len() == known;
        if changed.is_empty() {
            notes.push(
                "No output file changed: the parameters give the same geometry, or the script writes to another folder (set out_dir).".to_string(),
            );
        }
    }
    let sound = files
        .iter()
        .filter_map(|f| f.now.as_ref())
        .all(|c| c.ok != Some(false));
    let gates_pass = gates
        .iter()
        .all(|g| g.outcome != Some(GateOutcome::Fail) && g.outcome.is_some());
    Ok(RegenAuditReport {
        ok: regenerate.ok && sound && gates_pass && all_read && !files.is_empty(),
        printer: printer.name,
        changed: changed.len(),
        regenerate,
        files,
        gates,
        notes,
    })
}

/// The real path of a file that may be gone: its folder is resolved, its name is kept.
fn real_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| {
        match (
            path.parent().and_then(|d| d.canonicalize().ok()),
            path.file_name(),
        ) {
            (Some(dir), Some(name)) => dir.join(name),
            _ => path.to_path_buf(),
        }
    })
}

/// Run `geometry_ready` and `printable` for every assembly that uses one of the changed files.
/// A note is added for everything that could not be read or is missing, and only then.
fn rerun_gates(
    root: &Path,
    changed: &[&str],
    profile: &str,
    notes: &mut Vec<String>,
) -> Vec<GateRerun> {
    let changed: Vec<_> = changed
        .iter()
        .map(|rel| real_path(&root.join(rel)))
        .collect();
    let mut out = Vec::new();
    let scan = scan_project(root);
    notes.extend(
        scan.problems
            .iter()
            .map(|p| format!("{}: {}", p.path, p.message)),
    );
    for pack in scan.packs {
        if pack.manifest.kind != PackKind::Build {
            continue;
        }
        let Some(home) = pack.root() else { continue };
        let build = match load_build(&pack) {
            Ok(b) => b,
            Err(e) => {
                notes.push(format!("build {}: {e}", pack.manifest.id));
                continue;
            }
        };
        if let Err(e) = build.all_assemblies() {
            notes.push(format!("build {}: {e}", pack.manifest.id));
        }
        for part in build.assemblies.iter().flat_map(|a| &a.parts) {
            if let Some(s) = part.source.as_deref().filter(|s| !home.join(s).is_file()) {
                notes.push(format!(
                    "build {}: {s} of part {:?} is missing",
                    pack.manifest.id, part.name
                ));
            }
        }
        for asm in &build.assemblies {
            let uses = asm
                .parts
                .iter()
                .filter(|p| p.process != Process::Buy)
                .filter_map(|p| p.source.as_deref())
                .map(|s| real_path(&home.join(s)))
                .any(|s| changed.contains(&s));
            if !uses {
                continue;
            }
            for gate in [GateId::GeometryReady, GateId::Printable] {
                if !gate_applies(asm, gate) {
                    continue;
                }
                let run = run_gate_with_profile(&pack, &build, &asm.id, gate, Some(profile));
                let (outcome, detail) = match run {
                    Ok(rec) => (Some(rec.outcome), rec.detail),
                    Err(e) => (None, vec![e.to_string()]),
                };
                out.push(GateRerun {
                    assembly: asm.id.clone(),
                    gate,
                    outcome,
                    detail,
                });
                if outcome != Some(GateOutcome::Pass) {
                    break;
                }
            }
        }
    }
    out
}

/// `geometry.regenerate_audit` JSON dispatch helper.
#[must_use]
pub fn regenerate_audit_json(p: &RegenAuditParams) -> serde_json::Value {
    match regenerate_and_audit(p) {
        Ok(rep) => serde_json::to_value(&rep)
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Err(e) => serde_json::json!({"error": e}),
    }
}
