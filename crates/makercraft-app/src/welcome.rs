//! Upgraded First-Time User Welcome Screen ("3-3-1" studio pattern):
//! - Skin-aware colors (adapts cleanly to Dark Studio, High-Contrast Light, and Workshop Bench)
//! - Consumes `Esc` cleanly to enter workspace (never triggers E-Stop behind the modal)
//! - 3 high-signal 1-click starter cards (Open Real Build, Makerspace Laser Day, 3D/CNC Demo)
//! - Live E14 host tool readiness pills (cached once on open, zero per-frame probing)
//! - 10-second inline quick-pick footer: Gear Tier, Skin, Language, and startup preference

use crate::workbench_panels::pill_badge;
use egui::{Color32, Pos2, Stroke, Vec2};
use makercraft_core::bench::GearTier;
use makercraft_core::i18n::Lang;
use makercraft_core::skins::{builtin_skins, skin_by_id, Rgb};
use makercraft_core::{dispatch, Command};
use serde_json::Value;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WelcomeAction {
    None,
    OpenProjectBuild,
    OpenLaserWorkbench,
    LaunchDemo3d,
    EnterWorkspace,
}

pub struct WelcomeState {
    pub open: bool,
    pub show_on_startup: bool,
    probe_cache: Option<Value>,
}

impl Default for WelcomeState {
    fn default() -> Self {
        let show = should_show_on_startup();
        Self {
            open: show,
            show_on_startup: show,
            probe_cache: None,
        }
    }
}

fn c32(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb.r, rgb.g, rgb.b)
}

impl WelcomeState {
    pub fn set_show_on_startup(&mut self, show: bool) {
        self.show_on_startup = show;
        save_startup_pref(show);
    }

    pub fn draw(
        &mut self,
        ctx: &egui::Context,
        skin_id: &mut String,
        ui_zoom: &mut f32,
        locale: &mut Lang,
        gear_tier: &mut GearTier,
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

        let skin = skin_by_id(skin_id);
        let p = &skin.palette;
        let bg_modal = c32(p.bg_panel);
        let bg_card = c32(p.bg_widget);
        let border = c32(p.border);
        let fg_primary = c32(p.text_primary);
        let fg_muted = c32(p.text_muted);
        let accent = c32(p.accent);

        // Softly dimmed backdrop
        let screen = ctx.content_rect();
        let backdrop_alpha = if skin.dark { 175 } else { 110 };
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
            .fixed_size(Vec2::new(820.0, 560.0))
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
                    draw_emblem(ui, Vec2::new(60.0, 60.0), accent, c32(p.ok), c32(p.warn));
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
                                Color32::from_rgb(28, 118, 66),
                                Color32::WHITE,
                                "71 MCP Tools",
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
                ui.columns(3, |cols| {
                    action = starter_card(
                        &mut cols[0],
                        bg_card,
                        fg_primary,
                        fg_muted,
                        "1. Open a Build",
                        "Inspect BOM, batch-audit STLs, run per-assembly build gates, view Kanban, and pack print plates.",
                        "Open Project & Gates",
                        c32(p.ok),
                        WelcomeAction::OpenProjectBuild,
                    )
                    .or_else_action(action);

                    action = starter_card(
                        &mut cols[1],
                        bg_card,
                        fg_primary,
                        fg_muted,
                        "2. Makerspace Laser Day",
                        "Check material safety (refuses PVC/ABS/FR4), preflight DXF/SVG files, and print a Happylab job card.",
                        "Open Laser Workbench",
                        c32(p.warn),
                        WelcomeAction::OpenLaserWorkbench,
                    )
                    .or_else_action(action);

                    action = starter_card(
                        &mut cols[2],
                        bg_card,
                        fg_primary,
                        fg_muted,
                        "3. Try 3D & CNC Demo",
                        "Load a calibration STL + G2 circular arc toolpath onto the 3D Orbit bed and run the zero-collision linter.",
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
                    let cities = probe["city_packs"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|v| v.as_str())
                                .collect::<Vec<_>>()
                                .join(", ")
                        })
                        .unwrap_or_default();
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
                            Color32::from_rgb(28, 118, 66),
                            Color32::WHITE,
                            &format!("Host Tools: {ready}/{total} ready"),
                        );
                        pill_badge(
                            ui,
                            Color32::from_rgb(36, 98, 168),
                            Color32::WHITE,
                            &format!(
                                "City Packs: {}",
                                if cities.is_empty() { "none" } else { &cities }
                            ),
                        );
                        pill_badge(
                            ui,
                            if llm_ok {
                                Color32::from_rgb(28, 118, 66)
                            } else {
                                Color32::from_rgb(86, 96, 112)
                            },
                            Color32::WHITE,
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
                    ui.small("Skin:");
                    for s in builtin_skins() {
                        let short = match s.id.as_str() {
                            "dark_studio" => "Dark",
                            "light_high_contrast" => "Light",
                            _ => "Bench",
                        };
                        if ui.selectable_label(*skin_id == s.id, short).clicked() {
                            *skin_id = s.id.clone();
                            *ui_zoom = s.ui_scale_default;
                        }
                    }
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
    cta: &str,
    accent: Color32,
    on_click: WelcomeAction,
) -> WelcomeAction {
    let mut out = WelcomeAction::None;
    egui::Frame::new()
        .corner_radius(8.0)
        .fill(bg_card)
        .stroke(Stroke::new(1.2, accent))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_min_height(185.0);
            ui.label(
                egui::RichText::new(title)
                    .size(15.5)
                    .strong()
                    .color(fg_primary),
            );
            ui.add_space(6.0);
            ui.label(egui::RichText::new(desc).size(12.5).color(fg_muted));
            ui.add_space(14.0);
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                if ui.button(cta).clicked() {
                    out = on_click;
                }
            });
        });
    out
}

/// Vector MakerCraft emblem (gantry square + nozzle crosshair + arc).
fn draw_emblem(ui: &mut egui::Ui, size: Vec2, accent: Color32, ok: Color32, warn: Color32) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 10.0, Color32::from_rgb(20, 28, 44));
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
