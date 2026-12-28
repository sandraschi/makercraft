//! The Makerspaces page: the home city, what its pack says, and the search for other cities.

use super::makerspaces_seen::{Act, SeenForm, SharePart};
use crate::reference_views::GuideSubTab;
use crate::*;
use makercraft_core::builds::Process;
use makercraft_core::city_find::{self, Found, FoundSpace, Place};
use makercraft_core::city_seen;
use makercraft_core::home_city::{self, CityView, SpaceView};
use makercraft_core::i18n::{fmt, tr};
use makercraft_core::packs::{load_layers, Confidence, Fact, FactFile, PackKind};
use std::sync::mpsc::{Receiver, TryRecvError};

/// Facts shown on a card at once, in this order. The rest is one click away.
const MAIN_FACTS: &[&str] = &[
    "status",
    "address",
    "website",
    "opening_hours",
    "focus",
    "what_it_is",
    "access",
    "first_visit",
    "pricing",
    "briefings",
    "good_for",
];

/// An answer of the search thread.
enum Answer {
    Places(Result<Vec<Place>, String>),
    Spaces(Result<Found, String>),
}

/// What the page remembers between frames.
#[derive(Default)]
pub(crate) struct MakerspacesPage {
    /// Home city the fields below were read for; `None` before the first read.
    read_for: Option<String>,
    /// Id and title of every city pack.
    pub(crate) cities: Vec<(String, String)>,
    city: Option<CityView>,
    /// The home city has no pack any more.
    missing: bool,
    pub(crate) search_open: bool,
    query: String,
    waiting: Option<Receiver<Answer>>,
    places: Vec<Place>,
    found: Option<Found>,
    /// Id and title of the prepared pack of the city that was found.
    prepared: Option<(String, String)>,
    message: String,
    pub(crate) seen: SeenForm,
    pub(crate) share: SharePart,
}

impl MakerspacesPage {
    /// Forget what was read, so that the next [`Self::follow`] reads the packs.
    pub(crate) fn read_again(&mut self) {
        self.read_for = None;
    }

    pub(crate) fn has_city(&self) -> bool {
        self.city.is_some()
    }

    /// Read the packs once, and again after the home city changed.
    pub(crate) fn follow(&mut self, home: &str) {
        if self.read_for.as_deref() == Some(home) {
            return;
        }
        self.read_for = Some(home.to_string());
        let registry = load_layers(None).0;
        self.cities = registry
            .by_kind(PackKind::City)
            .iter()
            .map(|p| (p.manifest.id.clone(), p.manifest.title.clone()))
            .collect();
        let picked = home_city::pick(&registry, home, "");
        self.missing = picked.is_err();
        self.city = picked.ok().flatten().map(home_city::view);
    }

    /// Places of the home city that can be worked at.
    pub(crate) fn open_spaces(&self) -> Vec<String> {
        let spaces = self.city.iter().flat_map(|c| &c.spaces);
        spaces
            .filter(|s| !s.can.shut)
            .map(|s| s.can.title.clone())
            .collect()
    }

    /// Name of the home city for a menu.
    pub(crate) fn home_title(&self, home: &str) -> String {
        if home.is_empty() {
            return tr("ms.not_chosen");
        }
        if home == home_city::NO_CITY {
            return tr("ms.none");
        }
        self.cities
            .iter()
            .find(|(id, _)| id == home)
            .map_or_else(|| home.to_string(), |(_, title)| title.clone())
    }

    /// Run a search beside the window, so the window does not freeze.
    fn ask(&mut self, ctx: &egui::Context, job: impl FnOnce() -> Answer + Send + 'static) {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // The page may be gone; then nobody needs the answer.
            let _ = tx.send(job());
            ctx.request_repaint();
        });
        self.waiting = Some(rx);
        self.message.clear();
    }

    fn poll(&mut self) {
        let Some(rx) = &self.waiting else { return };
        let answer = match rx.try_recv() {
            Ok(a) => a,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.waiting = None;
                self.message = tr("ms.broke_off");
                return;
            }
        };
        self.waiting = None;
        match answer {
            Answer::Places(Ok(p)) if p.is_empty() => {
                self.message = fmt(&tr("ms.no_place"), &[("name", self.query.trim())]);
            }
            Answer::Places(Ok(p)) => self.places = p,
            Answer::Spaces(Ok(f)) => {
                self.prepared = city_find::prepared(&load_layers(None).0, &f)
                    .map(|p| (p.manifest.id.clone(), p.manifest.title.clone()));
                self.found = Some(f);
            }
            Answer::Places(Err(e)) | Answer::Spaces(Err(e)) => self.message = e,
        }
    }
}

pub(crate) fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let palette = skin_bridge::palette(ui.ctx());
    craft_biz_ui::skins::skin_card(ui, &palette, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
    ui.add_space(8.0);
}

pub(crate) fn heading(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(egui::RichText::new(text).size(18.0).strong());
}

pub(crate) fn colored(ui: &mut egui::Ui, color: egui::Color32, text: impl Into<String>) {
    ui.label(egui::RichText::new(text).size(15.0).color(color));
}

/// The name of a fact in the active language, or its key in plain letters.
pub(crate) fn key_label(key: &str) -> String {
    let id = format!("ms.key.{key}");
    let label = tr(&id);
    if label != id {
        return label;
    }
    let mut words = key.replace('_', " ");
    if let Some(first) = words.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    words
}

fn site(url: &str) -> &str {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.split('/').next().unwrap_or(rest)
}

fn is_web(text: &str) -> bool {
    text.starts_with("https://") || text.starts_with("http://")
}

fn fact_line(ui: &mut egui::Ui, fact: &Fact) {
    ui.horizontal_wrapped(|ui| {
        let ink = skin_bridge::ink(ui.ctx());
        colored(ui, ink.muted, format!("{}:", key_label(&fact.key)));
        if is_web(&fact.value) {
            ui.hyperlink_to(
                egui::RichText::new(site(&fact.value)).size(15.0),
                &fact.value,
            )
            .on_hover_text(&fact.value);
        } else {
            body_text(ui, &fact.value);
        }
    });
}

fn fact_source(ui: &mut egui::Ui, fact: &Fact) {
    ui.horizontal_wrapped(|ui| {
        let ink = skin_bridge::ink(ui.ctx());
        let (color, sure) = match fact.confidence {
            Confidence::OnSite => (ink.ok, "ms.sure.on_site"),
            Confidence::Published => (ink.ok, "ms.sure.published"),
            Confidence::Unconfirmed => (ink.warn, "ms.sure.unconfirmed"),
        };
        ui.label(egui::RichText::new(tr(sure)).color(color));
        ui.label(&fact.checked);
        if fact.source == city_seen::SEEN && fact.confidence == Confidence::OnSite {
            ui.label(tr("ms.seen.by_you"));
        } else if fact.source == city_seen::SEEN_BY_OTHERS {
            ui.label(tr("ms.seen.by_others"));
        } else if is_web(&fact.source) {
            ui.hyperlink_to(site(&fact.source), &fact.source)
                .on_hover_text(&fact.source);
        } else {
            // In its own words, so that no text from a file passes for one of the app.
            ui.label(fmt(&tr("ms.source"), &[("text", &fact.source)]));
        }
        if let Some(note) = &fact.note {
            ui.label(note);
        }
    });
}

fn machine_names(list: &[Process]) -> String {
    let names: Vec<String> = list
        .iter()
        // A microcontroller is flashed at home.
        .filter(|p| **p != Process::Flash)
        .map(|p| tr(&format!("ms.do.{}", p.as_str())))
        .collect();
    names.join(", ")
}

/// One place. With a form its facts can be confirmed and corrected.
pub(crate) fn space_card(
    ui: &mut egui::Ui,
    id: &str,
    space: &SpaceView,
    mut form: Option<&mut SeenForm>,
) -> Option<Act> {
    let mut act = None;
    card(ui, |ui| {
        let ink = skin_bridge::ink(ui.ctx());
        heading(ui, &space.can.title);
        let sure: Vec<Process> = space
            .can
            .processes
            .iter()
            .filter(|p| !space.can.ask_first.contains(p))
            .copied()
            .collect();
        if !space.can.shut {
            let (sure, ask) = (machine_names(&sure), machine_names(&space.can.ask_first));
            if !sure.is_empty() {
                colored(ui, ink.ok, fmt(&tr("ms.can"), &[("list", &sure)]));
            }
            if !ask.is_empty() {
                colored(ui, ink.warn, fmt(&tr("ms.ask"), &[("list", &ask)]));
            }
            if sure.is_empty() && ask.is_empty() {
                colored(ui, ink.muted, tr("ms.no_machines"));
            }
        }
        for key in MAIN_FACTS {
            if let Some(fact) = space.facts.iter().find(|f| f.key == *key) {
                fact_line(ui, fact);
            }
        }
        let count = space.facts.len().to_string();
        egui::CollapsingHeader::new(fmt(&tr("ms.all_facts"), &[("n", &count)]))
            .id_salt(("ms_facts", id))
            .show(ui, |ui| {
                if let Some(form) = &mut form {
                    form.day_row(ui, id);
                }
                for fact in &space.facts {
                    fact_line(ui, fact);
                    fact_source(ui, fact);
                    if let Some(form) = &mut form {
                        act = form.fact_row(ui, space, fact).or(act.take());
                    }
                    ui.add_space(4.0);
                }
                if let Some(form) = &mut form {
                    act = form.add_row(ui, space).or(act.take());
                }
            });
    });
    act
}

fn found_view(space: &FoundSpace) -> SpaceView {
    let file = FactFile {
        title: Some(space.title.clone()),
        fact: space.facts.clone(),
    };
    SpaceView {
        can: makercraft_core::planner::capabilities("", &file),
        facts: file.fact,
        corrected: Vec::new(),
    }
}

impl MakerCraftApp {
    /// Make `id` the home city, everywhere at once.
    pub(crate) fn use_city(&mut self, id: &str) {
        if let Err(e) = home_city::save(id, &BenchConfig::default_path()) {
            self.status_msg = Self::status_text("save_failed", &[("error", &e)]);
            return;
        }
        self.bench_cfg.home_city = id.to_string();
        self.makerspaces.read_for = None;
        self.makerspaces.follow(id);
        // The last plan was made for another city.
        self.project_tab.workbench.plan_json = None;
        let title = self.makerspaces.home_title(id);
        self.status_msg = Self::status_text("home_city", &[("name", &title)]);
    }

    /// The page with its two halves: where to make things, and what to buy.
    pub(crate) fn page_makerspaces_and_buying(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (tab, id) in [
                (GuideSubTab::Makerspaces, "ms.title"),
                (GuideSubTab::BuyingMatrix, "ms.tab_buying"),
            ] {
                ui.selectable_value(&mut self.buying_guide.sub_tab, tab, tr(id));
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt((
                "makerspaces_scroll",
                self.buying_guide.sub_tab == GuideSubTab::Makerspaces,
            ))
            .show(ui, |ui| match self.buying_guide.sub_tab {
                GuideSubTab::Makerspaces => self.page_makerspaces(ui),
                GuideSubTab::BuyingMatrix => render_buying_matrices(ui, &mut self.buying_guide),
            });
    }

    pub(crate) fn page_makerspaces(&mut self, ui: &mut egui::Ui) {
        self.makerspaces.follow(&self.bench_cfg.home_city);
        self.makerspaces.poll();
        big_heading(ui, &tr("ms.title"));
        ui.add_space(6.0);
        self.city_row(ui);
        ui.add_space(8.0);
        self.makerspaces.seen.open_row(ui);
        self.share_view(ui);
        if self.makerspaces.search_open {
            self.city_search(ui);
        }
        if self.makerspaces.missing {
            let ink = skin_bridge::ink(ui.ctx());
            let name = [("name", self.bench_cfg.home_city.as_str())];
            colored(ui, ink.warn, fmt(&tr("ms.missing"), &name));
            return;
        }
        let Some(city) = &self.makerspaces.city else {
            card(ui, |ui| {
                heading(ui, tr("ms.start"));
                body_text(ui, &tr("ms.start_text"));
            });
            return;
        };
        heading(ui, &city.title);
        body_text(ui, &city.description);
        let sum = city.fact_summary;
        let counts = [
            ("on_site", sum.on_site.to_string()),
            ("published", sum.published.to_string()),
            ("unconfirmed", sum.unconfirmed.to_string()),
        ];
        let counts: Vec<(&str, &str)> = counts.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let ink = skin_bridge::ink(ui.ctx());
        colored(ui, ink.muted, fmt(&tr("ms.rests_on"), &counts));
        for problem in &city.problems {
            colored(
                ui,
                ink.warn,
                fmt(&tr("ms.unreadable"), &[("error", problem)]),
            );
        }
        ui.add_space(8.0);
        let mut act = None;
        self.makerspaces.seen.city.clone_from(&city.id);
        for space in &city.spaces {
            let form = &mut self.makerspaces.seen;
            act = space_card(ui, &space.can.space_id, space, Some(form)).or(act);
        }
        card(ui, |ui| {
            heading(ui, tr("ms.before"));
            for id in ["ms.before_1", "ms.before_2", "ms.before_3"] {
                body_text(ui, &tr(id));
            }
        });
        for (i, page) in city.howto.iter().enumerate() {
            let title = page.lines().next().unwrap_or("").trim_start_matches('#');
            egui::CollapsingHeader::new(title.trim())
                .id_salt(("ms_howto", i))
                .show(ui, |ui| {
                    let rest = page.split_once('\n').map_or("", |(_, rest)| rest);
                    body_text(ui, rest.trim());
                });
        }
        if let Some(act) = act {
            self.city_act(&act);
        }
    }

    /// Choice of the home city, and the button that opens the search.
    fn city_row(&mut self, ui: &mut egui::Ui) {
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            body_text(ui, &tr("ms.home"));
            chosen = city_combo(ui, "ms_home", &self.makerspaces, &self.bench_cfg.home_city);
            if ui.button(tr("ms.find")).clicked() {
                self.makerspaces.search_open = !self.makerspaces.search_open;
            }
            self.share_menu(ui);
        });
        if let Some(id) = chosen {
            self.use_city(&id);
        }
    }

    fn city_search(&mut self, ui: &mut egui::Ui) {
        let mut save = false;
        let mut prepared = None;
        let page = &mut self.makerspaces;
        card(ui, |ui| {
            let ink = skin_bridge::ink(ui.ctx());
            heading(ui, tr("ms.find"));
            body_text(ui, &tr("ms.find_text"));
            colored(
                ui,
                ink.muted,
                fmt(&tr("ms.privacy"), &[("hosts", city_find::HOSTS)]),
            );
            let mut start = false;
            ui.horizontal_wrapped(|ui| {
                let field = ui.add_enabled(
                    page.waiting.is_none(),
                    egui::TextEdit::singleline(&mut page.query)
                        .hint_text(tr("ms.name_hint"))
                        .desired_width(260.0),
                );
                start = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let ready = page.waiting.is_none() && !page.query.trim().is_empty();
                start |= ui
                    .add_enabled(ready, egui::Button::new(tr("ms.search")))
                    .clicked();
                start &= ready;
                if page.waiting.is_some() {
                    ui.spinner();
                    body_text(ui, &tr("ms.searching"));
                }
            });
            if start {
                page.places.clear();
                page.found = None;
                let name = page.query.clone();
                page.ask(ui.ctx(), move || {
                    Answer::Places(city_find::places(&name, &makercraft_hal::web::ask))
                });
            }
            if !page.message.is_empty() {
                colored(ui, ink.warn, &page.message);
            }
            if !page.places.is_empty() {
                body_text(ui, &tr("ms.which"));
                let mut wanted = None;
                ui.horizontal_wrapped(|ui| {
                    for place in &page.places {
                        let is_shown = page.found.as_ref().is_some_and(|f| f.place == *place);
                        let button = egui::Button::new(place.label()).selected(is_shown);
                        if ui.add_enabled(page.waiting.is_none(), button).clicked() {
                            wanted = Some(place.clone());
                        }
                    }
                });
                if let Some(place) = wanted {
                    page.found = None;
                    page.ask(ui.ctx(), move || {
                        let date = chrono::Local::now().date_naive().to_string();
                        Answer::Spaces(city_find::search(&place, &date, &makercraft_hal::web::ask))
                    });
                }
            }
            let Some(found) = &page.found else { return };
            ui.add_space(6.0);
            let count = found.spaces.len().to_string();
            let label = found.place.label();
            heading(ui, fmt(&tr("ms.found"), &[("n", &count), ("name", &label)]));
            if let Some((id, title)) = &page.prepared {
                body_text(ui, &tr("ms.prepared"));
                if ui.button(title).clicked() {
                    prepared = Some(id.clone());
                }
            }
            for problem in &found.problems {
                colored(
                    ui,
                    ink.warn,
                    fmt(&tr("ms.incomplete"), &[("error", problem)]),
                );
            }
            if found.spaces.is_empty() {
                body_text(ui, &tr("ms.found_none"));
                return;
            }
            colored(ui, ink.warn, tr("ms.unchecked"));
            if ui.button(tr("ms.save")).clicked() {
                save = true;
            }
        });
        if let Some(id) = prepared {
            self.makerspaces.search_open = false;
            self.use_city(&id);
            return;
        }
        if save {
            self.save_found_city();
            return;
        }
        if let Some(found) = &self.makerspaces.found {
            for (i, space) in found.spaces.iter().enumerate() {
                space_card(ui, &format!("found-{i}"), &found_view(space), None);
            }
            let ink = skin_bridge::ink(ui.ctx());
            colored(
                ui,
                ink.muted,
                fmt(&tr("ms.credit"), &[("names", city_find::CREDIT)]),
            );
            ui.separator();
        }
    }

    fn save_found_city(&mut self) {
        let Some(found) = &self.makerspaces.found else {
            return;
        };
        let saved = makercraft_core::packs::user_packs_dir()
            .ok_or_else(|| tr("ms.no_folder"))
            .and_then(|dir| city_find::save(found, &dir));
        match saved {
            Ok(_) => {
                let id = found.place.pack_id();
                self.makerspaces.search_open = false;
                self.makerspaces.found = None;
                self.makerspaces.places.clear();
                self.use_city(&id);
            }
            Err(e) => self.makerspaces.message = e,
        }
    }
}

/// Menu of all city packs and "no city". Returns the id of a new choice.
pub(crate) fn city_combo(
    ui: &mut egui::Ui,
    salt: &str,
    page: &MakerspacesPage,
    home: &str,
) -> Option<String> {
    let mut chosen = None;
    egui::ComboBox::from_id_salt(salt)
        .selected_text(page.home_title(home))
        .show_ui(ui, |ui| {
            let none = (home_city::NO_CITY.to_string(), tr("ms.none"));
            for (id, title) in page.cities.iter().chain(std::iter::once(&none)) {
                if ui.selectable_label(id == home, title).clicked() && id != home {
                    chosen = Some(id.clone());
                }
            }
        });
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything the page writes, from a drawing without a window.
    fn shown(app: &mut MakerCraftApp) -> String {
        fn collect(shape: &egui::Shape, out: &mut String) {
            match shape {
                egui::Shape::Text(t) => {
                    out.push_str(t.galley.text());
                    out.push('\n');
                }
                egui::Shape::Vec(all) => all.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let mut out = String::new();
        for _ in 0..3 {
            let size = egui::vec2(1280.0, 3000.0);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            };
            let mut frame = ctx.run_ui(input, |ui| app.page_makerspaces(ui));
            frame.textures_delta.clear();
            out.clear();
            frame
                .shapes
                .iter()
                .for_each(|s| collect(&s.shape, &mut out));
        }
        out
    }

    #[test]
    fn without_a_city_no_makerspace_is_named() {
        let _lock = LANG_TEST_LOCK.lock();
        // Another test may have left German behind.
        makercraft_core::i18n::set_active(makercraft_core::i18n::Lang::En);
        let mut app = MakerCraftApp::new();
        app.bench_cfg.home_city = String::new();
        let page = shown(&mut app);
        assert!(page.contains(&tr("ms.start")), "{page}");
        assert!(!page.contains("Metalab"), "{page}");

        app.bench_cfg.home_city = "vienna".to_string();
        let page = shown(&mut app);
        for text in ["Metalab", "Happylab Wien", "Maker Austria", "900+ m2"] {
            assert!(page.contains(text), "{text} missing in\n{page}");
        }

        app.bench_cfg.home_city = "gone".to_string();
        let page = shown(&mut app);
        assert!(!page.contains("Metalab") && page.contains("gone"), "{page}");
    }

    #[test]
    fn a_search_result_says_that_nobody_checked_it() {
        let _lock = LANG_TEST_LOCK.lock();
        // Another test may have left German behind.
        makercraft_core::i18n::set_active(makercraft_core::i18n::Lang::En);
        let mut app = MakerCraftApp::new();
        app.bench_cfg.home_city = String::new();
        let fact = |key: &str, value: &str| Fact {
            key: key.to_string(),
            value: value.to_string(),
            source: "https://www.openstreetmap.org/node/1".to_string(),
            checked: "2026-12-28".to_string(),
            confidence: Confidence::Unconfirmed,
            note: None,
        };
        app.makerspaces.search_open = true;
        app.makerspaces.found = Some(Found {
            place: Place {
                name: "Lyon".to_string(),
                region: String::new(),
                country: "France".to_string(),
                osm: "r1".to_string(),
                lat: 45.7,
                lon: 4.8,
                area: [45.6, 4.7, 45.8, 4.9],
            },
            spaces: vec![FoundSpace {
                title: "Atelier".to_string(),
                state: city_find::SpaceState::Listed,
                at: None,
                facts: vec![fact("laser", "Laser cutting")],
            }],
            problems: vec!["fablabs.io: no answer in time".to_string()],
        });
        let page = shown(&mut app);
        for text in [
            tr("ms.unchecked"),
            "Atelier".to_string(),
            "no answer in time".to_string(),
            fmt(&tr("ms.ask"), &[("list", &tr("ms.do.laser"))]),
        ] {
            assert!(page.contains(&text), "{text} missing in\n{page}");
        }
    }

    #[test]
    fn a_fact_without_a_label_shows_its_key_in_plain_letters() {
        let _lock = LANG_TEST_LOCK.lock();
        // Another test may have left German behind.
        makercraft_core::i18n::set_active(makercraft_core::i18n::Lang::En);
        assert_eq!(key_label("wood_shop_rules"), "Wood shop rules");
        assert_eq!(key_label(""), "");
        assert_eq!(site("https://a.example/b/c"), "a.example");
    }
}
