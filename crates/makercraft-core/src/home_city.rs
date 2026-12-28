//! The home city: which city pack the planner and the Makerspaces page use.
//!
//! It is one id in `bench.json`. Nothing here ever falls back to a city nobody chose: a maker in
//! Lyon must not be sent to a workshop in Vienna.

use crate::bench::BenchConfig;
use crate::city_seen::{self, Corrected};
use crate::packs::{load_layers, read_pack_file, Fact, FactSummary, Pack, PackKind, PackRegistry};
use crate::planner::{capabilities, SpaceCapability};
use serde::Serialize;
use std::path::Path;

/// Stored when someone chose to work without a city, as opposed to not having chosen yet.
pub const NO_CITY: &str = "none";

/// The city pack to use: the one asked for, else the home city, else none.
///
/// # Errors
/// An id that no loaded pack has. It is never replaced by another city.
pub fn pick<'a>(
    registry: &'a PackRegistry,
    asked: &str,
    home: &str,
) -> Result<Option<&'a Pack>, String> {
    let (id, whose) = if asked.trim().is_empty() {
        (home.trim(), "the home city")
    } else {
        (asked.trim(), "the city asked for")
    };
    if id.is_empty() || id.eq_ignore_ascii_case(NO_CITY) {
        return Ok(None);
    }
    let cities = registry.by_kind(PackKind::City);
    match cities
        .iter()
        .find(|c| c.manifest.id.eq_ignore_ascii_case(id))
    {
        Some(pack) => Ok(Some(pack)),
        None => {
            let known: Vec<&str> = cities.iter().map(|c| c.manifest.id.as_str()).collect();
            Err(format!(
                "{whose} is {id:?}, and no city pack has that id. Loaded: {}",
                known.join(", ")
            ))
        }
    }
}

/// The home city saved in `bench.json`; empty when none was chosen yet.
#[must_use]
pub fn saved() -> String {
    BenchConfig::load_or_default(&BenchConfig::default_path()).home_city
}

/// Save `id` as the home city in the settings file at `path`. Every other setting stays as it is.
///
/// # Errors
/// The file exists but is not readable as settings (it is left alone), or cannot be written.
pub fn save(id: &str, path: &Path) -> Result<(), String> {
    let mut settings = match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&text)
            .map_err(|e| format!("{} is not readable: {e}", path.display()))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::Map::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    settings.insert("home_city".to_string(), id.trim().into());
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    crate::city_save::write_whole(path, &text)
}

/// One place of a city pack with everything the pack says about it.
#[derive(Debug, Clone, Serialize)]
pub struct SpaceView {
    #[serde(flatten)]
    pub can: SpaceCapability,
    pub facts: Vec<Fact>,
    /// Which of the facts were seen on site by the user or came with a shared pack.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub corrected: Vec<Corrected>,
}

/// A city pack, read.
#[derive(Debug, Clone, Serialize)]
pub struct CityView {
    pub id: String,
    pub title: String,
    pub description: String,
    pub origin: &'static str,
    pub reviewed: Option<String>,
    pub review_state: &'static str,
    pub fact_summary: FactSummary,
    pub spaces: Vec<SpaceView>,
    /// The pack's how-to pages, as Markdown.
    pub howto: Vec<String>,
    /// Files that could not be read, so what they say is missing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
}

/// Read a city pack for showing it.
#[must_use]
pub fn view(pack: &Pack) -> CityView {
    let files = pack.files();
    let read = |rel: &String| read_pack_file(pack, rel).ok();
    let m = &pack.manifest;
    let city = city_seen::facts(pack);
    let fact_summary = city.summary();
    let mut spaces: Vec<SpaceView> = city
        .spaces
        .into_iter()
        .map(|s| SpaceView {
            can: capabilities(&s.id, &s.file),
            facts: s.file.fact,
            corrected: s.corrected,
        })
        .collect();
    // Places nobody can go to come last, ones with known machines first.
    spaces.sort_by_key(|s| (s.can.shut, s.can.processes.is_empty()));
    CityView {
        id: m.id.clone(),
        title: m.title.clone(),
        description: m.description.clone(),
        origin: pack.origin.as_str(),
        reviewed: m.reviewed.map(|d| d.to_string()),
        review_state: m.review_state(chrono::Local::now().date_naive()).as_str(),
        fact_summary,
        spaces,
        problems: city.problems,
        howto: files
            .iter()
            .filter(|rel| rel.starts_with("howto/") && rel.ends_with(".md"))
            .filter_map(read)
            .collect(),
    }
}

fn layers(dir: &str) -> PackRegistry {
    let dir = dir.trim();
    load_layers((!dir.is_empty()).then_some(Path::new(dir))).0
}

/// `city.list`: every city pack in effect and which one is home.
#[must_use]
pub fn list_json(dir: &str) -> serde_json::Value {
    let home = saved();
    let registry = layers(dir);
    let cities: Vec<_> = registry
        .by_kind(PackKind::City)
        .into_iter()
        .map(|pack| {
            let v = view(pack);
            serde_json::json!({
                "id": v.id,
                "title": v.title,
                "origin": v.origin,
                "review_state": v.review_state,
                "spaces": v.spaces.iter().map(|s| s.can.title.clone()).collect::<Vec<_>>(),
                "facts": v.fact_summary,
                "home": v.id.eq_ignore_ascii_case(home.trim()),
            })
        })
        .collect();
    serde_json::json!({
        "home_city": home,
        "chosen": !home.trim().is_empty(),
        "cities": cities,
    })
}

/// `city.show`: one city pack with its places, or the home city when `id` is empty.
#[must_use]
pub fn show_json(id: &str, dir: &str) -> serde_json::Value {
    match pick(&layers(dir), id, &saved()) {
        Ok(Some(pack)) => serde_json::to_value(view(pack))
            .unwrap_or_else(|e| serde_json::json!({"error": e.to_string()})),
        Ok(None) => serde_json::json!({"error": NO_CITY_NOTE}),
        Err(e) => serde_json::json!({"error": e}),
    }
}

/// What to say when a plan was made without a city.
pub const NO_CITY_NOTE: &str = "No home city is chosen, so no makerspace was considered. \
`city list` shows the prepared cities, `city home <id>` picks one, and `city find <name>` looks up \
the makerspaces of any other city.";

/// `city.set_home`: make a loaded city pack the home city; `none` works without one.
#[must_use]
pub fn set_home_json(id: &str) -> serde_json::Value {
    let id = id.trim();
    if id.is_empty() {
        return serde_json::json!({"saved": false, "error": "say which city, or none"});
    }
    let registry = layers("");
    let chosen = match pick(&registry, id, "") {
        Ok(Some(pack)) => pack.manifest.id.clone(),
        Ok(None) => NO_CITY.to_string(),
        Err(e) => return serde_json::json!({"saved": false, "error": e}),
    };
    let path = BenchConfig::default_path();
    match save(&chosen, &path) {
        Ok(()) => serde_json::json!({
            "saved": true,
            "home_city": chosen,
            "path": path.to_string_lossy().replace('\\', "/"),
        }),
        Err(e) => serde_json::json!({"saved": false, "error": e}),
    }
}
