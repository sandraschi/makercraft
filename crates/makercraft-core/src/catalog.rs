//! Catalog engine (E13): everything a person reads or an agent follows, gathered from the
//! loaded packs into one list that can be browsed and searched.
//!
//! An entry is a page (any `.md` file of any pack), a link of a `reference` pack, the
//! procedure of a `workflow` pack or the palette of a `skin` pack. Pack text is hostile
//! input: nothing here executes it, and every read goes through [`read_pack_file`].

use crate::catalog_kinds::{
    parse_links, parse_skin, parse_workflow, LINKS_FILE, SKIN_FILE, WORKFLOW_FILE,
};
use crate::packs::{load_layers, read_pack_file, Pack, PackKind, PackRegistry};
use serde::Serialize;
use std::path::Path;

/// What a page says it rests on. "No false green" applies to advice as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Written from published sources.
    Sources,
    /// Checked by an agent against the tools.
    AgentChecked,
    /// Done on a real machine by a person.
    MachineDone,
    /// The page does not say.
    Unstated,
}

impl Level {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Sources => "sources",
            Level::AgentChecked => "agent_checked",
            Level::MachineDone => "machine_done",
            Level::Unstated => "unstated",
        }
    }

    /// Read the text after `Level:`. The strongest claim has to be spelled out to count.
    #[must_use]
    pub fn parse(text: &str) -> Level {
        // A clause that says what has not been done claims nothing.
        let t: String = text
            .to_lowercase()
            .split(['.', ';', ','])
            .filter(|clause| !clause.contains("not ") && !clause.contains("never "))
            .collect::<Vec<_>>()
            .join(".");
        if t.contains("real machine") || t.contains("by a person") {
            Level::MachineDone
        } else if t.contains("agent") {
            Level::AgentChecked
        } else if t.contains("source") {
            Level::Sources
        } else {
            Level::Unstated
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Heading {
    pub depth: usize,
    pub text: String,
    /// Anchor as a link would write it after `#`.
    pub slug: String,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub line: usize,
    pub text: String,
    pub target: String,
}

/// What can be read off a markdown page without rendering it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc {
    pub title: String,
    pub summary: String,
    pub level: Level,
    pub tags: Vec<String>,
    pub headings: Vec<Heading>,
    pub links: Vec<Link>,
    /// Numbered list items.
    pub steps: usize,
    pub words: usize,
}

/// Anchor of a heading, the way GitHub and most renderers build it.
#[must_use]
pub fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                Some(c)
            } else if c == ' ' {
                Some('-')
            } else {
                None
            }
        })
        .collect()
}

/// Links of one line: `[text](target)` and `<https://...>`. Inline code is skipped.
fn links_in_line(line: &str, line_no: usize, out: &mut Vec<Link>) {
    // Blank out inline code so a link in a code span is not taken for a link.
    let mut plain = String::with_capacity(line.len());
    let mut in_code = false;
    for c in line.chars() {
        if c == '`' {
            in_code = !in_code;
            plain.push(' ');
        } else {
            plain.push(if in_code { ' ' } else { c });
        }
    }
    let mut rest = plain.as_str();
    while let Some(mid) = rest.find("](") {
        let before = &rest[..mid];
        let after = &rest[mid + 2..];
        let Some(end) = after.find(')') else {
            break;
        };
        if let Some(open) = before.rfind('[') {
            let target = after[..end].split_whitespace().next().unwrap_or("");
            let target = target.trim_matches(|c| c == '<' || c == '>');
            if !target.is_empty() {
                out.push(Link {
                    line: line_no,
                    text: before[open + 1..].trim().to_string(),
                    target: target.to_string(),
                });
            }
        }
        rest = &after[end + 1..];
    }
    let mut rest = plain.as_str();
    while let Some(open) = rest.find("<http") {
        let after = &rest[open + 1..];
        let Some(end) = after.find('>') else {
            break;
        };
        let target = &after[..end];
        if !target.contains(char::is_whitespace) {
            out.push(Link {
                line: line_no,
                text: String::new(),
                target: target.to_string(),
            });
        }
        rest = &after[end + 1..];
    }
}

fn is_numbered_item(line: &str) -> bool {
    let t = line.trim_start();
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && digits <= 3 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") "))
}

/// Read title, summary, level, tags, headings, links and step count from a markdown page.
/// An optional block between two `---` lines at the top may give `title`, `summary`, `tags`
/// (comma separated) and `level` as `key: value` lines.
#[must_use]
pub fn parse_markdown(text: &str) -> Doc {
    let mut doc = Doc {
        title: String::new(),
        summary: String::new(),
        level: Level::Unstated,
        tags: Vec::new(),
        headings: Vec::new(),
        links: Vec::new(),
        steps: 0,
        words: 0,
    };
    let lines: Vec<&str> = text.lines().collect();
    let mut start = 0;
    if lines.first().is_some_and(|l| l.trim() == "---") {
        if let Some(end) = lines.iter().skip(1).position(|l| l.trim() == "---") {
            for line in &lines[1..=end] {
                let Some((key, value)) = line.split_once(':') else {
                    continue;
                };
                let value = value.trim().trim_matches('"');
                match key.trim().to_lowercase().as_str() {
                    "title" => doc.title = value.to_string(),
                    "summary" => doc.summary = value.to_string(),
                    "level" => doc.level = Level::parse(value),
                    "tags" => {
                        doc.tags = value
                            .trim_matches(|c| c == '[' || c == ']')
                            .split(',')
                            .map(|t| t.trim().trim_matches('"').to_lowercase())
                            .filter(|t| !t.is_empty())
                            .collect();
                    }
                    _ => {}
                }
            }
            start = end + 2;
        }
    }
    let mut in_fence = false;
    let mut paragraph = String::new();
    let mut summary_done = !doc.summary.is_empty();
    for (i, line) in lines.iter().enumerate().skip(start) {
        let line_no = i + 1;
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        doc.words += trimmed.split_whitespace().count();
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
            let heading = trimmed[hashes..].trim().trim_end_matches('#').trim();
            if hashes == 1 && doc.title.is_empty() {
                doc.title = heading.to_string();
            }
            doc.headings.push(Heading {
                depth: hashes,
                text: heading.to_string(),
                slug: slug(heading),
                line: line_no,
            });
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("Level:")
            .or_else(|| trimmed.strip_prefix("level:"))
        {
            if doc.level == Level::Unstated {
                doc.level = Level::parse(rest);
            }
            continue;
        }
        if is_numbered_item(line) {
            doc.steps += 1;
        }
        links_in_line(line, line_no, &mut doc.links);
        if !summary_done {
            let plain_text = !trimmed.is_empty()
                && !is_numbered_item(line)
                && !trimmed.starts_with(['-', '*', '|', '>', '!']);
            if plain_text {
                if !paragraph.is_empty() {
                    paragraph.push(' ');
                }
                paragraph.push_str(trimmed);
            } else if !paragraph.is_empty() {
                summary_done = true;
            }
        }
    }
    if doc.summary.is_empty() {
        doc.summary = paragraph.chars().take(280).collect();
    }
    doc
}

/// What kind of thing an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    Page,
    Link,
    Workflow,
    Skin,
}

/// One thing in the catalog.
#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    pub entry: EntryKind,
    /// Kind and id of the pack it belongs to.
    pub kind: PackKind,
    pub pack: String,
    pub pack_title: String,
    pub origin: String,
    pub language: String,
    /// File inside the pack.
    pub file: String,
    pub title: String,
    pub summary: String,
    pub level: Level,
    pub tags: Vec<String>,
    /// For a link: where it points.
    pub url: Option<String>,
    pub headings: Vec<String>,
    pub words: usize,
    /// Text that is searched, with its line numbers kept.
    #[serde(skip)]
    pub body: String,
}

/// A file of a pack that could not be turned into entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unreadable {
    pub pack: String,
    pub file: String,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub entries: Vec<Entry>,
    pub unreadable: Vec<Unreadable>,
}

fn base(pack: &Pack, entry: EntryKind, file: &str) -> Entry {
    let m = &pack.manifest;
    Entry {
        entry,
        kind: m.kind,
        pack: m.id.clone(),
        pack_title: m.title.clone(),
        origin: pack.origin.as_str().to_string(),
        language: m.language.clone(),
        file: file.to_string(),
        title: String::new(),
        summary: String::new(),
        level: Level::Unstated,
        tags: Vec::new(),
        url: None,
        headings: Vec::new(),
        words: 0,
        body: String::new(),
    }
}

fn file_stem(file: &str) -> String {
    let name = file.rsplit('/').next().unwrap_or(file);
    name.rsplit_once('.')
        .map_or(name, |(stem, _)| stem)
        .replace(['-', '_'], " ")
}

fn add_pack(pack: &Pack, catalog: &mut Catalog) {
    let kind = pack.manifest.kind;
    let pack_name = format!("{}:{}", kind.as_str(), pack.manifest.id);
    for file in pack.files() {
        let typed = matches!(
            (kind, file.as_str()),
            (PackKind::Reference, LINKS_FILE)
                | (PackKind::Workflow, WORKFLOW_FILE)
                | (PackKind::Skin, SKIN_FILE)
        );
        if !typed && !file.to_lowercase().ends_with(".md") {
            continue;
        }
        let text = match read_pack_file(pack, &file) {
            Ok(text) => text,
            Err(e) => {
                catalog.unreadable.push(Unreadable {
                    pack: pack_name.clone(),
                    file,
                    message: e.to_string(),
                });
                continue;
            }
        };
        let mut problem = None;
        match (kind, file.as_str()) {
            (PackKind::Reference, LINKS_FILE) => match parse_links(&text) {
                Ok(links) => {
                    for link in links {
                        let mut e = base(pack, EntryKind::Link, &file);
                        e.title = link.title.clone();
                        e.summary = link.good_for.clone();
                        e.tags = link.tags.clone();
                        e.body = format!("{}\n{}\n{}", link.title, link.good_for, link.url);
                        e.url = Some(link.url);
                        catalog.entries.push(e);
                    }
                }
                Err(e) => problem = Some(e),
            },
            (PackKind::Workflow, WORKFLOW_FILE) => match parse_workflow(&text) {
                Ok(wf) => {
                    let mut e = base(pack, EntryKind::Workflow, &file);
                    e.title = wf.title.clone();
                    e.summary = wf.summary.clone();
                    e.headings = wf.steps.iter().map(|s| s.tool.clone()).collect();
                    e.body = wf
                        .steps
                        .iter()
                        .map(|s| format!("{} {}", s.tool, s.description))
                        .collect::<Vec<_>>()
                        .join("\n");
                    catalog.entries.push(e);
                }
                Err(e) => problem = Some(e),
            },
            (PackKind::Skin, SKIN_FILE) => match parse_skin(&text) {
                Ok(skin) => {
                    let mut e = base(pack, EntryKind::Skin, &file);
                    e.title = skin.name.clone();
                    e.summary = format!(
                        "{} skin, {} density",
                        if skin.light { "Light" } else { "Dark" },
                        if skin.density.is_empty() {
                            "normal"
                        } else {
                            skin.density.as_str()
                        }
                    );
                    e.body = text;
                    catalog.entries.push(e);
                }
                Err(e) => problem = Some(e),
            },
            _ => {
                let doc = parse_markdown(&text);
                let mut e = base(pack, EntryKind::Page, &file);
                e.title = if doc.title.is_empty() {
                    file_stem(&file)
                } else {
                    doc.title
                };
                e.summary = doc.summary;
                e.level = doc.level;
                e.tags = doc.tags;
                e.headings = doc.headings.into_iter().map(|h| h.text).collect();
                e.words = doc.words;
                e.body = text;
                catalog.entries.push(e);
            }
        }
        if let Some(message) = problem {
            catalog.unreadable.push(Unreadable {
                pack: pack_name.clone(),
                file,
                message,
            });
        }
    }
}

/// Gather the entries of every pack in effect.
#[must_use]
pub fn build(registry: &PackRegistry) -> Catalog {
    let mut catalog = Catalog::default();
    for pack in registry.packs() {
        add_pack(pack, &mut catalog);
    }
    catalog
}

/// Narrow a browse or a search. Empty fields do not filter.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Pack kind, for example `howto`.
    pub kind: String,
    /// Pack id.
    pub pack: String,
    pub tag: String,
    /// `sources`, `agent_checked`, `machine_done` or `unstated`.
    pub level: String,
}

impl Filter {
    fn admits(&self, e: &Entry) -> bool {
        let is = |wanted: &str, got: &str| {
            wanted.trim().is_empty() || wanted.trim().eq_ignore_ascii_case(got)
        };
        is(&self.kind, e.kind.as_str())
            && is(&self.pack, &e.pack)
            && is(&self.level, e.level.as_str())
            && (self.tag.trim().is_empty()
                || e.tags
                    .iter()
                    .any(|t| t.eq_ignore_ascii_case(self.tag.trim())))
    }
}

/// Entries that pass the filter, by pack kind, pack and title.
#[must_use]
pub fn browse<'a>(catalog: &'a Catalog, filter: &Filter) -> Vec<&'a Entry> {
    let mut out: Vec<&Entry> = catalog
        .entries
        .iter()
        .filter(|e| filter.admits(e))
        .collect();
    out.sort_by(|a, b| {
        (a.kind, &a.pack, &a.file, &a.title).cmp(&(b.kind, &b.pack, &b.file, &b.title))
    });
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Snippet {
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Hit<'a> {
    pub score: u32,
    #[serde(flatten)]
    pub entry: &'a Entry,
    pub snippets: Vec<Snippet>,
}

/// Words of a query or a text: lower case, split at anything that is not a letter or digit.
#[must_use]
pub fn terms(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

fn score(e: &Entry, wanted: &[String]) -> u32 {
    let title = e.title.to_lowercase();
    let summary = e.summary.to_lowercase();
    let headings = e.headings.join("\n").to_lowercase();
    let pack = format!("{} {}", e.pack, e.pack_title).to_lowercase();
    let body = e.body.to_lowercase();
    let mut total = 0;
    for term in wanted {
        let mut s = 0;
        if title.contains(term) {
            s += 8;
        }
        if e.tags.iter().any(|t| t == term) {
            s += 6;
        }
        if headings.contains(term) {
            s += 4;
        }
        if summary.contains(term) {
            s += 3;
        }
        if pack.contains(term) {
            s += 2;
        }
        s += body.matches(term.as_str()).take(5).count() as u32;
        // Every word has to be found somewhere.
        if s == 0 {
            return 0;
        }
        total += s;
    }
    total
}

fn snippets(e: &Entry, wanted: &[String]) -> Vec<Snippet> {
    // The block between two `---` lines at the top is data about the page, not its text.
    let front = if e.body.starts_with("---") {
        e.body
            .lines()
            .skip(1)
            .position(|l| l.trim() == "---")
            .map_or(0, |i| i + 2)
    } else {
        0
    };
    e.body
        .lines()
        .enumerate()
        .skip(front)
        .filter(|(_, line)| {
            let lower = line.to_lowercase();
            wanted.iter().any(|t| lower.contains(t))
        })
        .take(2)
        .map(|(i, line)| Snippet {
            line: i + 1,
            text: line.trim().chars().take(180).collect(),
        })
        .collect()
}

/// Entries that contain every word of the query, best first. An empty query finds nothing.
#[must_use]
pub fn search<'a>(
    catalog: &'a Catalog,
    query: &str,
    filter: &Filter,
    limit: usize,
) -> Vec<Hit<'a>> {
    let wanted = terms(query);
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<Hit> = catalog
        .entries
        .iter()
        .filter(|e| filter.admits(e))
        .filter_map(|e| {
            let s = score(e, &wanted);
            (s > 0).then(|| Hit {
                score: s,
                entry: e,
                snippets: snippets(e, &wanted),
            })
        })
        .collect();
    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.entry.title.cmp(&b.entry.title))
    });
    hits.truncate(limit.clamp(1, 200));
    hits
}

fn project_dir(dir: &str) -> Option<&Path> {
    let t = dir.trim();
    (!t.is_empty()).then(|| Path::new(t))
}

/// `catalog_list`: the entries that pass the filter, with counts by pack kind.
#[must_use]
pub fn list_json(dir: &str, filter: &Filter) -> serde_json::Value {
    let (registry, _) = load_layers(project_dir(dir));
    let catalog = build(&registry);
    let entries = browse(&catalog, filter);
    let mut by_kind = std::collections::BTreeMap::new();
    for e in &catalog.entries {
        *by_kind.entry(e.kind.as_str()).or_insert(0usize) += 1;
    }
    serde_json::json!({
        "ok": true,
        "total": catalog.entries.len(),
        "shown": entries.len(),
        "by_kind": by_kind,
        "entries": entries,
        "unreadable": catalog.unreadable,
    })
}

/// `catalog_search`: entries containing every word of the query, best first.
#[must_use]
pub fn search_json(dir: &str, query: &str, filter: &Filter, limit: usize) -> serde_json::Value {
    if terms(query).is_empty() {
        return serde_json::json!({"error": "query is required"});
    }
    let (registry, _) = load_layers(project_dir(dir));
    let catalog = build(&registry);
    let hits = search(&catalog, query, filter, if limit == 0 { 20 } else { limit });
    serde_json::json!({
        "ok": true,
        "query": query,
        "searched": catalog.entries.len(),
        "found": hits.len(),
        "hits": hits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "---\ntitle: Kerf test\ntags: laser, kerf\n---\n# Ignored heading\n\nLevel: checked by an agent against the tools.\n\nCut the coupon and measure it.\nSecond line of the paragraph.\n\n## Steps\n\n1. Write the coupon, see [the job page](laser-job.md#run-it).\n2. Measure with calipers. `[not](a-link.md)`\n\n```\n[code](never.md)\n3. not a step\n```\n\nSee <https://example.org/kerf> and [up](../other/page.md \"title\").\n";

    #[test]
    fn a_page_gives_title_level_tags_summary_steps_and_links() {
        let doc = parse_markdown(PAGE);
        assert_eq!(doc.title, "Kerf test");
        assert_eq!(doc.level, Level::AgentChecked);
        assert_eq!(doc.tags, vec!["laser", "kerf"]);
        assert_eq!(
            doc.summary,
            "Cut the coupon and measure it. Second line of the paragraph."
        );
        assert_eq!(doc.steps, 2);
        let targets: Vec<&str> = doc.links.iter().map(|l| l.target.as_str()).collect();
        assert_eq!(
            targets,
            vec![
                "laser-job.md#run-it",
                "../other/page.md",
                "https://example.org/kerf"
            ]
        );
        assert_eq!(doc.links[0].line, 14);
        assert_eq!(doc.headings.len(), 2);
        assert_eq!(doc.headings[1].slug, "steps");
    }

    #[test]
    fn level_needs_the_claim_spelled_out() {
        assert_eq!(
            Level::parse("written from published sources. Not yet walked through on site."),
            Level::Sources
        );
        assert_eq!(
            Level::parse("done on a real machine by a person"),
            Level::MachineDone
        );
        assert_eq!(
            Level::parse("not yet done on a real machine"),
            Level::Unstated
        );
        assert_eq!(
            Level::parse("checked by an agent against the tools; not yet done on a real machine"),
            Level::AgentChecked
        );
        assert_eq!(Level::parse("good"), Level::Unstated);
        assert_eq!(parse_markdown("# T\n\ntext\n").level, Level::Unstated);
    }

    #[test]
    fn slugs_match_the_usual_anchor_rule() {
        assert_eq!(slug("Run it"), "run-it");
        assert_eq!(slug("What you end up with"), "what-you-end-up-with");
        assert_eq!(slug("Cost & time (ranges)"), "cost--time-ranges");
    }

    fn entry(title: &str, tags: &[&str], body: &str) -> Entry {
        Entry {
            entry: EntryKind::Page,
            kind: PackKind::Howto,
            pack: "p".to_string(),
            pack_title: "P".to_string(),
            origin: "builtin".to_string(),
            language: "en".to_string(),
            file: format!("{title}.md"),
            title: title.to_string(),
            summary: String::new(),
            level: Level::Unstated,
            tags: tags.iter().map(ToString::to_string).collect(),
            url: None,
            headings: Vec::new(),
            words: 0,
            body: body.to_string(),
        }
    }

    #[test]
    fn search_needs_every_word_and_ranks_titles_first() {
        let catalog = Catalog {
            entries: vec![
                entry(
                    "Milling a plate",
                    &[],
                    "tabs hold the part\nkerf is for lasers",
                ),
                entry("Kerf test", &["laser"], "cut the coupon\nmeasure the kerf"),
                entry("Unrelated", &[], "nothing here"),
            ],
            unreadable: Vec::new(),
        };
        let hits = search(&catalog, "KERF", &Filter::default(), 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].entry.title, "Kerf test");
        assert_eq!(
            hits[0].snippets[0],
            Snippet {
                line: 2,
                text: "measure the kerf".to_string()
            }
        );
        assert!(search(&catalog, "kerf tabs", &Filter::default(), 10).len() == 1);
        assert!(search(&catalog, "kerf unicorn", &Filter::default(), 10).is_empty());
        assert!(search(&catalog, "  ", &Filter::default(), 10).is_empty());
        let tagged = Filter {
            tag: "laser".to_string(),
            ..Filter::default()
        };
        assert_eq!(browse(&catalog, &tagged).len(), 1);
        let other_kind = Filter {
            kind: "cookbook".to_string(),
            ..Filter::default()
        };
        assert!(search(&catalog, "kerf", &other_kind, 10).is_empty());
    }
}
