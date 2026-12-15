//! Build Book generator (roadmap E11): renders a reproducible Markdown build guide
//! directly from a build pack's manifest, live gate report, 3D print plate plan,
//! recorded first-article metrology, and device bring-up records.

use crate::builds::{with_build, Build, Process};
use crate::device_bench::read_bring_up_records;
use crate::gates::gate_report;
use crate::metrology::{compensation_hints, read_measurements};
use crate::packs::{is_confined, Pack};
use crate::slicer::pack_project_plates;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildBookReport {
    pub id: String,
    pub title: String,
    pub status: String,
    pub assembly_count: usize,
    pub total_pieces: u64,
    pub markdown: String,
    pub written_path: Option<String>,
}

/// Generate a complete Markdown build guide from `pack` and `build` state.
pub fn generate_build_book(
    pack: &Pack,
    build: &Build,
    printer_profile: &str,
) -> Result<BuildBookReport, String> {
    let mut md = String::new();
    let _ = writeln!(md, "# {} - Build Book", pack.manifest.title);
    let _ = writeln!(md);
    let _ = writeln!(
        md,
        "- **Build ID:** `{}` (v{})",
        pack.manifest.id, pack.manifest.version
    );
    let _ = writeln!(md, "- **Status:** `{}`", build.spec.status.as_str());
    if !build.spec.summary.trim().is_empty() {
        let _ = writeln!(md, "- **Summary:** {}", build.spec.summary.trim());
    }
    let _ = writeln!(
        md,
        "- **Assemblies:** {} | **Total pieces:** {}",
        build.assemblies.len(),
        build.pieces()
    );
    let _ = writeln!(md);

    // 1. Totals per process
    let _ = writeln!(md, "## 1. Process Totals");
    let _ = writeln!(md);
    let _ = writeln!(md, "| Process | Lines | Pieces |");
    let _ = writeln!(md, "|---|---:|---:|");
    for tot in build.totals() {
        let _ = writeln!(
            md,
            "| `{}` | {} | {} |",
            tot.process.as_str(),
            tot.lines,
            tot.pieces
        );
    }
    let _ = writeln!(md);

    // 2. Gate status matrix
    let _ = writeln!(md, "## 2. Build Gates");
    let _ = writeln!(md);
    match gate_report(pack, build) {
        Ok(report) => {
            let _ = writeln!(md, "| Assembly | Gates |");
            let _ = writeln!(md, "|---|---|");
            for asm in &report.assemblies {
                let summary: Vec<String> = asm
                    .gates
                    .iter()
                    .map(|g| format!("`{}`: {:?}", g.gate.as_str(), g.state))
                    .collect();
                let _ = writeln!(
                    md,
                    "| **{}** (`{}`) | {} |",
                    asm.title,
                    asm.id,
                    summary.join(", ")
                );
            }
        }
        Err(e) => {
            let _ = writeln!(md, "_Gate report unavailable: {e}_");
        }
    }
    let _ = writeln!(md);

    // 3. Assemblies & BOM
    let _ = writeln!(md, "## 3. Assemblies & Bill of Materials");
    let _ = writeln!(md);
    for asm in &build.assemblies {
        let _ = writeln!(md, "### {} (`{}`)", asm.title, asm.id);
        if !asm.summary.trim().is_empty() {
            let _ = writeln!(md);
            let _ = writeln!(md, "{}", asm.summary.trim());
        }
        let _ = writeln!(md);
        let _ = writeln!(
            md,
            "| Part | Qty | Process | Material | Size | Source | Notes |"
        );
        let _ = writeln!(md, "|---|---:|---|---|---|---|---|");
        for p in &asm.parts {
            let _ = writeln!(
                md,
                "| {} | {} | `{}` | {} | {} | {} | {} |",
                p.name,
                p.qty,
                p.process.as_str(),
                p.material.as_deref().unwrap_or("-"),
                p.size.as_deref().unwrap_or("-"),
                p.source.as_deref().unwrap_or("-"),
                p.note.as_deref().unwrap_or("-"),
            );
        }
        let _ = writeln!(md);
    }

    // 4. 3D Print Plate Plan (if on disk and has printed parts)
    let has_prints = build
        .assemblies
        .iter()
        .any(|a| a.parts.iter().any(|p| p.process == Process::Print));
    if has_prints {
        if let Some(root) = pack.root() {
            let plan = pack_project_plates(&root.to_string_lossy(), printer_profile);
            if let Some(plate_count) = plan["plate_count"].as_u64() {
                let _ = writeln!(md, "## 4. 3D Print Plate Plan");
                let _ = writeln!(md);
                let prof = plan["printer_profile"].as_str().unwrap_or(printer_profile);
                let total_parts = plan["total_parts"].as_u64().unwrap_or(0);
                let _ = writeln!(
                    md,
                    "- **Printer profile:** {prof}\n- **Packed parts:** {total_parts} across **{plate_count} plate(s)**"
                );
                if let Some(plates) = plan["plates"].as_array() {
                    let _ = writeln!(md);
                    let _ = writeln!(md, "| Plate | Parts | Bed Area Used |");
                    let _ = writeln!(md, "|---:|---:|---:|");
                    for pl in plates {
                        let idx = pl["plate_index"].as_u64().unwrap_or(0);
                        let cnt = pl["part_count"].as_u64().unwrap_or(0);
                        let pct = pl["used_area_pct"].as_f64().unwrap_or(0.0);
                        let _ = writeln!(md, "| {idx} | {cnt} | {pct:.1}% |");
                    }
                }
                let _ = writeln!(md);
            }
        }
    }

    // 5. Metrology & Bring-up records
    if let Some(root) = pack.root() {
        let metro = read_measurements(root).unwrap_or_default();
        let _ = writeln!(md, "## 5. First-Article Metrology & Bring-Up");
        let _ = writeln!(md);
        if metro.is_empty() {
            let _ = writeln!(
                md,
                "- No metrology measurements recorded in `journal/metrology.jsonl` yet."
            );
        } else {
            let _ = writeln!(md, "- **Metrology records:** {}", metro.len());
            for hint in compensation_hints(&metro) {
                let _ = writeln!(md, "  - Compensation hint: {}", hint.advice);
            }
        }
        let bringup = read_bring_up_records(root).unwrap_or_default();
        if bringup.is_empty() {
            let _ = writeln!(
                md,
                "- No device bring-up tests recorded in `journal/bring_up.jsonl` yet."
            );
        } else {
            for rec in &bringup {
                let tag = if rec.ok { "PASS" } else { "FAIL" };
                let _ = writeln!(
                    md,
                    "- Bring-up #{}: `{}` ({}) -> **{}** ({})",
                    rec.seq, rec.assembly, rec.kind, tag, rec.detail
                );
            }
        }
        let _ = writeln!(md);
    }

    Ok(BuildBookReport {
        id: pack.manifest.id.clone(),
        title: pack.manifest.title.clone(),
        status: build.spec.status.as_str().to_string(),
        assembly_count: build.assemblies.len(),
        total_pieces: build.pieces(),
        markdown: md,
        written_path: None,
    })
}

/// `build.book`: generate Markdown build book; optionally write to `out_rel` when `confirm = true`.
#[must_use]
pub fn book_json(
    dir: &str,
    id: &str,
    printer_profile: &str,
    out_rel: &str,
    confirm: bool,
) -> serde_json::Value {
    with_build(dir, id, |pack, build| {
        let mut rep = match generate_build_book(pack, build, printer_profile) {
            Ok(r) => r,
            Err(e) => return serde_json::json!({"error": e}),
        };
        if confirm {
            let Some(root) = pack.root() else {
                return serde_json::json!({"error": "build pack is not on disk; cannot write BUILD_BOOK.md"});
            };
            let rel = if out_rel.trim().is_empty() {
                "BUILD_BOOK.md"
            } else {
                out_rel.trim()
            };
            if !is_confined(rel) {
                return serde_json::json!({"error": format!("output path must stay inside build folder: {rel}")});
            }
            let target = root.join(rel);
            if let Err(e) = std::fs::write(&target, &rep.markdown) {
                return serde_json::json!({"error": format!("failed to write {rel}: {e}")});
            }
            rep.written_path = Some(target.to_string_lossy().replace('\\', "/"));
        }
        serde_json::to_value(&rep).unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
    })
}
