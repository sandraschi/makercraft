//! The G-code page: what it is, whether this program is safe to run, and what each line says.

use crate::*;
use makercraft_core::gcode_explain::{explain_line, WordKind, WordNote};
use makercraft_core::i18n::{fmt, tr};
use std::collections::BTreeMap;

/// Above this many bytes the text is shown line by line instead of in an editor.
const EDITOR_LIMIT: usize = 200_000;
/// The line the introduction takes apart.
const EXAMPLE: &str = "G90 ; numbers are places\nG21 ; millimetres\nG0 Z5 F3000 ; up, clear of the material\nG0 X20 Y20\nM3 S8000 ; spindle on\nG1 Z-1 F200 ; down into the material\nG1 X80 F800\nG1 Y80\nG1 X20\nG1 Y20\nG0 Z5\nM5 ; spindle off\nM2\n";
const CODE_SIZE: f32 = 15.0;
/// Problems listed before the rest is only counted.
const SHOWN: usize = 6;

/// What the page remembers between frames.
#[derive(Default)]
pub(crate) struct GcodePage {
    /// Chosen line, counted from 0.
    line: Option<usize>,
    /// Bring the chosen line into view once.
    jump: bool,
    text: TextKey,
    /// Byte offset of every line start; only filled for a large file.
    starts: Vec<usize>,
    line_count: usize,
    explained: Option<(TextKey, usize, bool, makercraft_core::i18n::Lang)>,
    notes: Vec<WordNote>,
}

/// Tells one text from the next without reading all of it: a program is always replaced whole.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TextKey(usize, usize, u64);

impl TextKey {
    pub(crate) fn of(text: &str) -> Self {
        // An editor changes its text in place, so a small one is read in full.
        let sum = if text.len() <= EDITOR_LIMIT {
            text.bytes()
                .fold(7, |h: u64, b| h.wrapping_mul(31).wrapping_add(b.into()))
        } else {
            0
        };
        Self(text.as_ptr() as usize, text.len(), sum)
    }
}

/// The text of a G-code file. Prusa printers also take a packed kind, which is not text.
pub(crate) fn read_gcode(path: &std::path::Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.starts_with(b"GCDE") {
        return Err(tr("gc.binary"));
    }
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

/// PrusaSlicer writes its settings at the end of a file, the printer's name among them.
fn made_for_mk4s(text: &str) -> bool {
    text.lines()
        .rev()
        .take(1000)
        .any(|l| l.trim_end() == "; printer_model = MK4S")
}

impl GcodePage {
    fn follow(&mut self, text: &str) {
        let key = TextKey::of(text);
        if key == self.text {
            return;
        }
        self.text = key;
        self.line_count = text.lines().count();
        self.starts.clear();
        if text.len() > EDITOR_LIMIT {
            self.starts.push(0);
            self.starts
                .extend(text.match_indices('\n').map(|(i, _)| i + 1));
        }
        if self.line.is_some_and(|l| l >= self.line_count) {
            self.line = None;
        }
        // The first real move, so that the page shows at once what a line says.
        if self.line.is_none() {
            self.line = text
                .lines()
                .position(|l| l.starts_with("G1") && l.contains('X'));
        }
    }
}

fn kind_color(ui: &egui::Ui, kind: WordKind) -> egui::Color32 {
    let dark = ui.visuals().dark_mode;
    let pick = |on_dark, on_light| if dark { on_dark } else { on_light };
    match kind {
        WordKind::Rapid => pick(GOLD, egui::Color32::from_rgb(140, 80, 0)),
        WordKind::Move => pick(TEAL, egui::Color32::from_rgb(0, 105, 82)),
        WordKind::Switch => pick(ROSE, egui::Color32::from_rgb(175, 25, 40)),
        WordKind::Value => pick(MIST, egui::Color32::from_rgb(35, 70, 130)),
        WordKind::Other => skin_bridge::ink(ui.ctx()).muted,
    }
}

/// Colours of a few lines, by the first letters of each word.
fn highlight(ui: &egui::Ui, text: &str) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let mut add = |part: &str, kind: WordKind| {
        let style =
            egui::TextFormat::simple(egui::FontId::monospace(CODE_SIZE), kind_color(ui, kind));
        job.append(part, 0.0, style);
    };
    for line in text.split_inclusive('\n') {
        let (code, comment) = line.split_at(line.find([';', '(']).unwrap_or(line.len()));
        for word in code.split_inclusive(char::is_whitespace) {
            let up = word.trim().to_ascii_uppercase();
            add(
                word,
                match up.chars().next() {
                    Some('G') if up == "G0" || up == "G00" => WordKind::Rapid,
                    Some('G') => WordKind::Move,
                    Some('M') => WordKind::Switch,
                    _ => WordKind::Value,
                },
            );
        }
        add(comment, WordKind::Other);
    }
    job
}

/// `line 12: ...` as the line counted from 0.
fn line_of(message: &str) -> Option<usize> {
    let rest = message.strip_prefix("line ")?;
    let number: usize = rest.split(':').next()?.trim().parse().ok()?;
    number.checked_sub(1)
}

fn time_text(minutes: f64) -> String {
    let all = minutes.ceil().max(1.0) as u64;
    if all < 60 {
        return fmt(&tr("gc.minutes"), &[("n", &all.to_string())]);
    }
    fmt(
        &tr("gc.hours"),
        &[
            ("h", &(all / 60).to_string()),
            ("m", &(all % 60).to_string()),
        ],
    )
}

fn text(ui: &mut egui::Ui, s: impl Into<String>) {
    ui.label(egui::RichText::new(s).size(15.0));
}

/// The words of a line, one below the other, each with what it means.
fn word_list(ui: &mut egui::Ui, id: &str, notes: &[WordNote]) {
    let width = ui.available_width();
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([14.0, 8.0])
        .show(ui, |ui| {
            for note in notes {
                let color = kind_color(ui, note.kind);
                let word = egui::RichText::new(&note.word)
                    .monospace()
                    .size(CODE_SIZE)
                    .strong()
                    .color(color);
                ui.scope(|ui| {
                    ui.set_max_width(width * 0.35);
                    ui.add(egui::Label::new(word).wrap());
                });
                ui.scope(|ui| {
                    ui.set_max_width(width * 0.6);
                    ui.add(egui::Label::new(egui::RichText::new(&note.text).size(15.0)).wrap());
                });
                ui.end_row();
            }
        });
}

/// Numbers beside the text; lines with a problem are marked.
fn line_number(ui: &egui::Ui, at: egui::Pos2, line: usize, bad: bool, chosen: bool) {
    let ink = skin_bridge::ink(ui.ctx());
    let color = if bad {
        ink.danger
    } else if chosen {
        ui.visuals().strong_text_color()
    } else {
        ink.muted
    };
    let text = if bad {
        format!("! {}", line + 1)
    } else {
        (line + 1).to_string()
    };
    ui.painter().text(
        at,
        egui::Align2::RIGHT_TOP,
        text,
        egui::FontId::monospace(CODE_SIZE - 2.0),
        color,
    );
}

/// A plain surface under text, because some skins have a pattern behind the page.
fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let palette = skin_bridge::palette(ui.ctx());
    craft_biz_ui::skins::skin_card(ui, &palette, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

impl MakerCraftApp {
    pub(crate) fn page_gcode(&mut self, ui: &mut egui::Ui) {
        self.gcode_page.follow(&self.gcode_buffer);
        egui::ScrollArea::vertical()
            .id_salt("gcode_page")
            .show(ui, |ui| {
                big_heading(ui, &tr("gc.title"));
                ui.add_space(8.0);
                self.gcode_about(ui);
                ui.add_space(8.0);
                self.gcode_actions(ui);
                ui.add_space(8.0);
                self.gcode_result(ui);
                ui.add_space(8.0);
                if self.gcode_buffer.trim().is_empty() {
                    return;
                }
                // Text and explanation side by side, or one below the other in a narrow window.
                let height = (ui.ctx().content_rect().height() * 0.55).max(320.0);
                if ui.available_width() < 600.0 {
                    card(ui, |ui| self.gcode_line(ui));
                    ui.add_space(8.0);
                    self.gcode_text(ui, height);
                } else {
                    let all = ui.available_width();
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(all * 0.56, height),
                            egui::Layout::top_down(egui::Align::LEFT),
                            |ui| self.gcode_text(ui, height),
                        );
                        ui.add_space(8.0);
                        ui.vertical(|ui| card(ui, |ui| self.gcode_line(ui)));
                    });
                }
            });
    }

    fn gcode_about(&self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            let title = egui::RichText::new(tr("gc.about")).size(17.0).strong();
            egui::CollapsingHeader::new(title)
                .id_salt("gcode_about")
                .default_open(true)
                .show_unindented(ui, |ui| {
                    for id in [
                        "gc.about_what_text",
                        "gc.about_from_text",
                        "gc.about_do_text",
                    ] {
                        ui.add_space(4.0);
                        text(ui, tr(id));
                    }
                });
        });
    }

    fn gcode_actions(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("gc.open")).clicked() {
                let picked = rfd::FileDialog::new()
                    .set_title(tr("gc.open"))
                    .add_filter(
                        tr("gc.kind_files"),
                        &["gcode", "gco", "g", "nc", "ngc", "tap", "cnc"],
                    )
                    .add_filter(tr("gc.kind_all"), &["*"])
                    .pick_file();
                if let Some(path) = picked {
                    self.open_gcode(&path);
                }
            }
            if ui.button(tr("gc.example")).clicked() {
                self.active_profile = ActiveProfile::Cnc3018;
                self.set_gcode(EXAMPLE.to_string());
                self.gcode_page.line = Some(5);
            }
            let filled = !self.gcode_buffer.trim().is_empty();
            if ui
                .add_enabled(filled, egui::Button::new(tr("gc.save")))
                .clicked()
            {
                self.save_gcode_as();
            }
            let show = ui.add_enabled(filled, egui::Button::new(tr("gc.path")));
            if show.on_hover_text(tr("gc.path_hint")).clicked() {
                self.active_tab = BenchTab::Preview;
            }
            ui.separator();
            text(ui, tr("gc.machine"));
            let before = self.active_profile;
            egui::ComboBox::from_id_salt("gcode_machine")
                .selected_text(before.short_label())
                .show_ui(ui, |ui| {
                    for p in ActiveProfile::ALL {
                        ui.selectable_value(&mut self.active_profile, *p, p.short_label());
                    }
                });
            if self.active_profile != before {
                self.analyze();
            }
            if ui
                .add_enabled(filled, egui::Button::new(tr("gc.check")))
                .on_hover_text("F5")
                .clicked()
            {
                self.analyze();
            }
        });
    }

    pub(crate) fn open_gcode(&mut self, path: &std::path::Path) {
        match read_gcode(path) {
            Ok(contents) => {
                self.file_path_input = path.display().to_string();
                if made_for_mk4s(&contents) {
                    self.active_profile = ActiveProfile::PrusaMk4s;
                }
                // The sample block has nothing to do with the opened file.
                let sample = sample_calibration_part_stl().name;
                if self.stl_mesh.as_ref().is_some_and(|m| m.name == sample) {
                    self.stl_mesh = None;
                }
                self.set_gcode(contents);
                self.analyze();
                self.gcode_page.line = None;
            }
            Err(e) => {
                self.status_msg = Self::status_text("open_failed", &[("error", &e)]);
            }
        }
    }

    fn save_gcode_as(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title(tr("gc.save"))
            .add_filter(tr("gc.kind_files"), &["gcode", "nc"])
            .save_file()
        else {
            return;
        };
        self.status_msg = match std::fs::write(&path, &self.gcode_buffer) {
            Ok(()) => {
                self.file_path_input = path.display().to_string();
                Self::status_text("saved_file", &[("path", &self.file_path_input)])
            }
            Err(e) => Self::status_text("save_failed", &[("error", &e.to_string())]),
        };
    }

    /// Safe or not, in one sentence, and what to look at.
    fn gcode_result(&mut self, ui: &mut egui::Ui) {
        if self.gcode_buffer.trim().is_empty() {
            text(ui, tr("gc.none"));
            return;
        }
        let ink = skin_bridge::ink(ui.ctx());
        let machine = self.active_profile.short_label();
        let mut jump = None;
        let Some(report) = &self.lint_report else {
            skin_bridge::accent_card(ui, ink.danger, |ui| {
                ui.set_width(ui.available_width());
                let title = egui::RichText::new(tr("gc.unread")).size(17.0).strong();
                ui.label(title.color(ink.danger));
                text(ui, self.status_msg.as_str());
            });
            return;
        };
        let safe = report.passes_safety && report.errors.is_empty();
        let accent = if safe { ink.ok } else { ink.danger };
        skin_bridge::accent_card(ui, accent, |ui| {
            ui.set_width(ui.available_width());
            let n = report.errors.len().to_string();
            let id = match (safe, report.errors.len()) {
                (true, _) => "gc.ok",
                (false, 1) => "gc.bad_one",
                _ => "gc.bad",
            };
            let title = fmt(&tr(id), &[("machine", machine), ("n", &n)]);
            ui.label(egui::RichText::new(title).size(17.0).strong().color(accent));
            text(
                ui,
                fmt(
                    &tr("gc.facts"),
                    &[
                        ("lines", &self.gcode_page.line_count.to_string()),
                        ("moves", &report.segment_count.to_string()),
                        (
                            "metres",
                            &format!("{:.1}", report.travel_distance_mm / 1000.0),
                        ),
                        ("time", &time_text(report.estimated_minutes)),
                    ],
                ),
            );
            message_list(ui, &report.errors, &mut jump);
            if safe {
                text(ui, tr("gc.limits_of_check"));
            }
            if !report.warnings.is_empty() {
                let n = report.warnings.len().to_string();
                egui::CollapsingHeader::new(fmt(&tr("gc.notes"), &[("n", &n)]))
                    .id_salt("gcode_notes")
                    .show(ui, |ui| message_list(ui, &report.warnings, &mut jump));
            }
        });
        if jump.is_some() {
            self.gcode_page.line = jump;
            self.gcode_page.jump = true;
        }
    }

    /// The chosen line, taken apart.
    fn gcode_line(&mut self, ui: &mut egui::Ui) {
        let Some(line) = self.gcode_page.line else {
            text(ui, tr("gc.line_hint"));
            return;
        };
        let printer = self.active_profile != ActiveProfile::Cnc3018;
        let key = (self.gcode_page.text, line, printer, self.locale);
        if self.gcode_page.explained != Some(key) {
            self.gcode_page.notes = explain_line(&self.gcode_buffer, line, printer);
            self.gcode_page.explained = Some(key);
        }
        let title = fmt(&tr("gc.line"), &[("n", &(line + 1).to_string())]);
        ui.label(egui::RichText::new(title).size(17.0).strong());
        ui.add_space(6.0);
        if self.gcode_page.notes.is_empty() {
            text(ui, tr("gc.line_empty"));
        } else {
            word_list(ui, "gcode_line", &self.gcode_page.notes);
        }
    }

    fn gcode_text(&mut self, ui: &mut egui::Ui, height: f32) {
        let bad: BTreeMap<usize, ()> = self
            .lint_report
            .iter()
            .flat_map(|r| &r.errors)
            .filter_map(|e| Some((line_of(e)?, ())))
            .collect();
        let digits = self.gcode_page.line_count.max(1).ilog10() + 3;
        let gutter = digits as f32 * CODE_SIZE * 0.62;
        if self.gcode_buffer.len() > EDITOR_LIMIT {
            self.gcode_rows(ui, height, gutter, &bad);
        } else {
            self.gcode_editor(ui, height, gutter, &bad);
        }
    }

    fn gcode_editor(
        &mut self,
        ui: &mut egui::Ui,
        height: f32,
        gutter: f32,
        bad: &BTreeMap<usize, ()>,
    ) {
        egui::ScrollArea::vertical()
            .id_salt("gcode_editor")
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add_space(gutter);
                    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, width: f32| {
                        let mut job = highlight(ui, buf.as_str());
                        job.wrap.max_width = width;
                        ui.fonts_mut(|f| f.layout_job(job))
                    };
                    let before = TextKey::of(&self.gcode_buffer);
                    let out = egui::TextEdit::multiline(&mut self.gcode_buffer)
                        .id_salt("gcode_buffer")
                        .desired_width(f32::INFINITY)
                        .desired_rows(14)
                        .font(egui::FontId::monospace(CODE_SIZE))
                        .layouter(&mut layouter)
                        .show(ui);
                    if TextKey::of(&self.gcode_buffer).2 != before.2 {
                        // The result above has to belong to the text below it.
                        self.analyze();
                    }
                    if let Some(cursor) = out.cursor_range {
                        if !self.gcode_page.jump {
                            let ahead = self.gcode_buffer.chars().take(cursor.primary.index.into());
                            self.gcode_page.line = Some(ahead.filter(|c| *c == '\n').count());
                        }
                    }
                    let mut line = 0;
                    let mut first = true;
                    for row in &out.galley.rows {
                        if first {
                            let at = out.galley_pos + egui::vec2(-12.0, row.pos.y + 1.0);
                            let chosen = self.gcode_page.line == Some(line);
                            line_number(ui, at, line, bad.contains_key(&line), chosen);
                            if chosen && self.gcode_page.jump {
                                let rect = row.rect().translate(out.galley_pos.to_vec2());
                                ui.scroll_to_rect(rect, Some(egui::Align::Center));
                                self.gcode_page.jump = false;
                                out.response.surrender_focus();
                            }
                        }
                        first = row.ends_with_newline;
                        line += usize::from(first);
                    }
                    self.gcode_page.jump = false;
                });
            });
    }

    /// A large file: only the visible lines are drawn.
    fn gcode_rows(
        &mut self,
        ui: &mut egui::Ui,
        height: f32,
        gutter: f32,
        bad: &BTreeMap<usize, ()>,
    ) {
        let lines = self.gcode_page.line_count;
        text(ui, fmt(&tr("gc.large"), &[("lines", &lines.to_string())]));
        let row_height = CODE_SIZE + 6.0;
        let mut area = egui::ScrollArea::vertical()
            .id_salt("gcode_rows")
            .max_height(height)
            .auto_shrink([false, true]);
        if std::mem::take(&mut self.gcode_page.jump) {
            let line = self.gcode_page.line.unwrap_or(0) as f32;
            let full = row_height + ui.spacing().item_spacing.y;
            area = area.vertical_scroll_offset((line * full - height / 2.0).max(0.0));
        }
        area.show_rows(ui, row_height, lines, |ui, range| {
            for i in range {
                let start = self.gcode_page.starts.get(i).copied().unwrap_or(0);
                let line = self
                    .gcode_buffer
                    .get(start..)
                    .and_then(|t| t.lines().next())
                    .unwrap_or("");
                let size = egui::vec2(ui.available_width(), row_height);
                let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
                let chosen = self.gcode_page.line == Some(i);
                if chosen || response.hovered() {
                    let fill = if chosen {
                        ui.visuals().selection.bg_fill.gamma_multiply(0.5)
                    } else {
                        ui.visuals().faint_bg_color
                    };
                    ui.painter().rect_filled(rect, 3.0, fill);
                }
                line_number(
                    ui,
                    rect.left_top() + egui::vec2(gutter - 10.0, 3.0),
                    i,
                    bad.contains_key(&i),
                    chosen,
                );
                let mut job = highlight(ui, line);
                job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - gutter);
                let galley = ui.fonts_mut(|f| f.layout_job(job));
                let at = rect.left_top() + egui::vec2(gutter, 2.0);
                ui.painter().galley(at, galley, ui.visuals().text_color());
                if response.clicked() {
                    self.gcode_page.line = Some(i);
                }
            }
        });
    }
}

/// Messages of the check; one that names a line leads to it.
fn message_list(ui: &mut egui::Ui, messages: &[String], jump: &mut Option<usize>) {
    for m in messages.iter().take(SHOWN) {
        let line = line_of(m);
        let label = egui::RichText::new(m).size(15.0);
        if line.is_none() {
            ui.add(egui::Label::new(label).wrap());
        } else if ui.link(label).on_hover_text(tr("gc.jump")).clicked() {
            *jump = line;
        }
    }
    if messages.len() > SHOWN {
        let n = (messages.len() - SHOWN).to_string();
        text(ui, fmt(&tr("gc.more"), &[("n", &n)]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything the page writes, from a drawing without a window.
    fn shown(app: &mut MakerCraftApp) -> String {
        fn collect(shape: &egui::Shape, out: &mut String) {
            match shape {
                egui::Shape::Text(t) => {
                    out.push_str(t.galley.text());
                    out.push('\n');
                }
                egui::Shape::Vec(all) => all.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        let mut out = String::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1280.0, 1600.0),
                )),
                ..Default::default()
            };
            let mut frame = ctx.run_ui(input, |ui| app.page_gcode(ui));
            frame.textures_delta.clear();
            out.clear();
            frame
                .shapes
                .iter()
                .for_each(|s| collect(&s.shape, &mut out));
        }
        out
    }

    #[test]
    fn the_page_says_what_gcode_is_and_whether_it_is_safe() {
        let _lock = LANG_TEST_LOCK.lock();
        // Another test may have left German behind.
        makercraft_core::i18n::set_active(makercraft_core::i18n::Lang::En);
        let mut app = MakerCraftApp::new();
        let page = shown(&mut app);
        for id in ["gc.about", "gc.about_what_text", "gcx.g1"] {
            assert!(page.contains(&tr(id)), "{id} missing in\n{page}");
        }
        assert!(page.contains("place 20 mm"), "a line is explained:\n{page}");
        assert!(page.contains("No problem found for the 3018 CNC"), "{page}");

        app.set_gcode("G21\nG90\nG1 X900 F100\n".to_string());
        app.gcode_page.line = Some(2);
        let page = shown(&mut app);
        assert!(page.contains("Do not run this on the 3018 CNC"), "{page}");
        assert!(
            page.contains("! 3") && page.contains("place 900 mm"),
            "{page}"
        );
    }

    #[test]
    fn a_large_file_is_drawn_without_reading_all_of_it() {
        let _lock = LANG_TEST_LOCK.lock();
        // Another test may have left German behind.
        makercraft_core::i18n::set_active(makercraft_core::i18n::Lang::En);
        let mut app = MakerCraftApp::new();
        let mut program = "G21\nG90\n".to_string();
        for i in 0..60_000 {
            program += &format!("G1 X{} F900\n", i % 200);
        }
        app.set_gcode(program);
        app.gcode_page.line = Some(30_000);
        app.gcode_page.jump = true;
        let page = shown(&mut app);
        assert!(page.contains("60002 lines"), "{page}");
        assert!(page.contains("30001") && page.lines().count() < 400);
    }

    #[test]
    fn messages_lead_to_their_line() {
        assert_eq!(line_of("line 12: X=900.00mm outside"), Some(11));
        assert_eq!(line_of("no motion (G0/G1) commands found"), None);
        assert_eq!(line_of("line 0: odd"), None);
    }

    #[test]
    fn the_example_passes_the_check() {
        let mut app = MakerCraftApp::new();
        app.set_gcode(EXAMPLE.to_string());
        assert!(app.lint_report.is_some_and(|r| r.passes_safety));
    }
}
