//! Catalog page (E13): browse and search the pages, links, workflows and skins of the loaded
//! packs, read one, and run the catalog check. Everything shown comes from the core commands.

use eframe::egui;
use makercraft_core::{dispatch, Command};
use serde_json::Value;

/// Page text from catalog row `cat.<id>`.
fn cat_text(id: &str) -> String {
    makercraft_core::i18n::tr(&format!("cat.{id}"))
}

/// Page text from catalog row `cat.<id>` with its `{placeholders}` filled in.
fn cat_fmt(id: &str, args: &[(&str, &str)]) -> String {
    makercraft_core::i18n::fmt(&cat_text(id), args)
}

/// Pack kinds offered in the filter; the empty one is "all".
const KINDS: [&str; 9] = [
    "",
    "howto",
    "cookbook",
    "reference",
    "workflow",
    "skin",
    "skill",
    "city",
    "build",
];

#[derive(Default)]
pub struct CatalogPage {
    pub query: String,
    pub kind: String,
    /// Project folder whose packs are included; empty means built-in and user packs only.
    pub dir: String,
    pub online: bool,
    /// Entries shown: the result of the last list or search.
    entries: Vec<Value>,
    /// What the shown entries are: `None` before the first load.
    shown_for: Option<String>,
    selected: Option<usize>,
    /// Text of the selected page, or the error from reading it.
    content: Option<Result<String, String>>,
    report: Option<Value>,
    notice: String,
}

impl CatalogPage {
    fn load(&mut self) {
        let query = self.query.trim().to_string();
        let answer = if query.is_empty() {
            dispatch(Command::CatalogList {
                dir: self.dir.clone(),
                kind: self.kind.clone(),
                pack: String::new(),
                tag: String::new(),
                level: String::new(),
            })
        } else {
            dispatch(Command::CatalogSearch {
                dir: self.dir.clone(),
                query: query.clone(),
                kind: self.kind.clone(),
                limit: 50,
            })
        };
        self.set_entries(&answer, &query);
    }

    fn set_entries(&mut self, answer: &Value, query: &str) {
        let key = if query.is_empty() { "entries" } else { "hits" };
        self.entries = answer[key].as_array().cloned().unwrap_or_default();
        self.notice = answer["error"].as_str().unwrap_or("").to_string();
        self.shown_for = Some(query.to_string());
        self.selected = None;
        self.content = None;
    }

    fn select(&mut self, index: usize) {
        self.selected = Some(index);
        self.content = None;
        let Some(entry) = self.entries.get(index) else {
            return;
        };
        if entry["entry"] != "page" {
            return;
        }
        let answer = dispatch(Command::PackRead {
            kind: entry["kind"].as_str().unwrap_or("").to_string(),
            id: entry["pack"].as_str().unwrap_or("").to_string(),
            file: entry["file"].as_str().unwrap_or("").to_string(),
            dir: self.dir.clone(),
        });
        self.content = Some(match answer["content"].as_str() {
            Some(text) => Ok(text.to_string()),
            None => Err(answer["error"].as_str().unwrap_or("").to_string()),
        });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if self.shown_for.is_none() {
            self.load();
        }
        let ink = crate::skin_bridge::ink(ui.ctx());
        ui.heading(cat_text("title"));
        ui.label(cat_text("intro"));
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let search = ui.add(
                egui::TextEdit::singleline(&mut self.query)
                    .hint_text(cat_text("search_hint"))
                    .desired_width(260.0),
            );
            let entered = search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let mut reload = entered;
            egui::ComboBox::from_id_salt("catalog_kind")
                .selected_text(kind_label(&self.kind))
                .show_ui(ui, |ui| {
                    for kind in KINDS {
                        if ui
                            .selectable_label(self.kind == kind, kind_label(kind))
                            .clicked()
                        {
                            self.kind = kind.to_string();
                            reload = true;
                        }
                    }
                });
            if ui.button(cat_text("search")).clicked() {
                reload = true;
            }
            if ui.button(cat_text("show_all")).clicked() {
                self.query.clear();
                self.kind.clear();
                reload = true;
            }
            if reload {
                self.load();
            }
            ui.separator();
            ui.checkbox(&mut self.online, cat_text("online"))
                .on_hover_text(cat_text("online_hint"));
            if ui.button(cat_text("check")).clicked() {
                self.report = Some(dispatch(Command::CatalogCheck {
                    dir: self.dir.clone(),
                    online: self.online,
                }));
            }
        });
        ui.horizontal(|ui| {
            ui.label(cat_text("project_dir"));
            ui.add(
                egui::TextEdit::singleline(&mut self.dir)
                    .hint_text(cat_text("project_dir_hint"))
                    .desired_width(320.0),
            );
        });
        if !self.notice.is_empty() {
            ui.colored_label(ink.danger, &self.notice);
        }
        if let Some(report) = &self.report {
            show_report(ui, report);
        }
        ui.separator();
        let count = self.entries.len().to_string();
        let shown = self.shown_for.clone().unwrap_or_default();
        ui.small(if shown.is_empty() {
            cat_fmt("count", &[("n", &count)])
        } else {
            cat_fmt("found", &[("n", &count), ("query", &shown)])
        });
        let mut clicked = None;
        ui.columns(2, |cols| {
            egui::ScrollArea::vertical()
                .id_salt("catalog_list")
                .show(&mut cols[0], |ui| {
                    for (i, entry) in self.entries.iter().enumerate() {
                        let title = entry["title"].as_str().unwrap_or("");
                        let line = format!(
                            "{title}\n{} / {}",
                            kind_label(entry["kind"].as_str().unwrap_or("")),
                            level_label(entry["level"].as_str().unwrap_or(""))
                        );
                        if ui
                            .selectable_label(self.selected == Some(i), line)
                            .clicked()
                        {
                            clicked = Some(i);
                        }
                    }
                    if self.entries.is_empty() {
                        ui.label(cat_text("nothing"));
                    }
                });
            egui::ScrollArea::vertical()
                .id_salt("catalog_reader")
                .show(&mut cols[1], |ui| {
                    match self.selected.and_then(|i| self.entries.get(i)) {
                        Some(entry) => show_entry(ui, entry, self.content.as_ref()),
                        None => {
                            ui.label(cat_text("pick"));
                        }
                    }
                });
        });
        if let Some(i) = clicked {
            self.select(i);
        }
    }
}

fn kind_label(kind: &str) -> String {
    if kind.is_empty() {
        cat_text("kind_all")
    } else {
        let key = format!("kind_{kind}");
        let text = cat_text(&key);
        // A kind without a row of its own is shown by its name.
        if text == format!("cat.{key}") {
            kind.to_string()
        } else {
            text
        }
    }
}

fn level_label(level: &str) -> String {
    match level {
        "sources" => cat_text("level_sources"),
        "agent_checked" => cat_text("level_agent_checked"),
        "machine_done" => cat_text("level_machine_done"),
        _ => cat_text("level_unstated"),
    }
}

fn show_entry(ui: &mut egui::Ui, entry: &Value, content: Option<&Result<String, String>>) {
    let ink = crate::skin_bridge::ink(ui.ctx());
    let text = |key: &str| entry[key].as_str().unwrap_or("");
    ui.heading(text("title"));
    ui.small(cat_fmt(
        "from_pack",
        &[
            ("pack", text("pack_title")),
            ("origin", text("origin")),
            ("file", text("file")),
        ],
    ));
    let level = text("level");
    let colour = match level {
        "machine_done" => ink.ok,
        "agent_checked" | "sources" => ink.warn,
        _ => ink.muted,
    };
    if entry["entry"] == "page" {
        ui.colored_label(colour, level_label(level));
    }
    let tags: Vec<&str> = entry["tags"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if !tags.is_empty() {
        ui.small(cat_fmt("tags", &[("tags", &tags.join(", "))]));
    }
    ui.add_space(4.0);
    for snippet in entry["snippets"].as_array().into_iter().flatten() {
        ui.small(cat_fmt(
            "match_line",
            &[
                ("line", &snippet["line"].as_u64().unwrap_or(0).to_string()),
                ("text", snippet["text"].as_str().unwrap_or("")),
            ],
        ));
    }
    match entry["entry"].as_str().unwrap_or("") {
        "link" => {
            ui.label(text("summary"));
            let url = text("url");
            ui.hyperlink_to(url, url);
            ui.small(cat_text("link_note"));
        }
        "workflow" => {
            ui.label(text("summary"));
            for (i, tool) in entry["headings"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
            {
                ui.monospace(format!("{}. {}", i + 1, tool.as_str().unwrap_or("")));
            }
            ui.small(cat_text("workflow_note"));
        }
        "skin" => {
            ui.label(text("summary"));
            ui.small(cat_text("skin_note"));
        }
        _ => match content {
            Some(Ok(page)) => {
                ui.separator();
                ui.add(egui::Label::new(page.as_str()).wrap());
            }
            Some(Err(e)) => {
                ui.colored_label(ink.danger, e);
            }
            None => {
                ui.label(text("summary"));
            }
        },
    }
}

fn show_report(ui: &mut egui::Ui, report: &Value) {
    let ink = crate::skin_bridge::ink(ui.ctx());
    if let Some(e) = report["error"].as_str() {
        ui.colored_label(ink.danger, e);
        return;
    }
    let n = |key: &str| report[key].as_u64().unwrap_or(0).to_string();
    let ok = report["ok"].as_bool().unwrap_or(false);
    ui.colored_label(
        if ok { ink.ok } else { ink.danger },
        cat_fmt(
            if ok { "check_ok" } else { "check_bad" },
            &[
                ("packs", &n("packs")),
                ("entries", &n("entries")),
                ("errors", &n("errors")),
                ("warnings", &n("warnings")),
            ],
        ),
    );
    let online = report["online"].as_bool().unwrap_or(false);
    ui.small(cat_fmt(
        if online { "web_checked" } else { "web_listed" },
        &[("n", &n("web_links")), ("dead", &n("dead_links"))],
    ));
    egui::ScrollArea::vertical()
        .id_salt("catalog_findings")
        .max_height(160.0)
        .show(ui, |ui| {
            for finding in report["findings"].as_array().into_iter().flatten() {
                let colour = match finding["level"].as_str().unwrap_or("") {
                    "error" => ink.danger,
                    "warning" => ink.warn,
                    _ => ink.muted,
                };
                let line = finding["line"].as_u64().unwrap_or(0);
                let place = format!(
                    "{} {}{}",
                    finding["pack"].as_str().unwrap_or(""),
                    finding["file"].as_str().unwrap_or(""),
                    if line > 0 {
                        format!(":{line}")
                    } else {
                        String::new()
                    }
                );
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(colour, place.trim());
                    ui.label(finding["text"].as_str().unwrap_or(""));
                });
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use makercraft_core::i18n::{t, Lang};
    use serde_json::json;

    /// Row ids chosen at run time.
    const INDIRECT: [&str; 17] = [
        "kind_howto",
        "kind_cookbook",
        "kind_reference",
        "kind_workflow",
        "kind_skin",
        "kind_skill",
        "kind_city",
        "kind_build",
        "level_sources",
        "level_agent_checked",
        "level_machine_done",
        "level_unstated",
        "check_ok",
        "check_bad",
        "web_checked",
        "web_listed",
        "found",
    ];

    #[test]
    fn every_page_text_has_catalog_rows() {
        // The calls are written split in two here so this test does not find itself.
        let needles = [["cat_text", "("].concat(), ["cat_fmt", "("].concat()];
        let source = include_str!("catalog_page.rs");
        let mut ids: Vec<&str> = needles
            .iter()
            .flat_map(|needle| source.split(needle.as_str()).skip(1))
            .filter_map(|rest| rest.trim_start().strip_prefix('"'))
            .filter_map(|rest| rest.split('"').next())
            .chain(INDIRECT)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        assert!(ids.len() >= 35, "found only {} page text ids", ids.len());
        for id in ids {
            let key = format!("cat.{id}");
            assert_ne!(t(Lang::En, &key), key, "no en row {key}");
            assert_ne!(t(Lang::De, &key), key, "no de row {key}");
        }
        assert_ne!(t(Lang::De, "tab.catalog"), "tab.catalog");
    }

    fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_string()),
            egui::Shape::Vec(list) => list.iter().for_each(|s| collect(s, out)),
            _ => {}
        }
    }

    fn page_texts(lang: Lang, page: &mut CatalogPage) -> Vec<String> {
        makercraft_core::i18n::set_active(lang);
        let ctx = egui::Context::default();
        let mut texts = Vec::new();
        // Two frames: the first one sizes the layout.
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1600.0, 4000.0),
                )),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                page.ui(ui);
            });
            output.textures_delta.clear();
            texts.clear();
            for clipped in &output.shapes {
                collect(&clipped.shape, &mut texts);
            }
        }
        texts
    }

    #[test]
    fn the_page_lists_the_shipped_catalog_and_reads_a_page_in_both_languages() {
        let _guard = crate::LANG_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut page = CatalogPage {
            kind: "howto".to_string(),
            ..CatalogPage::default()
        };
        let de = page_texts(Lang::De, &mut page).join("\n");
        assert_eq!(page.entries.len(), 3, "the three shipped how-tos");
        assert!(de.contains("Katalog"), "{de}");
        assert!(de.contains("Measure the kerf"));
        // A page is read through the pack reader and shown.
        let at = page
            .entries
            .iter()
            .position(|e| e["file"] == "kerf-test.md");
        assert!(at.is_some());
        page.select(at.unwrap_or(0));
        assert!(page
            .content
            .as_ref()
            .is_some_and(|c| c.as_ref().is_ok_and(|t| t.contains("## Steps"))));
        // A search replaces the list; the check report is drawn with its findings.
        page.query = "tabs".to_string();
        page.kind.clear();
        page.load();
        assert!(page.entries.iter().any(|e| e["file"] == "mill-a-plate.md"));
        page.report = Some(json!({
            "ok": false, "packs": 2, "entries": 5, "errors": 1, "warnings": 0,
            "web_links": 3, "dead_links": 1, "online": true,
            "findings": [{"level": "error", "code": "link_dead", "pack": "reference:x",
                          "file": "links.toml", "line": 4, "text": "gone for good"}]
        }));
        let en = page_texts(Lang::En, &mut page).join("\n");
        makercraft_core::i18n::set_active(Lang::En);
        assert!(
            en.contains("Catalog") && en.contains("gone for good"),
            "{en}"
        );
        assert!(en.contains("reference:x links.toml:4"));
        assert!(
            !en.contains("cat."),
            "an untranslated row id is on screen: {en}"
        );
        assert!(
            !de.contains("cat."),
            "an untranslated row id is on screen: {de}"
        );
    }
}
