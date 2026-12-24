//! Agentic workflows (roadmap E16 slice 1):
//! Named, inspectable multi-step MCP procedures with explicit dry-run plans,
//! stop conditions, and non-bypassable confirm checkpoints for actuation steps.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStep {
    pub step: usize,
    pub tool: String,
    pub description: String,
    pub requires_confirm: bool,
    pub stop_on_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowDef {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub steps: Vec<WorkflowStep>,
}

/// Built-in inspectable workflows per roadmap §14.6.
#[must_use]
pub fn builtin_workflows() -> Vec<WorkflowDef> {
    vec![
        WorkflowDef {
            id: "geometry_to_checked_plates".to_string(),
            title: "Geometry to Checked Plates".to_string(),
            summary: "Check CAD source freshness, audit geometry and printability gates, pack build plates, and plan/execute slicing."
                .to_string(),
            steps: vec![
                WorkflowStep {
                    step: 1,
                    tool: "geometry_sources".to_string(),
                    description: "Check CAD scripts and source-newer-than-output staleness.".to_string(),
                    requires_confirm: false,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 2,
                    tool: "gate_run".to_string(),
                    description: "Run geometry_ready gate on target assembly.".to_string(),
                    requires_confirm: false,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 3,
                    tool: "gate_run".to_string(),
                    description: "Run printable gate against target printer bed profile.".to_string(),
                    requires_confirm: false,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 4,
                    tool: "slicer_pack".to_string(),
                    description: "Pack all printed STLs onto build plates.".to_string(),
                    requires_confirm: false,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 5,
                    tool: "slicer_slice".to_string(),
                    description: "Invoke PrusaSlicer/OrcaSlicer CLI and safety-lint output G-code (confirm-gated)."
                        .to_string(),
                    requires_confirm: true,
                    stop_on_error: true,
                },
            ],
        },
        WorkflowDef {
            id: "fit_test_first_article".to_string(),
            title: "First-Article Fit Test (One Before Many)".to_string(),
            summary: "Print and measure one coupon/spacer, compute XY hole-shrink compensation, and unlock the fits gate before batch printing."
                .to_string(),
            steps: vec![
                WorkflowStep {
                    step: 1,
                    tool: "gate_run".to_string(),
                    description: "Verify printable gate passes on target printer.".to_string(),
                    requires_confirm: false,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 2,
                    tool: "metrology_record".to_string(),
                    description: "Record measured-vs-nominal caliper reading in journal/metrology.jsonl (confirm-gated write)."
                        .to_string(),
                    requires_confirm: true,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 3,
                    tool: "metrology_report".to_string(),
                    description: "Compute per-printer XY hole-shrink compensation hints.".to_string(),
                    requires_confirm: false,
                    stop_on_error: false,
                },
                WorkflowStep {
                    step: 4,
                    tool: "gate_run".to_string(),
                    description: "Run fits gate to verify one-before-many clearance.".to_string(),
                    requires_confirm: false,
                    stop_on_error: true,
                },
            ],
        },
        WorkflowDef {
            id: "prepare_makerspace_day".to_string(),
            title: "Prepare a Makerspace Day".to_string(),
            summary: "Route parts to local city spaces, list required briefings, run laser safety preflight, pack USB transfer folder, and render Build Book."
                .to_string(),
            steps: vec![
                WorkflowStep {
                    step: 1,
                    tool: "build_plan".to_string(),
                    description: "Route build parts across Home Bench and city pack makerspaces; list required briefings."
                        .to_string(),
                    requires_confirm: false,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 2,
                    tool: "laser_preflight".to_string(),
                    description: "Validate laser material safety (refusing PVC/ABS/PC/FR4) and emit job card."
                        .to_string(),
                    requires_confirm: false,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 3,
                    tool: "makerspace_pack".to_string(),
                    description: "Assemble portable USB-stick folder with DXFs, STLs, and checklist (confirm-gated write)."
                        .to_string(),
                    requires_confirm: true,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 4,
                    tool: "build_book".to_string(),
                    description: "Generate Markdown Build Book for the visit.".to_string(),
                    requires_confirm: false,
                    stop_on_error: false,
                },
            ],
        },
        WorkflowDef {
            id: "board_bring_up".to_string(),
            title: "Board & Firmware Bring-Up".to_string(),
            summary: "Probe embedded toolchain, build firmware, detect RP2040 BOOTSEL drive, flash UF2, verify MIDI note map, and pass bring_up gate."
                .to_string(),
            steps: vec![
                WorkflowStep {
                    step: 1,
                    tool: "device_bench_probe".to_string(),
                    description: "Probe cargo, rustup, elf2uf2-rs, picotool, and probe-rs.".to_string(),
                    requires_confirm: false,
                    stop_on_error: false,
                },
                WorkflowStep {
                    step: 2,
                    tool: "firmware_build".to_string(),
                    description: "Compile release firmware (confirm-gated).".to_string(),
                    requires_confirm: true,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 3,
                    tool: "mcu_probe".to_string(),
                    description: "Detect serial ports and RP2040 BOOTSEL UF2 drive.".to_string(),
                    requires_confirm: false,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 4,
                    tool: "mcu_flash_uf2".to_string(),
                    description: "Copy UF2 image to verified INFO_UF2.TXT volume (confirm-gated)."
                        .to_string(),
                    requires_confirm: true,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 5,
                    tool: "midi_verify".to_string(),
                    description: "Verify captured MIDI Note-On map and write journal/bring_up.jsonl."
                        .to_string(),
                    requires_confirm: false,
                    stop_on_error: true,
                },
                WorkflowStep {
                    step: 6,
                    tool: "gate_run".to_string(),
                    description: "Run bring_up gate on firmware/controller assembly.".to_string(),
                    requires_confirm: false,
                    stop_on_error: true,
                },
            ],
        },
    ]
}

/// The built-in workflows, then the ones `workflow` packs bring (built-in packs, the user's
/// pack folder, the project in `dir`). A pack cannot replace a built-in workflow: an id that
/// is already taken is left out. Returns each workflow with where it came from.
#[must_use]
pub fn all_workflows(dir: &str) -> Vec<(WorkflowDef, String)> {
    let mut out: Vec<(WorkflowDef, String)> = builtin_workflows()
        .into_iter()
        .map(|w| (w, "builtin".to_string()))
        .collect();
    let t = dir.trim();
    let project = (!t.is_empty()).then(|| std::path::Path::new(t));
    let (registry, _) = crate::packs::load_layers(project);
    for pack in registry.by_kind(crate::packs::PackKind::Workflow) {
        let parsed = crate::packs::read_pack_file(pack, crate::catalog_kinds::WORKFLOW_FILE)
            .map_err(|e| e.to_string())
            .and_then(|text| crate::catalog_kinds::parse_workflow(&text));
        if let Ok(wf) = parsed {
            if !out.iter().any(|(w, _)| w.id == wf.id) {
                out.push((wf, format!("pack workflow:{}", pack.manifest.id)));
            }
        }
    }
    out
}

/// JSON dispatch helper for `workflows.list`.
#[must_use]
pub fn list_json() -> serde_json::Value {
    let items: Vec<serde_json::Value> = all_workflows("")
        .into_iter()
        .map(|(w, source)| {
            let confirm_steps = w.steps.iter().filter(|s| s.requires_confirm).count();
            serde_json::json!({
                "id": w.id,
                "title": w.title,
                "summary": w.summary,
                "step_count": w.steps.len(),
                "confirm_checkpoints": confirm_steps,
                "source": source,
            })
        })
        .collect();
    serde_json::json!({ "workflows": items })
}

/// JSON dispatch helper for `workflow.plan` (always dry-run; never pre-approves confirm gates).
#[must_use]
pub fn plan_json(id: &str, dir: &str) -> serde_json::Value {
    let wanted = id.trim();
    let all = all_workflows(dir);
    let Some(wf) = all
        .iter()
        .find(|(w, _)| w.id == wanted)
        .map(|(w, _)| w.clone())
    else {
        let ids: Vec<String> = all.into_iter().map(|(w, _)| w.id).collect();
        return serde_json::json!({
            "error": format!("unknown workflow: {wanted}"),
            "available": ids,
        });
    };
    let confirm_steps: Vec<usize> = wf
        .steps
        .iter()
        .filter(|s| s.requires_confirm)
        .map(|s| s.step)
        .collect();
    serde_json::json!({
        "dry_run": true,
        "target_dir": dir.trim(),
        "workflow": wf,
        "confirm_checkpoints": confirm_steps,
        "safety_note": "Workflows cannot pre-approve confirm-gated actuation steps; execute each confirm step explicitly.",
    })
}
