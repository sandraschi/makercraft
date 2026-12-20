//! Project selector for the Project page: recently scanned folders, build packs that
//! live in a folder on disk, and a native folder dialog.

use eframe::egui;
use makercraft_core::bench::BenchConfig;
use makercraft_core::packs::{load_layers, PackKind};
use std::path::{Path, PathBuf};

const MAX_RECENT: usize = 10;

pub struct ProjectPicker {
    recent: Vec<String>,
    /// (build id, folder) for every build pack with a folder on disk.
    builds: Vec<(String, String)>,
    store: PathBuf,
}

impl Default for ProjectPicker {
    fn default() -> Self {
        let store = BenchConfig::default_path().with_file_name("recent_projects.json");
        let recent = std::fs::read_to_string(&store)
            .ok()
            .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
            .unwrap_or_default();
        let (registry, _problems) = load_layers(None);
        let builds = registry
            .by_kind(PackKind::Build)
            .into_iter()
            .filter_map(|pack| {
                let root = pack.root()?;
                Some((pack.manifest.id.clone(), root.display().to_string()))
            })
            .collect();
        Self {
            recent,
            builds,
            store,
        }
    }
}

/// Put `path` first, drop an older entry for the same folder, keep at most `MAX_RECENT`.
fn push_recent(list: &mut Vec<String>, path: &str) {
    let path = path.trim();
    if path.is_empty() {
        return;
    }
    list.retain(|p| !p.eq_ignore_ascii_case(path));
    list.insert(0, path.to_string());
    list.truncate(MAX_RECENT);
}

/// Last path component, or the whole text when there is none.
fn folder_name(path: &str) -> String {
    Path::new(path.trim()).file_name().map_or_else(
        || path.trim().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

impl ProjectPicker {
    /// The most recent project whose folder still exists.
    pub fn latest_existing(&self) -> Option<String> {
        self.recent.iter().find(|p| Path::new(p).is_dir()).cloned()
    }

    /// Record a folder that scanned successfully and save the list.
    pub fn remember(&mut self, path: &str) {
        push_recent(&mut self.recent, path);
        if let Some(parent) = self.store.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(body) = serde_json::to_string_pretty(&self.recent) {
            let _ = std::fs::write(&self.store, body);
        }
    }

    /// Draws the selector. Returns the folder the user picked this frame, if any.
    pub fn ui(&mut self, ui: &mut egui::Ui, current: &str) -> Option<String> {
        let mut picked = None;
        let selected = if current.trim().is_empty() {
            "Select a project...".to_string()
        } else {
            folder_name(current)
        };
        egui::ComboBox::from_id_salt("project_selector")
            .selected_text(selected)
            .width(260.0)
            .show_ui(ui, |ui| {
                if self.recent.is_empty() && self.builds.is_empty() {
                    ui.weak("No projects yet. Use Browse... to open a folder.");
                }
                if !self.recent.is_empty() {
                    ui.strong("Recent");
                    for path in &self.recent {
                        let here = path.eq_ignore_ascii_case(current.trim());
                        if ui
                            .selectable_label(here, folder_name(path))
                            .on_hover_text(path)
                            .clicked()
                        {
                            picked = Some(path.clone());
                        }
                    }
                }
                if !self.builds.is_empty() {
                    ui.separator();
                    ui.strong("Builds");
                    for (id, path) in &self.builds {
                        let here = path.eq_ignore_ascii_case(current.trim());
                        if ui.selectable_label(here, id).on_hover_text(path).clicked() {
                            picked = Some(path.clone());
                        }
                    }
                }
            });
        if ui.button("Browse...").clicked() {
            let mut dialog = rfd::FileDialog::new().set_title("Open project folder");
            if Path::new(current.trim()).is_dir() {
                dialog = dialog.set_directory(current.trim());
            }
            if let Some(dir) = dialog.pick_folder() {
                picked = Some(dir.display().to_string());
            }
        }
        picked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_recent_puts_newest_first_without_duplicates() {
        let mut list = vec!["C:/a".to_string(), "C:/b".to_string()];
        push_recent(&mut list, "c:/B");
        assert_eq!(list, vec!["c:/B".to_string(), "C:/a".to_string()]);
        push_recent(&mut list, "  ");
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn push_recent_keeps_at_most_ten() {
        let mut list = Vec::new();
        for i in 0..15 {
            push_recent(&mut list, &format!("C:/p{i}"));
        }
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0], "C:/p14");
        assert_eq!(list[MAX_RECENT - 1], "C:/p5");
    }

    #[test]
    fn folder_name_is_the_last_component() {
        assert_eq!(folder_name(r"C:\hw\pedalboard"), "pedalboard");
        assert_eq!(folder_name("pedalboard"), "pedalboard");
    }
}
