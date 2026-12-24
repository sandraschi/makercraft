//! Catalog page (E13): browse and search the pages, links, workflows and skins of the loaded
//! packs, read one, and run the catalog check. Everything shown comes from the core commands.

use eframe::egui;
use makercraft_core::{dispatch, Command};
use serde_json::Value;

use crate::markdown_view::{self, Block};
use crate::skin_pack::{self, PackSkin, SkinChoice};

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
    /// The page as blocks to draw.
    blocks: Vec<Block>,
    /// Heading to bring into view after a link to it was followed.
    scroll_to: Option<String>,
    /// The selected skin, or why it cannot be used.
    skin: Option<Result<PackSkin, String>>,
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
        self.blocks.clear();
        self.scroll_to = None;
        self.skin = None;
        let Some(entry) = self.entries.get(index) else {
            return;
        };
        if entry["entry"] == "skin" {
            self.skin = Some(skin_pack::load(&SkinChoice {
                pack: entry["pack"].as_str().unwrap_or("").to_string(),
                file: entry["file"].as_str().unwrap_or("").to_string(),
                dir: self.dir.clone(),
            }));
        }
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
        if let Some(Ok(text)) = &self.content {
            self.blocks = markdown_view::parse(text);
        }
    }

    /// Follow a link inside a page: a heading of the same page, or another page of the pack.
    fn follow(&mut self, target: &str) {
        let (path, anchor) = target.split_once('#').unwrap_or((target, ""));
        let anchor = (!anchor.is_empty()).then(|| anchor.to_string());
        if path.is_empty() {
            self.scroll_to = anchor;
            return;
        }
        let Some(entry) = self.selected.and_then(|i| self.entries.get(i)) else {
            return;
        };
        let (kind, pack) = (entry["kind"].clone(), entry["pack"].clone());
        let file = beside(entry["file"].as_str().unwrap_or(""), path);
        let find = |entries: &[Value]| {
            entries.iter().position(|e| {
                e["entry"] == "page" && e["kind"] == kind && e["pack"] == pack && e["file"] == *file
            })
        };
        let mut at = find(&self.entries);
        if at.is_none() {
            // The filter may hide it: look in the whole catalog before giving up.
            let whole = dispatch(Command::CatalogList {
                dir: self.dir.clone(),
                kind: String::new(),
                pack: String::new(),
                tag: String::new(),
                level: String::new(),
            });
            if find(whole["entries"].as_array().map_or(&[], Vec::as_slice)).is_some() {
                self.query.clear();
                self.kind.clear();
                self.set_entries(&whole, "");
                at = find(&self.entries);
            }
        }
        match at {
            Some(index) => {
                self.notice.clear();
                self.select(index);
                self.scroll_to = anchor;
            }
            None => self.notice = cat_fmt("link_missing", &[("target", target)]),
        }
    }

    /// Draw the page. Returns a skin the user wants to use; `active` is the one in use.
    pub fn ui(&mut self, ui: &mut egui::Ui, active: Option<&SkinChoice>) -> Option<SkinChoice> {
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
        let mut followed = None;
        let mut wanted = None;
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
                        Some(entry) => {
                            show_entry(ui, entry, self.content.as_ref());
                            followed = markdown_view::show(
                                ui,
                                &self.blocks,
                                &mut self.scroll_to,
                                &cat_text("copy"),
                            );
                            if let Some(skin) = &self.skin {
                                wanted = show_skin(ui, skin, active);
                            }
                        }
                        None => {
                            ui.label(cat_text("pick"));
                        }
                    }
                });
        });
        if let Some(i) = clicked {
            self.select(i);
        }
        if let Some(target) = followed {
            self.follow(&target);
        }
        wanted
    }
}

/// `link` as seen from `file`, both paths inside a pack.
fn beside(file: &str, link: &str) -> String {
    let mut parts: Vec<&str> = file.split('/').collect();
    parts.pop();
    for part in link.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

/// Sample of a skin and the button that puts it to use.
fn show_skin(
    ui: &mut egui::Ui,
    skin: &Result<PackSkin, String>,
    active: Option<&SkinChoice>,
) -> Option<SkinChoice> {
    ui.add_space(6.0);
    match skin {
        Ok(skin) => {
            skin_pack::preview(ui, skin);
            ui.add_space(6.0);
            if active == Some(&skin.choice) {
                ui.label(cat_text("skin_in_use"));
                None
            } else {
                ui.button(cat_text("skin_use"))
                    .clicked()
                    .then(|| skin.choice.clone())
            }
        }
        Err(why) => {
            let ink = crate::skin_bridge::ink(ui.ctx());
            ui.colored_label(ink.danger, cat_fmt("skin_refused", &[("why", why)]));
            None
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
            // The page itself is drawn below by the markdown view.
            Some(Ok(_)) => {
                ui.separator();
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
                assert!(page.ui(ui, None).is_none());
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
        // It is drawn as formatted text: no heading marks, no front matter.
        let read = page_texts(Lang::En, &mut page);
        assert!(read.iter().any(|t| t == "Steps"), "{read:?}");
        assert!(!read.iter().any(|t| t.contains("## ") || t.contains("---")));
        // Links lead to a heading, to a page the filter hides, or to a clear message.
        page.follow("#steps");
        assert_eq!(page.scroll_to.as_deref(), Some("steps"));
        page.follow("mill-a-plate.md#x");
        let file = |p: &CatalogPage| {
            p.selected
                .and_then(|i| p.entries.get(i))
                .map(|e| e["file"].clone())
        };
        assert_eq!(file(&page), Some(json!("mill-a-plate.md")));
        page.entries.retain(|e| e["file"] == "mill-a-plate.md");
        page.selected = Some(0);
        page.follow("./kerf-test.md");
        assert_eq!(file(&page), Some(json!("kerf-test.md")));
        page.follow("no-such-page.md");
        assert!(page.notice.contains("no-such-page.md"));
        assert_eq!(beside("a/b.md", "../c/d.md"), "c/d.md");
        // A skin shows its sample and offers itself.
        page.kind = "skin".to_string();
        page.load();
        page.select(0);
        let skin = page_texts(Lang::En, &mut page).join("\n");
        assert!(
            skin.contains("Use this skin") && skin.contains("text_muted"),
            "{skin}"
        );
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
