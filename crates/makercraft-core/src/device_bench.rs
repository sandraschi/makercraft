//! Device test bench (roadmap E10 slice 1):
//! - Probe embedded build/flash toolchain (`cargo`, `elf2uf2-rs`, `picotool`, `probe-rs`).
//! - Confirm-gated Rust/Embassy firmware build wrapper (`build_firmware`).
//! - USB MIDI note-map verifier (e.g. OrganCraft 30-key pedalboard on channel 4, C2=36..F4=65)
//!   with append-only `journal/bring_up.jsonl` records backing `GateId::BringUp`.

use crate::builds::JOURNAL_DIR;
use crate::geometry_source::find_on_path;
use crate::packs::is_confined;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;

/// File name of the bring-up test log inside the build's `journal/` folder.
pub const BRING_UP_FILE: &str = "bring_up.jsonl";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolAvailability {
    pub binary: String,
    pub available: bool,
    pub path: Option<String>,
}

/// Probe embedded firmware/flash CLI tools without panicking.
#[must_use]
pub fn probe_device_bench_tools() -> Vec<ToolAvailability> {
    ["cargo", "rustup", "elf2uf2-rs", "picotool", "probe-rs"]
        .into_iter()
        .map(|bin| {
            let hit = find_on_path(bin);
            ToolAvailability {
                binary: bin.to_string(),
                available: hit.is_some(),
                path: hit.map(|p| p.to_string_lossy().replace('\\', "/")),
            }
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirmwareBuildReport {
    pub executed: bool,
    pub dry_run: bool,
    pub ok: bool,
    pub firmware_dir: String,
    pub package_name: Option<String>,
    pub target_hint: Option<String>,
    pub command: Vec<String>,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub note: String,
}

/// Plan (dry-run) or execute (`confirm = true`) a Cargo firmware build inside `root`.
pub fn build_firmware(
    root: &Path,
    fw_rel: &str,
    confirm: bool,
) -> Result<FirmwareBuildReport, String> {
    if !root.is_dir() {
        return Err(format!("not a directory: {}", root.display()));
    }
    let rel = if fw_rel.trim().is_empty() {
        "firmware"
    } else {
        fw_rel.trim()
    };
    if !is_confined(rel) {
        return Err(format!(
            "firmware path must stay inside project folder: {rel}"
        ));
    }
    let fw_dir = root.join(rel);
    let cargo_toml = fw_dir.join("Cargo.toml");
    if !cargo_toml.is_file() {
        return Err(format!("no Cargo.toml found in {rel}"));
    }

    let raw_toml = std::fs::read_to_string(&cargo_toml).map_err(|e| e.to_string())?;
    let package_name = raw_toml.lines().find_map(|line| {
        let trimmed = line.trim();
        trimmed
            .strip_prefix("name")
            .and_then(|rest| rest.trim_start().strip_prefix('='))
            .map(|v| v.trim().trim_matches('"').to_string())
    });

    let target_hint = std::fs::read_to_string(fw_dir.join(".cargo/config.toml"))
        .ok()
        .and_then(|cfg| {
            cfg.lines().find_map(|line| {
                let trimmed = line.trim();
                trimmed
                    .strip_prefix("target")
                    .and_then(|rest| rest.trim_start().strip_prefix('='))
                    .map(|v| v.trim().trim_matches('"').to_string())
            })
        });

    let command = vec![
        "cargo".to_string(),
        "build".to_string(),
        "--release".to_string(),
    ];

    if !confirm {
        return Ok(FirmwareBuildReport {
            executed: false,
            dry_run: true,
            ok: true,
            firmware_dir: rel.to_string(),
            package_name,
            target_hint,
            command,
            exit_code: None,
            stdout: String::new(),
            stderr: String::new(),
            note: "Dry-run only. Re-run with confirm=true to compile firmware.".to_string(),
        });
    }

    if find_on_path("cargo").is_none() {
        return Err("cargo not found on PATH".to_string());
    }

    let out = ProcessCommand::new("cargo")
        .args(["build", "--release"])
        .current_dir(&fw_dir)
        .output()
        .map_err(|e| format!("failed to launch cargo: {e}"))?;

    let ok = out.status.success();
    let code = out.status.code();
    let stdout: String = String::from_utf8_lossy(&out.stdout)
        .chars()
        .take(4000)
        .collect();
    let stderr: String = String::from_utf8_lossy(&out.stderr)
        .chars()
        .take(4000)
        .collect();
    let note = if ok {
        "Firmware build succeeded. Convert ELF to UF2 or flash via mcu_flash_uf2.".to_string()
    } else {
        format!("Firmware build failed (exit {code:?}). Inspect stderr.")
    };

    Ok(FirmwareBuildReport {
        executed: true,
        dry_run: false,
        ok,
        firmware_dir: rel.to_string(),
        package_name,
        target_hint,
        command,
        exit_code: code,
        stdout,
        stderr,
        note,
    })
}

/// One captured MIDI Note-On event (1-based MIDI channel 1..=16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiEvent {
    pub channel: u8,
    pub note: u8,
    pub velocity: u8,
}

/// Expected contiguous MIDI note range (e.g. OrganCraft pedalboard: ch 4, notes 36..=65).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiNoteMapPlan {
    pub channel: u8,
    pub start_note: u8,
    pub count: u8,
}

impl MidiNoteMapPlan {
    /// Standard 30-key organ pedalboard on MIDI channel 4 (C2 = 36 through F4 = 65).
    #[must_use]
    pub const fn pedalboard_30() -> Self {
        Self {
            channel: 4,
            start_note: 36,
            count: 30,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MidiNoteMapReport {
    pub channel: u8,
    pub expected_count: usize,
    pub hit_notes: Vec<u8>,
    pub missing_notes: Vec<u8>,
    pub wrong_channel_count: usize,
    pub out_of_range_notes: Vec<u8>,
    pub ok: bool,
    pub summary: String,
}

/// Verify captured MIDI Note-On events against `plan`.
#[must_use]
pub fn verify_midi_note_events(plan: &MidiNoteMapPlan, events: &[MidiEvent]) -> MidiNoteMapReport {
    let end_exclusive = u16::from(plan.start_note) + u16::from(plan.count);
    let mut hits = BTreeSet::new();
    let mut out_of_range = BTreeSet::new();
    let mut wrong_channel_count = 0usize;

    for ev in events {
        if ev.velocity == 0 {
            continue;
        }
        if ev.channel != plan.channel {
            wrong_channel_count += 1;
            continue;
        }
        let n = u16::from(ev.note);
        if n >= u16::from(plan.start_note) && n < end_exclusive {
            hits.insert(ev.note);
        } else {
            out_of_range.insert(ev.note);
        }
    }

    let mut missing = Vec::new();
    for offset in 0..plan.count {
        let note = plan.start_note.saturating_add(offset);
        if !hits.contains(&note) {
            missing.push(note);
        }
    }

    let ok = missing.is_empty() && wrong_channel_count == 0 && out_of_range.is_empty();
    let summary = if ok {
        format!(
            "All {} MIDI notes ({}..={}) verified on channel {}.",
            plan.count,
            plan.start_note,
            plan.start_note.saturating_add(plan.count.saturating_sub(1)),
            plan.channel
        )
    } else {
        format!(
            "{}/{} notes hit on ch {}; missing: {}, wrong_channel: {}, out_of_range: {}",
            hits.len(),
            plan.count,
            plan.channel,
            missing.len(),
            wrong_channel_count,
            out_of_range.len()
        )
    };

    MidiNoteMapReport {
        channel: plan.channel,
        expected_count: usize::from(plan.count),
        hit_notes: hits.into_iter().collect(),
        missing_notes: missing,
        wrong_channel_count,
        out_of_range_notes: out_of_range.into_iter().collect(),
        ok,
        summary,
    }
}

/// Append-only bring-up record stored in `<root>/journal/bring_up.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BringUpRecord {
    pub seq: u64,
    pub at: String,
    pub assembly: String,
    pub kind: String,
    pub ok: bool,
    pub detail: String,
}

fn bring_up_path(root: &Path) -> PathBuf {
    root.join(JOURNAL_DIR).join(BRING_UP_FILE)
}

/// Read all valid bring-up test records from `<root>/journal/bring_up.jsonl`.
pub fn read_bring_up_records(root: &Path) -> Result<Vec<BringUpRecord>, String> {
    let path = bring_up_path(root);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(rec) = serde_json::from_str::<BringUpRecord>(trimmed) {
            out.push(rec);
        }
    }
    Ok(out)
}

/// Run MIDI note-map verification and append a `BringUpRecord` to `<root>/journal/bring_up.jsonl`.
pub fn record_midi_bring_up(
    root: &Path,
    assembly: &str,
    plan: &MidiNoteMapPlan,
    events: &[MidiEvent],
) -> Result<(MidiNoteMapReport, BringUpRecord), String> {
    if !root.is_dir() {
        return Err(format!("not a directory: {}", root.display()));
    }
    if assembly.trim().is_empty() {
        return Err("assembly is required".to_string());
    }
    let report = verify_midi_note_events(plan, events);
    let existing = read_bring_up_records(root)?;
    let seq = existing.iter().map(|r| r.seq).max().unwrap_or(0) + 1;
    let rec = BringUpRecord {
        seq,
        at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        assembly: assembly.trim().to_string(),
        kind: "midi_note_map".to_string(),
        ok: report.ok,
        detail: report.summary.clone(),
    };
    let dir = root.join(JOURNAL_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut line = serde_json::to_string(&rec).map_err(|e| e.to_string())?;
    line.push('\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(bring_up_path(root))
        .map_err(|e| e.to_string())?;
    file.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    Ok((report, rec))
}

/// JSON dispatch helper for `device_bench.probe`.
#[must_use]
pub fn probe_json() -> serde_json::Value {
    serde_json::json!({ "tools": probe_device_bench_tools() })
}

/// JSON dispatch helper for `firmware.build`.
#[must_use]
pub fn firmware_build_json(dir: &str, firmware_dir: &str, confirm: bool) -> serde_json::Value {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return serde_json::json!({"error": "dir is required"});
    }
    match build_firmware(Path::new(trimmed), firmware_dir, confirm) {
        Ok(rep) => serde_json::to_value(&rep)
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Err(e) => serde_json::json!({"error": e}),
    }
}

/// JSON dispatch helper for `midi.verify`.
#[must_use]
pub fn midi_verify_json(
    dir: &str,
    assembly: &str,
    channel: u8,
    start_note: u8,
    count: u8,
    events: &[MidiEvent],
) -> serde_json::Value {
    let plan = MidiNoteMapPlan {
        channel,
        start_note,
        count,
    };
    let trimmed = dir.trim();
    if trimmed.is_empty() || assembly.trim().is_empty() {
        let rep = verify_midi_note_events(&plan, events);
        return serde_json::to_value(&rep)
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}));
    }
    match record_midi_bring_up(Path::new(trimmed), assembly, &plan, events) {
        Ok((report, record)) => serde_json::json!({
            "report": report,
            "record": record,
        }),
        Err(e) => serde_json::json!({"error": e}),
    }
}
