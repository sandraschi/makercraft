//! Find my city: look up a place by name, ask two public directories for its makerspaces, and
//! save the answer as a city pack.
//!
//! Three servers are asked, and only when someone searches: Photon turns the name into a place,
//! OpenStreetMap (Overpass) and fablabs.io know makerspaces. What they say is old in part and
//! nobody checked it, so every fact is saved as `unconfirmed` with its source and date. All of it
//! is text written by strangers: it is cut, cleaned and never followed.

pub use crate::city_save::save;
use crate::packs::{Confidence, Fact, Pack, PackKind, PackRegistry};
use serde::Serialize;
use serde_json::Value;

/// Turns a name into places. OpenStreetMap data.
pub const PLACES_URL: &str = "https://photon.komoot.io/api/";
/// OpenStreetMap's query server.
pub const OSM_URL: &str = "https://overpass-api.de/api/interpreter";
/// The public list of all fab labs. It has no search by area, so the whole list is read.
pub const FABLABS_URL: &str = "https://api.fablabs.io/0/labs.json";
/// Servers a search talks to, for the text beside the button.
pub const HOSTS: &str = "photon.komoot.io, overpass-api.de, api.fablabs.io";
/// Shown wherever results are.
pub const CREDIT: &str = "OpenStreetMap contributors (ODbL), fablabs.io";

/// Status of a place the directories disagree about.
pub(crate) const DISPUTED: &str =
    "disputed: OpenStreetMap lists it, fablabs.io says it is closed or only planned";

const MAX_SPACES: usize = 200;
const TEXT_LEN: usize = 200;
const KM_PER_DEGREE: f64 = 111.32;
/// The searched box reaches at least and at most this far from the middle of the place.
const REACH_KM: (f64, f64) = (8.0, 30.0);

/// Asks a server: address, fields, and whether to send them as a form. Tests put files here.
pub type Ask<'a> = &'a dyn Fn(&str, &[(&str, &str)], bool) -> Result<String, String>;

/// A place a name can mean.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Place {
    pub name: String,
    pub region: String,
    pub country: String,
    /// OpenStreetMap id such as `r62422`. It tells the two Berlins in the USA apart.
    pub osm: String,
    pub lat: f64,
    pub lon: f64,
    /// South, west, north, east of the box that is searched.
    pub area: [f64; 4],
}

impl Place {
    /// `Berlin, New Hampshire, United States`; a region of the same name is not repeated.
    #[must_use]
    pub fn label(&self) -> String {
        let mut parts = vec![self.name.as_str()];
        for part in [self.region.as_str(), self.country.as_str()] {
            if !part.is_empty() && !parts.contains(&part) {
                parts.push(part);
            }
        }
        parts.join(", ")
    }

    /// Id of the pack this place is saved as. It cannot collide with a prepared pack.
    #[must_use]
    pub fn pack_id(&self) -> String {
        let mut slug = String::new();
        for c in self.name.to_lowercase().chars() {
            if c.is_ascii_alphanumeric() {
                slug.push(c);
            } else if !slug.ends_with('-') {
                slug.push('-');
            }
        }
        let slug: String = slug.trim_matches('-').chars().take(30).collect();
        let slug = match slug.trim_matches('-') {
            "" => "place",
            s => s,
        };
        format!("found-{slug}-{}", self.osm)
    }
}

/// Whether a found place still exists, as far as the directories say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpaceState {
    Listed,
    /// One directory says closed, the other still lists it.
    Disputed,
    Planned,
    Closed,
}

/// A makerspace as the directories know it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FoundSpace {
    pub title: String,
    pub state: SpaceState,
    pub at: Option<(f64, f64)>,
    pub facts: Vec<Fact>,
}

impl FoundSpace {
    /// The value of the first fact with this key.
    #[must_use]
    pub fn fact(&self, key: &str) -> Option<&str> {
        self.facts
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.value.as_str())
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = &str> {
        entries(&self.facts)
    }
}

/// Addresses of the directory entries these facts come from.
pub(crate) fn entries(facts: &[Fact]) -> impl Iterator<Item = &str> {
    facts
        .iter()
        .filter(|f| f.key == "listed_in")
        .map(|f| f.source.as_str())
}

/// The answer to one search.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found {
    pub place: Place,
    pub spaces: Vec<FoundSpace>,
    /// What went wrong, such as a server that did not answer. The list is then incomplete.
    pub problems: Vec<String>,
}

/// Text from a directory: one line, no control or direction characters, not endless.
fn clean(text: &str) -> String {
    let kept: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| {
            !c.is_control()
                && !matches!(*c, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
        })
        .collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    words.join(" ").chars().take(TEXT_LEN).collect()
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().map(clean).unwrap_or_default()
}

/// A web address that is safe to show as a link, or nothing.
fn web(raw: &str) -> Option<String> {
    let raw = raw.split(';').next().unwrap_or(raw).trim();
    let full = if raw.starts_with("https://") || raw.starts_with("http://") {
        raw.to_string()
    } else if raw.contains('.') && !raw.contains(':') {
        format!("https://{raw}")
    } else {
        return None;
    };
    let odd = |c: char| c.is_whitespace() || c.is_control() || "\"<>\\@".contains(c);
    (full.len() <= 300 && full.is_ascii() && !full.contains(odd) && host(&full).contains('.'))
        .then_some(full)
}

fn host(url: &str) -> &str {
    let rest = url.split("://").nth(1).unwrap_or(url);
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..end];
    host.strip_prefix("www.").unwrap_or(host)
}

/// What follows the host, without the last slash.
fn page(url: &str) -> &str {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.find(['/', '?', '#'])
        .map_or("", |i| rest[i..].trim_matches('/'))
}

/// The box to search: the place's own, but not smaller or larger than a day trip.
fn area(lat: f64, lon: f64, extent: Option<[f64; 4]>) -> [f64; 4] {
    let (near, far) = REACH_KM;
    let lat_km = KM_PER_DEGREE;
    let lon_km = KM_PER_DEGREE * lat.to_radians().cos().max(0.05);
    let reach =
        |edge: f64, middle: f64, km: f64| ((edge - middle).abs() * km).clamp(near, far) / km;
    // Photon writes west, north, east, south.
    let [w, n, e, s] = extent.unwrap_or([lon, lat, lon, lat]);
    [
        (lat - reach(s.min(n), lat, lat_km)).max(-90.0),
        across(lon - reach(w, lon, lon_km)),
        (lat + reach(n.max(s), lat, lat_km)).min(90.0),
        across(lon + reach(e, lon, lon_km)),
    ]
}

/// A longitude past the date line, written from the other side. West is then greater than east,
/// which is how Overpass wants it too.
fn across(lon: f64) -> f64 {
    if lon < -180.0 {
        lon + 360.0
    } else if lon > 180.0 {
        lon - 360.0
    } else {
        lon
    }
}

/// The places in a Photon answer that are towns of some kind.
fn read_places(answer: &str) -> Result<Vec<Place>, String> {
    const KINDS: &[&str] = &[
        "city",
        "town",
        "village",
        "borough",
        "suburb",
        "municipality",
        "province",
    ];
    let v: Value = serde_json::from_str(answer).map_err(|e| format!("place search: {e}"))?;
    let features = v["features"]
        .as_array()
        .ok_or("place search: not the expected answer")?;
    let mut places: Vec<Place> = Vec::new();
    let mut counties = Vec::new();
    for f in features {
        let p = &f["properties"];
        if !p["osm_value"].as_str().is_some_and(|k| KINDS.contains(&k)) {
            continue;
        }
        let at = &f["geometry"]["coordinates"];
        let (Some(lon), Some(lat)) = (at[0].as_f64(), at[1].as_f64()) else {
            continue;
        };
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            continue;
        }
        let kind = match p["osm_type"].as_str() {
            Some("N") => 'n',
            Some("W") => 'w',
            _ => 'r',
        };
        let Some(id) = p["osm_id"].as_u64() else {
            continue;
        };
        let extent = p["extent"].as_array().and_then(|e| {
            let n: Vec<f64> = e.iter().filter_map(Value::as_f64).collect();
            <[f64; 4]>::try_from(n).ok()
        });
        let place = Place {
            name: text(p, "name"),
            region: text(p, "state"),
            country: text(p, "country"),
            osm: format!("{kind}{id}"),
            lat,
            lon,
            area: area(lat, lon, extent),
        };
        // The same town is often listed as a point and as a border.
        let here = Some((lat, lon));
        let again =
            |q: &Place| q.label() == place.label() && km_apart(Some((q.lat, q.lon)), here) < 10.0;
        if !place.name.is_empty() && !places.iter().any(again) {
            places.push(place);
            counties.push(text(p, "county"));
        }
    }
    // Two towns of the same name in the same region are told apart by county, or by position.
    let labels: Vec<String> = places.iter().map(Place::label).collect();
    let twice = |l: &String| labels.iter().filter(|m| *m == l).count() > 1;
    for (i, place) in places
        .iter_mut()
        .enumerate()
        .filter(|(i, _)| twice(&labels[*i]))
    {
        let mark = if counties[i].is_empty() {
            format!("{:.2} {:.2}", place.lat, place.lon)
        } else {
            counties[i].clone()
        };
        place.region = join(&[mark, place.region.clone()], ", ");
    }
    let labels: Vec<String> = places.iter().map(Place::label).collect();
    for (i, place) in places.iter_mut().enumerate() {
        if labels.iter().filter(|m| **m == labels[i]).count() > 1 {
            place.region = format!("{:.2} {:.2}, {}", place.lat, place.lon, place.region);
        }
    }
    Ok(places)
}

/// Places a name can mean, best match first. One request.
///
/// # Errors
/// An empty name, no answer, or an answer that cannot be read.
pub fn places(name: &str, ask: Ask) -> Result<Vec<Place>, String> {
    let name = clean(name);
    if name.is_empty() {
        return Err("type the name of a city".to_string());
    }
    let fields = [
        ("q", name.as_str()),
        ("limit", "10"),
        ("lang", "en"),
        ("osm_tag", "place"),
    ];
    read_places(&ask(PLACES_URL, &fields, false)?)
}

fn fact(key: &str, value: String, source: &str, date: &str) -> Fact {
    Fact {
        key: key.to_string(),
        value,
        source: source.to_string(),
        checked: date.to_string(),
        confidence: Confidence::Unconfirmed,
        note: None,
    }
}

/// Collects the facts of one directory entry; empty values are left out.
struct Entry<'a> {
    source: String,
    date: &'a str,
    facts: Vec<Fact>,
}

impl<'a> Entry<'a> {
    fn new(directory: &str, source: String, date: &'a str) -> Self {
        let first = fact("listed_in", directory.to_string(), &source, date);
        Self {
            source,
            date,
            facts: vec![first],
        }
    }

    fn add(&mut self, key: &str, value: Option<String>) {
        if let Some(v) = value.filter(|v| !v.is_empty()) {
            self.facts.push(fact(key, v, &self.source, self.date));
        }
    }
}

fn join(parts: &[String], by: &str) -> String {
    let some: Vec<&str> = parts
        .iter()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect();
    some.join(by)
}

/// The entries, and whether there may be more than the server was asked for.
fn read_osm(answer: &str, date: &str) -> Result<(Vec<FoundSpace>, bool), String> {
    let v: Value = serde_json::from_str(answer).map_err(|_| {
        "OpenStreetMap: the server sent no list, it is often busy; try again in a minute"
            .to_string()
    })?;
    // A query that ran out of time ends with a remark and an empty or cut list.
    if let Some(remark) = v["remark"].as_str() {
        return Err(format!("OpenStreetMap: {}", clean(remark)));
    }
    let elements = v["elements"]
        .as_array()
        .ok_or("OpenStreetMap: not the expected answer")?;
    let mut out = Vec::new();
    for e in elements.iter().take(MAX_SPACES) {
        let tags = &e["tags"];
        let title = text(tags, "name");
        let (Some(id), Some(kind)) = (
            e["id"].as_u64(),
            e["type"]
                .as_str()
                .filter(|t| ["node", "way", "relation"].contains(t)),
        ) else {
            continue;
        };
        if title.is_empty() {
            continue;
        }
        let point = if e["lat"].is_number() {
            e
        } else {
            &e["center"]
        };
        let at = point["lat"].as_f64().zip(point["lon"].as_f64());
        let source = format!("https://www.openstreetmap.org/{kind}/{id}");
        let mut entry = Entry::new("OpenStreetMap", source, date);
        let street = join(
            &[text(tags, "addr:street"), text(tags, "addr:housenumber")],
            " ",
        );
        let town = join(&[text(tags, "addr:postcode"), text(tags, "addr:city")], " ");
        entry.add("address", Some(join(&[street, town], ", ")));
        entry.add(
            "website",
            ["website", "contact:website", "url"]
                .iter()
                .find_map(|k| tags[k].as_str().and_then(web)),
        );
        entry.add("opening_hours", Some(text(tags, "opening_hours")));
        out.push(FoundSpace {
            title,
            state: SpaceState::Listed,
            at,
            facts: entry.facts,
        });
    }
    Ok((out, elements.len() >= MAX_SPACES))
}

/// The machine kinds fablabs.io knows, as fact key and value. The keys are ones the planner reads.
const MACHINES: &[(&str, &str, &str)] = &[
    ("three_d_printing", "printer_3d", "3D printing"),
    ("laser", "laser", "Laser cutting"),
    ("cnc_milling", "cnc_milling", "CNC milling"),
    ("vinyl_cutting", "vinyl_cutter", "Vinyl cutting"),
    ("circuit_production", "electronics", "Circuit making"),
    (
        "precision_milling",
        "precision_work",
        "Fine work on small parts and circuit boards",
    ),
];

/// Pages many places have, so sharing one says nothing.
const SHARED_HOSTS: &[&str] = &[
    "facebook.com",
    "twitter.com",
    "x.com",
    "instagram.com",
    "meetup.com",
    "github.com",
    "linkedin.com",
    "youtube.com",
    "flickr.com",
    "3dhubs.com",
    "google.com",
    "sites.google.com",
    "fablabs.io",
    "wikipedia.org",
    "linktr.ee",
    "discord.gg",
    "discord.com",
    "t.me",
    "eventbrite.com",
];

fn shared(url: &str) -> bool {
    let h = host(url).to_ascii_lowercase();
    SHARED_HOSTS
        .iter()
        .any(|s| h == *s || h.ends_with(&format!(".{s}")))
}

fn read_fablabs(answer: &str, place: &Place, date: &str) -> Result<Vec<FoundSpace>, String> {
    let v: Value = serde_json::from_str(answer).map_err(|e| format!("fablabs.io: {e}"))?;
    let labs = v
        .as_array()
        .or_else(|| v["labs"].as_array())
        .ok_or("fablabs.io: not the expected answer")?;
    let [s, w, n, e] = place.area;
    let mut out = Vec::new();
    for lab in labs {
        let at = lab["latitude"].as_f64().zip(lab["longitude"].as_f64());
        // Every twelfth lab has no position; a town of the same name could be anywhere.
        let Some((lat, lon)) = at else { continue };
        let inside = if w <= e {
            (w..=e).contains(&lon)
        } else {
            lon >= w || lon <= e
        };
        if !(s..=n).contains(&lat) || !inside {
            continue;
        }
        let title = text(lab, "name");
        let slug = lab["slug"].as_str().unwrap_or_default();
        let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
        if title.is_empty() || slug.is_empty() || !slug.chars().all(plain) {
            continue;
        }
        let source = format!("https://www.fablabs.io/labs/{slug}");
        let mut entry = Entry::new("fablabs.io", source, date);
        let state = match lab["activity_status"].as_str() {
            Some("closed") => SpaceState::Closed,
            Some("planned") => SpaceState::Planned,
            _ => SpaceState::Listed,
        };
        let town = join(&[text(lab, "postal_code"), text(lab, "city")], " ");
        entry.add("address", Some(join(&[text(lab, "address_1"), town], ", ")));
        entry.add(
            "website",
            lab["links"].as_array().and_then(|links| {
                links
                    .iter()
                    .filter_map(|l| l["url"].as_str().and_then(web))
                    .find(|u| !shared(u))
            }),
        );
        let has = |id: &str| {
            lab["capabilities"]
                .as_array()
                .is_some_and(|c| c.iter().any(|x| x == id))
        };
        for (id, key, name) in MACHINES {
            if has(id) {
                entry.add(key, Some(format!("{name}, according to its own entry")));
            }
        }
        out.push(FoundSpace {
            title,
            state,
            at,
            facts: entry.facts,
        });
        if out.len() == MAX_SPACES {
            break;
        }
    }
    Ok(out)
}

fn km_apart(a: Option<(f64, f64)>, b: Option<(f64, f64)>) -> f64 {
    let (Some(a), Some(b)) = (a, b) else {
        return f64::INFINITY;
    };
    let lat = (a.0 - b.0) * KM_PER_DEGREE;
    let lon = across(a.1 - b.1) * KM_PER_DEGREE * a.0.to_radians().cos();
    lat.hypot(lon)
}

/// Whether the words of one name appear in the other: `Happylab` in `Happylab Berlin`, but not
/// `Werkstatt` in `Holzwerkstatt`.
fn within(short: &str, long: &str) -> bool {
    let words = |t: &str| -> Vec<String> {
        t.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect()
    };
    let (short, long) = (words(short), words(long));
    !short.is_empty() && long.windows(short.len()).any(|w| w == short)
}

/// Whether two entries are the same makerspace: near each other, and the same website or name.
fn same_space(a: &FoundSpace, b: &FoundSpace) -> bool {
    let bare = |t: &str| -> String {
        t.to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect()
    };
    let km = km_apart(a.at, b.at);
    let (na, nb) = (bare(&a.title), bare(&b.title));
    let short = na.chars().count().min(nb.chars().count());
    // "Fab Lab" alone is part of half the names.
    let vague = |n: &str| ["fablab", "makerspace", "hackerspace"].contains(&n);
    let named = if vague(&na) || vague(&nb) {
        na == nb && km < 0.3
    } else {
        na == nb || short >= 5 && (within(&a.title, &b.title) || within(&b.title, &a.title))
    };
    let site = match (a.fact("website"), b.fact("website")) {
        // Two labs of one university share the host, not the page.
        (Some(x), Some(y)) => {
            let (px, py) = (page(x), page(y));
            !shared(x)
                && host(x).eq_ignore_ascii_case(host(y))
                && (px == py || km < 0.3 && (px.is_empty() || py.is_empty()))
        }
        _ => false,
    };
    km < 2.0 && named || km < 1.0 && site
}

fn merge(osm: Vec<FoundSpace>, labs: Vec<FoundSpace>, date: &str) -> Vec<FoundSpace> {
    let mut all = osm;
    let from_osm = all.len();
    for lab in labs {
        let twin = all[..from_osm]
            .iter_mut()
            .find(|s| s.entries().count() == 1 && same_space(s, &lab));
        let Some(twin) = twin else {
            all.push(lab);
            continue;
        };
        if lab.state != SpaceState::Listed {
            twin.state = SpaceState::Disputed;
        }
        for f in lab.facts {
            if f.key == "listed_in" || twin.fact(&f.key).is_none() {
                twin.facts.push(f);
            }
        }
    }
    for space in &mut all {
        let said = match space.state {
            SpaceState::Listed => continue,
            SpaceState::Closed => "closed",
            SpaceState::Planned => "planned, may not exist yet",
            SpaceState::Disputed => DISPUTED,
        };
        let source = space.entries().last().unwrap_or(FABLABS_URL).to_string();
        space
            .facts
            .insert(0, fact("status", said.to_string(), &source, date));
    }
    all.sort_by_key(|s| {
        (
            s.state,
            std::cmp::Reverse(s.facts.len()),
            s.title.to_lowercase(),
        )
    });
    all
}

impl PartialOrd for SpaceState {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SpaceState {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (*self as u8).cmp(&(*other as u8))
    }
}

/// Ask both directories for the makerspaces of `place`. `date` is today, as `2026-12-28`.
///
/// # Errors
/// Neither directory gave a usable answer. If only one failed, it is named in `problems`.
pub fn search(place: &Place, date: &str, ask: Ask) -> Result<Found, String> {
    let [s, w, n, e] = place.area;
    let query = format!(
        "[out:json][timeout:25];nwr[\"leisure\"=\"hackerspace\"]({s:.5},{w:.5},{n:.5},{e:.5});out center tags {MAX_SPACES};"
    );
    let mut osm_full = false;
    let osm = ask(OSM_URL, &[("data", &query)], true)
        .map_err(|e| format!("OpenStreetMap: {e}"))
        .and_then(|a| read_osm(&a, date))
        .map(|(spaces, full)| {
            osm_full = full;
            spaces
        });
    let labs = ask(FABLABS_URL, &[], false)
        .map_err(|e| format!("fablabs.io: {e}"))
        .and_then(|a| read_fablabs(&a, place, date));
    let mut problems = Vec::new();
    if let (Err(a), Err(b)) = (&osm, &labs) {
        return Err(format!("{a}; {b}"));
    }
    let mut keep = |r: Result<Vec<FoundSpace>, String>| {
        r.unwrap_or_else(|e| {
            problems.push(e);
            Vec::new()
        })
    };
    let (osm, labs) = (keep(osm), keep(labs));
    if osm_full || labs.len() == MAX_SPACES {
        problems.push(format!("only the first {MAX_SPACES} entries were read"));
    }
    Ok(Found {
        place: place.clone(),
        spaces: merge(osm, labs, date),
        problems,
    })
}

/// The prepared pack of the place that was searched, if there is one. A name is not enough, there is
/// a Vienna in Virginia: two of the websites found have to appear in the pack too.
#[must_use]
pub fn prepared<'a>(registry: &'a PackRegistry, found: &Found) -> Option<&'a Pack> {
    let sites: std::collections::BTreeSet<String> = found
        .spaces
        .iter()
        .filter_map(|s| s.fact("website"))
        .filter(|u| !shared(u))
        .map(|u| host(u).to_ascii_lowercase())
        .collect();
    let cities = registry.by_kind(PackKind::City).into_iter();
    cities
        .filter(|p| !p.manifest.id.starts_with("found-"))
        .find(|p| {
            let known: Vec<String> = p
                .manifest
                .sources
                .iter()
                .map(|u| host(u).to_ascii_lowercase())
                .collect();
            sites.iter().filter(|s| known.contains(s)).count() >= 2
        })
}

/// `city.find`: without `pick` the places a name can mean; with it the makerspaces of that one,
/// and with `confirm` they are saved as a city pack.
#[must_use]
pub fn find_json(name: &str, pick: usize, confirm: bool, ask: Ask) -> Value {
    let error = |e: String| serde_json::json!({"error": e});
    let places = match places(name, ask) {
        Ok(p) if p.is_empty() => return error(format!("no town called {name:?} was found")),
        Ok(p) => p,
        Err(e) => return error(e),
    };
    if pick == 0 {
        let list: Vec<Value> = places
            .iter()
            .enumerate()
            .map(|(i, p)| serde_json::json!({"pick": i + 1, "place": p.label()}))
            .collect();
        return serde_json::json!({
            "places": list,
            "next": "call again with the pick of the right place",
            "credit": CREDIT,
        });
    }
    let Some(place) = places.get(pick - 1) else {
        return error(format!("pick is 1 to {}", places.len()));
    };
    let date = chrono::Local::now().date_naive().to_string();
    let found = match search(place, &date, ask) {
        Ok(f) => f,
        Err(e) => return error(e),
    };
    let mut out = serde_json::json!({
        "place": place.label(),
        "id": place.pack_id(),
        "spaces": found.spaces,
        "problems": found.problems,
        "checked": date,
        "note": "Entries of public directories, not checked by anyone. Ask the place before you go.",
        "credit": CREDIT,
        "saved": false,
    });
    if let Some(pack) = prepared(&crate::packs::load_layers(None).0, &found) {
        out["prepared"] = pack.manifest.id.clone().into();
    }
    if confirm {
        match crate::packs::user_packs_dir()
            .ok_or_else(|| "there is no pack folder to save in".to_string())
            .and_then(|dir| save(&found, &dir))
        {
            Ok((path, _)) => {
                out["saved"] = true.into();
                out["path"] = path.to_string_lossy().replace('\\', "/").into();
                out["next"] =
                    format!("make it the home city: city home {}", place.pack_id()).into();
            }
            Err(e) => out["error"] = e.into(),
        }
    }
    out
}
