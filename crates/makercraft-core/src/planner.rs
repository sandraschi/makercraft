//! Capability planner on city packs (roadmap E9 slice 1):
//! Reads a build manifest plus the chosen `PackKind::City` pack (prepared, found by a search,
//! or written by hand) and routes every part to Home Bench,
//! a local Makerspace, or Supplier/Buy, listing required briefings and files to bring.

use crate::bench::GearTier;
use crate::builds::{load_build, Build, Process};
use crate::packs::{
    load_layers, parse_fact_file, read_pack_file, Confidence, FactFile, Pack, PackKind,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpaceCapability {
    pub space_id: String,
    pub title: String,
    pub address: Option<String>,
    pub processes: Vec<Process>,
    /// Processes only an unconfirmed fact speaks for. They are also in `processes`.
    #[serde(default)]
    pub ask_first: Vec<Process>,
    /// Closed or not open yet, so nothing is sent there.
    #[serde(default)]
    pub shut: bool,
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
    /// The place may not have this machine: nobody has confirmed it.
    #[serde(default)]
    pub ask_first: bool,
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

/// Makerspace capabilities and briefing notes from the `spaces/*.toml` of a city pack.
#[must_use]
pub fn extract_city_spaces(city: &Pack) -> Vec<SpaceCapability> {
    city.files()
        .iter()
        .filter_map(|rel| {
            let id = rel.strip_prefix("spaces/")?.strip_suffix(".toml")?;
            let file = parse_fact_file(&read_pack_file(city, rel).ok()?).ok()?;
            Some(capabilities(id, &file))
        })
        .collect()
}

/// Facts that say where a place is or how to reach it. A word in them is no machine: a street or
/// a web address can have "laser" in it.
const NOT_ABOUT_MACHINES: &[&str] = &[
    "address",
    "website",
    "opening_hours",
    "listed_in",
    "status",
    "machine_list",
    "not_known",
];

/// Whether a status says that nobody can work there now.
fn is_shut(status: &str) -> bool {
    let status = status.trim();
    if status.starts_with("disputed") {
        return false;
    }
    // "Closed on Mondays" and "planned maintenance" are open places.
    let after = |word: &str| status.strip_prefix(word).map(str::trim_start);
    let ends = |rest: &str| rest.is_empty() || rest.starts_with([',', '.', ';', ':', '(', '-']);
    ["closed", "planned", "geschlossen", "geplant"]
        .iter()
        .any(|w| after(w).is_some_and(|rest| ends(rest) || rest.starts_with("since")))
        || [
            "permanently closed",
            "temporarily closed",
            "currently closed",
            "closed down",
            "closed permanently",
            "closed for good",
            "shut down",
            "not open yet",
            "dauerhaft geschlossen",
            "derzeit geschlossen",
        ]
        .iter()
        .any(|s| status.contains(s))
}

/// How a part of a text speaks about the machines it names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Says {
    Yes,
    /// It has a "without", a "sold" or the like: a person has to read it.
    Unclear,
    /// It begins with "no" or "not".
    No,
}

fn says(part: &str) -> Says {
    const NO: &[&str] = &["no", "not", "none", "kein", "keine", "keinen", "nicht"];
    const ODD: &[&str] = &[
        "without", "never", "nothing", "cannot", "don", "doesn", "isn", "sold", "broken",
        "removed", "gone", "ohne", "keiner", "nichts", "verkauft", "kaputt", "defekt", "entfernt",
    ];
    let mut words = part
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .peekable();
    if words.peek().is_some_and(|w| NO.contains(w)) {
        Says::No
    } else if words.any(|w| NO.contains(&w) || ODD.contains(&w)) {
        Says::Unclear
    } else {
        Says::Yes
    }
}

/// The machines of one fact, each with what the fact says about it.
fn statements(key: &str, value: &str) -> Vec<(Says, Vec<Process>)> {
    let value = value.replace(" but ", ",").replace(" aber ", ",");
    let parts: Vec<&str> = value.split([',', ';', '.', ':', '(']).collect();
    // `laser = "No laser any more"`: the key names the machine, the text denies it.
    let mut out = vec![(says(parts.first().unwrap_or(&"")), machines(key, ""))];
    out.extend(parts.iter().map(|p| (says(p), machines("", p))));
    out
}

/// Machines a fact names, by its key and its text, both in small letters.
fn machines(k: &str, v: &str) -> Vec<Process> {
    let mut procs = Vec::new();
    if k.contains("fdm") || k.contains("printer") || v.contains("prusa") || v.contains("3d print") {
        procs.push(Process::Print);
    }
    if k.contains("laser") || v.contains("laser") {
        procs.push(Process::Laser);
    }
    if k.contains("cnc") || k.contains("mill") || v.contains("cnc") {
        procs.push(Process::Mill);
    }
    if k.contains("wood")
        || k.contains("saw")
        || v.contains("wood workshop")
        || v.contains("table saw")
    {
        procs.push(Process::Saw);
    }
    // A wood lathe does not turn metal parts.
    let metal = |t: &str| {
        t.replace("wood lathe", "")
            .replace("wood_lathe", "")
            .contains("lathe")
    };
    if metal(k) || k.contains("turn") || metal(v) {
        procs.push(Process::Turn);
    }
    if k.contains("electronics")
        || k.contains("solder")
        || v.contains("solder")
        || v.contains("oscilloscope")
    {
        procs.push(Process::Solder);
        procs.push(Process::Flash);
    }
    procs
}

/// What a place can do, read from its facts.
#[must_use]
pub fn capabilities(space_id: &str, file: &FactFile) -> SpaceCapability {
    let title = file.title.clone().unwrap_or_else(|| space_id.to_string());
    let mut sure = BTreeSet::new();
    let mut all = BTreeSet::new();
    let mut gone = BTreeSet::new();
    let mut briefings = Vec::new();
    let mut address = None;
    let mut shut = false;

    for fact in &file.fact {
        let k = fact.key.to_ascii_lowercase();
        let v = fact.value.to_ascii_lowercase();
        if k == "address" && address.is_none() {
            address = Some(fact.value.clone());
        }
        if k == "status" {
            shut |= is_shut(&v);
        }
        if NOT_ABOUT_MACHINES.contains(&k.as_str()) {
            continue;
        }
        let briefing =
            k.contains("briefing") || v.contains("briefing") || v.contains("einschulung");
        let confirmed = fact.confidence != Confidence::Unconfirmed;
        for (says, procs) in statements(&k, &v) {
            match says {
                Says::Yes if confirmed => sure.extend(procs.iter().copied()),
                Says::No => {
                    if confirmed {
                        gone.extend(procs);
                    }
                    continue;
                }
                Says::Yes | Says::Unclear => {}
            }
            all.extend(procs);
        }
        if briefing {
            briefings.push(format!("{title}: {}", fact.value));
        }
    }

    // Someone who was there and found no laser outweighs a directory that lists one.
    all.retain(|p| sure.contains(p) || !gone.contains(p));
    SpaceCapability {
        space_id: space_id.to_string(),
        title,
        address,
        ask_first: all.difference(&sure).copied().collect(),
        processes: all.into_iter().collect(),
        briefings,
        shut,
    }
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
                    ask_first: false,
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
                    ask_first: false,
                });
                continue;
            }
            let able = |s: &&SpaceCapability| !s.shut && s.processes.contains(&part.process);
            let certain = |s: &&SpaceCapability| able(s) && !s.ask_first.contains(&part.process);
            if let Some(space) = spaces
                .iter()
                .find(certain)
                .or_else(|| spaces.iter().find(able))
            {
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
                    ask_first: space.ask_first.contains(&part.process),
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
                    ask_first: false,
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

    let city_pack = match crate::home_city::pick(&registry, city_id, &crate::home_city::saved()) {
        Ok(city) => city,
        Err(e) => return serde_json::json!({"error": e}),
    };

    let tier = parse_gear_tier(gear_tier);
    let plan = plan_build_capabilities(&build_pack.manifest.id, &build, city_pack, tier);
    let mut out =
        serde_json::to_value(&plan).unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}));
    if city_pack.is_none() {
        out["city_note"] = crate::home_city::NO_CITY_NOTE.into();
    }
    out
}
