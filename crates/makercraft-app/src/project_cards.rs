//! Project cards for the Project page: every project and project idea as a card, with a
//! Details button that opens a details view and an Open button for projects that have a
//! folder on disk. The catalog is data (`catalog/projects.json`), not code.

use crate::skin_bridge;
use eframe::egui;
use serde::Deserialize;
use std::path::Path;

const CATALOG: &str = include_str!("../catalog/projects.json");

/// Width a card aims for; the grid fits as many columns as the page allows.
const CARD_WIDTH: f32 = 300.0;
const CARD_GAP: f32 = 12.0;

#[derive(Debug, Clone, Deserialize)]
pub struct CatalogProject {
    pub id: String,
    pub title: String,
    pub status: String,
    pub area: String,
    pub summary: String,
    pub details: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub docs: Vec<String>,
}

impl CatalogProject {
    /// The folder, when one is set and exists on this machine (checks cwd and exe ancestors for relative paths like `packs/<id>`).
    pub fn existing_folder(&self) -> Option<String> {
        let f = self.folder.trim();
        if f.is_empty() {
            return None;
        }
        let direct = Path::new(f);
        if direct.is_dir() {
            return Some(f.to_string());
        }
        if direct.is_relative() {
            if let Ok(exe) = std::env::current_exe() {
                for ancestor in exe.ancestors().skip(1).take(4) {
                    let cand = ancestor.join(direct);
                    if cand.is_dir() {
                        return Some(cand.display().to_string());
                    }
                }
            }
        }
        None
    }

    fn status_label(&self) -> &'static str {
        match self.status.as_str() {
            "building" => "Building",
            "design" => "Design",
            "planned" => "Planned",
            _ => "Idea",
        }
    }
}

#[derive(Deserialize)]
struct Catalog {
    projects: Vec<CatalogProject>,
}

/// The built-in catalog. A broken catalog is a build defect, caught by the test below.
pub fn catalog() -> Vec<CatalogProject> {
    serde_json::from_str::<Catalog>(CATALOG)
        .map(|c| c.projects)
        .unwrap_or_default()
}

/// What the user asked for on the cards page this frame.
pub enum CardsAction {
    None,
    ShowDetails(String),
    OpenFolder(String),
}

fn status_color(ctx: &egui::Context, status: &str) -> egui::Color32 {
    let ink = skin_bridge::ink(ctx);
    match status {
        "building" => ink.ok,
        "design" => ink.heading,
        "planned" => ink.warn,
        _ => ink.muted,
    }
}

/// Cards for the catalog plus `extra` (folders the user opened that the catalog lacks).
pub fn cards_ui(
    ui: &mut egui::Ui,
    projects: &[CatalogProject],
    extra: &[(String, String)],
) -> CardsAction {
    let mut action = CardsAction::None;
    // Areas in catalog order, each once.
    let mut areas: Vec<&str> = Vec::new();
    for p in projects {
        if !areas.contains(&p.area.as_str()) {
            areas.push(&p.area);
        }
    }
    let columns = ((ui.available_width() + CARD_GAP) / (CARD_WIDTH + CARD_GAP))
        .floor()
        .max(1.0) as usize;
    let card_width = (ui.available_width() - CARD_GAP * (columns as f32 - 1.0)) / columns as f32;

    for area in areas {
        ui.add_space(8.0);
        ui.label(egui::RichText::new(area).size(16.0).strong());
        ui.add_space(4.0);
        let in_area: Vec<&CatalogProject> = projects.iter().filter(|p| p.area == area).collect();
        for row in in_area.chunks(columns) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = CARD_GAP;
                for p in row {
                    // Top-down inside the card: a card in a horizontal row would otherwise
                    // lay its title, summary and buttons out side by side.
                    ui.allocate_ui_with_layout(
                        egui::vec2(card_width, 0.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            ui.set_width(card_width);
                            ui.set_max_width(card_width);
                            if let Some(a) = card(ui, p) {
                                action = a;
                            }
                        },
                    );
                }
            });
            ui.add_space(CARD_GAP);
        }
    }

    if !extra.is_empty() {
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new("Your other folders")
                .size(16.0)
                .strong(),
        );
        ui.add_space(4.0);
        for (name, path) in extra {
            ui.horizontal(|ui| {
                ui.strong(name);
                ui.weak(path);
                if Path::new(path).is_dir() && ui.button("Open").clicked() {
                    action = CardsAction::OpenFolder(path.clone());
                }
            });
        }
    }
    action
}

fn card(ui: &mut egui::Ui, p: &CatalogProject) -> Option<CardsAction> {
    let color = status_color(ui.ctx(), &p.status);
    let mut action = None;
    skin_bridge::accent_card(ui, color, |ui| {
        ui.set_min_height(150.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(&p.title).size(15.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(p.status_label())
                        .small()
                        .strong()
                        .color(color),
                );
            });
        });
        ui.add_space(4.0);
        ui.label(egui::RichText::new(&p.summary).size(12.5));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button("Details").clicked() {
                action = Some(CardsAction::ShowDetails(p.id.clone()));
            }
            match p.existing_folder() {
                Some(folder) => {
                    if ui
                        .button("Open")
                        .on_hover_text(format!("Open {folder} in the workspace"))
                        .clicked()
                    {
                        action = Some(CardsAction::OpenFolder(folder));
                    }
                }
                None => {
                    ui.weak("No project folder yet");
                }
            }
        });
    });
    action
}

/// What the user asked for on the details view this frame.
pub enum DetailsAction {
    None,
    Back,
    OpenFolder(String),
}

pub fn details_ui(ui: &mut egui::Ui, p: &CatalogProject) -> DetailsAction {
    let mut action = DetailsAction::None;
    let color = status_color(ui.ctx(), &p.status);
    if ui.button("< All projects").clicked() {
        action = DetailsAction::Back;
    }
    ui.add_space(8.0);
    skin_bridge::accent_card(ui, color, |ui| {
        ui.set_width(ui.available_width().min(760.0));
        ui.label(egui::RichText::new(&p.title).size(20.0).strong());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(p.status_label()).strong().color(color));
            ui.weak(format!("| {}", p.area));
        });
        ui.add_space(6.0);
        ui.label(egui::RichText::new(&p.summary).size(14.0));
        ui.add_space(6.0);
        ui.label(&p.details);
        ui.add_space(10.0);

        ui.strong("Project folder");
        match p.existing_folder() {
            Some(folder) => {
                ui.horizontal(|ui| {
                    ui.monospace(&folder);
                    if ui.button("Open in workspace").clicked() {
                        action = DetailsAction::OpenFolder(folder);
                    }
                });
            }
            None if p.folder.trim().is_empty() => {
                ui.weak("None yet. Use the New Project page to start one.");
            }
            None => {
                ui.weak(format!("{} (not found on this machine)", p.folder));
            }
        }

        if !p.docs.is_empty() {
            ui.add_space(8.0);
            ui.strong("Documents");
            for doc in &p.docs {
                ui.horizontal(|ui| {
                    let exists = Path::new(doc).exists();
                    ui.monospace(doc);
                    if exists {
                        if ui.small_button("Show").clicked() {
                            reveal(doc);
                        }
                    } else {
                        ui.weak("(missing)");
                    }
                });
            }
        }
    });
    action
}

/// Opens a document or folder with the system's default program.
fn reveal(path: &str) {
    #[cfg(windows)]
    let cmd = "explorer";
    #[cfg(not(windows))]
    let cmd = "xdg-open";
    let _ = std::process::Command::new(cmd).arg(path).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_parses_and_ids_are_unique() -> Result<(), serde_json::Error> {
        let raw: Catalog = serde_json::from_str(CATALOG)?;
        assert!(raw.projects.len() >= 12);
        let mut ids: Vec<&str> = raw.projects.iter().map(|p| p.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), raw.projects.len(), "duplicate project id");
        Ok(())
    }

    #[test]
    fn statuses_are_known_and_text_is_ascii() {
        for p in catalog() {
            assert!(
                ["idea", "planned", "design", "building"].contains(&p.status.as_str()),
                "{}: unknown status {}",
                p.id,
                p.status
            );
            for text in [&p.title, &p.summary, &p.details, &p.area] {
                assert!(text.is_ascii(), "{}: non-ASCII text", p.id);
            }
        }
    }
}
