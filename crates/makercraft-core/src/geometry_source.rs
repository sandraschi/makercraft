//! Geometry source adapters (roadmap E2 slice 1): discover parametric CAD scripts
//! (`cad/*.py`, SolidCraft `*.sc` / `*.solidcraft`, `*.cadcraft`, `*.stencilcraft`), detect source-newer-than-output
//! staleness, probe installed CAD/generator CLIs, and regenerate outputs behind an
//! explicit confirm gate.

use crate::gates::sha256_file;
use crate::packs::is_confined;
pub use crate::stencilcraft::StencilCraftAdapter;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::time::UNIX_EPOCH;

/// Supported geometry source adapter families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeometrySourceKind {
    GeneratorScript,
    SolidCraft,
    CadCraft,
    StencilCraft,
}

impl GeometrySourceKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GeneratorScript => "generator_script",
            Self::SolidCraft => "solidcraft",
            Self::CadCraft => "cadcraft",
            Self::StencilCraft => "stencilcraft",
        }
    }

    /// Infer adapter kind from file extension.
    #[must_use]
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "py" => Some(Self::GeneratorScript),
            // SolidCraft designs: `.sc` (current), `.solidcraft` (older releases, still opened).
            // `.scad` is OpenSCAD and `.solid` is no SolidCraft format: not ours to run.
            "sc" | "solidcraft" => Some(Self::SolidCraft),
            "cadcraft" => Some(Self::CadCraft),
            "stencilcraft" => Some(Self::StencilCraft),
            _ => None,
        }
    }
}

/// A planned external CLI invocation for regenerating geometry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedCommand {
    pub adapter: GeometrySourceKind,
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
}

/// Trait implemented by every geometry source adapter (E2).
pub trait GeometrySource {
    fn kind(&self) -> GeometrySourceKind;
    fn tool_binary(&self) -> &'static str;

    /// Where the tool is installed, if it is.
    fn locate(&self) -> Option<PathBuf> {
        find_on_path(self.tool_binary())
    }

    fn probe_available(&self) -> bool {
        self.locate().is_some()
    }

    /// Reason to refuse this source, output or parameter set, checked before dry runs too.
    fn check(
        &self,
        _source: &Path,
        _out_dir: Option<&str>,
        _params: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        Ok(())
    }

    /// Set up what the tool needs right before a confirmed run.
    fn prepare(&self, _root: &Path, _planned: &PlannedCommand) -> Result<(), String> {
        Ok(())
    }

    fn plan_command(
        &self,
        root: &Path,
        script_rel: &str,
        out_dir: Option<&str>,
        params: &BTreeMap<String, String>,
    ) -> PlannedCommand;
}

/// Python CAD generator script adapter (e.g. OrganCraft's `cad/pedalboard.py` via `uv`).
pub struct GeneratorScriptAdapter;

impl GeometrySource for GeneratorScriptAdapter {
    fn kind(&self) -> GeometrySourceKind {
        GeometrySourceKind::GeneratorScript
    }

    fn tool_binary(&self) -> &'static str {
        "uv"
    }

    fn plan_command(
        &self,
        root: &Path,
        script_rel: &str,
        out_dir: Option<&str>,
        params: &BTreeMap<String, String>,
    ) -> PlannedCommand {
        let mut args = vec!["run".to_string()];
        args.extend(python_packages(root, script_rel));
        args.push(script_rel.to_string());
        if let Some(out) = out_dir.map(str::trim).filter(|s| !s.is_empty()) {
            args.push("--out".to_string());
            args.push(out.to_string());
        }
        for (k, v) in params {
            args.push(format!("--{k}"));
            args.push(v.clone());
        }
        PlannedCommand {
            adapter: self.kind(),
            program: self.tool_binary().to_string(),
            args,
            cwd: root.to_string_lossy().replace('\\', "/"),
        }
    }
}

/// How `uv` learns which packages a generator needs: from the `# /// script` block in the script
/// itself (PEP 723), else from a `requirements.txt` next to it. Without either, plain Python.
fn python_packages(root: &Path, script_rel: &str) -> Vec<String> {
    let inline = std::fs::read_to_string(root.join(script_rel))
        .is_ok_and(|text| text.lines().any(|l| l.trim_end() == "# /// script"));
    if inline {
        return vec!["--script".to_string()];
    }
    let list = Path::new(script_rel).with_file_name("requirements.txt");
    let mut args = Vec::new();
    if root.join(&list).is_file() {
        args.push("--with-requirements".to_string());
        args.push(list.to_string_lossy().replace('\\', "/"));
    }
    args.push("python".to_string());
    args
}

/// File extensions `solidcraft-cli run --out` writes; the extension picks the format.
const SOLIDCRAFT_OUT_EXTS: [&str; 5] = ["stl", "step", "stp", "3mf", "obj"];

/// Output file for `solidcraft-cli run --out`, which takes a file, not a folder.
/// An `out` already naming a file with a known extension is used as given; otherwise `out`
/// (default `stl`, the folder the staleness scan reads) is a folder for `<stem>.stl`.
fn solidcraft_out_file(script_rel: &str, out: Option<&str>) -> String {
    let out = out
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("stl");
    let names_file = Path::new(out)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SOLIDCRAFT_OUT_EXTS.contains(&e.to_ascii_lowercase().as_str()));
    if names_file {
        return out.to_string();
    }
    let stem = Path::new(script_rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("part");
    format!("{}/{stem}.stl", out.trim_end_matches(['/', '\\']))
}

/// SolidCraft CLI adapter: `solidcraft-cli run <design.sc> --param k=v --out <dir>/<stem>.stl`.
/// `--param NAME=EXPR` overrides a design parameter for this run only (the file is untouched).
pub struct SolidCraftAdapter;

impl GeometrySource for SolidCraftAdapter {
    fn kind(&self) -> GeometrySourceKind {
        GeometrySourceKind::SolidCraft
    }

    fn tool_binary(&self) -> &'static str {
        "solidcraft-cli"
    }

    fn plan_command(
        &self,
        root: &Path,
        script_rel: &str,
        out_dir: Option<&str>,
        params: &BTreeMap<String, String>,
    ) -> PlannedCommand {
        let mut args = vec!["run".to_string(), script_rel.to_string()];
        for (k, v) in params {
            args.push("--param".to_string());
            args.push(format!("{k}={v}"));
        }
        args.push("--out".to_string());
        args.push(solidcraft_out_file(script_rel, out_dir));
        PlannedCommand {
            adapter: self.kind(),
            program: self.tool_binary().to_string(),
            args,
            cwd: root.to_string_lossy().replace('\\', "/"),
        }
    }
}

/// CADCraft CLI adapter for 2D DXF generation (`cadcraft-cli export <script> --out <dir>`).
pub struct CadCraftAdapter;

impl GeometrySource for CadCraftAdapter {
    fn kind(&self) -> GeometrySourceKind {
        GeometrySourceKind::CadCraft
    }

    fn tool_binary(&self) -> &'static str {
        "cadcraft-cli"
    }

    fn plan_command(
        &self,
        root: &Path,
        script_rel: &str,
        out_dir: Option<&str>,
        params: &BTreeMap<String, String>,
    ) -> PlannedCommand {
        let mut args = vec!["export".to_string(), script_rel.to_string()];
        for (k, v) in params {
            args.push("--param".to_string());
            args.push(format!("{k}={v}"));
        }
        if let Some(out) = out_dir.map(str::trim).filter(|s| !s.is_empty()) {
            args.push("--out".to_string());
            args.push(out.to_string());
        }
        PlannedCommand {
            adapter: self.kind(),
            program: self.tool_binary().to_string(),
            args,
            cwd: root.to_string_lossy().replace('\\', "/"),
        }
    }
}

fn adapter_for(kind: GeometrySourceKind) -> Box<dyn GeometrySource> {
    match kind {
        GeometrySourceKind::GeneratorScript => Box::new(GeneratorScriptAdapter),
        GeometrySourceKind::SolidCraft => Box::new(SolidCraftAdapter),
        GeometrySourceKind::CadCraft => Box::new(CadCraftAdapter),
        GeometrySourceKind::StencilCraft => Box::new(StencilCraftAdapter),
    }
}

/// Source-vs-output freshness status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceFreshness {
    /// No geometry source scripts were discovered in this folder.
    NoSources,
    /// Sources exist, but no generated STL/DXF/3MF/STEP outputs were found yet.
    NoOutputs,
    /// At least one geometry source file has a newer modification time than an output file.
    StaleSourceNewer,
    /// All discovered outputs are at least as new as every discovered source file.
    Fresh,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredSource {
    pub path: String,
    pub kind: GeometrySourceKind,
    pub tool_binary: String,
    pub tool_available: bool,
    pub sha256: String,
    pub mtime_secs: u64,
    pub planned: PlannedCommand,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdapterStatus {
    pub kind: GeometrySourceKind,
    pub binary: String,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeometrySourcesReport {
    pub root: String,
    pub sources: Vec<DiscoveredSource>,
    pub outputs_count: usize,
    pub newest_source_mtime: Option<u64>,
    pub oldest_output_mtime: Option<u64>,
    pub freshness: SourceFreshness,
    pub stale_reason: Option<String>,
    pub adapters: Vec<AdapterStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegenerateReport {
    pub executed: bool,
    pub dry_run: bool,
    pub ok: bool,
    pub planned: PlannedCommand,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub outputs_after: usize,
    pub note: String,
}

/// Look up an executable on `PATH` (respecting `PATHEXT` on Windows) without spawning a shell.
#[must_use]
pub fn find_on_path(binary: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string())
            .split(';')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
            .collect()
    } else {
        vec![String::new()]
    };
    for dir in std::env::split_paths(&path_var) {
        let direct = dir.join(binary);
        if direct.is_file() {
            return Some(direct);
        }
        if cfg!(windows) {
            for ext in &exts {
                let candidate = dir.join(format!("{binary}{ext}"));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

fn mtime_secs(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

pub(crate) fn is_output_ext(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "stl" | "dxf" | "3mf" | "step" | "stp" | "plt"
    )
}

/// Folders searched for generated outputs, relative to the project root.
pub(crate) const OUTPUT_DIRS: [&str; 6] = ["stl", "drawings", "dxf", "mesh", "plt", ""];

pub(crate) fn collect_files(
    root: &Path,
    rel_dirs: &[&str],
    matcher: &dyn Fn(&str) -> bool,
) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    for rel_dir in rel_dirs {
        let dir = if rel_dir.is_empty() {
            root.to_path_buf()
        } else {
            root.join(rel_dir)
        };
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !matcher(ext) {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            // Skip Python packaging / test helpers when scanning root
            if rel_dir.is_empty() && matches!(name, "setup.py" | "conftest.py") {
                continue;
            }
            let rel = if rel_dir.is_empty() {
                name.to_string()
            } else {
                format!("{rel_dir}/{name}")
            };
            found.push((rel, path));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// Scan a project/build directory for parametric geometry sources and generated outputs,
/// checking source-newer-than-output staleness.
pub fn scan_geometry_sources(root: &Path) -> Result<GeometrySourcesReport, String> {
    if !root.is_dir() {
        return Err(format!("not a directory: {}", root.display()));
    }
    let adapters_list: Vec<Box<dyn GeometrySource>> = vec![
        Box::new(GeneratorScriptAdapter),
        Box::new(SolidCraftAdapter),
        Box::new(CadCraftAdapter),
        Box::new(StencilCraftAdapter),
    ];
    let adapter_statuses: Vec<AdapterStatus> = adapters_list
        .iter()
        .map(|a| AdapterStatus {
            kind: a.kind(),
            binary: a.tool_binary().to_string(),
            available: a.probe_available(),
        })
        .collect();

    let source_files = collect_files(root, &["cad", "scripts", ""], &|ext| {
        GeometrySourceKind::from_extension(ext).is_some()
    });
    let output_files = collect_files(root, &OUTPUT_DIRS, &is_output_ext);

    let mut sources = Vec::new();
    let mut newest_source: Option<(String, u64)> = None;
    for (rel, abs) in source_files {
        let ext = abs.extension().and_then(|e| e.to_str()).unwrap_or("");
        let Some(kind) = GeometrySourceKind::from_extension(ext) else {
            continue;
        };
        let adapter = adapter_for(kind);
        let mt = mtime_secs(&abs);
        let hash = sha256_file(&abs).unwrap_or_default();
        if newest_source.as_ref().is_none_or(|(_, t)| mt > *t) {
            newest_source = Some((rel.clone(), mt));
        }
        let planned = adapter.plan_command(root, &rel, None, &BTreeMap::new());
        sources.push(DiscoveredSource {
            path: rel,
            kind,
            tool_binary: adapter.tool_binary().to_string(),
            tool_available: adapter.probe_available(),
            sha256: hash,
            mtime_secs: mt,
            planned,
        });
    }

    let mut oldest_output: Option<(String, u64)> = None;
    for (rel, abs) in &output_files {
        let mt = mtime_secs(abs);
        if oldest_output.as_ref().is_none_or(|(_, t)| mt < *t) {
            oldest_output = Some((rel.clone(), mt));
        }
    }

    let (freshness, stale_reason) = match (&newest_source, &oldest_output) {
        (None, _) => (SourceFreshness::NoSources, None),
        (Some(_), None) => (
            SourceFreshness::NoOutputs,
            Some("geometry sources exist but no generated STL/DXF outputs were found".to_string()),
        ),
        (Some((src_rel, src_mt)), Some((out_rel, out_mt))) if src_mt > out_mt => (
            SourceFreshness::StaleSourceNewer,
            Some(format!(
                "source {src_rel} (mtime {src_mt}) is newer than output {out_rel} (mtime {out_mt})"
            )),
        ),
        (Some(_), Some(_)) => (SourceFreshness::Fresh, None),
    };

    Ok(GeometrySourcesReport {
        root: root.to_string_lossy().replace('\\', "/"),
        sources,
        outputs_count: output_files.len(),
        newest_source_mtime: newest_source.map(|(_, t)| t),
        oldest_output_mtime: oldest_output.map(|(_, t)| t),
        freshness,
        stale_reason,
        adapters: adapter_statuses,
    })
}

/// Plan or execute regeneration of a geometry source script.
///
/// Dry-run by default (`confirm = false`). Refuses paths that escape `root`.
pub fn regenerate_geometry(
    root: &Path,
    script_rel: &str,
    params: &BTreeMap<String, String>,
    out_dir: Option<&str>,
    confirm: bool,
) -> Result<RegenerateReport, String> {
    if !root.is_dir() {
        return Err(format!("not a directory: {}", root.display()));
    }
    let rel = script_rel.trim();
    if rel.is_empty() || !is_confined(rel) {
        return Err(format!(
            "script path must stay inside project folder: {rel}"
        ));
    }
    if let Some(out) = out_dir.map(str::trim).filter(|s| !s.is_empty()) {
        if !is_confined(out) {
            return Err(format!("out_dir must stay inside project folder: {out}"));
        }
    }
    let abs = root.join(rel);
    if !abs.is_file() {
        return Err(format!("geometry source not found: {rel}"));
    }
    let ext = abs.extension().and_then(|e| e.to_str()).unwrap_or("");
    let kind = GeometrySourceKind::from_extension(ext)
        .ok_or_else(|| format!("unsupported geometry source extension: {ext}"))?;
    let adapter = adapter_for(kind);
    adapter.check(&abs, out_dir, params)?;
    let planned = adapter.plan_command(root, rel, out_dir, params);

    if !confirm {
        let outputs_now = collect_files(root, &OUTPUT_DIRS, &is_output_ext).len();
        return Ok(RegenerateReport {
            executed: false,
            dry_run: true,
            ok: true,
            planned,
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
            outputs_after: outputs_now,
            note: "Dry-run only. Re-run with confirm=true to execute regeneration.".to_string(),
        });
    }

    let program = adapter.locate().ok_or_else(|| {
        format!(
            "required tool '{}' is not installed or not on PATH",
            adapter.tool_binary()
        )
    })?;
    adapter.prepare(root, &planned)?;

    let output = ProcessCommand::new(&program)
        .args(&planned.args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("failed to launch {}: {e}", planned.program))?;

    let outputs_after = collect_files(root, &OUTPUT_DIRS, &is_output_ext).len();
    let code = output.status.code();
    let ok = output.status.success();
    let stdout: String = String::from_utf8_lossy(&output.stdout)
        .chars()
        .take(4000)
        .collect();
    let stderr: String = String::from_utf8_lossy(&output.stderr)
        .chars()
        .take(4000)
        .collect();
    let note = if ok {
        format!(
            "Regenerated via {} ({} output files present). Re-run build gates to verify.",
            planned.program, outputs_after
        )
    } else {
        let missing = if stderr.contains("ModuleNotFoundError") {
            " A Python package is missing: list what the script needs in a requirements.txt next to it, or in a '# /// script' block at its top."
        } else {
            ""
        };
        format!("Regeneration exited with status {code:?}. Inspect stderr.{missing}")
    };
    Ok(RegenerateReport {
        executed: true,
        dry_run: false,
        ok,
        planned,
        exit_code: code,
        stdout,
        stderr,
        outputs_after,
        note,
    })
}

/// `geometry.sources` JSON dispatch helper.
#[must_use]
pub fn sources_json(dir: &str) -> serde_json::Value {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return serde_json::json!({"error": "dir is required"});
    }
    match scan_geometry_sources(Path::new(trimmed)) {
        Ok(rep) => serde_json::to_value(&rep)
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Err(e) => serde_json::json!({"error": e}),
    }
}

/// `geometry.regenerate` JSON dispatch helper.
#[must_use]
pub fn regenerate_json(
    dir: &str,
    script: &str,
    params: &BTreeMap<String, String>,
    out_dir: &str,
    confirm: bool,
) -> serde_json::Value {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return serde_json::json!({"error": "dir is required"});
    }
    let out = (!out_dir.trim().is_empty()).then_some(out_dir.trim());
    match regenerate_geometry(Path::new(trimmed), script, params, out, confirm) {
        Ok(rep) => serde_json::to_value(&rep)
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Err(e) => serde_json::json!({"error": e}),
    }
}
