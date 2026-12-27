//! Is the finished thing within the `[limits]` of its `build.toml` (roadmap E15)?
//!
//! Only a measurement of the finished thing can pass a limit. Measurements are appended to
//! `journal/limits.jsonl` with the hashes of the parts at that moment, so a later change of a
//! part makes them stale. The part files alone can show that a limit cannot be kept, or that
//! it is at risk; they can never show that it is kept.

use crate::builds::{Build, Limits, Process, JOURNAL_DIR};
use crate::gates::{sha256_file, GateOutcome};
use crate::journal::append_line;
use crate::packs::{is_confined, Pack};
use crate::project::audit_stl_file;
use crate::{FilamentMaterial, MachineProfile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// File name of the measurement log inside the build's `journal/` folder.
pub const LIMITS_FILE: &str = "limits.jsonl";

/// What was measured on the finished thing. A value left out was not measured.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Measured {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_mm: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight_g: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runtime_h: Option<f64>,
    pub note: String,
}

impl Measured {
    fn values(&self) -> [Option<f64>; 5] {
        [
            self.length_mm,
            self.width_mm,
            self.height_mm,
            self.weight_g,
            self.runtime_h,
        ]
    }

    /// True when no value is given.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values().iter().all(Option::is_none)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LimitRecord {
    pub seq: u64,
    /// RFC 3339 UTC.
    pub at: String,
    pub measured: Measured,
    /// SHA-256 of every file of the build at that moment, by path.
    pub inputs: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LimitState {
    /// Measured, and kept.
    Pass,
    /// Measured and not kept, or a part alone is already too big.
    Fail,
    /// Not measured, and the parts point to a problem.
    AtRisk,
    /// Measured before a part changed.
    Stale,
    Unmeasured,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LimitRow {
    pub limit: &'static str,
    pub target: u32,
    pub unit: &'static str,
    pub measured: Option<f64>,
    pub state: LimitState,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LimitReport {
    /// Pass only when every limit is measured and kept, and the journal is undamaged.
    pub outcome: GateOutcome,
    pub limits: Vec<LimitRow>,
    pub measurements: usize,
    pub problems: Vec<String>,
}

const LENGTH: usize = 0;
const HEIGHT: usize = 2;
const WEIGHT: usize = 3;
const RUNTIME: usize = 4;

fn targets(l: &Limits) -> [(&'static str, Option<u32>, &'static str); 5] {
    [
        ("max_length_mm", l.max_length_mm, "mm"),
        ("max_width_mm", l.max_width_mm, "mm"),
        ("max_height_mm", l.max_height_mm, "mm"),
        ("max_weight_g", l.max_weight_g, "g"),
        ("runtime_h", l.runtime_h, "h"),
    ]
}

/// Hash of every assembly file and part source. An unreadable file has an empty hash.
fn hashes(root: &Path, build: &Build) -> BTreeMap<String, String> {
    let mut files: Vec<String> = Vec::new();
    for a in &build.assemblies {
        files.push(format!("assemblies/{}.toml", a.id));
        files.extend(a.parts.iter().filter_map(|p| p.source.clone()));
    }
    files
        .into_iter()
        .filter(|f| is_confined(f))
        .map(|f| {
            let hash = sha256_file(&root.join(&f)).unwrap_or_default();
            (f, hash)
        })
        .collect()
}

fn read_log(root: &Path) -> (Vec<LimitRecord>, Vec<String>) {
    let path = root.join(JOURNAL_DIR).join(LIMITS_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Vec::new(), Vec::new()),
        Err(e) => {
            return (
                Vec::new(),
                vec![format!("{JOURNAL_DIR}/{LIMITS_FILE}: {e}")],
            )
        }
    };
    let mut records = Vec::new();
    let mut problems = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str(line) {
            Ok(r) => records.push(r),
            Err(e) => problems.push(format!("{JOURNAL_DIR}/{LIMITS_FILE} line {} cannot be read, and no limit passes until it is repaired or removed: {e}", i + 1)),
        }
    }
    (records, problems)
}

/// What the part files say about each limit before anything is measured: a state and a reason.
#[derive(Default)]
struct Forecast {
    size: Option<(LimitState, String)>,
    weight: Option<String>,
}

fn forecast(root: &Path, build: &Build, limits: &Limits) -> Forecast {
    let mut out = Forecast::default();
    let mut box_mm = [
        limits.max_length_mm,
        limits.max_width_mm,
        limits.max_height_mm,
    ]
    .map(|v| v.map_or(f64::INFINITY, f64::from));
    box_mm.sort_by(f64::total_cmp);
    let diagonal = box_mm.iter().map(|v| v * v).sum::<f64>().sqrt();
    let mut printed_g = 0.0;
    let mut printed = 0_u32;
    for part in build.assemblies.iter().flat_map(|a| &a.parts) {
        let Some(source) = part.source.as_deref().filter(|s| {
            !part.optional && is_confined(s) && s.to_ascii_lowercase().ends_with(".stl")
        }) else {
            continue;
        };
        let material = FilamentMaterial::from_name(part.material.as_deref().unwrap_or(""));
        let Ok(audit) = audit_stl_file(
            &root.join(source),
            part.qty,
            &MachineProfile::default_printer(),
            material,
        ) else {
            continue; // geometry_ready reports unreadable files.
        };
        if part.process == Process::Print {
            printed_g += audit.est_mass_g_total;
            printed += part.qty;
        }
        let mut size = audit.size_mm;
        size.sort_by(f64::total_cmp);
        let dims = format!(
            "{source} is {:.1} x {:.1} x {:.1} mm",
            size[2], size[1], size[0]
        );
        // The file may hold the part tilted, so its shortest side proves nothing. Its longest
        // side is a real distance, and nothing longer than the diagonal fits.
        if size[2] > diagonal {
            out.size = Some((LimitState::Fail, format!("{dims}: too big in any position")));
            break;
        }
        if out.size.is_none() && size.iter().zip(&box_mm).any(|(s, b)| s > b) {
            out.size = Some((
                LimitState::AtRisk,
                format!("{dims}: does not fit inside the size limits the way it lies in the file, turned by quarter turns"),
            ));
        }
    }
    if let Some(max) = limits.max_weight_g.map(f64::from) {
        if printed_g > max {
            out.weight = Some(format!(
                "the {printed} printed parts alone are estimated at {printed_g:.0} g (55% fill)"
            ));
        }
    }
    out
}

/// Judge every limit of the build. `None` when it sets no limits.
#[must_use]
pub fn check_limits(pack: &Pack, build: &Build) -> Option<LimitReport> {
    if build.spec.limits.is_empty() {
        return None;
    }
    let root = pack.root();
    let (records, problems) = root.map(read_log).unwrap_or_default();
    let current = root.map(|r| hashes(r, build)).unwrap_or_default();
    let ahead = root
        .map(|r| forecast(r, build, &build.spec.limits))
        .unwrap_or_default();

    let mut rows = Vec::new();
    for (i, (limit, target, unit)) in targets(&build.spec.limits).into_iter().enumerate() {
        let Some(target) = target else { continue };
        let latest = records
            .iter()
            .rev()
            .find_map(|r| r.measured.values()[i].map(|v| (v, r)));
        let (mut state, mut detail) = match latest {
            None => (LimitState::Unmeasured, "not measured yet".to_string()),
            Some((value, rec)) => {
                let kept = if i == RUNTIME {
                    value >= f64::from(target)
                } else {
                    value <= f64::from(target)
                };
                let when = format!("measured {value} {unit} at {}", rec.at);
                if !same_parts(&rec.inputs, &current) {
                    (
                        LimitState::Stale,
                        format!("{when}, before the parts changed"),
                    )
                } else if kept {
                    (LimitState::Pass, when)
                } else {
                    (LimitState::Fail, when)
                }
            }
        };
        if matches!(state, LimitState::Unmeasured | LimitState::Stale) {
            if let Some((s, why)) = ahead
                .size
                .as_ref()
                .filter(|_| (LENGTH..=HEIGHT).contains(&i))
            {
                state = *s;
                detail = format!("{detail}; {why}");
            }
            if let Some(why) = ahead.weight.as_ref().filter(|_| i == WEIGHT) {
                state = LimitState::AtRisk;
                detail = format!("{detail}; {why}");
            }
        }
        rows.push(LimitRow {
            limit,
            target,
            unit,
            measured: latest.map(|(v, _)| v),
            state,
            detail,
        });
    }
    let outcome = if rows.iter().any(|r| r.state == LimitState::Fail) {
        GateOutcome::Fail
    } else if problems.is_empty() && rows.iter().all(|r| r.state == LimitState::Pass) {
        GateOutcome::Pass
    } else {
        GateOutcome::Inconclusive
    };
    Some(LimitReport {
        outcome,
        limits: rows,
        measurements: records.len(),
        problems,
    })
}

/// A file that could not be read never counts as unchanged.
fn same_parts(then: &BTreeMap<String, String>, now: &BTreeMap<String, String>) -> bool {
    then == now && now.values().all(|h| !h.is_empty())
}

/// Append one measurement of the finished thing to the journal.
pub fn record_measured(
    pack: &Pack,
    build: &Build,
    measured: Measured,
) -> Result<LimitRecord, String> {
    check_values(&measured)?;
    let root = pack
        .root()
        .ok_or("this build is not in a folder on disk, so it cannot keep a journal")?;
    let (records, _) = read_log(root);
    let record = LimitRecord {
        seq: records.iter().map(|r| r.seq).max().unwrap_or(0) + 1,
        at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        measured,
        inputs: hashes(root, build),
    };
    let line = serde_json::to_string(&record).map_err(|e| e.to_string())?;
    append_line(&root.join(JOURNAL_DIR).join(LIMITS_FILE), &line).map_err(|e| e.to_string())?;
    Ok(record)
}

fn check_values(m: &Measured) -> Result<(), String> {
    if m.is_empty() {
        return Err("no measured value given".to_string());
    }
    if m.values()
        .iter()
        .flatten()
        .any(|v| !v.is_finite() || *v <= 0.0)
    {
        return Err("measured values have to be greater than 0".to_string());
    }
    Ok(())
}

/// `build.limits`: judge the limits; with measured values, record them first (`confirm`).
#[must_use]
pub fn limits_json(dir: &str, id: &str, measured: &Measured, confirm: bool) -> serde_json::Value {
    crate::builds::with_build(dir, id, |pack, build| {
        let mut recorded = serde_json::Value::Null;
        if !measured.is_empty() {
            let done = if confirm {
                record_measured(pack, build, measured.clone()).map(|r| serde_json::json!(r.seq))
            } else {
                check_values(measured).map(|()| {
                    serde_json::json!("not written: run again with confirm to record the values")
                })
            };
            match done {
                Ok(v) => recorded = v,
                Err(e) => return serde_json::json!({"error": e}),
            }
        }
        serde_json::json!({
            "id": pack.manifest.id,
            "recorded": recorded,
            "report": check_limits(pack, build),
            "note": if build.spec.limits.is_empty() {
                "build.toml sets no [limits]"
            } else {
                "only a measurement of the finished thing can pass a limit"
            },
        })
    })
}
