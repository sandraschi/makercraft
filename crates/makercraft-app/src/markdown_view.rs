//! Markdown drawn with egui, for the Catalog reader: headings, paragraphs, nested lists,
//! task lists, code blocks, quotes, tables and links. Front matter and HTML comments are left
//! out. Web links open in the browser; every other link is handed back to the caller.

use eframe::egui;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// A stretch of text with one format.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: u8,
        spans: Vec<Span>,
    },
    /// A paragraph or list item; `depth` is how many lists it is inside of, and `marker` is
    /// set on the first paragraph of an item.
    Text {
        spans: Vec<Span>,
        depth: usize,
        marker: Option<String>,
        quote: bool,
    },
    Code {
        text: String,
        language: String,
        depth: usize,
    },
    Table {
        rows: Vec<Vec<Vec<Span>>>,
    },
    Rule,
}

/// Plain text of some spans.
#[must_use]
pub fn plain(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

#[derive(Default)]
struct Builder {
    out: Vec<Block>,
    spans: Vec<Span>,
    bold: usize,
    italic: usize,
    strike: usize,
    links: Vec<String>,
    /// Next number of each open list; `None` for a bulleted one.
    lists: Vec<Option<u64>>,
    marker: Option<String>,
    quotes: usize,
    code: Option<(String, String)>,
    skipping: bool,
    table: Vec<Vec<Vec<Span>>>,
}

impl Builder {
    fn push(&mut self, text: &str, code: bool) {
        self.spans.push(Span {
            text: text.to_string(),
            bold: self.bold > 0,
            italic: self.italic > 0,
            strike: self.strike > 0,
            code,
            link: self.links.last().cloned(),
        });
    }

    /// Close the running paragraph.
    fn flush(&mut self) {
        if self.spans.is_empty() && self.marker.is_none() {
            return;
        }
        self.out.push(Block::Text {
            spans: std::mem::take(&mut self.spans),
            depth: self.lists.len(),
            marker: self.marker.take(),
            quote: self.quotes > 0,
        });
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Strong => self.bold += 1,
            Tag::Emphasis | Tag::Image { .. } => self.italic += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { dest_url, .. } => self.links.push(dest_url.to_string()),
            Tag::List(first) => {
                self.flush();
                self.lists.push(first);
            }
            Tag::Item => {
                self.marker = Some(match self.lists.last_mut() {
                    Some(Some(n)) => {
                        let text = format!("{n}.");
                        *n += 1;
                        text
                    }
                    _ => "•".to_string(),
                });
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.quotes += 1;
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                let language = match kind {
                    CodeBlockKind::Fenced(name) => name.to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((String::new(), language));
            }
            Tag::MetadataBlock(_) => self.skipping = true,
            Tag::Table(_) => {
                self.flush();
                self.table.clear();
            }
            Tag::TableHead | Tag::TableRow => self.table.push(Vec::new()),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Emphasis | TagEnd::Image => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strikethrough => self.strike = self.strike.saturating_sub(1),
            TagEnd::Link => {
                self.links.pop();
            }
            TagEnd::Paragraph | TagEnd::Item | TagEnd::HtmlBlock => self.flush(),
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.quotes = self.quotes.saturating_sub(1);
            }
            TagEnd::Heading(level) => {
                let spans = std::mem::take(&mut self.spans);
                self.out.push(Block::Heading {
                    level: match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        HeadingLevel::H3 => 3,
                        _ => 4,
                    },
                    spans,
                });
            }
            TagEnd::CodeBlock => {
                if let Some((text, language)) = self.code.take() {
                    self.out.push(Block::Code {
                        text: text.trim_end().to_string(),
                        language,
                        depth: self.lists.len(),
                    });
                }
            }
            TagEnd::MetadataBlock(_) => self.skipping = false,
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.spans);
                if let Some(row) = self.table.last_mut() {
                    row.push(cell);
                }
            }
            TagEnd::Table => {
                let rows = std::mem::take(&mut self.table);
                self.out.push(Block::Table { rows });
            }
            _ => {}
        }
    }
}

/// Read a page into blocks.
#[must_use]
pub fn parse(text: &str) -> Vec<Block> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut b = Builder::default();
    for event in Parser::new_ext(text, options) {
        match event {
            Event::Start(tag) => b.start(tag),
            Event::End(tag) => b.end(tag),
            _ if b.skipping => {}
            Event::Text(t) => match &mut b.code {
                Some((code, _)) => code.push_str(&t),
                None => b.push(&t, false),
            },
            Event::Code(t) => b.push(&t, true),
            Event::Html(t) | Event::InlineHtml(t) => {
                if !t.trim_start().starts_with("<!--") {
                    b.push(&t, false);
                }
            }
            Event::SoftBreak => b.push(" ", false),
            Event::HardBreak => b.push("\n", false),
            Event::Rule => b.out.push(Block::Rule),
            Event::TaskListMarker(done) => {
                b.marker = Some(if done { "[x]" } else { "[ ]" }.to_string());
            }
            _ => {}
        }
    }
    b.flush();
    b.out
}

fn is_web(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// Draw spans in a running line. Returns the target of a clicked link that is not on the web.
fn spans_ui(ui: &mut egui::Ui, spans: &[Span], size: Option<f32>) -> Option<String> {
    let ink = crate::skin_bridge::ink(ui.ctx());
    let mut clicked = None;
    for span in spans {
        let mut text = egui::RichText::new(&span.text);
        if let Some(size) = size {
            text = text.size(size).color(ink.heading);
        }
        // The app font has no bold cut, so weight is shown by colour.
        if span.bold {
            text = text.color(ink.heading);
        }
        if span.italic {
            text = text.italics();
        }
        if span.strike {
            text = text.strikethrough();
        }
        if span.code {
            text = text.code();
        }
        match &span.link {
            Some(url) if is_web(url) => {
                ui.hyperlink_to(text, url).on_hover_text(url);
            }
            Some(target) => {
                if ui.link(text).on_hover_text(target).clicked() {
                    clicked = Some(target.clone());
                }
            }
            None => {
                ui.label(text);
            }
        }
    }
    clicked
}

fn line_ui(ui: &mut egui::Ui, spans: &[Span], size: Option<f32>) -> Option<String> {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        spans_ui(ui, spans, size)
    })
    .inner
}

const INDENT: f32 = 18.0;

/// Draw a page. `scroll_to` is the anchor of a heading to bring into view; it is taken once
/// that heading was drawn. `copy_label` is the text of the button on code blocks. Returns the
/// target of a clicked link that does not lead to the web.
pub fn show(
    ui: &mut egui::Ui,
    blocks: &[Block],
    scroll_to: &mut Option<String>,
    copy_label: &str,
) -> Option<String> {
    let mut clicked = None;
    for (index, block) in blocks.iter().enumerate() {
        match block {
            Block::Heading { level, spans } => {
                ui.add_space(if *level <= 2 { 10.0 } else { 6.0 });
                let size = match level {
                    1 => 22.0,
                    2 => 18.0,
                    3 => 16.0,
                    _ => 14.5,
                };
                let row = ui.scope(|ui| line_ui(ui, spans, Some(size)));
                clicked = row.inner.or(clicked);
                let anchor = makercraft_core::catalog::slug(&plain(spans));
                if scroll_to.as_deref() == Some(anchor.as_str()) {
                    row.response.scroll_to_me(Some(egui::Align::TOP));
                    *scroll_to = None;
                }
                ui.add_space(2.0);
            }
            Block::Text {
                spans,
                depth,
                marker,
                quote,
            } => {
                let row = ui.horizontal_top(|ui| {
                    let indent = depth.saturating_sub(1) as f32 * INDENT;
                    ui.add_space(indent);
                    if *quote {
                        ui.separator();
                    }
                    if let Some(marker) = marker {
                        ui.label(marker);
                    } else if *depth > 0 {
                        ui.add_space(INDENT);
                    }
                    ui.vertical(|ui| line_ui(ui, spans, None)).inner
                });
                clicked = row.inner.or(clicked);
                ui.add_space(if *depth > 0 { 1.0 } else { 5.0 });
            }
            Block::Code {
                text,
                language,
                depth,
            } => {
                ui.horizontal_top(|ui| {
                    ui.add_space(*depth as f32 * INDENT);
                    egui::Frame::group(ui.style())
                        .fill(ui.visuals().extreme_bg_color)
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    if ui.small_button(copy_label).clicked() {
                                        ui.ctx().copy_text(text.clone());
                                    }
                                    ui.small(language);
                                });
                                egui::ScrollArea::horizontal()
                                    .id_salt(("markdown_code", index))
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(egui::RichText::new(text).monospace())
                                                .extend(),
                                        );
                                    });
                            });
                        });
                });
                ui.add_space(5.0);
            }
            Block::Table { rows } => {
                let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
                let width = (ui.available_width() / columns as f32 - 14.0).max(60.0);
                egui::Grid::new(("markdown_table", index))
                    .striped(true)
                    .max_col_width(width)
                    .show(ui, |ui| {
                        for (r, row) in rows.iter().enumerate() {
                            for cell in row {
                                let mut cell = cell.clone();
                                if r == 0 {
                                    cell.iter_mut().for_each(|s| s.bold = true);
                                }
                                clicked = line_ui(ui, &cell, None).or(clicked.take());
                            }
                            ui.end_row();
                        }
                    });
                ui.add_space(5.0);
            }
            Block::Rule => {
                ui.separator();
            }
        }
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "---\ntitle: Hidden\nlevel: sources\n---\n# Mill a **plate**\n\nRead [the kerf page](kerf-test.md#measure) and\n[the web](https://example.org/).\n\n<!-- a note for editors -->\n\n1. First\n2. Second, with `code`\n   - inner\n\n- [x] done\n- [ ] open\n\n```sh\ncargo run\n\nsecond\n```\n\n| Tool | Feed |\n|---|---|\n| em4 | 1920 |\n\n> careful\n\n---\nlast\n";

    #[test]
    fn a_page_becomes_blocks() {
        let blocks = parse(PAGE);
        let text = |b: &Block| match b {
            Block::Heading { spans, .. } | Block::Text { spans, .. } => plain(spans),
            Block::Code { text, .. } => text.clone(),
            Block::Table { rows } => format!("{} rows", rows.len()),
            Block::Rule => "rule".to_string(),
        };
        let all: Vec<String> = blocks.iter().map(text).collect();
        assert_eq!(
            all,
            [
                "Mill a plate",
                "Read the kerf page and the web.",
                "First",
                "Second, with code",
                "inner",
                "done",
                "open",
                "cargo run\n\nsecond",
                "2 rows",
                "careful",
                "rule",
                "last"
            ],
            "{blocks:?}"
        );
        let markers: Vec<(String, usize)> = blocks
            .iter()
            .filter_map(|b| match b {
                Block::Text {
                    marker: Some(m),
                    depth,
                    ..
                } => Some((m.clone(), *depth)),
                _ => None,
            })
            .collect();
        let want = [("1.", 1), ("2.", 1), ("•", 2), ("[x]", 1), ("[ ]", 1)];
        assert_eq!(markers, want.map(|(m, d)| (m.to_string(), d)));
        assert!(blocks
            .iter()
            .any(|b| matches!(b, Block::Text { quote: true, .. })));
    }

    #[test]
    fn formats_and_links_are_kept_on_their_words() {
        let blocks = parse("a **b** *c* ~~d~~ [e](x.md)");
        let Some(Block::Text { spans, .. }) = blocks.first() else {
            unreachable!("{blocks:?}");
        };
        let find = |t: &str| spans.iter().find(|s| s.text == t).cloned();
        assert!(find("b").is_some_and(|s| s.bold && !s.italic));
        assert!(find("c").is_some_and(|s| s.italic && !s.bold));
        assert!(find("d").is_some_and(|s| s.strike));
        assert_eq!(find("e").and_then(|s| s.link), Some("x.md".to_string()));
    }

    /// Drawing in a narrow and a wide column must not panic, and an anchor is used up by the
    /// heading it names.
    #[test]
    fn every_block_draws_and_an_anchor_is_found() {
        let blocks = parse(PAGE);
        for width in [220.0, 1200.0] {
            let ctx = egui::Context::default();
            let mut anchor = Some("mill-a-plate".to_string());
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 900.0),
                    )),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        assert_eq!(show(ui, &blocks, &mut anchor, "Copy"), None);
                    });
                });
                output.textures_delta.clear();
                assert!(!output.shapes.is_empty());
            }
            assert_eq!(anchor, None);
        }
    }
}
