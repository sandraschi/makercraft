//! New Project page (`BenchTab::NewProject`): describe an electronics project (what it is,
//! processor board, power supply, display, sensors, case) and create its folder as a build
//! pack. The files are written by `makercraft_core::project_new`.

use crate::skin_bridge;
use eframe::egui;
use makercraft_core::project_new::{
    parse_sensors, scaffold_project, slug, Choice, NewProjectSpec, BOARDS, CASES, DISPLAYS, POWER,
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
    fn spec(&self) -> NewProjectSpec {
        NewProjectSpec {
            name: self.name.clone(),
            what: self.what.clone(),
            board: self.board.clone(),
            case: self.case.clone(),
            power: self.power.clone(),
            display: self.display.clone(),
            sensors: parse_sensors(&self.sensors),
            notes: self.notes.clone(),
        }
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
                section(ui, "Power supply", "", |ui| {
                    choice_combo(ui, "np_power", POWER, &mut self.power);
                });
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
                section(ui, "Case", "", |ui| {
                    choice_combo(ui, "np_case", CASES, &mut self.case);
                });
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
                        match scaffold_project(Path::new(self.parent.trim()), &self.spec()) {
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
