//! Capability planner on city packs (roadmap E9 slice 1):
//! Reads a build manifest plus the chosen `PackKind::City` pack (prepared, found by a search,
//! or written by hand) and routes every part to Home Bench,
//! a local Makerspace, or Supplier/Buy, listing required briefings and files to bring.

use crate::bench::GearTier;
use crate::builds::{load_build, Build, Process};
use crate::packs::{load_layers, Confidence, FactFile, Pack, PackKind};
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

/// Makerspace capabilities and briefing notes from the `spaces/*.toml` of a city pack, and from
/// what the user saw there.
#[must_use]
pub fn extract_city_spaces(city: &Pack) -> Vec<SpaceCapability> {
    crate::city_seen::facts(city)
        .spaces
        .iter()
        .map(|s| capabilities(&s.id, &s.file))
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
    const TIMES: &[&str] = &[
        "on", "at", "every", "between", "during", "from", "weekends", "sundays", "sunday",
        "mondays", "monday", "tuesdays", "tuesday", "am", "an", "montags", "sonntags",
    ];
    let status = status.trim();
    if status.starts_with("disputed") {
        return false;
    }
    let first_word = |t: &str| -> String {
        let words = t.split(|c: char| !c.is_alphanumeric());
        words.take(1).collect()
    };
    let after = |word: &str| status.strip_prefix(word);
    // "Closed on Mondays" and "planned maintenance" are open places.
    let closed = ["closed", "geschlossen"]
        .iter()
        .filter_map(|w| after(w))
        .any(|rest| !TIMES.contains(&first_word(rest.trim_start()).as_str()));
    let planned = ["planned", "geplant"]
        .iter()
        .filter_map(|w| after(w))
        .any(|rest| first_word(rest.trim_start()).is_empty());
    closed
        || planned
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

/// How a fact speaks about the machines it names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Says {
    Yes,
    /// There is a "without", a "sold" or the like in it: a person has to read it.
    Unclear,
    /// A plain no.
    No,
}

const NO: &[&str] = &["no", "not", "none", "kein", "keine", "keinen", "nicht"];
const DOUBT: &[&str] = &[
    "without",
    "never",
    "nothing",
    "cannot",
    "don",
    "doesn",
    "isn",
    "aren",
    "wasn",
    "won",
    "sold",
    "broken",
    "removed",
    "gone",
    "repair",
    "repairs",
    "unavailable",
    "missing",
    "defective",
    "ohne",
    "keiner",
    "nichts",
    "verkauft",
    "kaputt",
    "defekt",
    "entfernt",
    "reparatur",
    "dismantled",
    "offline",
    "disabled",
    "faulty",
    "inoperative",
    "unusable",
    "retired",
    "stolen",
    "abgebaut",
    "gesperrt",
    "stillgelegt",
    "gestohlen",
    "fehlt",
    "panne",
];
const DOUBT_PHRASES: &[&str] = &[
    "out of order",
    "out of service",
    "out of use",
    "is down",
    "can't",
    "can\u{2019}t",
    "in storage",
    "hors service",
    "ausser betrieb",
    "au\u{df}er betrieb",
    "steht still",
];
/// Endings of keys with rules about a machine. They do not say that it is there.
const RULES: &[&str] = &["_materials", "_pricing", "_rules"];

/// What a "no" can be about besides the machine itself.
const NOT_MACHINES: &[&str] = &[
    "induction",
    "training",
    "briefing",
    "booking",
    "reservation",
    "model",
    "models",
    "details",
    "einschulung",
    "anmeldung",
];

fn words(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect()
}

/// The machines of one fact, each with what the fact says about it.
fn statements(key: &str, value: &str) -> Vec<(Says, Vec<Process>)> {
    let value = value.replace(" but ", ";").replace(" aber ", ";");
    let begins_no = |t: &str| words(t).first().is_some_and(|w| NO.contains(w));
    let mut out = Vec::new();
    let mut doubt = DOUBT_PHRASES.iter().any(|p| value.contains(p));
    for (i, sentence) in value.split(['.', ';']).enumerate() {
        let parts: Vec<&str> = sentence.split([',', ':', '(']).collect();
        let first = parts.first().copied().unwrap_or("");
        // "No laser, CNC machine or 3D printer" denies all three, "None any more" the machine of
        // the key. "No induction needed, Trotec Speedy" denies something else.
        let short = words(first).len() <= 4 && parts.len() == 1 || words(first).len() <= 2;
        let about_else = words(first).iter().any(|w| NOT_MACHINES.contains(w));
        let denies = begins_no(first) && !about_else && (short || !machines("", first).is_empty());
        let mut key_says = Says::Yes;
        if denies {
            key_says = Says::No;
            out.push((Says::No, machines("", sentence)));
        } else {
            for part in parts {
                if begins_no(part) && !machines("", part).is_empty() {
                    out.push((Says::No, machines("", part)));
                    continue;
                }
                doubt |= words(part)
                    .iter()
                    .any(|w| NO.contains(w) || DOUBT.contains(w));
                out.push((Says::Yes, machines("", part)));
            }
        }
        // `laser = "No laser any more"`: the key names the machine, the text denies it.
        if i == 0 {
            out.push((key_says, machines(key, "")));
        } else if denies && machines("", sentence).is_empty() {
            doubt = true;
        }
    }
    if doubt {
        for (says, _) in &mut out {
            if *says == Says::Yes {
                *says = Says::Unclear;
            }
        }
    }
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
        || v.contains("wood shop")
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
    // What a person found at the place itself: a yes, a doubt, a no.
    let (mut seen, mut seen_doubt, mut seen_no) =
        (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    // A no in the fact that is named after the machine.
    let mut denied = BTreeSet::new();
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
            if fact.confidence == Confidence::OnSite && !RULES.iter().any(|r| k.ends_with(r)) {
                match says {
                    Says::Yes => seen.extend(procs.iter().copied()),
                    Says::Unclear => seen_doubt.extend(procs.iter().copied()),
                    Says::No => {
                        let own = machines(&k, "");
                        denied.extend(procs.iter().filter(|p| own.contains(p)).copied());
                        seen_no.extend(procs.iter().copied());
                    }
                }
            }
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
    // It also outweighs a page that still has rules for that laser.
    all.retain(|p| !denied.contains(p) && (seen.contains(p) || !seen_no.contains(p)));
    sure.retain(|p| !seen_no.contains(p) && !seen_doubt.contains(p));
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
