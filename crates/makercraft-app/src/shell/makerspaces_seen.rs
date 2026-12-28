//! The part of the Makerspaces page where people say what they saw, and share a city.

use super::page_makerspaces::{card, colored, heading, key_label};
use crate::*;
use makercraft_core::city_seen::{self, Corrected, Sighting};
use makercraft_core::city_share::{self, Arrival, Offered};
use makercraft_core::home_city::{self, SpaceView};
use makercraft_core::i18n::{fmt, tr};
use makercraft_core::packs::{load_layers, user_packs_dir, Fact, PackKind};
use std::path::{Path, PathBuf};

/// Things worth adding when the pack does not know them, in the order of the menu.
const TO_ADD: &[&str] = &[
    "status",
    "opening_hours",
    "pricing",
    "access",
    "first_visit",
    "briefings",
    "laser",
    "laser_materials",
    "printer_3d",
    "cnc_milling",
    "wood_shop",
    "metal_shop",
    "electronics",
    "other_machines",
];
/// Facts nobody sees on site.
const NOT_SEEN: &[&str] = &["listed_in", "not_known", "machine_list"];

/// What someone said about a place.
pub(crate) enum Act {
    Say(Sighting),
    TakeBack { space: String, key: String },
}

/// What is being typed. One place at a time.
#[derive(Default)]
pub(crate) struct SeenForm {
    /// Day of the visit, kept while going from fact to fact.
    pub(crate) day: String,
    /// City that is shown now, and the one the form was opened in.
    pub(crate) city: String,
    in_city: String,
    space: String,
    /// Name of the place, for the reader.
    title: String,
    /// The fact being corrected; empty when none is.
    key: String,
    /// Whether `key` is chosen from the menu, for something the pack does not say.
    adding: bool,
    value: String,
    note: String,
    pub(crate) message: String,
}

impl SeenForm {
    fn open(&mut self, space: &SpaceView, key: &str, value: &str, adding: bool) {
        self.in_city.clone_from(&self.city);
        self.space.clone_from(&space.can.space_id);
        self.title.clone_from(&space.can.title);
        self.key = key.to_string();
        self.value = value.to_string();
        self.adding = adding;
        self.note.clear();
        self.message.clear();
    }

    fn close(&mut self) {
        self.key.clear();
        self.adding = false;
        self.value.clear();
        self.note.clear();
        self.message.clear();
    }

    /// Whether something is being typed, about any place.
    fn is_open(&self) -> bool {
        self.adding || !self.key.is_empty()
    }

    /// Whether it is about this place of the city that is shown.
    fn is_about(&self, space: &str) -> bool {
        self.is_open() && self.in_city == self.city && self.space == space
    }

    /// What is being typed, at the top of the page. The place may be folded up, in another city or
    /// gone, and then this is the only way out.
    pub(crate) fn open_row(&mut self, ui: &mut egui::Ui) {
        if !self.is_open() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let ink = skin_bridge::ink(ui.ctx());
            let about = if self.key.is_empty() {
                String::new()
            } else {
                key_label(&self.key)
            };
            let words = [
                ("space", self.title.as_str()),
                ("city", self.in_city.as_str()),
                ("key", about.as_str()),
                ("text", self.value.as_str()),
            ];
            colored(ui, ink.warn, fmt(&tr("ms.seen.open"), &words));
            if ui.button(tr("ms.seen.discard")).clicked() {
                self.close();
            }
        });
    }

    /// A button that would throw away what is being typed waits until that is done.
    fn button(&self, ui: &mut egui::Ui, text: &str) -> egui::Response {
        ui.add_enabled(!self.is_open(), egui::Button::new(tr(text)))
            .on_disabled_hover_text(fmt(&tr("ms.seen.busy"), &[("space", &self.title)]))
    }

    fn sighting(&self, space: &str, key: &str, value: &str) -> Sighting {
        Sighting {
            space: space.to_string(),
            key: key.to_string(),
            value: value.to_string(),
            note: self.note.clone(),
            date: self.day.clone(),
        }
    }

    /// The day of the visit, above the facts of a place.
    pub(crate) fn day_row(&mut self, ui: &mut egui::Ui, space: &str) {
        if self.day.is_empty() {
            self.day = chrono::Local::now().date_naive().to_string();
        }
        body_text(ui, &tr("ms.seen.intro"));
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(tr("ms.seen.day"));
            ui.add(egui::TextEdit::singleline(&mut self.day).desired_width(110.0))
                .labelled_by(label.id);
        });
        if self.space == space && !self.message.is_empty() {
            let ink = skin_bridge::ink(ui.ctx());
            colored(ui, ink.warn, &self.message);
        }
        ui.add_space(4.0);
    }

    /// Text, note and buttons. Returns what was said.
    fn fields(&mut self, ui: &mut egui::Ui, space: &str) -> Option<Act> {
        let mut act = None;
        ui.add(
            egui::TextEdit::multiline(&mut self.value)
                .desired_rows(2)
                .desired_width(ui.available_width().min(620.0))
                .hint_text(tr("ms.seen.value")),
        );
        ui.add(
            egui::TextEdit::singleline(&mut self.note)
                .desired_width(ui.available_width().min(620.0))
                .hint_text(tr("ms.seen.note")),
        );
        ui.horizontal(|ui| {
            let ready = !self.value.trim().is_empty() && !self.key.is_empty();
            if ui
                .add_enabled(ready, egui::Button::new(tr("ms.seen.save")))
                .clicked()
            {
                act = Some(Act::Say(self.sighting(space, &self.key, &self.value)));
            }
            if ui.button(tr("ms.seen.cancel")).clicked() {
                self.close();
            }
        });
        act
    }

    /// Below one fact: what the pack says instead, and the buttons.
    pub(crate) fn fact_row(
        &mut self,
        ui: &mut egui::Ui,
        space: &SpaceView,
        fact: &Fact,
    ) -> Option<Act> {
        let id = &space.can.space_id;
        let corrected = space.corrected.iter().find(|c| c.key == fact.key);
        if let Some(c) = corrected {
            pack_says(ui, c, fact);
        }
        if NOT_SEEN.contains(&fact.key.as_str()) {
            return None;
        }
        if self.is_about(id) && !self.adding && self.key == fact.key {
            return self.fields(ui, id);
        }
        let mut act = None;
        ui.horizontal(|ui| {
            if self
                .button(ui, "ms.seen.true")
                .on_hover_text(fmt(&tr("ms.seen.true_tip"), &[("day", &self.day)]))
                .clicked()
            {
                self.close();
                self.space.clone_from(id);
                act = Some(Act::Say(self.sighting(id, &fact.key, &fact.value)));
            }
            if self.button(ui, "ms.seen.correct").clicked() {
                self.open(space, &fact.key, &fact.value, false);
                if corrected.is_some() {
                    self.note = fact.note.clone().unwrap_or_default();
                }
            }
            if corrected.is_some() && self.button(ui, "ms.seen.back").clicked() {
                self.close();
                self.space.clone_from(id);
                act = Some(Act::TakeBack {
                    space: id.clone(),
                    key: fact.key.clone(),
                });
            }
        });
        act
    }

    /// Below all facts of a place: something the pack does not say.
    pub(crate) fn add_row(&mut self, ui: &mut egui::Ui, space: &SpaceView) -> Option<Act> {
        let id = &space.can.space_id;
        if !(self.is_about(id) && self.adding) {
            if self.button(ui, "ms.seen.add").clicked() {
                self.open(space, "", "", true);
            }
            return None;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("ms.seen.about"));
            let shown = if self.key.is_empty() {
                tr("ms.seen.choose")
            } else {
                key_label(&self.key)
            };
            egui::ComboBox::from_id_salt(("ms_seen_key", id))
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    let new = TO_ADD
                        .iter()
                        .filter(|k| !space.facts.iter().any(|f| f.key == **k));
                    for key in new {
                        ui.selectable_value(&mut self.key, (*key).to_string(), key_label(key));
                    }
                });
        });
        self.fields(ui, id)
    }
}

/// The pack's own words, when they differ from what was seen.
fn pack_says(ui: &mut egui::Ui, corrected: &Corrected, fact: &Fact) {
    let ink = skin_bridge::ink(ui.ctx());
    for f in corrected.pack_says.iter().filter(|f| f.value != fact.value) {
        let words = [("text", f.value.as_str()), ("day", f.checked.as_str())];
        ui.label(egui::RichText::new(fmt(&tr("ms.seen.pack_says"), &words)).color(ink.muted));
    }
}

fn offered_line(ui: &mut egui::Ui, offered: &Offered) {
    let f = &offered.fact;
    let words = [
        ("space", offered.space.as_str()),
        ("key", &key_label(&f.key)),
        ("text", f.value.as_str()),
        ("day", f.checked.as_str()),
    ];
    body_text(ui, &fmt(&tr("ms.share.line"), &words));
    let ink = skin_bridge::ink(ui.ctx());
    for here in offered.here.iter().filter(|h| h.value != f.value) {
        let words = [
            ("text", here.value.as_str()),
            ("day", here.checked.as_str()),
        ];
        ui.label(egui::RichText::new(fmt(&tr("ms.share.here"), &words)).color(ink.muted));
    }
}

/// Names of what does not travel, the first few of them.
fn left_out(list: &[String]) -> Option<String> {
    const SHOWN: usize = 12;
    let first: Vec<&str> = list.iter().take(SHOWN).map(String::as_str).collect();
    let more = if list.len() > SHOWN { " ..." } else { "" };
    let (n, text) = (
        list.len().to_string(),
        format!("{}{more}", first.join("; ")),
    );
    (!list.is_empty()).then(|| fmt(&tr("ms.share.left"), &[("n", &n), ("list", &text)]))
}

/// What a shared pack would bring. `Some(true)` takes it over, `Some(false)` does not.
fn arrival_card(ui: &mut egui::Ui, arrival: &Arrival) -> Option<bool> {
    let mut answer = None;
    card(ui, |ui| {
        let ink = skin_bridge::ink(ui.ctx());
        heading(ui, fmt(&tr("ms.share.brings"), &[("name", &arrival.title)]));
        if arrival.is_empty() {
            body_text(ui, &tr("ms.share.nothing"));
        } else {
            colored(ui, ink.warn, tr("ms.share.trust"));
        }
        if !arrival.new_spaces.is_empty() {
            let names = arrival.new_spaces.join(", ");
            body_text(ui, &fmt(&tr("ms.share.new"), &[("list", &names)]));
        }
        for offered in &arrival.taken {
            offered_line(ui, offered);
        }
        if !arrival.yours_stay.is_empty() {
            colored(ui, ink.muted, tr("ms.share.yours"));
            for offered in &arrival.yours_stay {
                offered_line(ui, offered);
            }
        }
        if let Some(text) = left_out(&arrival.left_out) {
            colored(ui, ink.muted, text);
        }
        ui.horizontal(|ui| {
            if !arrival.is_empty() && ui.button(tr("ms.share.take")).clicked() {
                answer = Some(true);
            }
            if ui.button(tr("ms.seen.cancel")).clicked() {
                answer = Some(false);
            }
        });
    });
    answer
}

fn look_into(from: &Path, confirm: bool) -> Result<Arrival, String> {
    let dir = user_packs_dir().ok_or_else(|| tr("ms.no_folder"))?;
    let today = chrono::Local::now().date_naive();
    city_share::import(from, &load_layers(None).0, &dir, today, confirm)
}

/// A shared pack that was looked into and not taken over yet.
#[derive(Default)]
pub(crate) struct SharePart {
    arrival: Option<(PathBuf, Arrival)>,
    message: String,
}

impl MakerCraftApp {
    /// Read the packs again after something in them changed.
    fn city_changed(&mut self) {
        self.makerspaces.read_again();
        self.makerspaces.follow(&self.bench_cfg.home_city);
        // The last plan may rest on a machine that is gone.
        self.project_tab.workbench.plan_json = None;
    }

    pub(crate) fn city_act(&mut self, act: &Act) {
        let registry = load_layers(None).0;
        let done = match registry.get(PackKind::City, &self.bench_cfg.home_city) {
            None => Err(tr("ms.no_folder")),
            Some(pack) => match act {
                Act::Say(s) => {
                    city_seen::record(pack, s, chrono::Local::now().date_naive()).map(|_| ())
                }
                Act::TakeBack { space, key } => city_seen::take_back(pack, space, key).map(|_| ()),
            },
        };
        match done {
            Ok(()) => {
                self.makerspaces.seen.close();
                self.city_changed();
                self.status_msg = Self::status_text("seen_saved", &[]);
            }
            Err(e) => self.makerspaces.seen.message = e,
        }
    }

    /// The menu beside the home city.
    pub(crate) fn share_menu(&mut self, ui: &mut egui::Ui) {
        let mut send = false;
        let mut take = false;
        ui.menu_button(tr("ms.share"), |ui| {
            let has_city = self.makerspaces.has_city();
            send = ui
                .add_enabled(has_city, egui::Button::new(tr("ms.share.send")))
                .clicked();
            take = ui.button(tr("ms.share.open")).clicked();
            if send || take {
                ui.close();
            }
        });
        if !send && !take {
            return;
        }
        let title = tr(if send {
            "ms.share.send"
        } else {
            "ms.share.open"
        });
        let Some(folder) = rfd::FileDialog::new().set_title(title).pick_folder() else {
            return;
        };
        self.makerspaces.share.message.clear();
        if take {
            self.look_into_shared(&folder);
        } else {
            self.send_city(&folder);
        }
    }

    pub(crate) fn look_into_shared(&mut self, folder: &Path) {
        let share = &mut self.makerspaces.share;
        share.arrival = None;
        match look_into(folder, false) {
            Ok(arrival) => share.arrival = Some((folder.to_path_buf(), arrival)),
            Err(e) => share.message = e,
        }
    }

    fn send_city(&mut self, folder: &Path) {
        let registry = load_layers(None).0;
        let sent = home_city::pick(&registry, "", &self.bench_cfg.home_city)
            .and_then(|pack| pack.ok_or_else(|| tr("ms.missing")))
            .and_then(|pack| city_share::export(pack, folder, true));
        self.makerspaces.share.message = match sent {
            Ok(parcel) => {
                let folder = parcel.folder.display().to_string();
                let count = parcel.seen_on_site.to_string();
                let sent = fmt(&tr("ms.share.sent"), &[("folder", &folder), ("n", &count)]);
                let left = left_out(&parcel.left_out).unwrap_or_default();
                format!("{sent} {left}").trim_end().to_string()
            }
            Err(e) => e,
        };
    }

    /// The answer of the last share, and what a shared pack would bring.
    pub(crate) fn share_view(&mut self, ui: &mut egui::Ui) {
        let share = &mut self.makerspaces.share;
        if !share.message.is_empty() {
            body_text(ui, &share.message);
            ui.add_space(6.0);
        }
        let Some((folder, arrival)) = &share.arrival else {
            return;
        };
        let Some(take) = arrival_card(ui, arrival) else {
            return;
        };
        if !take {
            share.arrival = None;
            return;
        }
        let taken = look_into(folder, true);
        share.arrival = None;
        match taken {
            Ok(arrival) => {
                share.message = fmt(&tr("ms.share.done"), &[("name", &arrival.title)]);
                self.city_changed();
            }
            Err(e) => share.message = e,
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::shell::page_makerspaces::space_card;
    use makercraft_core::packs::builtin_packs;

    /// A window without a screen: it draws, finds a text and clicks on it.
    struct Hand {
        ctx: egui::Context,
        space: SpaceView,
        form: SeenForm,
        texts: Vec<(String, egui::Rect)>,
        time: f64,
    }

    fn collect(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => {
                out.push((t.galley.text().to_string(), t.visual_bounding_rect()));
            }
            egui::Shape::Vec(all) => all.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }

    impl Hand {
        fn draw(&mut self, events: Vec<egui::Event>) -> Option<Act> {
            self.time += 0.5;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1200.0, 6000.0),
                )),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let mut act = None;
            let (space, form) = (&self.space, &mut self.form);
            let mut frame = self.ctx.run_ui(input, |ui| {
                act = space_card(ui, "place", space, Some(&mut *form)).or(act.take());
            });
            // Nothing is shown, so nobody needs the letters as pictures.
            frame.textures_delta.clear();
            self.texts.clear();
            for s in &frame.shapes {
                collect(&s.shape, &mut self.texts);
            }
            act
        }

        /// Click on the `nth` place where `text` stands.
        fn click(&mut self, text: &str, nth: usize) -> Option<Act> {
            self.draw(vec![]);
            let mut places = self.texts.iter().filter(|(t, _)| t == text);
            let pos = places.nth(nth).expect(text).1.center();
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let mut act = self.draw(vec![egui::Event::PointerMoved(pos)]);
            act = self.draw(vec![button(true)]).or(act);
            act = self.draw(vec![button(false)]).or(act);
            // Let the part that opens finish opening.
            for _ in 0..3 {
                act = self.draw(vec![]).or(act);
            }
            act
        }

        fn shows(&self, text: &str) -> bool {
            self.texts.iter().any(|(t, _)| t.contains(text))
        }
    }

    #[test]
    fn facts_are_confirmed_corrected_and_added_by_clicking() {
        let _lock = LANG_TEST_LOCK.lock();
        makercraft_core::i18n::set_active(makercraft_core::i18n::Lang::En);
        let packs = builtin_packs();
        let london = packs.iter().find(|p| p.manifest.id == "london");
        let city = home_city::view(london.expect("london"));
        let space = city.spaces[0].clone();
        let first = space.facts[0].clone();
        let count = space.facts.len().to_string();
        let mut hand = Hand {
            ctx: egui::Context::default(),
            space,
            form: SeenForm::default(),
            texts: Vec::new(),
            time: 0.0,
        };
        hand.click(&fmt(&tr("ms.all_facts"), &[("n", &count)]), 0);
        assert!(hand.shows("Were you there?"));

        let Some(Act::Say(s)) = hand.click("Still true", 0) else {
            panic!("a click on Still true says something");
        };
        assert_eq!((&s.key, &s.value), (&first.key, &first.value));
        assert_eq!(s.date, chrono::Local::now().date_naive().to_string());

        assert!(hand.click("Correct", 0).is_none());
        assert_eq!(hand.form.key, first.key);
        hand.form.value = "Something else".to_string();
        // Nothing else can be pressed now, so the text stays.
        assert!(hand.click("Still true", 0).is_none());
        assert_eq!(hand.form.value, "Something else");
        let Some(Act::Say(s)) = hand.click("Save", 0) else {
            panic!("a click on Save says something");
        };
        assert_eq!(
            (s.key.as_str(), s.value.as_str()),
            (first.key.as_str(), "Something else")
        );

        // Also not in another city, and the text can be given up from the top of the page.
        hand.form.city = "paris".to_string();
        assert!(hand.click("Correct", 0).is_none());
        assert_eq!(hand.form.value, "Something else");
        hand.form.city.clear();

        hand.click("Cancel", 0);
        hand.click("Add something you saw", 0);
        assert!(hand.form.adding && hand.shows("choose"));
        assert!(hand.click("Save", 0).is_none(), "nothing to save yet");
    }
}
