//! Capability planner on city packs (roadmap E9 slice 1):
//! Reads a build manifest plus any loaded `PackKind::City` pack (built-in Vienna or any
//! user/project city pack with zero Rust changes) and routes every part to Home Bench,
//! a local Makerspace, or Supplier/Buy, listing required briefings and files to bring.

use crate::bench::GearTier;
use crate::builds::{load_build, Build, Process};
use crate::packs::{load_layers, parse_facts, read_pack_file, Pack, PackKind};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpaceCapability {
    pub space_id: String,
    pub title: String,
    pub address: Option<String>,
    pub processes: Vec<Process>,
    pub briefings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartRoute {
    pub assembly: String,
    pub part: String,
    pub qty: u32,
    pub process: Process,
    pub location: String,
    pub source: Option<String>,
    pub briefing_needed: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityPlan {
    pub build_id: String,
    pub city_id: Option<String>,
    pub gear_tier: String,
    pub spaces_loaded: Vec<SpaceCapability>,
    pub routes: Vec<PartRoute>,
    pub briefings_to_book: Vec<String>,
    pub files_for_makerspace_usb: Vec<String>,
    pub unresolved_parts: Vec<String>,
}

/// Extract makerspace capabilities and briefing notes from a `PackKind::City` pack's `spaces/*.toml`.
#[must_use]
pub fn extract_city_spaces(city: &Pack) -> Vec<SpaceCapability> {
    let mut spaces = Vec::new();
    for rel in city.files() {
        if !rel.starts_with("spaces/") || !rel.ends_with(".toml") {
            continue;
        }
        let Ok(raw) = read_pack_file(city, &rel) else {
            continue;
        };
        let Ok(facts) = parse_facts(&raw) else {
            continue;
        };
        let space_id = rel
            .trim_start_matches("spaces/")
            .trim_end_matches(".toml")
            .to_string();
        let title = raw
            .lines()
            .find_map(|l| {
                l.trim()
                    .strip_prefix("title")
                    .and_then(|r| r.trim_start().strip_prefix('='))
                    .map(|v| v.trim().trim_matches('"').to_string())
            })
            .unwrap_or_else(|| space_id.clone());
        let mut procs = BTreeSet::new();
        let mut briefings = Vec::new();
        let mut address = None;

        for fact in &facts {
            let k = fact.key.to_ascii_lowercase();
            let v = fact.value.to_ascii_lowercase();
            if k == "address" {
                address = Some(fact.value.clone());
            }
            if k.contains("fdm")
                || k.contains("printer")
                || v.contains("prusa")
                || v.contains("3d print")
            {
                procs.insert(Process::Print);
            }
            if k.contains("laser") || v.contains("laser") {
                procs.insert(Process::Laser);
            }
            if k.contains("cnc") || k.contains("mill") || v.contains("cnc") {
                procs.insert(Process::Mill);
            }
            if k.contains("wood")
                || k.contains("saw")
                || v.contains("wood workshop")
                || v.contains("table saw")
            {
                procs.insert(Process::Saw);
            }
            if k.contains("lathe") || k.contains("turn") || v.contains("lathe") {
                procs.insert(Process::Turn);
            }
            if k.contains("electronics")
                || k.contains("solder")
                || v.contains("solder")
                || v.contains("oscilloscope")
            {
                procs.insert(Process::Solder);
                procs.insert(Process::Flash);
            }
            if k.contains("briefing") || v.contains("briefing") || v.contains("einschulung") {
                briefings.push(format!("{title}: {}", fact.value));
            }
        }

        spaces.push(SpaceCapability {
            space_id,
            title,
            address,
            processes: procs.into_iter().collect(),
            briefings,
        });
    }
    spaces
}

fn home_can_do(tier: GearTier, proc_kind: Process) -> bool {
    match proc_kind {
        Process::Buy | Process::Flash => true,
        Process::Solder => !matches!(tier, GearTier::MakerspaceCommuter),
        Process::Print => matches!(tier, GearTier::HomeDen | GearTier::FullLab),
        Process::Mill | Process::Saw | Process::Turn => matches!(tier, GearTier::FullLab),
        Process::Laser => false,
    }
}

/// Plan where every part of `build` gets made given `tier` and optional `city` pack.
#[must_use]
pub fn plan_build_capabilities(
    build_id: &str,
    build: &Build,
    city: Option<&Pack>,
    tier: GearTier,
) -> CapabilityPlan {
    let spaces = city.map(extract_city_spaces).unwrap_or_default();
    let mut routes = Vec::new();
    let mut briefings_set = BTreeSet::new();
    let mut usb_files = BTreeSet::new();
    let mut unresolved = Vec::new();

    for asm in &build.assemblies {
        for part in &asm.parts {
            if part.process == Process::Buy {
                routes.push(PartRoute {
                    assembly: asm.id.clone(),
                    part: part.name.clone(),
                    qty: part.qty,
                    process: part.process,
                    location: "Supplier / Buy".to_string(),
                    source: part.source.clone(),
                    briefing_needed: None,
                });
                continue;
            }
            if home_can_do(tier, part.process) {
                routes.push(PartRoute {
                    assembly: asm.id.clone(),
                    part: part.name.clone(),
                    qty: part.qty,
                    process: part.process,
                    location: "Home Bench".to_string(),
                    source: part.source.clone(),
                    briefing_needed: None,
                });
                continue;
            }
            if let Some(space) = spaces.iter().find(|s| s.processes.contains(&part.process)) {
                let matching_briefing = space
                    .briefings
                    .iter()
                    .find(|b| {
                        let bl = b.to_ascii_lowercase();
                        match part.process {
                            Process::Saw => bl.contains("wood") || bl.contains("holz"),
                            Process::Laser => bl.contains("laser"),
                            Process::Mill => bl.contains("cnc"),
                            _ => false,
                        }
                    })
                    .cloned();
                if let Some(b) = &matching_briefing {
                    briefings_set.insert(b.clone());
                }
                if let Some(src) = &part.source {
                    usb_files.insert(src.clone());
                }
                routes.push(PartRoute {
                    assembly: asm.id.clone(),
                    part: part.name.clone(),
                    qty: part.qty,
                    process: part.process,
                    location: space.title.clone(),
                    source: part.source.clone(),
                    briefing_needed: matching_briefing,
                });
            } else {
                unresolved.push(format!(
                    "{}/{} ({})",
                    asm.id,
                    part.name,
                    part.process.as_str()
                ));
                routes.push(PartRoute {
                    assembly: asm.id.clone(),
                    part: part.name.clone(),
                    qty: part.qty,
                    process: part.process,
                    location: "Unassigned (no local machine or city space)".to_string(),
                    source: part.source.clone(),
                    briefing_needed: None,
                });
            }
        }
    }

    CapabilityPlan {
        build_id: build_id.to_string(),
        city_id: city.map(|c| c.manifest.id.clone()),
        gear_tier: format!("{tier:?}"),
        spaces_loaded: spaces,
        routes,
        briefings_to_book: briefings_set.into_iter().collect(),
        files_for_makerspace_usb: usb_files.into_iter().collect(),
        unresolved_parts: unresolved,
    }
}

fn parse_gear_tier(raw: &str) -> GearTier {
    match raw.trim().to_ascii_lowercase().as_str() {
        "apartment" => GearTier::Apartment,
        "commuter" | "makerspace" | "makerspace_commuter" => GearTier::MakerspaceCommuter,
        "full_lab" | "fulllab" => GearTier::FullLab,
        _ => GearTier::HomeDen,
    }
}

/// `build.plan`: produce a capability & makerspace visit plan for one build and city pack.
#[must_use]
pub fn plan_json(dir: &str, id: &str, city_id: &str, gear_tier: &str) -> serde_json::Value {
    let trimmed = dir.trim();
    let project = (!trimmed.is_empty()).then_some(Path::new(trimmed));
    let (registry, _) = load_layers(project);
    let builds = registry.by_kind(PackKind::Build);
    let wanted = id.trim();
    let build_pack = if wanted.is_empty() {
        match builds.as_slice() {
            [only] => *only,
            [] => return serde_json::json!({"error": "no build pack found"}),
            _ => {
                let ids: Vec<&str> = builds.iter().map(|p| p.manifest.id.as_str()).collect();
                return serde_json::json!({"error": "more than one build pack loaded; pass id", "builds": ids});
            }
        }
    } else {
        match builds.iter().find(|p| p.manifest.id == wanted) {
            Some(p) => *p,
            None => return serde_json::json!({"error": format!("no such build: {wanted}")}),
        }
    };
    let build = match load_build(build_pack) {
        Ok(b) => b,
        Err(e) => return serde_json::json!({"error": e.to_string()}),
    };

    let cities = registry.by_kind(PackKind::City);
    let city_pack = if city_id.trim().is_empty() {
        cities.first().copied()
    } else {
        cities
            .iter()
            .find(|c| c.manifest.id.eq_ignore_ascii_case(city_id.trim()))
            .copied()
    };

    let tier = parse_gear_tier(gear_tier);
    let plan = plan_build_capabilities(&build_pack.manifest.id, &build, city_pack, tier);
    serde_json::to_value(&plan).unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
}
