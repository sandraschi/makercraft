//! New Project page (`BenchTab::NewProject`): describe an electronics project (what it is,
//! processor board, power supply and runtime, display, sensors, actuators, microphone and
//! speaker, for a robot its type, drive base or legs, mast and appendages, size and weight
//! limits, case) and
//! create its folder as a build pack. The files are written by `makercraft_core::project_new`.

use crate::skin_bridge;
use eframe::egui;
use makercraft_core::builds::Limits;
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

fn choice_combo(ui: &mut egui::Ui, salt: &str, list: &'static [Choice], id: &mut String) {
    let label = list
        .iter()
        .find(|c| c.id == id.as_str())
        .map_or("Choose...", |c| c.label);
    egui::ComboBox::from_id_salt(salt)
        .selected_text(label)
        .width(330.0)
        .show_ui(ui, |ui| {
            for c in list {
                if ui.selectable_label(c.id == id.as_str(), c.label).clicked() {
                    *id = c.id.to_string();
                }
            }
        });
}

/// An optional whole number above zero: empty text is "not set".
fn whole_number(label: &str, text: &str) -> Result<Option<u32>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse::<u32>() {
        Ok(n) if n > 0 => Ok(Some(n)),
        _ => Err(format!(
            "{label}: \"{text}\" is not a whole number above zero. Leave it empty for no limit."
        )),
    }
}

fn number_field(ui: &mut egui::Ui, label: &str, unit: &str, text: &mut String) {
    ui.label(label);
    ui.add(egui::TextEdit::singleline(text).desired_width(70.0));
    ui.label(unit);
}

fn section(ui: &mut egui::Ui, title: &str, hint: &str, body: impl FnOnce(&mut egui::Ui)) {
    let ink = skin_bridge::ink(ui.ctx());
    let border = skin_bridge::palette(ui.ctx()).card_border;
    skin_bridge::accent_card(ui, border, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            egui::RichText::new(title)
                .size(17.0)
                .strong()
                .color(ink.heading),
        );
        if !hint.is_empty() {
            ui.label(egui::RichText::new(hint).size(13.0).color(ink.muted));
        }
        ui.add_space(4.0);
        body(ui);
    });
    ui.add_space(8.0);
}

impl NewProjectState {
    fn spec(&self) -> Result<NewProjectSpec, String> {
        let limits = Limits {
            max_length_mm: whole_number("Max length", &self.max_length)?,
            max_width_mm: whole_number("Max width", &self.max_width)?,
            max_height_mm: whole_number("Max height", &self.max_height)?,
            max_weight_g: whole_number("Max weight", &self.max_weight)?,
            runtime_h: whole_number("Runtime", &self.runtime)?,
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
                ui.heading("New Project");
                ui.small(
                    "Describe the thing you want to build. MakerCraft creates a project folder \
                     with a parts list per assembly, a BOM and a README. It is a starting point: \
                     every part is a line to check, nothing is marked as made.",
                );
                ui.add_space(8.0);

                section(ui, "What it is", "A name and what the thing does.", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.name)
                                .desired_width(320.0)
                                .hint_text("Balcony weather station"),
                        );
                    });
                    ui.add(
                        egui::TextEdit::multiline(&mut self.what)
                            .desired_width(f32::INFINITY)
                            .desired_rows(2)
                            .hint_text("Logs temperature and humidity, shows them on a display."),
                    );
                });

                section(
                    ui,
                    "Processor board",
                    "Microcontroller boards run one program; the Raspberry Pi Zero and 5 run Linux.",
                    |ui| choice_combo(ui, "np_board", BOARDS, &mut self.board),
                );
                section(
                    ui,
                    "Power supply",
                    "The runtime is how long one charge should last. Leave it empty for mains or USB power.",
                    |ui| {
                        choice_combo(ui, "np_power", POWER, &mut self.power);
                        ui.horizontal(|ui| {
                            number_field(ui, "Runtime:", "h", &mut self.runtime);
                        });
                    },
                );
                section(ui, "Display", "", |ui| {
                    choice_combo(ui, "np_display", DISPLAYS, &mut self.display);
                });
                section(
                    ui,
                    "Sensors",
                    "One per line or separated by commas. Leave empty for none.",
                    |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.sensors)
                                .desired_width(f32::INFINITY)
                                .desired_rows(2)
                                .hint_text("BME280, PIR motion sensor"),
                        );
                    },
                );
                section(
                    ui,
                    "Actuators",
                    "Things that move or switch: servos, steppers, relays, pumps. One per line or separated by commas.",
                    |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.actuators)
                                .desired_width(f32::INFINITY)
                                .desired_rows(2)
                                .hint_text("SG90 servo, 5 V relay"),
                        );
                    },
                );
                section(ui, "Microphone and speaker", "", |ui| {
                    choice_combo(ui, "np_audio", AUDIO, &mut self.audio);
                });
                section(
                    ui,
                    "Robot",
                    "Wheeled, legged or fixed in place, with a mast and appendages if it has them.",
                    |ui| {
                        choice_combo(ui, "np_robot", ROBOTS, &mut self.robot);
                        if self.robot == "none" {
                            return;
                        }
                        if self.robot == "wheeled" {
                            ui.horizontal(|ui| {
                                ui.label("Drive base:");
                                // The first entry is "no drive base", which a wheeled robot cannot have.
                                choice_combo(ui, "np_drive", &DRIVES[1..], &mut self.drive);
                            });
                        }
                        if self.robot == "legged" {
                            ui.horizontal(|ui| {
                                ui.label("Legs:");
                                ui.add(egui::DragValue::new(&mut self.legs).range(1..=MAX_LIMBS));
                            });
                        }
                        ui.horizontal(|ui| {
                            ui.label("Mast:");
                            choice_combo(ui, "np_mast", MASTS, &mut self.mast);
                        });
                        ui.horizontal(|ui| {
                            ui.label("Appendages:");
                            ui.add(
                                egui::DragValue::new(&mut self.appendages).range(0..=MAX_LIMBS),
                            );
                            if self.appendages > 0 {
                                ui.label("each ending in:");
                                choice_combo(
                                    ui,
                                    "np_appendage_end",
                                    APPENDAGE_ENDS,
                                    &mut self.appendage_end,
                                );
                            }
                        });
                    },
                );
                section(
                    ui,
                    "Size and weight",
                    "Limits the finished thing must stay within. Leave a field empty for no limit. \
                     They are written down in the project; nothing checks them yet.",
                    |ui| {
                        ui.horizontal_wrapped(|ui| {
                            number_field(ui, "Max length:", "mm", &mut self.max_length);
                            ui.add_space(10.0);
                            number_field(ui, "Max width:", "mm", &mut self.max_width);
                            ui.add_space(10.0);
                            number_field(ui, "Max height:", "mm", &mut self.max_height);
                            ui.add_space(10.0);
                            number_field(ui, "Max weight:", "g", &mut self.max_weight);
                        });
                    },
                );
                section(ui, "Case", "", |ui| {
                    choice_combo(ui, "np_case", CASES, &mut self.case);
                });
                section(
                    ui,
                    "Decoration",
                    "How the finished thing is dressed. Tick any that apply; add others by name.",
                    |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (c, on) in DECORATIONS.iter().zip(self.decorations.iter_mut()) {
                                ui.checkbox(on, c.label);
                                ui.add_space(8.0);
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Other:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.decoration_other)
                                    .desired_width(420.0)
                                    .hint_text("vinyl decals, brass nameplate"),
                            );
                        });
                    },
                );
                section(ui, "Notes", "Anything else worth keeping in the README.", |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.notes)
                            .desired_width(f32::INFINITY)
                            .desired_rows(2),
                    );
                });

                section(ui, "Where", "The project gets its own folder inside this one.", |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.parent).desired_width(420.0));
                        if ui.button("Browse...").clicked() {
                            if let Some(dir) = rfd::FileDialog::new()
                                .set_title("Folder for new projects")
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
                    .add_sized([180.0, 32.0], egui::Button::new("Create project"))
                    .clicked()
                {
                    if self.parent.trim().is_empty() {
                        self.error = Some("Choose a folder for the project.".to_string());
                    } else {
                        let made = self
                            .spec()
                            .and_then(|spec| scaffold_project(Path::new(self.parent.trim()), &spec));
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
