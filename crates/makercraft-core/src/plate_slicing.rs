//! From the parts of a project to one checked G-code file per build plate (roadmap E3).
//!
//! 1. Quantities come from the build manifest when the folder holds a build, else from the
//!    parts list (CSV), as in the project report.
//! 2. The parts are packed onto plates of the chosen printer and written as one STL per plate,
//!    already in place.
//! 3. PrusaSlicer slices each plate with the bed of that printer and `--dont-arrange`.
//! 4. Every G-code file goes through the safety check of the same printer.
//! 5. `plates/plates.json` records which part is on which plate, with the hashes of the parts
//!    and the G-code. The `sliced` gate reads it.

use crate::builds::{load_build, Process};
use crate::filament::FilamentMaterial;
use crate::gates::sha256_file;
use crate::geometry_source::collect_files;
use crate::packs::{is_confined, scan_project, PackKind};
use crate::project::{audit_stl_file, inspect_project, match_bom};
use crate::slicer::{pack_plates, parse_sliced_gcode_meta, prusa_exe, PlacedPart, PlateItem};
use crate::{find_profile, parse_stl, MachineProfile, MakerEngine, ProfileKind, StlMesh};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;

/// Where the record of the last run is kept, relative to the project.
pub const PLATES_FILE: &str = "plates/plates.json";

const DEFAULT_LAYER_MM: f64 = 0.2;
const DEFAULT_INFILL_PCT: u8 = 20;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlateParams {
    pub dir: String,
    /// Printer profile; empty means the default printer.
    pub profile: String,
    /// PrusaSlicer config (`.ini`) inside the project: nozzle, filament, start and end G-code.
    pub config: String,
    /// Left out: from the config, or 0.2 mm without one.
    pub layer_height_mm: Option<f64>,
    /// Left out: from the config, or 20 percent without one.
    pub infill_pct: Option<u8>,
    pub confirm: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlicedPlate {
    pub plate: usize,
    pub stl: String,
    pub gcode: String,
    /// Pieces of each part file on this plate.
    pub parts: BTreeMap<String, u32>,
    pub used_area_pct: f64,
    /// Filled in after slicing.
    pub gcode_sha256: String,
    pub hours: Option<f64>,
    /// `slicer` when the slicer wrote the time into the file, else `safety_check`, which
    /// ignores acceleration and is too short.
    pub hours_from: String,
    pub filament_g: Option<f64>,
    /// `slicer`, or `volume_as_pla` when the slicer had no density for its filament.
    #[serde(default)]
    pub filament_from: String,
    pub safe: Option<bool>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlatesReport {
    /// RFC 3339 UTC; empty for a dry run.
    pub at: String,
    pub executed: bool,
    /// Every part is on a plate and every G-code file passed the safety check.
    pub ok: bool,
    pub printer: String,
    pub root: String,
    pub quantities_from: String,
    pub commands: Vec<Vec<String>>,
    pub plates: Vec<SlicedPlate>,
    pub total_parts: u32,
    pub total_hours: Option<f64>,
    pub total_filament_g: Option<f64>,
    /// Parts that are on no plate, with the reason.
    pub left_out: Vec<String>,
    /// SHA-256 of every part file that is on a plate.
    pub sources: BTreeMap<String, String>,
    /// SHA-256 of every file this command wrote that is still there, also from earlier runs. Empty
    /// while the file is being written, so a run that was cut off can be repeated.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    pub notes: Vec<String>,
}

/// One part file and how many of it are wanted.
struct Wanted {
    rel: String,
    qty: u32,
}

/// Runs one slicer command in the project folder.
pub type Runner<'a> = &'a dyn Fn(&[String], &Path) -> Result<(), String>;

/// Plan or slice all plates with the installed PrusaSlicer.
pub fn slice_plates(p: &PlateParams) -> Result<PlatesReport, String> {
    let exe = prusa_exe();
    if p.confirm {
        let exe = exe?;
        return slice_plates_with(p, &exe, &run_slicer);
    }
    match exe {
        Ok(exe) => slice_plates_with(p, &exe, &run_slicer),
        Err(why) => slice_plates_with(p, "prusa-slicer-console", &run_slicer).map(|mut rep| {
            rep.notes.push(why);
            rep
        }),
    }
}

fn run_slicer(command: &[String], cwd: &Path) -> Result<(), String> {
    let (exe, args) = command.split_first().ok_or("empty command")?;
    let out = ProcessCommand::new(exe)
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|e| format!("failed to run {exe}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&out.stderr);
    let text: String = text.chars().take(1000).collect();
    Err(format!(
        "slicer exited with {:?}: {text}",
        out.status.code()
    ))
}

/// Same as [`slice_plates`] with the slicer named and run by the caller.
pub fn slice_plates_with(
    p: &PlateParams,
    exe: &str,
    run: Runner<'_>,
) -> Result<PlatesReport, String> {
    let dir = p.dir.trim();
    if dir.is_empty() || !Path::new(dir).is_dir() {
        return Err(format!("not a directory: {dir}"));
    }
    let printer = printer(&p.profile)?;
    let Parts {
        root,
        quantities_from,
        wanted,
        mut left_out,
        mut notes,
    } = wanted_parts(Path::new(dir), &p.profile)?;
    let config = p.config.trim();
    if !config.is_empty() && !(is_confined(config) && root.join(config).is_file()) {
        return Err(format!(
            "no slicer config '{config}' inside {}",
            root.display()
        ));
    }

    let pieces = wanted.iter().fold(0_u32, |n, w| n.saturating_add(w.qty));
    if pieces > MAX_PIECES {
        return Err(format!(
            "{pieces} pieces: more than {MAX_PIECES} in one run"
        ));
    }

    // Only closed meshes that fit the printer go on a plate.
    let mut meshes: BTreeMap<String, StlMesh> = BTreeMap::new();
    let mut items = Vec::new();
    for w in &wanted {
        let path = root.join(&w.rel);
        let audit = match audit_stl_file(&path, w.qty, &printer, FilamentMaterial::Pla) {
            Ok(a) => a,
            Err(e) => {
                left_out.push(format!("{}: {e}", w.rel));
                continue;
            }
        };
        if !audit.watertight {
            left_out.push(format!(
                "{}: not watertight ({})",
                w.rel,
                audit.topology.summary()
            ));
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", w.rel))?;
        let mesh = parse_stl(&w.rel, &bytes).map_err(|e| e.to_string())?;
        items.push(PlateItem {
            name: w.rel.clone(),
            qty: w.qty,
            dx_mm: f64::from(mesh.max[0] - mesh.min[0]),
            dy_mm: f64::from(mesh.max[1] - mesh.min[1]),
            dz_mm: f64::from(mesh.max[2] - mesh.min[2]),
        });
        meshes.insert(w.rel.clone(), mesh);
    }
    let plan = pack_plates(
        &items,
        if p.profile.trim().is_empty() {
            "printer"
        } else {
            &p.profile
        },
        8.0,
        5.0,
    );
    left_out.extend(plan.oversized.iter().cloned());
    if plan.plates.is_empty() {
        return Err(format!("nothing to slice: {}", left_out.join("; ")));
    }

    let mut plates = Vec::new();
    let mut commands = Vec::new();
    let mut sources = BTreeMap::new();
    for packed in &plan.plates {
        let mut parts: BTreeMap<String, u32> = BTreeMap::new();
        for part in &packed.parts {
            *parts.entry(part.name.clone()).or_default() += 1;
            if !sources.contains_key(&part.name) {
                let hash = sha256_file(&root.join(&part.name)).map_err(|e| e.to_string())?;
                sources.insert(part.name.clone(), hash);
            }
        }
        let stl = format!("plates/plate_{:02}.stl", packed.plate_index);
        let gcode = format!("gcode/plate_{:02}.gcode", packed.plate_index);
        commands.push(slicer_command(exe, p, &printer, &stl, &gcode));
        plates.push(SlicedPlate {
            plate: packed.plate_index,
            stl,
            gcode,
            parts,
            used_area_pct: packed.used_area_pct,
            gcode_sha256: String::new(),
            hours: None,
            hours_from: String::new(),
            filament_g: None,
            filament_from: String::new(),
            safe: None,
            errors: Vec::new(),
        });
    }

    let files = own_files(&root, &plates, &wanted)?;
    if config.is_empty() {
        notes.push(
            "No slicer config given: nozzle, filament, temperatures and start code are PrusaSlicer's defaults, only bed and height come from the machine profile. Give config=<file.ini> exported from your printer's setup.".to_string(),
        );
    }
    if !p.confirm {
        notes.push("Dry run: nothing was written. Run again with confirm to slice.".to_string());
    }
    let mut report = PlatesReport {
        at: if p.confirm {
            chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
        } else {
            String::new()
        },
        executed: p.confirm,
        ok: !p.confirm && left_out.is_empty(),
        printer: printer.name.clone(),
        root: root.to_string_lossy().replace('\\', "/"),
        quantities_from,
        total_parts: plates.iter().flat_map(|p| p.parts.values()).sum(),
        total_hours: None,
        total_filament_g: None,
        commands,
        plates,
        left_out,
        sources,
        files,
        notes,
    };
    if !p.confirm {
        return Ok(report);
    }
    std::fs::create_dir_all(root.join("plates")).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(root.join("gcode")).map_err(|e| e.to_string())?;
    set_unclear_aside(&root, &mut report)?;
    for (i, packed) in plan.plates.iter().enumerate() {
        let mut plate = report.plates[i].clone();
        // The record goes first: a run that is cut off leaves files that are known to be ours.
        for file in [&plate.stl, &plate.gcode] {
            report.files.insert(file.clone(), String::new());
        }
        save(&root, &report)?;
        let bytes = plate_stl(&packed.parts, &meshes)?;
        std::fs::write(root.join(&plate.stl), bytes).map_err(|e| format!("{}: {e}", plate.stl))?;
        let hash = sha256_file(&root.join(&plate.stl)).map_err(|e| e.to_string())?;
        report.files.insert(plate.stl.clone(), hash);
        // An old file must not be taken for the result of a run that wrote nothing.
        remove_if_there(&root.join(&plate.gcode))?;
        if let Err(e) =
            run(&report.commands[i], &root).and_then(|()| judge(&root, &mut plate, &printer))
        {
            plate.safe = Some(false);
            plate.errors.push(e);
        }
        if plate.gcode_sha256.is_empty() {
            // Half written by this run, so it is ours to take away.
            remove_if_there(&root.join(&plate.gcode))?;
            report.files.remove(&plate.gcode);
        } else {
            report
                .files
                .insert(plate.gcode.clone(), plate.gcode_sha256.clone());
        }
        report.plates[i] = plate;
        save(&root, &report)?;
    }
    remove_leftovers(&root, &mut report)?;
    if report
        .plates
        .iter()
        .any(|p| p.filament_from == "volume_as_pla")
    {
        report.notes.push("The slicer had no density for its filament, so the weight is its volume counted as PLA.".to_string());
    }

    let sum = |f: fn(&SlicedPlate) -> Option<f64>| {
        report
            .plates
            .iter()
            .map(f)
            .sum::<Option<f64>>()
            .map(|v| (v * 100.0).round() / 100.0)
    };
    (report.total_hours, report.total_filament_g) = (sum(|p| p.hours), sum(|p| p.filament_g));
    report.ok = report.left_out.is_empty() && report.plates.iter().all(|p| p.safe == Some(true));
    save(&root, &report)?;
    Ok(report)
}

fn save(root: &Path, report: &PlatesReport) -> Result<(), String> {
    let text = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
    // Written next to it and then renamed: a cut-off write must not cost the record.
    let new = root.join(format!("{PLATES_FILE}.tmp"));
    std::fs::write(&new, text + "\n")
        .and_then(|()| std::fs::rename(&new, root.join(PLATES_FILE)))
        .map_err(|e| format!("{PLATES_FILE}: {e}"))
}

/// A run that was cut off leaves files without a hash. They may be half written, or made by hand
/// since, so they are renamed and never written over.
fn set_unclear_aside(root: &Path, report: &mut PlatesReport) -> Result<(), String> {
    let stamp = chrono::Utc::now().format("%Y%m%d_%H%M%S_%3f");
    for (file, _) in report.files.clone().iter().filter(|(_, h)| h.is_empty()) {
        let aside = format!("{file}.{stamp}.kept");
        std::fs::rename(root.join(file), root.join(&aside)).map_err(|e| format!("{file}: {e}"))?;
        report.files.remove(file);
        report.notes.push(format!(
            "{file} was there from a run that was cut off, or made by hand since: kept as {aside}"
        ));
    }
    Ok(())
}

/// Take away plates of an earlier, larger run. One that was changed since stays, and stays in the
/// record, so it is neither overwritten nor taken for a part.
fn remove_leftovers(root: &Path, report: &mut PlatesReport) -> Result<(), String> {
    let current: BTreeSet<String> = report
        .plates
        .iter()
        .flat_map(|p| [p.stl.clone(), p.gcode.clone()])
        .collect();
    let (mut removed, mut kept) = (Vec::new(), Vec::new());
    for (file, hash) in report.files.clone() {
        if current.contains(&file) {
            continue;
        }
        let path = root.join(&file);
        if sha256_file(&path).ok().as_ref() == Some(&hash) {
            remove_if_there(&path)?;
            report.files.remove(&file);
            removed.push(file);
        } else {
            kept.push(file);
        }
    }
    if !removed.is_empty() {
        report.notes.push(format!(
            "removed, from an earlier run with more plates: {}",
            removed.join(", ")
        ));
    }
    if !kept.is_empty() {
        report.notes.push(format!(
            "from an earlier run and changed since, so left alone: {}",
            kept.join(", ")
        ));
    }
    Ok(())
}

/// The files on disk this command wrote, from the record. An error when it would have to write over
/// anything else: a part file, or a plate file that was changed or never was its own.
fn own_files(
    root: &Path,
    plates: &[SlicedPlate],
    wanted: &[Wanted],
) -> Result<BTreeMap<String, String>, String> {
    let mut ours = std::fs::read_to_string(root.join(PLATES_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<PlatesReport>(&text).ok())
        .map(|old| old.files)
        .unwrap_or_default();
    // The record is a file anyone can edit: only plate files count, nothing outside the project.
    ours.retain(|f, _| {
        let plate = f.starts_with("plates/plate_") || f.starts_with("gcode/plate_");
        plate && is_confined(f) && root.join(f).exists()
    });
    for w in wanted {
        ours.retain(|f, _| !w.rel.eq_ignore_ascii_case(f));
    }
    for out in plates.iter().flat_map(|p| [&p.stl, &p.gcode]) {
        if wanted.iter().any(|w| w.rel.eq_ignore_ascii_case(out)) {
            return Err(format!(
                "{out} is a part of this project and would be overwritten: rename it"
            ));
        }
        let path = root.join(out);
        if !path.exists() {
            continue;
        }
        let known = ours.get(out);
        if known.is_some_and(String::is_empty)
            || (known.is_some() && sha256_file(&path).ok().as_ref() == known)
        {
            continue;
        }
        return Err(format!(
            "{out} is there already and is not as this command wrote it: move it away first"
        ));
    }
    Ok(ours)
}

/// True for a G-code file of the plates in the record, or of the same name when the record
/// cannot be read. Such a file never stands for a single part.
pub(crate) fn is_plate_output(root: &Path, gcode: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(root.join(PLATES_FILE)) else {
        return false;
    };
    serde_json::from_str::<PlatesReport>(&text).map_or(gcode.contains("/plate_"), |rec| {
        rec.files.keys().any(|f| f.eq_ignore_ascii_case(gcode))
    })
}

fn remove_if_there(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

fn printer(name: &str) -> Result<MachineProfile, String> {
    let name = name.trim();
    let found =
        find_profile(if name.is_empty() { "printer" } else { name }).map_err(|e| e.to_string())?;
    if found.kind == ProfileKind::Printer {
        Ok(found)
    } else {
        Err(format!("{} is not a printer", found.name))
    }
}

struct Parts {
    root: PathBuf,
    quantities_from: String,
    wanted: Vec<Wanted>,
    left_out: Vec<String>,
    notes: Vec<String>,
}

/// Most pieces of one run; more is a typing error.
const MAX_PIECES: u32 = 10_000;

fn wanted_parts(dir: &Path, profile: &str) -> Result<Parts, String> {
    let scan = scan_project(dir);
    if let Some(p) = scan.problems.first() {
        return Err(format!("{}: {}", p.path, p.message));
    }
    let builds: Vec<_> = scan
        .packs
        .into_iter()
        .filter(|p| p.manifest.kind == PackKind::Build)
        .collect();
    let mut left_out = Vec::new();
    match builds.as_slice() {
        [] => {}
        [pack] => {
            let build = load_build(pack).map_err(|e| e.to_string())?;
            build.all_assemblies()?;
            let root = pack.root().unwrap_or(dir).to_path_buf();
            let mut qty: BTreeMap<String, u32> = BTreeMap::new();
            for part in build.assemblies.iter().flat_map(|a| &a.parts) {
                if part.process != Process::Print {
                    continue;
                }
                match part.source.as_deref() {
                    Some(s) if is_confined(s) && s.to_ascii_lowercase().ends_with(".stl") => {
                        let n = qty.entry(s.to_string()).or_default();
                        *n = n.saturating_add(part.qty);
                    }
                    Some(s) => left_out.push(format!("{}: {s} is not an STL file", part.name)),
                    None => left_out.push(format!("{}: no file to print yet", part.name)),
                }
            }
            let wanted = qty
                .into_iter()
                .map(|(rel, qty)| Wanted { rel, qty })
                .collect();
            return Ok(Parts {
                root,
                quantities_from: format!("build {}", pack.manifest.id),
                wanted,
                left_out,
                notes: Vec::new(),
            });
        }
        many => {
            let ids: Vec<&str> = many.iter().map(|p| p.manifest.id.as_str()).collect();
            return Err(format!(
                "several builds in this folder ({}): give the folder of one",
                ids.join(", ")
            ));
        }
    }
    let report = inspect_project(dir, profile, FilamentMaterial::Pla).map_err(|e| e.to_string())?;
    let mut wanted = Vec::new();
    let mut notes = Vec::new();
    // The project report drops files it cannot read; here they have to be named.
    for (rel, _) in collect_files(dir, &["stl", "fabrication/stl", ""], &|e| {
        e.eq_ignore_ascii_case("stl")
    }) {
        let audit = report
            .stl_audits
            .iter()
            .find(|a| Path::new(&a.path) == dir.join(&rel));
        match audit {
            Some(a) => {
                match match_bom(&a.file_name, &report.bom_items) {
                    Some(row) if row.qty_unclear => {
                        left_out.push(format!("{rel}: no clear quantity in the parts list"));
                        continue;
                    }
                    None if report.bom_csv_path.is_some() => {
                        notes.push(format!("{rel} is not in the parts list: one piece taken"));
                    }
                    _ => {}
                }
                wanted.push(Wanted { rel, qty: a.qty });
            }
            None => left_out.push(format!("{rel}: not a readable STL file")),
        }
    }
    for row in &report.bom_items {
        let kind = row.kind.trim().to_ascii_lowercase();
        let printed = matches!(kind.as_str(), "print" | "printed" | "3d" | "stl");
        let has_file = report.stl_audits.iter().any(|a| {
            match_bom(&a.file_name, &report.bom_items).is_some_and(|r| std::ptr::eq(r, row))
        });
        let names_file = row.part.trim().to_ascii_lowercase().ends_with(".stl");
        if (printed || names_file) && !has_file {
            left_out.push(format!(
                "{}: in the parts list, but no such STL file",
                row.part
            ));
        }
    }
    let from = report.bom_csv_path.map_or_else(
        || "one of each STL file".to_string(),
        |p| p.replace('\\', "/"),
    );
    Ok(Parts {
        root: dir.to_path_buf(),
        quantities_from: from,
        wanted,
        left_out,
        notes,
    })
}

/// Options as in the PrusaSlicer 2.9 manual page. Options after `--load` win over the file.
fn slicer_command(
    exe: &str,
    p: &PlateParams,
    printer: &MachineProfile,
    stl: &str,
    gcode: &str,
) -> Vec<String> {
    let (x, y) = (printer.bed_x_mm, printer.bed_y_mm);
    let mut out: Vec<String> = vec![exe.into(), "--export-gcode".into(), "--dont-arrange".into()];
    let mut add = |key: &str, value: String| out.extend([key.to_string(), value]);
    let config = p.config.trim();
    if !config.is_empty() {
        add("--load", config.to_string());
    }
    add("--bed-shape", format!("0x0,{x}x0,{x}x{y},0x{y}"));
    add("--max-print-height", printer.max_z_mm.to_string());
    let default = config.is_empty();
    if let Some(h) = p.layer_height_mm.or(default.then_some(DEFAULT_LAYER_MM)) {
        add("--layer-height", format!("{:.2}", h.clamp(0.05, 0.6)));
    }
    if let Some(i) = p.infill_pct.or(default.then_some(DEFAULT_INFILL_PCT)) {
        add("--fill-density", format!("{}%", i.min(100)));
    }
    add("--output", gcode.to_string());
    out.push(stl.to_string());
    out
}

/// All parts of one plate as one binary STL, moved and turned into place, standing on Z 0.
fn plate_stl(parts: &[PlacedPart], meshes: &BTreeMap<String, StlMesh>) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    let mut count = 0_u32;
    for part in parts {
        let mesh = meshes
            .get(&part.name)
            .ok_or_else(|| format!("{}: mesh missing", part.name))?;
        let depth = mesh.max[1] - mesh.min[1];
        let (px, py) = (part.x_mm as f32, part.y_mm as f32);
        for tri in &mesh.triangles {
            // A zero normal tells the reader to take it from the winding order, which stays right.
            body.extend([0_u8; 12]);
            for v in &tri.verts {
                let (x, y) = (v[0] - mesh.min[0], v[1] - mesh.min[1]);
                let (x, y) = if part.rotated_90 {
                    (depth - y, x)
                } else {
                    (x, y)
                };
                for c in [x + px, y + py, v[2] - mesh.min[2]] {
                    body.extend(c.to_le_bytes());
                }
            }
            body.extend([0_u8; 2]);
            count += 1;
        }
    }
    let mut out = vec![0_u8; 80];
    out.extend(count.to_le_bytes());
    out.extend(body);
    Ok(out)
}

/// Read the G-code the slicer wrote and check it against the printer.
fn judge(root: &Path, plate: &mut SlicedPlate, printer: &MachineProfile) -> Result<(), String> {
    let path = root.join(&plate.gcode);
    plate.gcode_sha256 = sha256_file(&path)
        .map_err(|e| format!("the slicer reported success but {}: {e}", plate.gcode))?;
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("the slicer reported success but {}: {e}", plate.gcode))?;
    let lint = MakerEngine::lint_gcode_with_profile(&text, printer).map_err(|e| e.to_string())?;
    if lint.segment_count == 0 {
        return Err(format!("{} holds no moves", plate.gcode));
    }
    let meta = parse_sliced_gcode_meta(&text);
    let (minutes, from) = match meta.estimated_minutes {
        Some(m) => (m, "slicer"),
        None => (lint.estimated_minutes, "safety_check"),
    };
    plate.hours = Some((minutes / 60.0 * 100.0).round() / 100.0);
    plate.hours_from = from.to_string();
    (plate.filament_g, plate.filament_from) = match (meta.filament_grams, meta.filament_cm3) {
        (Some(g), _) => (Some(g), "slicer".to_string()),
        (None, Some(cm3)) => {
            let g = cm3 * FilamentMaterial::Pla.density_g_cm3();
            (Some((g * 10.0).round() / 10.0), "volume_as_pla".to_string())
        }
        _ => (None, String::new()),
    };
    plate.safe = Some(lint.passes_safety && lint.errors.is_empty());
    plate.errors = lint.errors;
    Ok(())
}

/// The G-code files that hold all pieces of one part, from the record of the last run.
/// `Ok(None)` when there is no record or the part is not in it.
pub fn plates_for(root: &Path, source: &str, qty: u32) -> Result<Option<Vec<String>>, String> {
    let path = root.join(PLATES_FILE);
    if !path.is_file() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{PLATES_FILE}: {e}"))?;
    let rec: PlatesReport =
        serde_json::from_str(&text).map_err(|e| format!("{PLATES_FILE}: {e}"))?;
    let Some(hash) = rec.sources.get(source) else {
        return Ok(None);
    };
    if sha256_file(&root.join(source)).ok().as_ref() != Some(hash) {
        return Err(format!("{source} has changed since the plates were sliced"));
    }
    let mut files = Vec::new();
    let mut have = 0;
    for plate in &rec.plates {
        let Some(n) = plate.parts.get(source) else {
            continue;
        };
        if !is_confined(&plate.gcode)
            || sha256_file(&root.join(&plate.gcode)).ok().as_ref() != Some(&plate.gcode_sha256)
        {
            return Err(format!(
                "{} is missing or not the file that was checked",
                plate.gcode
            ));
        }
        have += n;
        files.push(plate.gcode.clone());
    }
    if have < qty {
        return Err(format!(
            "{source}: {have} of {qty} pieces are on the plates"
        ));
    }
    Ok(Some(files))
}

/// `slicer.plates` JSON dispatch helper.
#[must_use]
pub fn plates_json(p: &PlateParams) -> serde_json::Value {
    match slice_plates(p) {
        Ok(rep) => serde_json::to_value(&rep)
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Err(e) => serde_json::json!({"error": e}),
    }
}
