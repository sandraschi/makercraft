//! Project list for the Project page: the projects this user has, kept in
//! `projects.json` beside `bench.json`, with a selector and a native folder dialog.

use eframe::egui;
use makercraft_core::bench::BenchConfig;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Discover project folders from `MAKERCRAFT_PROJECTS_DIR` (if set) on a first run.
fn discover_env_projects() -> Vec<Entry> {
    let Ok(root) = std::env::var("MAKERCRAFT_PROJECTS_DIR") else {
        return Vec::new();
    };
    let root_path = Path::new(root.trim());
    let Ok(entries) = std::fs::read_dir(root_path) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() && (p.join("build.toml").is_file() || p.join("pack.toml").is_file()) {
            let path_str = p.to_string_lossy().to_string();
            found.push(Entry {
                name: folder_name(&path_str),
                path: path_str,
            });
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    name: String,
    path: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Store {
    #[serde(default)]
    projects: Vec<Entry>,
    /// Folder of the project opened last.
    #[serde(default)]
    last: Option<String>,
}

/// Last path component, or the whole text when there is none. Splits on both separators on
/// every system: `std::path` does not split `C:\a\b` on Linux or macOS.
fn folder_name(path: &str) -> String {
    let path = path.trim();
    path.split(['\\', '/'])
        .rfind(|part| !part.is_empty())
        .unwrap_or(path)
        .to_string()
}

fn same_folder(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.trim().trim_end_matches(['\\', '/']).replace('/', "\\");
    norm(a).eq_ignore_ascii_case(&norm(b))
}

impl Store {
    /// Add the folder if it is not listed yet and make it the last opened one.
    fn open(&mut self, path: &str) {
        let path = path.trim();
        if path.is_empty() {
            return;
        }
        if !self.projects.iter().any(|e| same_folder(&e.path, path)) {
            self.projects.push(Entry {
                name: folder_name(path),
                path: path.to_string(),
            });
        }
        self.last = Some(path.to_string());
    }

    fn forget(&mut self, path: &str) {
        self.projects.retain(|e| !same_folder(&e.path, path));
        if self.last.as_deref().is_some_and(|l| same_folder(l, path)) {
            self.last = None;
        }
    }
}

pub struct ProjectPicker {
    store: Store,
    file: PathBuf,
}

impl Default for ProjectPicker {
    fn default() -> Self {
        let file = BenchConfig::default_path().with_file_name("projects.json");
        let store = std::fs::read_to_string(&file)
            .ok()
            .and_then(|raw| serde_json::from_str::<Store>(&raw).ok())
            .unwrap_or_else(|| Store {
                projects: discover_env_projects(),
                last: None,
            });
        Self { store, file }
    }
}

impl ProjectPicker {
    fn save(&self) {
        if let Some(parent) = self.file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(body) = serde_json::to_string_pretty(&self.store) {
            let _ = std::fs::write(&self.file, body);
        }
    }

    /// The project opened last if its folder still exists, else the first one that does.
    pub fn latest_existing(&self) -> Option<String> {
        self.store
            .last
            .iter()
            .chain(self.store.projects.iter().map(|e| &e.path))
            .find(|p| Path::new(p).is_dir())
            .cloned()
    }

    /// The listed projects as (name, folder) pairs.
    pub fn entries(&self) -> Vec<(String, String)> {
        self.store
            .projects
            .iter()
            .map(|e| (e.name.clone(), e.path.clone()))
            .collect()
    }

    /// True when `a` and `b` name the same folder (case, slashes and a trailing slash ignored).
    pub fn is_same_folder(a: &str, b: &str) -> bool {
        same_folder(a, b)
    }

    /// Record a folder that scanned successfully: listed if new, and the last opened one.
    pub fn remember(&mut self, path: &str) {
        self.store.open(path);
        self.save();
    }

    /// Draws the selector. Returns the folder the user picked this frame, if any.
    pub fn ui(&mut self, ui: &mut egui::Ui, current: &str) -> Option<String> {
        let mut picked = None;
        let listed = self
            .store
            .projects
            .iter()
            .find(|e| same_folder(&e.path, current));
        let selected = match listed {
            Some(entry) => entry.name.clone(),
            None if current.trim().is_empty() => "Select a project...".to_string(),
            None => folder_name(current),
        };
        egui::ComboBox::from_id_salt("project_selector")
            .selected_text(selected)
            .width(260.0)
            .show_ui(ui, |ui| {
                if self.store.projects.is_empty() {
                    ui.weak("No projects yet. Use Browse... or the New Project page.");
                }
                for entry in &self.store.projects {
                    let here = same_folder(&entry.path, current);
                    let label = if Path::new(&entry.path).is_dir() {
                        entry.name.clone()
                    } else {
                        format!("{} (folder missing)", entry.name)
                    };
                    if ui
                        .selectable_label(here, label)
                        .on_hover_text(&entry.path)
                        .clicked()
                    {
                        picked = Some(entry.path.clone());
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
        if listed.is_some()
            && ui
                .small_button("Remove from list")
                .on_hover_text("Takes the project off this list. The folder is not touched.")
                .clicked()
        {
            self.store.forget(current);
            self.save();
        }
        picked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_lists_a_folder_once_and_marks_it_last() {
        let mut store = Store::default();
        store.open(r"C:\hw\pedalboard");
        store.open("c:/hw/pedalboard/");
        store.open(r"C:\hw\clicker");
        store.open("  ");
        let names: Vec<&str> = store.projects.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["pedalboard", "clicker"]);
        assert_eq!(store.last.as_deref(), Some(r"C:\hw\clicker"));
    }

    #[test]
    fn forget_removes_the_entry_and_a_matching_last() {
        let mut store = Store::default();
        store.open(r"C:\hw\pedalboard");
        store.open(r"C:\hw\clicker");
        store.forget(r"c:\hw\CLICKER");
        assert_eq!(store.projects.len(), 1);
        assert_eq!(store.last, None);
    }

    #[test]
    fn folder_name_is_the_last_component() {
        assert_eq!(folder_name(r"C:\hw\pedalboard"), "pedalboard");
        assert_eq!(folder_name("pedalboard"), "pedalboard");
    }
}
