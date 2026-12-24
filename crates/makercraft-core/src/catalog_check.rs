//! Catalog checks (E13): what each pack kind must contain, and whether its links lead
//! anywhere. Links inside and between packs are always resolved. Web links are only opened
//! when asked for; a dead one is reported and stays in its file, marked, not deleted.

use crate::catalog::{build, parse_markdown, Level};
use crate::catalog_kinds::{
    parse_links, parse_skin, parse_workflow, skin_pairs, COOKBOOK_FILE, COOKBOOK_SECTIONS,
    LINKS_FILE, MIN_CONTRAST, SKIN_FILE, WORKFLOW_FILE,
};
use crate::packs::{
    load_layers, read_pack_file, Pack, PackKind, PackProblem, PackRegistry, REVIEW_MAX_AGE_DAYS,
};
use chrono::NaiveDate;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Most web addresses opened in one run.
pub const MAX_ONLINE_LINKS: usize = 200;

/// Asks a web address for its HTTP status. `Err` means no answer at all.
pub type Probe<'a> = &'a dyn Fn(&str) -> Result<u16, String>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    /// `error`, `warning` or `info`.
    pub level: &'static str,
    pub code: &'static str,
    /// `kind:id` of the pack.
    pub pack: String,
    pub file: String,
    /// Line in the file, 0 when the finding is about the whole file or pack.
    pub line: usize,
    pub text: String,
}

/// One link and what became of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkResult {
    pub pack: String,
    pub file: String,
    pub line: usize,
    pub target: String,
    /// `file`, `anchor`, `pack` or `web`.
    pub kind: &'static str,
    /// `ok`, `missing`, `bad_anchor`, `outside_pack`, `unknown_pack`, `not_checked`, `alive`,
    /// `dead` or `no_answer`.
    pub status: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CheckReport {
    /// No finding of level `error`.
    pub ok: bool,
    pub packs: usize,
    pub entries: usize,
    pub errors: usize,
    pub warnings: usize,
    pub web_links: usize,
    /// Whether web links were opened in this run.
    pub online: bool,
    pub dead_links: usize,
    pub findings: Vec<Finding>,
    pub links: Vec<LinkResult>,
}

struct Ctx<'a> {
    registry: &'a PackRegistry,
    today: NaiveDate,
    findings: Vec<Finding>,
    links: Vec<LinkResult>,
}

impl Ctx<'_> {
    fn find(
        &mut self,
        level: &'static str,
        code: &'static str,
        pack: &str,
        file: &str,
        line: usize,
        text: String,
    ) {
        self.findings.push(Finding {
            level,
            code,
            pack: pack.to_string(),
            file: file.to_string(),
            line,
            text,
        });
    }
}

fn pack_name(pack: &Pack) -> String {
    format!("{}:{}", pack.manifest.kind.as_str(), pack.manifest.id)
}

/// `dir/of/file.md` plus `../x.md` as a path inside the pack; `None` when it leaves the pack.
fn resolve(file: &str, target: &str) -> Option<String> {
    let mut parts: Vec<&str> = file.split('/').collect();
    parts.pop();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

fn has_anchor(pack: &Pack, file: &str, anchor: &str) -> bool {
    read_pack_file(pack, file).is_ok_and(|text| {
        parse_markdown(&text)
            .headings
            .iter()
            .any(|h| h.slug == anchor.to_lowercase())
    })
}

/// Check one link of one file and record what it is.
fn check_link(ctx: &mut Ctx, pack: &Pack, file: &str, line: usize, target: &str) {
    let name = pack_name(pack);
    let mut result = LinkResult {
        pack: name.clone(),
        file: file.to_string(),
        line,
        target: target.to_string(),
        kind: "file",
        status: "ok",
        detail: String::new(),
    };
    let lower = target.to_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        result.kind = "web";
        result.status = "not_checked";
    } else if lower.starts_with("mailto:") {
        return;
    } else if let Some(rest) = target.strip_prefix("pack:") {
        // pack:kind:id or pack:kind:id/file.md#anchor
        result.kind = "pack";
        let (pack_part, path) = rest.split_once('/').map_or((rest, ""), |(a, b)| (a, b));
        let (path, anchor) = path.split_once('#').map_or((path, ""), |(a, b)| (a, b));
        let other = pack_part
            .split_once(':')
            .and_then(|(kind, id)| ctx.registry.get(PackKind::parse(kind)?, id));
        match other {
            None => {
                result.status = "unknown_pack";
                ctx.find(
                    "error",
                    "link_unknown_pack",
                    &name,
                    file,
                    line,
                    format!("{target}: no such pack is loaded"),
                );
            }
            Some(other) if !path.is_empty() && !other.has_file(path) => {
                result.status = "missing";
                ctx.find(
                    "error",
                    "link_missing_file",
                    &name,
                    file,
                    line,
                    format!("{target}: the pack has no file {path}"),
                );
            }
            Some(other) if !anchor.is_empty() && !has_anchor(other, path, anchor) => {
                result.status = "bad_anchor";
                ctx.find(
                    "warning",
                    "link_bad_anchor",
                    &name,
                    file,
                    line,
                    format!("{target}: no heading #{anchor}"),
                );
            }
            Some(_) => {}
        }
    } else if target.contains("://")
        || lower.starts_with("javascript:")
        || lower.starts_with("file:")
    {
        result.status = "outside_pack";
        ctx.find(
            "error",
            "link_scheme",
            &name,
            file,
            line,
            format!("{target}: only http, https, pack: and files of the pack can be linked"),
        );
    } else {
        let (path, anchor) = target.split_once('#').map_or((target, ""), |(a, b)| (a, b));
        let path = path.replace("%20", " ");
        if path.is_empty() {
            result.kind = "anchor";
            if !has_anchor(pack, file, anchor) {
                result.status = "bad_anchor";
                ctx.find(
                    "warning",
                    "link_bad_anchor",
                    &name,
                    file,
                    line,
                    format!("{target}: this page has no such heading"),
                );
            }
        } else {
            match resolve(file, &path) {
                None => {
                    result.status = "outside_pack";
                    ctx.find(
                        "error",
                        "link_outside_pack",
                        &name,
                        file,
                        line,
                        format!("{target}: leaves the pack; a pack is read on its own"),
                    );
                }
                Some(rel) if !pack.has_file(&rel) => {
                    result.status = "missing";
                    ctx.find(
                        "error",
                        "link_missing_file",
                        &name,
                        file,
                        line,
                        format!("{target}: the pack has no file {rel}"),
                    );
                }
                Some(rel) if !anchor.is_empty() && !has_anchor(pack, &rel, anchor) => {
                    result.status = "bad_anchor";
                    ctx.find(
                        "warning",
                        "link_bad_anchor",
                        &name,
                        file,
                        line,
                        format!("{target}: {rel} has no heading #{anchor}"),
                    );
                }
                Some(_) => {}
            }
        }
    }
    ctx.links.push(result);
}

fn check_page(ctx: &mut Ctx, pack: &Pack, file: &str, text: &str) {
    let name = pack_name(pack);
    let kind = pack.manifest.kind;
    let doc = parse_markdown(text);
    if doc.title.is_empty() {
        ctx.find(
            "warning",
            "page_no_title",
            &name,
            file,
            0,
            "The page has no title: start it with a '# ' heading.".to_string(),
        );
    }
    if matches!(kind, PackKind::Howto | PackKind::Cookbook) && doc.level == Level::Unstated {
        ctx.find("warning", "level_missing", &name, file, 0, "The page does not say what it rests on. Add a line 'Level:' with one of: written from published sources, checked by an agent against the tools, done on a real machine by a person.".to_string());
    }
    if kind == PackKind::Howto && doc.steps == 0 {
        ctx.find(
            "warning",
            "howto_no_steps",
            &name,
            file,
            0,
            "A how-to is a task from start to finish: number its steps.".to_string(),
        );
    }
    if kind == PackKind::Cookbook && file == COOKBOOK_FILE {
        for section in COOKBOOK_SECTIONS {
            let found = doc
                .headings
                .iter()
                .any(|h| h.text.to_lowercase().starts_with(&section.to_lowercase()));
            if !found {
                ctx.find(
                    "warning",
                    "cookbook_section_missing",
                    &name,
                    file,
                    0,
                    format!("The cookbook has no section '{section}'."),
                );
            }
        }
    }
    for link in &doc.links {
        check_link(ctx, pack, file, link.line, &link.target);
    }
}

fn check_reference(ctx: &mut Ctx, pack: &Pack) {
    let name = pack_name(pack);
    let Ok(text) = read_pack_file(pack, LINKS_FILE) else {
        ctx.find(
            "error",
            "links_missing",
            &name,
            LINKS_FILE,
            0,
            "A reference pack needs a links.toml.".to_string(),
        );
        return;
    };
    let links = match parse_links(&text) {
        Ok(links) => links,
        Err(e) => {
            ctx.find("error", "links_invalid", &name, LINKS_FILE, 0, e);
            return;
        }
    };
    if links.is_empty() {
        ctx.find(
            "warning",
            "links_empty",
            &name,
            LINKS_FILE,
            0,
            "The reference pack has no links.".to_string(),
        );
    }
    for link in &links {
        let line = text
            .lines()
            .position(|l| l.contains(link.url.as_str()))
            .map_or(0, |i| i + 1);
        if !(link.url.starts_with("https://") || link.url.starts_with("http://")) {
            ctx.find(
                "error",
                "link_scheme",
                &name,
                LINKS_FILE,
                line,
                format!("{:?}: a reference is an http or https address", link.url),
            );
            continue;
        }
        if link.good_for.trim().is_empty() {
            ctx.find(
                "warning",
                "link_no_purpose",
                &name,
                LINKS_FILE,
                line,
                format!("{}: say what the link is good for (good_for).", link.title),
            );
        }
        match NaiveDate::parse_from_str(link.checked.trim(), "%Y-%m-%d") {
            Err(_) if link.checked.trim().is_empty() => {
                ctx.find(
                    "warning",
                    "link_never_checked",
                    &name,
                    LINKS_FILE,
                    line,
                    format!("{}: no date it was last checked.", link.title),
                );
            }
            Err(_) => {
                ctx.find(
                    "error",
                    "link_bad_date",
                    &name,
                    LINKS_FILE,
                    line,
                    format!(
                        "{}: checked must be a date like 2026-12-24, got {:?}",
                        link.title, link.checked
                    ),
                );
            }
            Ok(date) if date > ctx.today => {
                ctx.find(
                    "error",
                    "link_bad_date",
                    &name,
                    LINKS_FILE,
                    line,
                    format!("{}: checked on {date}, which is in the future.", link.title),
                );
            }
            Ok(date) if (ctx.today - date).num_days() > REVIEW_MAX_AGE_DAYS => {
                ctx.find(
                    "info",
                    "link_check_old",
                    &name,
                    LINKS_FILE,
                    line,
                    format!("{}: last checked {date}, more than a year ago.", link.title),
                );
            }
            Ok(_) => {}
        }
        ctx.links.push(LinkResult {
            pack: name.clone(),
            file: LINKS_FILE.to_string(),
            line,
            target: link.url.clone(),
            kind: "web",
            status: "not_checked",
            detail: if link.dead {
                "marked dead".to_string()
            } else {
                String::new()
            },
        });
    }
}

fn check_typed(ctx: &mut Ctx, pack: &Pack) {
    let name = pack_name(pack);
    match pack.manifest.kind {
        PackKind::Howto => {
            if !pack
                .files()
                .iter()
                .any(|f| f.to_lowercase().ends_with(".md"))
            {
                ctx.find(
                    "error",
                    "howto_empty",
                    &name,
                    "",
                    0,
                    "A how-to pack needs at least one .md page.".to_string(),
                );
            }
        }
        PackKind::Cookbook => {
            if !pack.has_file(COOKBOOK_FILE) {
                ctx.find(
                    "error",
                    "cookbook_missing",
                    &name,
                    COOKBOOK_FILE,
                    0,
                    "A cookbook pack needs a cookbook.md.".to_string(),
                );
            }
        }
        PackKind::Reference => check_reference(ctx, pack),
        PackKind::Workflow => match read_pack_file(pack, WORKFLOW_FILE)
            .map_err(|e| e.to_string())
            .and_then(|t| parse_workflow(&t))
        {
            Ok(wf) => {
                if !wf.steps.iter().any(|s| s.requires_confirm) {
                    ctx.find("info", "workflow_no_checkpoint", &name, WORKFLOW_FILE, 0, "No step asks for confirmation. That is right only when nothing is written and no machine moves.".to_string());
                }
            }
            Err(e) => ctx.find("error", "workflow_invalid", &name, WORKFLOW_FILE, 0, e),
        },
        PackKind::Skin => match read_pack_file(pack, SKIN_FILE)
            .map_err(|e| e.to_string())
            .and_then(|t| parse_skin(&t))
        {
            Ok(skin) => {
                for pair in skin_pairs(&skin) {
                    match pair.ratio {
                        None => ctx.find("error", "skin_bad_colour", &name, SKIN_FILE, 0, format!("{} or {} is not a colour like #1a2b3c.", pair.text, pair.on)),
                        Some(ratio) if !pair.passes => ctx.find("error", "skin_low_contrast", &name, SKIN_FILE, 0, format!("{} on {} has contrast {ratio:.2}; at least {MIN_CONTRAST} is needed to read it.", pair.text, pair.on)),
                        Some(_) => {}
                    }
                }
            }
            Err(e) => ctx.find("error", "skin_invalid", &name, SKIN_FILE, 0, e),
        },
        _ => {}
    }
}

/// Open the web links, each address once, and record which are dead.
fn probe_web(ctx: &mut Ctx, probe: Probe) {
    let mut seen: BTreeMap<String, (&'static str, String)> = BTreeMap::new();
    let mut extra = Vec::new();
    for i in 0..ctx.links.len() {
        if ctx.links[i].kind != "web" {
            continue;
        }
        let url = ctx.links[i].target.clone();
        if !seen.contains_key(&url) {
            if seen.len() >= MAX_ONLINE_LINKS {
                continue;
            }
            let outcome = match probe(&url) {
                Ok(status) if status < 400 => ("alive", format!("HTTP {status}")),
                // Refused or rate-limited is an answer from a live server, not a dead page.
                Ok(status) if matches!(status, 401 | 403 | 429) || status >= 500 => (
                    "no_answer",
                    format!("HTTP {status}: the server answered but did not show the page"),
                ),
                Ok(status) => ("dead", format!("HTTP {status}")),
                Err(e) => ("no_answer", e.chars().take(160).collect()),
            };
            seen.insert(url.clone(), outcome);
        }
        let Some((status, detail)) = seen.get(&url).cloned() else {
            continue;
        };
        let marked_dead = ctx.links[i].detail == "marked dead";
        let link = &mut ctx.links[i];
        link.status = status;
        link.detail = if marked_dead {
            format!("{detail}; marked dead")
        } else {
            detail.clone()
        };
        let (pack, file, line) = (link.pack.clone(), link.file.clone(), link.line);
        match (status, marked_dead) {
            ("dead", false) => extra.push((
                "error",
                "link_dead",
                pack,
                file,
                line,
                format!("{url}: {detail}. Mark it dead or replace it; do not delete the entry."),
            )),
            ("dead", true) => extra.push((
                "info",
                "link_dead_marked",
                pack,
                file,
                line,
                format!("{url}: {detail}, and marked dead."),
            )),
            ("alive", true) => extra.push((
                "info",
                "link_alive_again",
                pack,
                file,
                line,
                format!("{url} is marked dead but answers."),
            )),
            ("no_answer", _) => extra.push((
                "warning",
                "link_no_answer",
                pack,
                file,
                line,
                format!("{url}: {detail}"),
            )),
            _ => {}
        }
    }
    for (level, code, pack, file, line, text) in extra {
        ctx.find(level, code, &pack, &file, line, text);
    }
}

/// Check every pack in effect. `probe` opens web links; without it they are listed as
/// `not_checked`.
#[must_use]
pub fn check(
    registry: &PackRegistry,
    problems: &[PackProblem],
    today: NaiveDate,
    probe: Option<Probe>,
) -> CheckReport {
    let mut ctx = Ctx {
        registry,
        today,
        findings: Vec::new(),
        links: Vec::new(),
    };
    for p in problems {
        ctx.find(
            "error",
            "pack_not_loaded",
            "",
            &p.path,
            0,
            p.message.clone(),
        );
    }
    for unmet in registry.unmet_requires() {
        ctx.find(
            "error",
            "requires_missing",
            &unmet.pack,
            "pack.toml",
            0,
            format!("requires {}, which is not loaded.", unmet.missing),
        );
    }
    for pack in registry.packs() {
        check_typed(&mut ctx, pack);
        for file in pack.files() {
            if !file.to_lowercase().ends_with(".md") {
                continue;
            }
            match read_pack_file(pack, &file) {
                Ok(text) => check_page(&mut ctx, pack, &file, &text),
                Err(e) => ctx.find(
                    "error",
                    "file_unreadable",
                    &pack_name(pack),
                    &file,
                    0,
                    e.to_string(),
                ),
            }
        }
        for (i, source) in pack.manifest.sources.iter().enumerate() {
            if source.starts_with("http://") || source.starts_with("https://") {
                ctx.links.push(LinkResult {
                    pack: pack_name(pack),
                    file: "pack.toml".to_string(),
                    line: 0,
                    target: source.clone(),
                    kind: "web",
                    status: "not_checked",
                    detail: format!("source {}", i + 1),
                });
            }
        }
    }
    if let Some(probe) = probe {
        probe_web(&mut ctx, probe);
    }
    let count = |level: &str| ctx.findings.iter().filter(|f| f.level == level).count();
    let errors = count("error");
    CheckReport {
        ok: errors == 0,
        packs: registry.packs().len(),
        entries: build(registry).entries.len(),
        errors,
        warnings: count("warning"),
        web_links: ctx.links.iter().filter(|l| l.kind == "web").count(),
        online: probe.is_some(),
        dead_links: ctx.links.iter().filter(|l| l.status == "dead").count(),
        findings: ctx.findings,
        links: ctx.links,
    }
}

/// `catalog_check`: check the packs in effect; with `online`, open the web links too.
#[must_use]
pub fn check_json(dir: &str, online: bool, today: NaiveDate) -> serde_json::Value {
    let t = dir.trim();
    let (registry, problems) = load_layers((!t.is_empty()).then(|| Path::new(t)));
    let probe: Probe = &makercraft_hal::web::http_status;
    let report = check(&registry, &problems, today, online.then_some(probe));
    serde_json::to_value(&report).unwrap_or_else(|e| serde_json::json!({"error": e.to_string()}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_links_resolve_inside_the_pack_or_not_at_all() {
        assert_eq!(resolve("howto/a.md", "b.md").as_deref(), Some("howto/b.md"));
        assert_eq!(
            resolve("howto/a.md", "../spaces/x.toml").as_deref(),
            Some("spaces/x.toml")
        );
        assert_eq!(resolve("a.md", "./img/p.svg").as_deref(), Some("img/p.svg"));
        assert_eq!(resolve("a.md", "../outside.md"), None);
        assert_eq!(resolve("howto/a.md", "../../../etc/passwd"), None);
    }
}
