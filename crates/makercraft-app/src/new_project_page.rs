//! New Project page (`BenchTab::NewProject`): describe an electronics project (what it is,
//! processor board, power supply and runtime, display, sensors, actuators, microphone and
//! speaker, for a robot its type, drive base or legs, mast and appendages, size and weight
//! limits, case) and
//! create its folder as a build pack. The files are written by `makercraft_core::project_new`.
//!
//! Every label on the page is a catalog row (`np.*` in `makercraft-core/i18n/*.tsv`), and so
//! are the reasons `project_new` gives for refusing a project (`np.err.*`). The files the
//! page writes are English.

use crate::skin_bridge;
use eframe::egui;
use makercraft_core::builds::Limits;
use makercraft_core::i18n::{self, tr};
use makercraft_core::project_new::{
    parse_sensors, scaffold_project, slug, Choice, NewProjectSpec, APPENDAGE_ENDS, AUDIO, BOARDS,
    CASES, DECORATIONS, DISPLAYS, DRIVES, MASTS, MAX_LIMBS, POWER, ROBOTS,
};
use std::path::{Path, PathBuf};

pub struct NewProjectState {
    name: String,
    what: String,
    board: String,
    case: String,
    power: String,
    display: String,
    sensors: String,
    actuators: String,
    audio: String,
    /// Robot type; "none" hides drive base, legs, mast and appendages.
    robot: String,
    drive: String,
    legs: u32,
    mast: String,
    appendages: u32,
    appendage_end: String,
    /// One tick per entry of `DECORATIONS`.
    decorations: Vec<bool>,
    /// Further decoration as free text.
    decoration_other: String,
    // Limits as typed; empty means not set.
    max_length: String,
    max_width: String,
    max_height: String,
    max_weight: String,
    runtime: String,
    notes: String,
    /// Folder the project folder is created in.
    parent: String,
    error: Option<String>,
}

impl Default for NewProjectState {
    fn default() -> Self {
        let parent = std::env::var("USERPROFILE")
            .map(|home| {
                Path::new(&home)
                    .join("Documents")
                    .join("MakerCraft")
                    .join("projects")
                    .display()
                    .to_string()
            })
            .unwrap_or_default();
        Self {
            name: String::new(),
            what: String::new(),
            board: "esp32".to_string(),
            case: "printed".to_string(),
            power: "usb".to_string(),
            display: "none".to_string(),
            sensors: String::new(),
            actuators: String::new(),
            audio: "none".to_string(),
            robot: "none".to_string(),
            drive: "diff2".to_string(),
            legs: 4,
            mast: "none".to_string(),
            appendages: 0,
            appendage_end: "gripper".to_string(),
            decorations: vec![false; DECORATIONS.len()],
            decoration_other: String::new(),
            max_length: String::new(),
            max_width: String::new(),
            max_height: String::new(),
            max_weight: String::new(),
            runtime: String::new(),
            notes: String::new(),
            parent,
            error: None,
        }
    }
}

/// The label of a choice in the active language: row `np.<group>.<id>`, or the English
/// label from `project_new` when the catalog has no such row.
fn choice_label(group: &str, c: &Choice) -> String {
    let key = format!("np.{group}.{}", c.id);
    let text = tr(&key);
    if text == key {
        c.label.to_string()
    } else {
        text
    }
}

/// A selection list. `group` is both the widget id and the catalog group of its labels.
fn choice_combo(ui: &mut egui::Ui, group: &str, list: &'static [Choice], id: &mut String) {
    let label = list
        .iter()
        .find(|c| c.id == id.as_str())
        .map_or_else(|| tr("np.choose"), |c| choice_label(group, c));
    egui::ComboBox::from_id_salt(("np", group))
        .selected_text(label)
        .width(330.0)
        .show_ui(ui, |ui| {
            for c in list {
                if ui
                    .selectable_label(c.id == id.as_str(), choice_label(group, c))
                    .clicked()
                {
                    *id = c.id.to_string();
                }
            }
        });
}

/// An optional whole number above zero: empty text is "not set". `label_id` is the catalog
/// row of the field's label.
fn whole_number(label_id: &str, text: &str) -> Result<Option<u32>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<u32>() {
        Ok(n) if n > 0 => Ok(Some(n)),
        _ => {
            let label = tr(label_id);
            Err(i18n::fmt(
                &tr("np.err.number"),
                &[("label", label.trim_end_matches(':')), ("text", text)],
            ))
        }
    }
}

fn number_field(ui: &mut egui::Ui, label_id: &str, unit: &str, text: &mut String) {
    ui.label(tr(label_id));
    ui.add(egui::TextEdit::singleline(text).desired_width(70.0));
    ui.label(unit);
}

/// One card of the form. `id` names the catalog rows `np.<id>.title` and, with `hint`,
/// `np.<id>.hint`.
fn section(ui: &mut egui::Ui, id: &str, hint: bool, body: impl FnOnce(&mut egui::Ui)) {
    let ink = skin_bridge::ink(ui.ctx());
    let border = skin_bridge::palette(ui.ctx()).card_border;
    skin_bridge::accent_card(ui, border, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            egui::RichText::new(tr(&format!("np.{id}.title")))
                .size(17.0)
                .strong()
                .color(ink.heading),
        );
        if hint {
            ui.label(
                egui::RichText::new(tr(&format!("np.{id}.hint")))
                    .size(13.0)
                    .color(ink.muted),
            );
        }
        ui.add_space(4.0);
        body(ui);
    });
    ui.add_space(8.0);
}

impl NewProjectState {
    fn spec(&self) -> Result<NewProjectSpec, String> {
        let limits = Limits {
            max_length_mm: whole_number("np.max_length", &self.max_length)?,
            max_width_mm: whole_number("np.max_width", &self.max_width)?,
            max_height_mm: whole_number("np.max_height", &self.max_height)?,
            max_weight_g: whole_number("np.max_weight", &self.max_weight)?,
            runtime_h: whole_number("np.runtime", &self.runtime)?,
        };
        // Mast and appendages only count for a robot.
        let is_robot = self.robot != "none";
        let mast = if is_robot {
            self.mast.clone()
        } else {
            String::new()
        };
        let appendages = if is_robot { self.appendages } else { 0 };
        Ok(NewProjectSpec {
            name: self.name.clone(),
            what: self.what.clone(),
            board: self.board.clone(),
            case: self.case.clone(),
            power: self.power.clone(),
            display: self.display.clone(),
            sensors: parse_sensors(&self.sensors),
            actuators: parse_sensors(&self.actuators),
            audio: self.audio.clone(),
            robot: self.robot.clone(),
            drive: self.drive.clone(),
            legs: self.legs,
            appendages,
            appendage_end: self.appendage_end.clone(),
            decorations: DECORATIONS
                .iter()
                .zip(&self.decorations)
                .filter(|(_, on)| **on)
                .map(|(c, _)| c.id.to_string())
                .chain(parse_sensors(&self.decoration_other))
                .collect(),
            mast,
            limits,
            notes: self.notes.clone(),
        })
    }

    /// Draws the page. Returns the new project folder in the frame it was created.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Option<PathBuf> {
        let mut created = None;
        egui::ScrollArea::vertical()
            .id_salt("new_project_scroll")
            .show(ui, |ui| {
                ui.heading(tr("tab.new_project"));
                ui.small(tr("np.intro"));
                ui.add_space(8.0);

                section(ui, "what", true, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(tr("np.name"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.name)
                                .desired_width(320.0)
                                .hint_text(tr("np.name.example")),
                        );
                    });
                    ui.add(
                        egui::TextEdit::multiline(&mut self.what)
                            .desired_width(f32::INFINITY)
                            .desired_rows(2)
                            .hint_text(tr("np.what.example")),
                    );
                });

                section(ui, "board", true, |ui| {
                    choice_combo(ui, "board", BOARDS, &mut self.board);
                });
                section(ui, "power", true, |ui| {
                    choice_combo(ui, "power", POWER, &mut self.power);
                    ui.horizontal(|ui| {
                        number_field(ui, "np.runtime", "h", &mut self.runtime);
                    });
                });
                section(ui, "display", false, |ui| {
                    choice_combo(ui, "display", DISPLAYS, &mut self.display);
                });
                section(ui, "sensors", true, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.sensors)
                            .desired_width(f32::INFINITY)
                            .desired_rows(2)
                            .hint_text(tr("np.sensors.example")),
                    );
                });
                section(ui, "actuators", true, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.actuators)
                            .desired_width(f32::INFINITY)
                            .desired_rows(2)
                            .hint_text(tr("np.actuators.example")),
                    );
                });
                section(ui, "audio", false, |ui| {
                    choice_combo(ui, "audio", AUDIO, &mut self.audio);
                });
                section(ui, "robot", true, |ui| {
                    choice_combo(ui, "robot", ROBOTS, &mut self.robot);
                    if self.robot == "none" {
                        return;
                    }
                    if self.robot == "wheeled" {
                        ui.horizontal(|ui| {
                            ui.label(tr("np.drive"));
                            // The first entry is "no drive base", which a wheeled robot cannot have.
                            choice_combo(ui, "drive", &DRIVES[1..], &mut self.drive);
                        });
                    }
                    if self.robot == "legged" {
                        ui.horizontal(|ui| {
                            ui.label(tr("np.legs"));
                            ui.add(egui::DragValue::new(&mut self.legs).range(1..=MAX_LIMBS));
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label(tr("np.mast"));
                        choice_combo(ui, "mast", MASTS, &mut self.mast);
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("np.appendages"));
                        ui.add(egui::DragValue::new(&mut self.appendages).range(0..=MAX_LIMBS));
                        if self.appendages > 0 {
                            ui.label(tr("np.appendage_end"));
                            choice_combo(ui, "end", APPENDAGE_ENDS, &mut self.appendage_end);
                        }
                    });
                });
                section(ui, "limits", true, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        number_field(ui, "np.max_length", "mm", &mut self.max_length);
                        ui.add_space(10.0);
                        number_field(ui, "np.max_width", "mm", &mut self.max_width);
                        ui.add_space(10.0);
                        number_field(ui, "np.max_height", "mm", &mut self.max_height);
                        ui.add_space(10.0);
                        number_field(ui, "np.max_weight", "g", &mut self.max_weight);
                    });
                });
                section(ui, "case", false, |ui| {
                    choice_combo(ui, "case", CASES, &mut self.case);
                });
                section(ui, "decoration", true, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (c, on) in DECORATIONS.iter().zip(self.decorations.iter_mut()) {
                            ui.checkbox(on, choice_label("deco", c));
                            ui.add_space(8.0);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("np.decoration.other"));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.decoration_other)
                                .desired_width(420.0)
                                .hint_text(tr("np.decoration.example")),
                        );
                    });
                });
                section(ui, "notes", true, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.notes)
                            .desired_width(f32::INFINITY)
                            .desired_rows(2),
                    );
                });

                section(ui, "where", true, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.parent).desired_width(420.0));
                        if ui.button(tr("np.browse")).clicked() {
                            if let Some(dir) = rfd::FileDialog::new()
                                .set_title(tr("np.browse.title"))
                                .pick_folder()
                            {
                                self.parent = dir.display().to_string();
                            }
                        }
                    });
                    let id = slug(&self.name);
                    if !id.is_empty() && !self.parent.trim().is_empty() {
                        ui.monospace(
                            Path::new(self.parent.trim())
                                .join(&id)
                                .display()
                                .to_string(),
                        );
                    }
                });

                if let Some(err) = &self.error {
                    ui.colored_label(skin_bridge::ink(ui.ctx()).danger, err);
                }
                if ui
                    .add_sized([180.0, 32.0], egui::Button::new(tr("np.create")))
                    .clicked()
                {
                    if self.parent.trim().is_empty() {
                        self.error = Some(tr("np.err.no_folder"));
                    } else {
                        let made = self.spec().and_then(|spec| {
                            scaffold_project(Path::new(self.parent.trim()), &spec)
                        });
                        match made {
                            Ok(dir) => {
                                let parent = std::mem::take(&mut self.parent);
                                *self = Self {
                                    parent,
                                    ..Self::default()
                                };
                                created = Some(dir);
                            }
                            Err(e) => self.error = Some(e),
                        }
                    }
                }
                ui.add_space(12.0);
            });
        created
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_core::i18n::Lang;

    fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_string()),
            egui::Shape::Vec(list) => list.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }

    /// Every text the page draws for a legged robot with appendages, in one language.
    fn page_texts(lang: Lang) -> Vec<String> {
        i18n::set_active(lang);
        let ctx = egui::Context::default();
        let mut state = NewProjectState {
            robot: "legged".to_string(),
            appendages: 2,
            ..NewProjectState::default()
        };
        let mut texts = Vec::new();
        // Two frames: the first one only measures the scroll area.
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1400.0, 6000.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let _ = state.ui(ui);
            });
            // Nothing paints here, so the font texture is not uploaded anywhere.
            output.textures_delta.clear();
            texts.clear();
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut texts);
            }
        }
        texts
    }

    // One test for both languages: the active language is process-wide.
    #[test]
    fn page_is_drawn_from_the_catalog_in_english_and_german() {
        let _lang = crate::LANG_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let de = page_texts(Lang::De);
        let en = page_texts(Lang::En);
        let has = |texts: &[String], want: &str| texts.iter().any(|t| t == want);
        for want in [
            "Neues Projekt",
            "Prozessorplatine",
            "Laufzeit:",
            "Roboter auf Beinen",
            "Beine:",
            "Gliedmaßen:",
            "Greifer (zwei Backen)",
            "Größe und Gewicht",
            "Max. Höhe:",
            "Zierkacheln",
            "Sonstiges:",
            "Durchsuchen...",
            "Projekt anlegen",
        ] {
            assert!(has(&de, want), "German page lacks \"{want}\": {de:?}");
        }
        for want in [
            "New Project",
            "Processor board",
            "Robot, legged",
            "Legs:",
            "Size and weight",
            "Decorative tiles",
            "Create project",
        ] {
            assert!(has(&en, want), "English page lacks \"{want}\": {en:?}");
            assert!(!has(&de, want), "German page still shows \"{want}\"");
        }
        assert_eq!(en.len(), de.len(), "same number of texts in both languages");
    }
}
