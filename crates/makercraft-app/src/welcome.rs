//! Upgraded First-Time User Welcome Screen ("3-3-1" studio pattern):
//! - Skin-aware colors (takes its palette from the shared craft-biz-ui skin engine)
//! - Consumes `Esc` cleanly to enter workspace (never triggers E-Stop behind the modal)
//! - 3 high-signal 1-click starter cards (Open Real Build, Makerspace Laser Day, 3D/CNC Demo)
//! - Live E14 host tool readiness pills (cached once on open, zero per-frame probing)
//! - 10-second inline quick-pick footer: Gear Tier, Skin, Language, and startup preference

use crate::shell::page_makerspaces::{city_combo, MakerspacesPage};
use crate::workbench_panels::pill_badge;
use craft_biz_ui::skins::{SkinId, SkinState};
use egui::{Color32, Pos2, Stroke, Vec2};
use makercraft_core::bench::GearTier;
use makercraft_core::i18n::Lang;
use makercraft_core::{dispatch, Command};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeAction {
    None,
    OpenProjectBuild,
    OpenLaserWorkbench,
    LaunchDemo3d,
    FindMyCity,
    EnterWorkspace,
}

pub struct WelcomeState {
    pub open: bool,
    pub show_on_startup: bool,
    probe_cache: Option<Value>,
    /// A home city chosen in the footer, for the app to take.
    pub city_picked: Option<String>,
}

impl Default for WelcomeState {
    fn default() -> Self {
        let show = should_show_on_startup();
        Self {
            open: show,
            show_on_startup: show,
            probe_cache: None,
            city_picked: None,
        }
    }
}

impl WelcomeState {
    pub fn set_show_on_startup(&mut self, show: bool) {
        self.show_on_startup = show;
        save_startup_pref(show);
    }

    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        skin: &mut SkinState,
        locale: &mut Lang,
        gear_tier: &mut GearTier,
        cities: &MakerspacesPage,
        home_city: &str,
    ) -> WelcomeAction {
        if !self.open {
            return WelcomeAction::None;
        }
        if self.probe_cache.is_none() {
            self.probe_cache = Some(dispatch(Command::OnboardingProbe));
        }

        let mut action = WelcomeAction::None;
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.open = false;
            return WelcomeAction::EnterWorkspace;
        }

        let p = crate::skin_bridge::palette(ctx);
        let bg_modal = p.chassis;
        let bg_card = p.card_fill;
        let border = p.card_border;
        let fg_primary = p.text_primary;
        let fg_muted = p.text_secondary;
        let accent = p.accent_a;

        // Softly dimmed backdrop
        let screen = ctx.content_rect();
        let backdrop_alpha = if p.is_light { 110 } else { 175 };
        egui::Area::new(egui::Id::unique("welcome_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(backdrop_alpha));
            });

        egui::Window::new("Welcome to MakerCraft")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            // Fixed width, height follows the content: a fixed height left the
            // window with spare room once the cards fit their text.
            .min_width(820.0)
            .max_width(820.0)
            .frame(
                egui::Frame::new()
                    .corner_radius(12.0)
                    .fill(bg_modal)
                    .stroke(Stroke::new(1.5, border))
                    .inner_margin(egui::Margin::same(24)),
            )
            .show(ctx, |ui| {
                // 1. Hero Header with Vector Emblem
                ui.horizontal(|ui| {
                    draw_emblem(ui, Vec2::new(60.0, 60.0), accent, p.accent_ok, p.accent_warn);
                    ui.add_space(14.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "MakerCraft Studio  v{}",
                                    env!("CARGO_PKG_VERSION")
                                ))
                                .size(23.0)
                                .strong()
                                .color(fg_primary),
                            );
                            pill_badge(
                                ui,
                                p.accent_ok,
                                crate::skin_bridge::on_color(p.accent_ok),
                                &format!("{} MCP Tools", makercraft_core::MCP_TOOL_COUNT),
                            );
                        });
                        ui.label(
                            egui::RichText::new(
                                "Local-first preflight, build gates, makerspace laser/CNC workbench, and electronics bench.",
                            )
                            .size(13.5)
                            .color(fg_muted),
                        );
                    });
                });

                ui.add_space(14.0);
                ui.separator();
                ui.add_space(12.0);

                // 2. Three 1-Click Starter Cards
                const DESC_BUILD: &str = "Inspect BOM, batch-audit STLs, run per-assembly build gates, view Kanban, and pack print plates.";
                const DESC_LASER: &str = "Check material safety (refuses PVC/ABS/FR4), preflight DXF/SVG files, and print a job card for the makerspace.";
                const DESC_DEMO: &str = "Load a calibration STL + G2 circular arc toolpath onto the 3D Orbit bed and run the zero-collision linter.";
                ui.columns(3, |cols| {
                    let desc_height = tallest_desc(
                        &cols[0],
                        cols[0].available_width(),
                        &[DESC_BUILD, DESC_LASER, DESC_DEMO],
                    );
                    action = starter_card(
                        &mut cols[0],
                        bg_card,
                        fg_primary,
                        fg_muted,
                        "1. Open a Build",
                        DESC_BUILD,
                        desc_height,
                        "Open Project & Gates",
                        p.accent_ok,
                        WelcomeAction::OpenProjectBuild,
                    )
                    .or_else_action(action);

                    action = starter_card(
                        &mut cols[1],
                        bg_card,
                        fg_primary,
                        fg_muted,
                        "2. Makerspace Laser Day",
                        DESC_LASER,
                        desc_height,
                        "Open Laser Workbench",
                        p.accent_warn,
                        WelcomeAction::OpenLaserWorkbench,
                    )
                    .or_else_action(action);

                    action = starter_card(
                        &mut cols[2],
                        bg_card,
                        fg_primary,
                        fg_muted,
                        "3. Try 3D & CNC Demo",
                        DESC_DEMO,
                        desc_height,
                        "Launch 3D Demo",
                        accent,
                        WelcomeAction::LaunchDemo3d,
                    )
                    .or_else_action(action);
                });

                ui.add_space(14.0);

                // 3. Live Host Readiness Strip (E14 Onboarding Probe)
                if let Some(probe) = &self.probe_cache {
                    let ready = probe["ready_count"].as_u64().unwrap_or(0);
                    let total = probe["tools"].as_array().map_or(0, Vec::len);
                    let llm_p = probe["llm_provider"].as_str().unwrap_or("ollama");
                    let llm_ok = probe["llm_model_set"].as_bool().unwrap_or(false);
                    let llm_badge = if llm_ok {
                        format!("LLM: {llm_p} ready")
                    } else {
                        "LLM: unset (usable offline)".to_string()
                    };

                    ui.horizontal_wrapped(|ui| {
                        pill_badge(
                            ui,
                            p.accent_ok,
                            crate::skin_bridge::on_color(p.accent_ok),
                            &format!("Host Tools: {ready}/{total} ready"),
                        );
                        pill_badge(
                            ui,
                            p.accent_a,
                            crate::skin_bridge::on_color(p.accent_a),
                            &format!(
                                "{} {}",
                                makercraft_core::i18n::tr("ms.home"),
                                cities.home_title(home_city)
                            ),
                        );
                        let llm_bg = if llm_ok {
                            p.accent_ok
                        } else {
                            p.text_secondary
                        };
                        pill_badge(
                            ui,
                            llm_bg,
                            crate::skin_bridge::on_color(llm_bg),
                            &llm_badge,
                        );
                    });
                }

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                // 4. Inline 10-Second Quick-Pick Footer (Gear Tier, Skin, Language)
                ui.horizontal_wrapped(|ui| {
                    ui.small("Gear:");
                    for (tier, lbl) in [
                        (GearTier::Apartment, "Apartment"),
                        (GearTier::HomeDen, "Home Den"),
                        (GearTier::MakerspaceCommuter, "Commuter"),
                        (GearTier::FullLab, "Full Lab"),
                    ] {
                        ui.selectable_value(gear_tier, tier, lbl);
                    }
                    ui.separator();
                    ui.small(makercraft_core::i18n::tr("ms.home"));
                    if let Some(id) = city_combo(ui, "welcome_city", cities, home_city) {
                        self.city_picked = Some(id);
                    }
                    if ui
                        .small_button(makercraft_core::i18n::tr("ms.find"))
                        .clicked()
                    {
                        action = WelcomeAction::FindMyCity;
                    }
                    ui.separator();
                    ui.small("Skin:");
                    egui::ComboBox::from_id_salt("welcome_skin_combo")
                        .selected_text(skin.skin.label())
                        .show_ui(ui, |ui| {
                            for id in SkinId::ALL {
                                if ui.selectable_label(skin.skin == id, id.label()).clicked() {
                                    skin.select(id);
                                }
                            }
                        });
                    ui.separator();
                    ui.small("Lang:");
                    for &l in makercraft_core::i18n::offered() {
                        let _ = ui.selectable_value(locale, l, l.display_name());
                    }
                });

                ui.add_space(10.0);

                // 5. Startup preference + Enter Workspace button
                ui.horizontal(|ui| {
                    let mut show = self.show_on_startup;
                    if ui.checkbox(&mut show, "Show on startup").changed() {
                        self.set_show_on_startup(show);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Enter Workspace (Esc)").clicked() {
                            action = WelcomeAction::EnterWorkspace;
                        }
                    });
                });
            });

        if action != WelcomeAction::None {
            self.open = false;
        }
        action
    }
}

impl WelcomeAction {
    fn or_else_action(self, prev: Self) -> Self {
        if self != Self::None {
            self
        } else {
            prev
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn starter_card(
    ui: &mut egui::Ui,
    bg_card: Color32,
    fg_primary: Color32,
    fg_muted: Color32,
    title: &str,
    desc: &str,
    desc_height: f32,
    cta: &str,
    accent: Color32,
    on_click: WelcomeAction,
) -> WelcomeAction {
    let mut out = WelcomeAction::None;
    egui::Frame::new()
        .corner_radius(8.0)
        .fill(bg_card)
        .stroke(Stroke::new(1.2, accent))
        .inner_margin(egui::Margin::same(CARD_MARGIN))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(title)
                    .size(15.5)
                    .strong()
                    .color(fg_primary),
            );
            ui.add_space(6.0);
            // The text block is as tall as the longest of the three texts, so
            // the cards match and the buttons line up without spare room.
            let width = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(width, desc_height),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    ui.set_min_height(desc_height);
                    ui.label(egui::RichText::new(desc).size(DESC_SIZE).color(fg_muted));
                },
            );
            ui.add_space(10.0);
            if ui.button(cta).clicked() {
                out = on_click;
            }
        });
    out
}

/// Text size of a starter card's description.
const DESC_SIZE: f32 = 12.5;
/// Inner margin of a starter card, per side.
const CARD_MARGIN: i8 = 14;

/// Height the tallest of `texts` needs when wrapped to a card in `column_width`.
fn tallest_desc(ui: &egui::Ui, column_width: f32, texts: &[&str]) -> f32 {
    let wrap = (column_width - 2.0 * f32::from(CARD_MARGIN)).max(40.0);
    texts
        .iter()
        .map(|text| {
            ui.painter()
                .layout(
                    (*text).to_owned(),
                    egui::FontId::proportional(DESC_SIZE),
                    Color32::WHITE,
                    wrap,
                )
                .size()
                .y
        })
        .fold(0.0, f32::max)
}

/// Vector MakerCraft emblem (gantry square + nozzle crosshair + arc).
fn draw_emblem(ui: &mut egui::Ui, size: Vec2, accent: Color32, ok: Color32, warn: Color32) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let bg = crate::skin_bridge::palette(ui.ctx()).chassis;
    let p = ui.painter();
    p.rect_filled(rect, 10.0, bg);
    p.rect_stroke(
        rect,
        10.0,
        Stroke::new(1.5, accent),
        egui::StrokeKind::Inside,
    );

    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.30;
    p.circle_stroke(c, r, Stroke::new(2.0, ok));
    p.line_segment(
        [
            Pos2::new(c.x - r * 1.15, c.y),
            Pos2::new(c.x + r * 1.15, c.y),
        ],
        Stroke::new(1.4, accent),
    );
    p.line_segment(
        [
            Pos2::new(c.x, c.y - r * 1.15),
            Pos2::new(c.x, c.y + r * 1.15),
        ],
        Stroke::new(1.4, accent),
    );
    p.circle_filled(c, 4.0, warn);
}

fn pref_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)?;
    Some(home.join(".makercraft").join("welcome_pref.txt"))
}

fn should_show_on_startup() -> bool {
    let Some(path) = pref_path() else {
        return true;
    };
    match std::fs::read_to_string(path) {
        Ok(text) => text.trim() != "false",
        Err(_) => true,
    }
}

fn save_startup_pref(show: bool) {
    let Some(path) = pref_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, if show { "true" } else { "false" });
}
