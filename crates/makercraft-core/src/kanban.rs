//! Build-driven Kanban (roadmap E15 slice 1):
//! Derives Kanban cards directly from a build pack's assemblies and live gate states.
//! Enforces §14.4: a card CANNOT sit in `done` while any of its gates is `stale` or `fail`.

use crate::builds::{with_build, Build};
use crate::gates::{gate_report, GateState};
use crate::packs::Pack;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KanbanColumn {
    Backlog,
    InProgress,
    BlockedOrStale,
    Done,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KanbanCard {
    pub assembly_id: String,
    pub title: String,
    pub column: KanbanColumn,
    pub locked_by_gate: bool,
    pub part_lines: usize,
    pub total_pieces: u64,
    pub passing_gates: usize,
    pub total_gates: usize,
    pub next_action: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildKanbanBoard {
    pub build_id: String,
    pub title: String,
    pub status: String,
    pub backlog: Vec<KanbanCard>,
    pub in_progress: Vec<KanbanCard>,
    pub blocked_or_stale: Vec<KanbanCard>,
    pub done: Vec<KanbanCard>,
}

/// Derive a gate-locked Kanban board from `pack` and `build`.
pub fn derive_build_kanban(pack: &Pack, build: &Build) -> Result<BuildKanbanBoard, String> {
    let report = gate_report(pack, build).map_err(|e| e.to_string())?;
    let mut backlog = Vec::new();
    let mut in_progress = Vec::new();
    let mut blocked_or_stale = Vec::new();
    let mut done = Vec::new();

    for (asm, asm_gates) in build.assemblies.iter().zip(report.assemblies.iter()) {
        let total_gates = asm_gates.gates.len();
        let passing_gates = asm_gates
            .gates
            .iter()
            .filter(|g| g.state == GateState::Pass)
            .count();
        let first_bad = asm_gates
            .gates
            .iter()
            .find(|g| matches!(g.state, GateState::Fail | GateState::Stale));
        let first_unrun = asm_gates
            .gates
            .iter()
            .find(|g| matches!(g.state, GateState::Unrun | GateState::Inconclusive));

        let (column, next_action) = if let Some(bad) = first_bad {
            let verb = if bad.state == GateState::Stale {
                "Re-run stale"
            } else {
                "Fix failing"
            };
            (
                KanbanColumn::BlockedOrStale,
                format!("{verb} gate `{}`", bad.gate.as_str()),
            )
        } else if total_gates > 0 && passing_gates == total_gates {
            (KanbanColumn::Done, "All gates passing".to_string())
        } else if passing_gates > 0 {
            let next = first_unrun
                .map(|g| format!("Run next gate `{}`", g.gate.as_str()))
                .unwrap_or_else(|| "Continue assembly".to_string());
            (KanbanColumn::InProgress, next)
        } else {
            let next = first_unrun
                .map(|g| format!("Start with gate `{}`", g.gate.as_str()))
                .unwrap_or_else(|| "Inspect assembly".to_string());
            (KanbanColumn::Backlog, next)
        };

        let card = KanbanCard {
            assembly_id: asm.id.clone(),
            title: asm.title.clone(),
            column,
            locked_by_gate: true,
            part_lines: asm.parts.len(),
            total_pieces: asm.parts.iter().map(|p| u64::from(p.qty)).sum(),
            passing_gates,
            total_gates,
            next_action,
        };

        match column {
            KanbanColumn::Backlog => backlog.push(card),
            KanbanColumn::InProgress => in_progress.push(card),
            KanbanColumn::BlockedOrStale => blocked_or_stale.push(card),
            KanbanColumn::Done => done.push(card),
        }
    }

    Ok(BuildKanbanBoard {
        build_id: pack.manifest.id.clone(),
        title: pack.manifest.title.clone(),
        status: build.spec.status.as_str().to_string(),
        backlog,
        in_progress,
        blocked_or_stale,
        done,
    })
}

/// JSON dispatch helper for `build.kanban`.
#[must_use]
pub fn kanban_json(dir: &str, id: &str) -> serde_json::Value {
    with_build(dir, id, |pack, build| {
        match derive_build_kanban(pack, build) {
            Ok(board) => serde_json::to_value(&board)
                .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
            Err(e) => serde_json::json!({"error": e}),
        }
    })
}
