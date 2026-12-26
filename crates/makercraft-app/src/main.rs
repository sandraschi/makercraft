#![forbid(unsafe_code)]
mod catalog_page;
mod chat_dock;
mod dashboard;
mod dxf_calc_tab;
mod embedded_tab;
mod gates_panel;
mod hardware_viz;
mod laser_job_panel;
mod markdown_view;
mod mill_page;
mod new_project_page;
mod project_cards;
mod project_picker;
mod project_tab;
mod reference_views;
mod skin_bridge;
mod skin_pack;
mod telemetry_page;
mod viewer3d;
mod welcome;
mod workbench_panels;

use chat_dock::ChatDockState;
use clap::Parser;
use dashboard::{DashboardAction, DashboardState};
use dxf_calc_tab::{draw_instrument_hud, DxfCalcState};
use embedded_tab::EmbeddedTabState;
use hardware_viz::{draw_hardware_diagram, draw_workshop_panorama, HardwareKind, WorkshopAction};
use makercraft_core::bench::{BenchConfig, GearTier};
use makercraft_core::{
    dispatch, estimate_filament, parse_stl, sample_calibration_part_stl, Command, FilamentMaterial,
    MachineProfile, MakerEngine, StlMesh, ToolpathLintReport, INSTRUMENT_SOURCES,
};
use project_tab::ProjectTabState;
use reference_views::{
    render_help_docs_window, render_licenses_window, render_shortcuts_window,
    render_vienna_and_buying_tab, BuyingGuideState, HelpDocTab,
};
use serde_json::json;
use viewer3d::{Viewer3dOpts, Viewer3dState};
use welcome::{WelcomeAction, WelcomeState};

#[derive(Parser, Debug)]
#[command(name = "makercraft", about = "MakerCraft Digital Fabrication Studio")]
struct Args {
    #[arg(long)]
    smoke: bool,
}

// Precision Lab / Industrial Slate palette.
const INK_BG: egui::Color32 = egui::Color32::from_rgb(11, 16, 27);
const GOLD: egui::Color32 = egui::Color32::from_rgb(255, 205, 105);
const PAPER: egui::Color32 = egui::Color32::from_rgb(242, 246, 252);
const MIST: egui::Color32 = egui::Color32::from_rgb(186, 206, 232);
const TEAL: egui::Color32 = egui::Color32::from_rgb(110, 240, 205);
const ROSE: egui::Color32 = egui::Color32::from_rgb(255, 125, 125);
const LINE_BRIGHT: egui::Color32 = egui::Color32::from_rgb(48, 72, 112);
const OK_GREEN: egui::Color32 = egui::Color32::from_rgb(120, 255, 170);

#[derive(PartialEq, Eq, Clone, Copy)]
enum BenchTab {
    Dashboard,
    Workshop,
    Project,
    DxfCalc,
    Embedded,
    Preview,
    Safety,
    Machines,
    Instruments,
    Gcode,
    ViennaBuying,
    Telemetry,
    NewProject,
    Catalog,
    Mill,
}

/// Every page, in navigation order, with its i18n key. The left sidebar lists these;
/// when the sidebar is switched off the top bar shows the same list as buttons.
const NAV_PAGES: &[(BenchTab, &str)] = &[
    (BenchTab::Dashboard, "tab.dashboard"),
    (BenchTab::Workshop, "tab.workshop"),
    (BenchTab::Project, "tab.project"),
    (BenchTab::NewProject, "tab.new_project"),
    (BenchTab::DxfCalc, "tab.dxf_calc"),
    (BenchTab::Mill, "tab.mill"),
    (BenchTab::Embedded, "tab.embedded"),
    (BenchTab::Preview, "tab.preview"),
    (BenchTab::Safety, "tab.safety"),
    (BenchTab::Machines, "tab.machines"),
    (BenchTab::Instruments, "tab.instruments"),
    (BenchTab::Telemetry, "tab.telemetry"),
    (BenchTab::Gcode, "tab.gcode"),
    (BenchTab::ViennaBuying, "tab.vienna"),
    (BenchTab::Catalog, "tab.catalog"),
];

#[derive(PartialEq, Eq, Clone, Copy)]
enum ActiveProfile {
    Cnc3018,
    Ender3Klipper,
    PrusaMk4s,
    BambuX1c,
    Voron24,
}

impl ActiveProfile {
    const ALL: &'static [ActiveProfile] = &[
        Self::Cnc3018,
        Self::Ender3Klipper,
        Self::PrusaMk4s,
        Self::BambuX1c,
        Self::Voron24,
    ];

    fn short_label(self) -> &'static str {
        match self {
            Self::Cnc3018 => "3018 CNC",
            Self::Ender3Klipper => "Ender-3",
            Self::PrusaMk4s => "Prusa MK4S",
            Self::BambuX1c => "Bambu X1C",
            Self::Voron24 => "Voron 2.4",
        }
    }

    fn cli_key(self) -> &'static str {
        match self {
            Self::Cnc3018 => "cnc",
            Self::Ender3Klipper => "printer",
            Self::PrusaMk4s => "prusa",
            Self::BambuX1c => "bambu",
            Self::Voron24 => "voron",
        }
    }
}

pub struct MakerCraftApp {
    status_msg: String,
    locale: makercraft_core::i18n::Lang,
    gcode_buffer: String,
    undo_stack: Vec<String>,
    redo_stack: Vec<String>,
    active_tab: BenchTab,
    active_profile: ActiveProfile,
    filament_material: FilamentMaterial,
    lint_report: Option<ToolpathLintReport>,
    preview_zoom: f32,
    preview_pan: egui::Vec2,
    preview_3d: bool,
    viewer_3d: Viewer3dState,
    stl_mesh: Option<StlMesh>,
    show_grid: bool,
    show_rapids: bool,
    z_filter_enabled: bool,
    z_filter_max: f64,
    show_sidebar: bool,
    estop: bool,
    skin: craft_biz_ui::skins::SkinState,
    /// Skin from a pack, drawn instead of the built-in one.
    pack_skin: Option<skin_pack::PackSkin>,
    pack_skins: Vec<(skin_pack::SkinChoice, String)>,
    /// The built-in skin of the last frame, to notice when another one is picked.
    builtin_skin: craft_biz_ui::skins::SkinId,
    show_skin_settings: bool,
    /// Workshop Bench mode: large touch targets for dirty hands.
    bench_mode: bool,
    ui_zoom: f32,
    is_authenticated: bool,
    auth_username: String,
    auth_password_input: String,
    show_auth_modal: bool,
    show_about_dialog: bool,
    show_command_palette: bool,
    palette_query: String,
    show_shortcuts: bool,
    show_docs: bool,
    help_doc_tab: HelpDocTab,
    selected_skill_idx: usize,
    show_licenses: bool,
    file_modal_is_open: Option<bool>,
    file_path_input: String,
    last_probe_json: String,
    selected_station: Option<HardwareKind>,
    printer_firmware_idx: usize,
    jog_step_mm: f64,
    jog_armed: bool,
    bench_cfg: BenchConfig,
    detected_ports: Vec<String>,
    project_tab: ProjectTabState,
    new_project: new_project_page::NewProjectState,
    catalog: catalog_page::CatalogPage,
    mill: mill_page::MillPage,
    dxf_calc: DxfCalcState,
    embedded_tab: EmbeddedTabState,
    buying_guide: BuyingGuideState,
    dashboard: DashboardState,
    welcome: WelcomeState,
    chat: ChatDockState,
}

impl Default for MakerCraftApp {
    fn default() -> Self {
        Self::new()
    }
}

impl MakerCraftApp {
    pub fn new() -> Self {
        let gcode_buffer =
            "G90\nG21\nG0 Z25.0 F3000\nG1 X20 Y20 F1200\nG1 Z-1.0 F300\nG1 X80 Y20\nG1 X80 Y80\nG1 X20 Y80\nG1 X20 Y20\nG0 Z25\nM2"
                .to_string();
        let lint_report = MakerEngine::lint_gcode(&gcode_buffer).ok();
        Self {
            // Empty until something reports; the top bar then shows `ui.status_ready`.
            status_msg: String::new(),
            locale: makercraft_core::i18n::Lang::default(),
            gcode_buffer,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_tab: BenchTab::Preview,
            active_profile: ActiveProfile::Cnc3018,
            filament_material: FilamentMaterial::Pla,
            lint_report,
            preview_zoom: 1.0,
            preview_pan: egui::Vec2::ZERO,
            preview_3d: true,
            viewer_3d: Viewer3dState::default(),
            stl_mesh: Some(sample_calibration_part_stl()),
            show_grid: true,
            show_rapids: true,
            z_filter_enabled: false,
            z_filter_max: 25.0,
            show_sidebar: true,
            estop: false,
            skin: load_skin(),
            pack_skin: skin_pack::read_choice(&skin_pack::choice_path())
                .and_then(|choice| skin_pack::load(&choice).ok()),
            pack_skins: skin_pack::available(),
            builtin_skin: craft_biz_ui::skins::SkinState::load("makercraft").skin,
            show_skin_settings: false,
            bench_mode: false,
            ui_zoom: 1.0,
            is_authenticated: false,
            auth_username: "fabricator".to_string(),
            auth_password_input: String::new(),
            show_auth_modal: false,
            show_about_dialog: false,
            show_command_palette: false,
            palette_query: String::new(),
            show_shortcuts: false,
            show_docs: false,
            help_doc_tab: HelpDocTab::GetStarted,
            selected_skill_idx: 0,
            show_licenses: false,
            file_modal_is_open: None,
            file_path_input: "sample.gcode".to_string(),
            last_probe_json: String::new(),
            selected_station: Some(HardwareKind::Printer3d),
            printer_firmware_idx: 0,
            jog_step_mm: 1.0,
            jog_armed: false,
            bench_cfg: BenchConfig::load_or_default(&BenchConfig::default_path()),
            detected_ports: Vec::new(),
            project_tab: ProjectTabState::default(),
            new_project: new_project_page::NewProjectState::default(),
            catalog: catalog_page::CatalogPage::default(),
            mill: mill_page::MillPage::default(),
            dxf_calc: DxfCalcState::default(),
            embedded_tab: EmbeddedTabState::default(),
            buying_guide: BuyingGuideState::default(),
            dashboard: DashboardState::new(),
            welcome: WelcomeState::default(),
            chat: ChatDockState::default(),
        }
    }

    /// Draw with a skin from a pack, or with the built-in one for `None`, and remember it.
    fn use_pack_skin(&mut self, choice: Option<skin_pack::SkinChoice>) {
        if choice.is_none() && self.pack_skin.is_none() {
            return;
        }
        let result = match choice {
            None => {
                self.pack_skin = None;
                skin_pack::write_choice(&skin_pack::choice_path(), None)
            }
            Some(choice) => skin_pack::load(&choice).and_then(|skin| {
                self.status_msg = Self::status_text("skin_applied", &[("name", &skin.skin.name)]);
                if skin.skin.density == "bench" {
                    self.bench_mode = true;
                }
                self.pack_skin = Some(skin);
                skin_pack::write_choice(&skin_pack::choice_path(), Some(&choice))
            }),
        };
        if let Err(e) = result {
            self.status_msg = Self::status_text("skin_failed", &[("error", &e)]);
        }
    }

    fn set_gcode(&mut self, next: String) {
        if self.gcode_buffer != next {
            self.undo_stack.push(self.gcode_buffer.clone());
            self.redo_stack.clear();
            self.gcode_buffer = next;
            self.analyze();
        }
    }

    /// A top bar status message in the active language: catalog row `status.<id>` with its
    /// `{name}` placeholders filled. It keeps the language it was written in until replaced.
    fn status_text(id: &str, args: &[(&str, &str)]) -> String {
        makercraft_core::i18n::fmt(&makercraft_core::i18n::tr(&format!("status.{id}")), args)
    }

    fn undo_gcode(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.gcode_buffer.clone());
            self.gcode_buffer = prev;
            self.analyze();
            self.status_msg = Self::status_text("undo", &[]);
        }
    }

    fn redo_gcode(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.gcode_buffer.clone());
            self.gcode_buffer = next;
            self.analyze();
            self.status_msg = Self::status_text("redo", &[]);
        }
    }

    fn run_command(&mut self, label: &str, cmd: Command) {
        let val = dispatch(cmd);
        self.last_probe_json =
            serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string());
        self.status_msg = Self::status_text("executed", &[("label", label)]);
    }

    fn execute_palette_cmd(&mut self, id: &str) {
        match id {
            "dashboard" => self.active_tab = BenchTab::Dashboard,
            "workshop" => self.active_tab = BenchTab::Workshop,
            "lint" => {
                self.analyze();
                self.active_tab = BenchTab::Safety;
            }
            "preview" => self.active_tab = BenchTab::Preview,
            "machines" => self.active_tab = BenchTab::Machines,
            "instruments" => self.active_tab = BenchTab::Instruments,
            "telemetry" => self.active_tab = BenchTab::Telemetry,
            "new_project" => self.active_tab = BenchTab::NewProject,
            "sidebar" => self.show_sidebar = !self.show_sidebar,
            "vienna" => self.active_tab = BenchTab::ViennaBuying,
            "catalog" => self.active_tab = BenchTab::Catalog,
            "mill" => self.active_tab = BenchTab::Mill,
            "chat" => self.chat.open = !self.chat.open,
            "probe_printer" => {
                self.run_command("printer_live", Command::PrinterLive { url: String::new() });
                self.active_tab = BenchTab::Machines;
            }
            "probe_cnc" => {
                self.run_command(
                    "cnc_probe",
                    Command::CncProbe {
                        port: String::new(),
                    },
                );
                self.active_tab = BenchTab::Machines;
            }
            "probe_bus" => {
                self.run_command(
                    "bus_probe",
                    Command::BusProbe {
                        port: String::new(),
                    },
                );
                self.active_tab = BenchTab::Machines;
            }
            "probe_scope" => {
                self.run_command(
                    "scope_idn",
                    Command::ScopeIdn {
                        addr: String::new(),
                    },
                );
                self.active_tab = BenchTab::Instruments;
            }
            "probe_logic" => {
                self.run_command(
                    "logic_capture",
                    Command::LogicCapture {
                        port: String::new(),
                        hz: 1000,
                        samples: 32,
                    },
                );
                self.active_tab = BenchTab::Instruments;
            }
            "docs" => self.show_docs = true,
            "estop" => {
                self.estop = true;
                self.status_msg = Self::status_text("estop_latched", &[]);
            }
            _ => {}
        }
    }

    fn profile(&self) -> MachineProfile {
        match self.active_profile {
            ActiveProfile::Cnc3018 => MachineProfile::default_cnc(),
            ActiveProfile::Ender3Klipper => MachineProfile::default_printer(),
            ActiveProfile::PrusaMk4s => MachineProfile::prusa_mk4s(),
            ActiveProfile::BambuX1c => MachineProfile::bambu_x1c(),
            ActiveProfile::Voron24 => MachineProfile::voron_24(),
        }
    }

    fn analyze(&mut self) {
        match MakerEngine::lint_gcode_with_profile(&self.gcode_buffer, &self.profile()) {
            Ok(report) => {
                self.status_msg = if report.passes_safety {
                    Self::status_text(
                        "lint_pass",
                        &[
                            ("segments", &report.segment_count.to_string()),
                            ("travel", &format!("{:.1}", report.travel_distance_mm)),
                            ("minutes", &format!("{:.1}", report.estimated_minutes)),
                            ("warnings", &report.warnings.len().to_string()),
                        ],
                    )
                } else {
                    Self::status_text(
                        "lint_fail",
                        &[
                            ("errors", &report.errors.len().to_string()),
                            ("warnings", &report.warnings.len().to_string()),
                        ],
                    )
                };
                self.lint_report = Some(report);
            }
            Err(e) => {
                // The last result belongs to another program.
                self.lint_report = None;
                self.status_msg = Self::status_text("lint_error", &[("error", &e.to_string())]);
            }
        }
    }
}

/// The saved skin, or on a first run the default skin with a quieter backdrop: most pages
/// put plain text straight on the backdrop, so full strength hurts reading.
fn load_skin() -> craft_biz_ui::skins::SkinState {
    let mut skin = craft_biz_ui::skins::SkinState::load("makercraft");
    let saved = std::env::var("LOCALAPPDATA").is_ok_and(|base| {
        std::path::Path::new(&base)
            .join("makercraft/skin.json")
            .is_file()
    });
    if !saved {
        skin.backdrop_intensity = 0.45;
    }
    skin
}

fn big_heading(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(22.0).strong());
}

fn body_text(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(15.0));
}

fn highlight_gcode_job(text: &str, dark: bool) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let font = egui::FontId::monospace(14.0);
    let comment_col = if dark {
        egui::Color32::from_rgb(120, 140, 170)
    } else {
        egui::Color32::from_rgb(100, 115, 135)
    };
    let coord_col = if dark {
        MIST
    } else {
        egui::Color32::from_rgb(35, 70, 130)
    };
    let feed_col = if dark {
        TEAL
    } else {
        egui::Color32::from_rgb(0, 120, 95)
    };
    let rapid_col = if dark {
        GOLD
    } else {
        egui::Color32::from_rgb(175, 105, 0)
    };
    let mcode_col = if dark {
        ROSE
    } else {
        egui::Color32::from_rgb(185, 35, 45)
    };
    let base_col = if dark { PAPER } else { egui::Color32::BLACK };

    for line in text.split_inclusive('\n') {
        let (code_part, comment_part) = if let Some(idx) = line.find(';') {
            (&line[..idx], &line[idx..])
        } else {
            (line, "")
        };
        let mut i = 0;
        let bytes = code_part.as_bytes();
        while i < bytes.len() {
            if bytes[i].is_ascii_whitespace() {
                let start = i;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                job.append(
                    &code_part[start..i],
                    0.0,
                    egui::TextFormat::simple(font.clone(), base_col),
                );
            } else {
                let start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                let tok = &code_part[start..i];
                let up = tok.to_ascii_uppercase();
                let color = if up == "G0" || up == "G00" {
                    rapid_col
                } else if up.starts_with('G') {
                    feed_col
                } else if up.starts_with('M') {
                    mcode_col
                } else if up.starts_with(['X', 'Y', 'Z', 'F', 'S', 'E']) {
                    coord_col
                } else {
                    base_col
                };
                job.append(tok, 0.0, egui::TextFormat::simple(font.clone(), color));
            }
        }
        if !comment_part.is_empty() {
            job.append(
                comment_part,
                0.0,
                egui::TextFormat::simple(font.clone(), comment_col),
            );
        }
    }
    job
}

impl eframe::App for MakerCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        makercraft_core::i18n::set_active(self.locale);
        if self.skin.skin != self.builtin_skin {
            // A built-in skin was picked somewhere (menu, toolbar, settings, welcome).
            self.builtin_skin = self.skin.skin;
            self.use_pack_skin(None);
        }
        let skin_palette = match &self.pack_skin {
            Some(own) => {
                let palette = own.palette(self.skin.decor);
                skin_pack::apply(ui.ctx(), &palette);
                palette
            }
            None => {
                self.skin.apply_to_ctx(ui.ctx());
                self.skin.palette()
            }
        };
        skin_bridge::publish(ui.ctx(), skin_palette);
        skin_bridge::publish_ink(ui.ctx(), self.pack_skin.as_ref().map(|s| s.ink.clone()));
        let compact = self
            .pack_skin
            .as_ref()
            .is_some_and(|s| s.skin.density == "compact");
        ui.ctx().set_zoom_factor(self.ui_zoom.clamp(0.8, 2.0));
        ui.ctx().all_styles_mut(|style| {
            style.spacing.interact_size.y = if self.bench_mode { 36.0 } else { 24.0 };
            if self.bench_mode {
                style.spacing.button_padding = egui::vec2(14.0, 9.0);
                style.spacing.item_spacing = egui::vec2(10.0, 8.0);
            } else if compact {
                style.spacing.button_padding = egui::vec2(6.0, 2.0);
                style.spacing.item_spacing = egui::vec2(6.0, 4.0);
            } else {
                style.spacing.button_padding = egui::vec2(8.0, 4.0);
                style.spacing.item_spacing = egui::vec2(8.0, 6.0);
            }
        });

        self.chat.poll();
        if self.chat.busy {
            ui.ctx().request_repaint();
        }
        if matches!(self.active_tab, BenchTab::Workshop | BenchTab::Instruments) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(60));
        }

        // Drag-and-drop G-code or STL file loading
        let dropped = ui.ctx().input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            let path = file.path();
            if !path.as_os_str().is_empty() {
                let is_stl = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("stl"))
                    .unwrap_or(false);
                if is_stl {
                    match std::fs::read(path) {
                        Ok(bytes) => {
                            let name = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("part.stl");
                            match parse_stl(name, &bytes) {
                                Ok(mesh) => {
                                    self.status_msg = Self::status_text(
                                        "stl_loaded",
                                        &[
                                            ("name", &mesh.name),
                                            ("count", &mesh.triangles.len().to_string()),
                                        ],
                                    );
                                    self.stl_mesh = Some(mesh);
                                    self.preview_3d = true;
                                    self.active_tab = BenchTab::Preview;
                                }
                                Err(e) => {
                                    self.status_msg = Self::status_text(
                                        "stl_parse_failed",
                                        &[("error", &e.to_string())],
                                    )
                                }
                            }
                        }
                        Err(e) => {
                            self.status_msg =
                                Self::status_text("stl_drop_failed", &[("error", &e.to_string())])
                        }
                    }
                } else {
                    match std::fs::read_to_string(path) {
                        Ok(contents) => {
                            self.file_path_input = path.to_string_lossy().to_string();
                            self.set_gcode(contents);
                            self.active_tab = BenchTab::Preview;
                            self.status_msg = Self::status_text(
                                "dropped",
                                &[("path", &path.display().to_string())],
                            );
                        }
                        Err(e) => {
                            self.status_msg =
                                Self::status_text("drop_failed", &[("error", &e.to_string())]);
                        }
                    }
                }
            }
        }

        // Global keyboard shortcuts
        ui.ctx().input(|i| {
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::K) {
                self.show_command_palette = !self.show_command_palette;
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::J) {
                self.chat.open = !self.chat.open;
            }
            if i.key_pressed(egui::Key::F1)
                || ((i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::Slash))
            {
                self.show_shortcuts = !self.show_shortcuts;
            }
            if i.key_pressed(egui::Key::F5) {
                self.analyze();
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::N) {
                self.set_gcode("G90\nG21\nG0 Z25.0\nM2".to_string());
                self.active_tab = BenchTab::Gcode;
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::O) {
                self.file_modal_is_open = Some(true);
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::S) {
                self.file_modal_is_open = Some(false);
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::Equals) {
                self.preview_zoom = (self.preview_zoom * 1.25).clamp(0.25, 8.0);
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::Minus) {
                self.preview_zoom = (self.preview_zoom / 1.25).clamp(0.25, 8.0);
            }
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::Num0) {
                self.preview_zoom = 1.0;
                self.preview_pan = egui::Vec2::ZERO;
                self.ui_zoom = 1.0;
            }
            // Global Ctrl + mouse wheel UI zoom (E18)
            if (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.smooth_scroll_delta.y.abs() > 0.0 {
                let step = if i.smooth_scroll_delta.y > 0.0 {
                    1.08
                } else {
                    1.0 / 1.08
                };
                self.ui_zoom = (self.ui_zoom * step).clamp(0.8, 2.0);
            }
            if i.key_pressed(egui::Key::Escape) && !self.show_command_palette && !self.welcome.open
            {
                self.estop = true;
                self.status_msg = Self::status_text("estop_latched_esc", &[]);
            }
        });

        // 0. Universal 8-Menu Bar (File, Edit, View, Insert, Modify, Commands, Window, Help)
        let tr = makercraft_core::i18n::tr;
        egui::Panel::top("desktop_menu_bar").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button(tr("menu.file"), |ui| {
                    if ui.button("New Program (Ctrl+N)").clicked() {
                        self.set_gcode("G90\nG21\nG0 Z25.0\nM2".to_string());
                        self.active_tab = BenchTab::Gcode;
                        ui.close();
                    }
                    if ui.button("Open G-code... (Ctrl+O)").clicked() {
                        self.file_modal_is_open = Some(true);
                        ui.close();
                    }
                    if ui.button("Save G-code... (Ctrl+S)").clicked() {
                        self.file_modal_is_open = Some(false);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Export Lint Report JSON").clicked() {
                        let cmd = Command::GcodeLint {
                            gcode: self.gcode_buffer.clone(),
                            profile: self.active_profile.cli_key().to_string(),
                        };
                        self.run_command("Export Lint JSON", cmd);
                        self.active_tab = BenchTab::Safety;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Quit (Ctrl+Q)").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });

                ui.menu_button(tr("menu.edit"), |ui| {
                    if ui.button("Undo G-code (Ctrl+Z)").clicked() {
                        self.undo_gcode();
                        ui.close();
                    }
                    if ui.button("Redo G-code (Ctrl+Y)").clicked() {
                        self.redo_gcode();
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Copy G-code to Clipboard").clicked() {
                        ui.ctx().copy_text(self.gcode_buffer.clone());
                        self.status_msg = Self::status_text("copied", &[]);
                        ui.close();
                    }
                    if ui.button("LLM & Bench Preferences...").clicked() {
                        self.chat.open = true;
                        self.chat.show_settings = true;
                        ui.close();
                    }
                });

                ui.menu_button(tr("menu.view"), |ui| {
                    if ui.button("Zoom In (Ctrl+=)").clicked() {
                        self.preview_zoom = (self.preview_zoom * 1.25).clamp(0.25, 8.0);
                        ui.close();
                    }
                    if ui.button("Zoom Out (Ctrl+-)").clicked() {
                        self.preview_zoom = (self.preview_zoom / 1.25).clamp(0.25, 8.0);
                        ui.close();
                    }
                    if ui.button("Fit Bed to Window (Ctrl+0)").clicked() {
                        self.preview_zoom = 1.0;
                        self.preview_pan = egui::Vec2::ZERO;
                        ui.close();
                    }
                    ui.separator();
                    if ui.checkbox(&mut self.show_grid, "Show Bed Grid").clicked() {
                        ui.close();
                    }
                    if ui.checkbox(&mut self.show_rapids, "Show Rapid Moves (G0)").clicked() {
                        ui.close();
                    }
                    ui.separator();
                    ui.label(format!("UI Zoom: {:.0}%", self.ui_zoom * 100.0));
                    if ui.button(tr("ui.zoom_in")).clicked() {
                        self.ui_zoom = (self.ui_zoom * 1.1).clamp(0.8, 2.0);
                        ui.close();
                    }
                    if ui.button(tr("ui.zoom_out")).clicked() {
                        self.ui_zoom = (self.ui_zoom / 1.1).clamp(0.8, 2.0);
                        ui.close();
                    }
                    if ui.button(tr("ui.zoom_reset")).clicked() {
                        self.ui_zoom = 1.0;
                        ui.close();
                    }
                    ui.separator();
                    ui.label(tr("ui.skin_heading"));
                    for skin in craft_biz_ui::skins::SkinId::ALL {
                        if ui
                            .selectable_label(
                                self.pack_skin.is_none() && self.skin.skin == skin,
                                skin.label(),
                            )
                            .clicked()
                        {
                            self.skin.select(skin);
                            self.use_pack_skin(None);
                            ui.close();
                        }
                    }
                    if !self.pack_skins.is_empty() {
                        ui.label(tr("ui.pack_skins"));
                    }
                    let mut picked = None;
                    for (choice, name) in &self.pack_skins {
                        let active = self.pack_skin.as_ref().is_some_and(|s| s.choice == *choice);
                        if ui.selectable_label(active, name).clicked() {
                            picked = Some(choice.clone());
                            ui.close();
                        }
                    }
                    if picked.is_some() {
                        self.use_pack_skin(picked);
                    }
                    if ui.button(tr("ui.skin_settings")).clicked() {
                        self.show_skin_settings = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui
                        .checkbox(&mut self.bench_mode, tr("ui.bench_mode"))
                        .clicked()
                    {
                        self.ui_zoom = if self.bench_mode { 1.15 } else { 1.0 };
                        ui.close();
                    }
                });

                ui.menu_button(tr("menu.insert"), |ui| {
                    if ui.button("Sample 60x60 CNC Square").clicked() {
                        self.set_gcode("G90\nG21\nG0 Z25.0 F3000\nG1 X20 Y20 F1200\nG1 Z-1.0 F300\nG1 X80 Y20\nG1 X80 Y80\nG1 X20 Y80\nG1 X20 Y20\nG0 Z25\nM2".to_string());
                        self.active_tab = BenchTab::Preview;
                        ui.close();
                    }
                    if ui.button("Sample CNC Arc (G2 Circle)").clicked() {
                        self.active_profile = ActiveProfile::Cnc3018;
                        self.set_gcode("G90\nG21\nG0 Z25.0 F3000\nG0 X80 Y50\nG1 Z-1.0 F300\nG2 X80 Y50 I-30 J0 F900\nG0 Z25\nM2".to_string());
                        self.active_tab = BenchTab::Preview;
                        ui.close();
                    }
                    if ui.button("Sample Printer Calibration Frame").clicked() {
                        self.active_profile = ActiveProfile::Ender3Klipper;
                        self.set_gcode("G90\nG21\nM104 S205\nM140 S60\nG0 Z0.3 F3000\nG1 X20 Y20 F1500\nG1 X120 Y20 E4.0\nG1 X120 Y120 E8.0\nG1 X20 Y120 E12.0\nG1 X20 Y20 E16.0\nG0 Z20\nM104 S0\nM140 S0\nM2".to_string());
                        self.active_tab = BenchTab::Preview;
                        ui.close();
                    }
                    if ui.button("Safe Retract (G0 Z25)").clicked() {
                        let mut next = self.gcode_buffer.clone();
                        next.push_str("\nG0 Z25.0");
                        self.set_gcode(next);
                        ui.close();
                    }
                });

                ui.menu_button(tr("menu.modify"), |ui| {
                    for prof in ActiveProfile::ALL {
                        if ui.button(format!("Profile: {}", prof.short_label())).clicked() {
                            self.active_profile = *prof;
                            self.analyze();
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Prepend Work Zero (G92 X0 Y0 Z0)").clicked() {
                        let next = format!("G92 X0 Y0 Z0\n{}", self.gcode_buffer);
                        self.set_gcode(next);
                        self.status_msg = Self::status_text("g92", &[]);
                        ui.close();
                    }
                    if ui.button("Basic Auth / Operator Sign-In...").clicked() {
                        self.show_auth_modal = true;
                        ui.close();
                    }
                });

                ui.menu_button(tr("menu.commands"), |ui| {
                    if ui.button("Run Safety Lint (F5)").clicked() {
                        self.analyze();
                        self.active_tab = BenchTab::Safety;
                        ui.close();
                    }
                    if ui.button("Probe Klipper Printer (Moonraker)").clicked() {
                        self.run_command("printer_live", Command::PrinterLive { url: String::new() });
                        self.active_tab = BenchTab::Machines;
                        ui.close();
                    }
                    if ui.button("Probe GRBL CNC (Serial)").clicked() {
                        self.run_command("cnc_probe", Command::CncProbe { port: String::new() });
                        self.active_tab = BenchTab::Machines;
                        ui.close();
                    }
                    if ui.button("Probe Bus Pirate (Serial)").clicked() {
                        self.run_command("bus_probe", Command::BusProbe { port: String::new() });
                        self.active_tab = BenchTab::Machines;
                        ui.close();
                    }
                    if ui.button("Capture Oscilloscope (SCPI)").clicked() {
                        self.run_command("scope_idn", Command::ScopeIdn { addr: String::new() });
                        self.active_tab = BenchTab::Instruments;
                        ui.close();
                    }
                    if ui.button("Capture Logic Analyzer").clicked() {
                        self.run_command("logic_capture", Command::LogicCapture { port: String::new(), hz: 1000, samples: 32 });
                        self.active_tab = BenchTab::Instruments;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Emergency Stop (Esc)").clicked() {
                        self.estop = true;
                        self.status_msg = Self::status_text("estop_cut", &[]);
                        ui.close();
                    }
                    if ui.button("Reset E-Stop").clicked() {
                        self.estop = false;
                        self.status_msg = Self::status_text("estop_cleared", &[]);
                        ui.close();
                    }
                });

                ui.menu_button(tr("menu.window"), |ui| {
                    if ui.button("Reset Panel Layout").clicked() {
                        self.show_sidebar = true;
                        self.chat.open = false;
                        self.chat.maximized = false;
                        ui.close();
                    }
                    ui.separator();
                    if ui.checkbox(&mut self.show_sidebar, "Navigation Sidebar").clicked() {
                        ui.close();
                    }
                    if ui.button("AI Bench Chat (Ctrl+J)").clicked() {
                        self.chat.open = !self.chat.open;
                        ui.close();
                    }
                    ui.separator();
                    for (tab, label) in [
                        (BenchTab::Dashboard, "Dashboard & Kanban"),
                        (BenchTab::Workshop, "Workshop"),
                        (BenchTab::Project, "Project & BOM"),
                        (BenchTab::NewProject, "New Project"),
                        (BenchTab::DxfCalc, "DXF & Calc"),
                        (BenchTab::Mill, "Milling"),
                        (BenchTab::Embedded, "Bring-Up & Jobs"),
                        (BenchTab::Preview, "2D Preview"),
                        (BenchTab::Safety, "Safety Lint"),
                        (BenchTab::Machines, "Machines"),
                        (BenchTab::Instruments, "Instruments"),
                        (BenchTab::Telemetry, "Telemetry"),
                        (BenchTab::Gcode, "G-code Editor"),
                        (BenchTab::ViennaBuying, "Vienna & Buying"),
                        (BenchTab::Catalog, "Catalog"),
                    ] {
                        if ui.button(label).clicked() {
                            self.active_tab = tab;
                            ui.close();
                        }
                    }
                });

                ui.menu_button(tr("menu.help"), |ui| {
                    if ui.button("Welcome Screen...").clicked() {
                        self.welcome.open = true;
                        ui.close();
                    }
                    if ui.button("Command Palette... (Ctrl+K)").clicked() {
                        self.show_command_palette = true;
                        ui.close();
                    }
                    if ui.button("Keyboard Shortcuts... (F1)").clicked() {
                        self.show_shortcuts = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Getting Started...").clicked() {
                        self.help_doc_tab = HelpDocTab::GetStarted;
                        self.show_docs = true;
                        ui.close();
                    }
                    if ui.button("Usage (GUI, CLI & MCP)...").clicked() {
                        self.help_doc_tab = HelpDocTab::Usage;
                        self.show_docs = true;
                        ui.close();
                    }
                    if ui.button("Tips & Tricks...").clicked() {
                        self.help_doc_tab = HelpDocTab::Tips;
                        self.show_docs = true;
                        ui.close();
                    }
                    if ui.button("Common Pitfalls & Safety...").clicked() {
                        self.help_doc_tab = HelpDocTab::Pitfalls;
                        self.show_docs = true;
                        ui.close();
                    }
                    if ui.button("Planned Extensions...").clicked() {
                        self.help_doc_tab = HelpDocTab::PlannedExtensions;
                        self.show_docs = true;
                        ui.close();
                    }
                    if ui.button("Bundled Skills (8)...").clicked() {
                        self.help_doc_tab = HelpDocTab::Skills;
                        self.show_docs = true;
                        ui.close();
                    }
                    if ui.button("Project Files & Docs...").clicked() {
                        self.help_doc_tab = HelpDocTab::FullManual;
                        self.show_docs = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Licenses & Notices...").clicked() {
                        self.show_licenses = true;
                        ui.close();
                    }
                    if ui.button("About MakerCraft").clicked() {
                        self.show_about_dialog = true;
                        ui.close();
                    }
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let cur_loc = self.locale;
                    egui::ComboBox::from_id_salt("topbar_locale_selector")
                        .selected_text(cur_loc.display_name())
                        .show_ui(ui, |ui| {
                            for loc_item in makercraft_core::i18n::offered() {
                                let text = loc_item.display_name();
                                let _ = ui.selectable_value(&mut self.locale, *loc_item, text);
                            }
                        });

                    if ui
                        .small_button(if self.chat.open {
                            tr("ui.chat_on")
                        } else {
                            tr("ui.chat_open")
                        })
                        .clicked()
                    {
                        self.chat.open = !self.chat.open;
                    }
                    if self.estop {
                        ui.colored_label(skin_bridge::ink(ui.ctx()).danger,tr("ui.estop_active"));
                    }
                    craft_biz_ui::skins::skin_toolbar_controls(ui, &mut self.skin);
                });
            });
        });

        // 1. Top button bar: sidebar switch + status. With the sidebar off, the pages
        //    move up here as buttons so navigation never disappears.
        egui::Panel::top("bench_tabs").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(self.show_sidebar, tr("ui.sidebar_toggle"))
                    .clicked()
                {
                    self.show_sidebar = !self.show_sidebar;
                }
                ui.separator();
                ui.heading(tr("ui.bench_heading"));
                ui.separator();
                if !self.show_sidebar {
                    for (tab, key) in NAV_PAGES {
                        if ui
                            .selectable_label(self.active_tab == *tab, tr(key))
                            .clicked()
                        {
                            self.active_tab = *tab;
                        }
                    }
                    ui.separator();
                }
                let status = if self.status_msg.is_empty() {
                    tr("ui.status_ready")
                } else {
                    self.status_msg.clone()
                };
                ui.label(egui::RichText::new(status).size(15.0));
            });
        });

        // 2. Left sidebar: page navigation + machine profile
        if self.show_sidebar && !(self.chat.open && self.chat.maximized) {
            egui::Panel::left("nav_sidebar").show(ui, |ui| {
                ui.set_width(240.0);
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                    for (tab, key) in NAV_PAGES {
                        if ui
                            .selectable_label(
                                self.active_tab == *tab,
                                egui::RichText::new(tr(key)).size(16.0),
                            )
                            .clicked()
                        {
                            self.active_tab = *tab;
                        }
                    }
                });
                ui.separator();
                ui.label(
                    egui::RichText::new(tr("ui.machine_profile"))
                        .size(19.0)
                        .strong()
                        .color(skin_bridge::ink(ui.ctx()).heading),
                );
                ui.horizontal_wrapped(|ui| {
                    for prof in ActiveProfile::ALL {
                        if ui
                            .selectable_label(self.active_profile == *prof, prof.short_label())
                            .clicked()
                        {
                            self.active_profile = *prof;
                            self.analyze();
                        }
                    }
                });
                let p = self.profile();
                ui.label(
                    egui::RichText::new(format!(
                        "{:.0}x{:.0}x{:.0}mm | max {:.0}mm/min",
                        p.bed_x_mm, p.bed_y_mm, p.max_z_mm, p.max_feedrate_mm_min
                    ))
                    .size(14.5)
                    .color(skin_bridge::ink(ui.ctx()).muted),
                );
                if p.kind == makercraft_core::ProfileKind::Printer {
                    egui::ComboBox::from_id_salt("filament_material_combo")
                        .selected_text(self.filament_material.label())
                        .show_ui(ui, |ui| {
                            for m in FilamentMaterial::ALL {
                                if ui
                                    .selectable_value(&mut self.filament_material, *m, m.label())
                                    .clicked()
                                {
                                    self.status_msg =
                                        Self::status_text("material", &[("name", m.label())]);
                                }
                            }
                        });
                    let est = estimate_filament(&self.gcode_buffer, self.filament_material);
                    if est.length_mm > 0.0 {
                        ui.small(format!(
                            "Filament: {:.1} mm ({:.2} g | ~{:.2} EUR)",
                            est.length_mm, est.weight_g, est.est_cost_eur
                        ));
                    }
                }
            });
        }

        // Right-side AI Chat Dock (when open and not maximized)
        if self.chat.open && !self.chat.maximized {
            let profile_name = self.profile().name;
            let estop = self.estop;
            let lint = self.lint_report.clone();
            egui::Panel::right("makercraft_chat_dock")
                .default_size(380.0)
                .resizable(true)
                .show(ui, |ui| {
                    self.chat.ui(ui, &profile_name, estop, lint.as_ref());
                });
        }

        // 3. Center tabs (or maximized Chat)
        egui::CentralPanel::default().show(ui, |ui| {
            // Skin backdrop: painted inside the central panel only, behind the page.
            // A pack skin's contrast is checked against plain grounds, so it gets one.
            let backdrop = if self.pack_skin.is_some() {
                craft_biz_ui::skins::BackdropStyle::Solid
            } else {
                self.skin.backdrop
            };
            let animate = self.skin.animate_backdrop && backdrop.animated();
            let backdrop_time = if animate {
                ui.ctx().input(|input| input.time) as f32
            } else {
                craft_biz_ui::skins::FROZEN_BACKDROP_TIME
            };
            craft_biz_ui::skins::paint_backdrop(
                ui,
                &skin_palette,
                backdrop,
                backdrop_time,
                0.5,
                self.skin.backdrop_intensity,
            );
            if animate {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(120));
            }
            if self.chat.open && self.chat.maximized {
                let profile_name = self.profile().name;
                let estop = self.estop;
                let lint = self.lint_report.clone();
                self.chat.ui(ui, &profile_name, estop, lint.as_ref());
                return;
            }
            match self.active_tab {
            BenchTab::Dashboard => {
                let profile_name = self.profile().name;
                let estop = self.estop;
                let lint = self.lint_report.clone();
                match self.dashboard.ui(ui, &profile_name, estop, lint.as_ref()) {
                    DashboardAction::LoadSafeCnc => {
                        self.active_profile = ActiveProfile::Cnc3018;
                        self.set_gcode("G90\nG21\nG0 Z25.0 F3000\nG1 X20 Y20 F1200\nG1 Z-1.0 F300\nG1 X80 Y20\nG1 X80 Y80\nG1 X20 Y80\nG1 X20 Y20\nG0 Z25\nM2".to_string());
                        self.status_msg = Self::status_text("loaded_safe_square", &[]);
                    }
                    DashboardAction::LoadBadPlungeDemo => {
                        self.active_profile = ActiveProfile::Cnc3018;
                        self.set_gcode("G90\nG21\nG0 X20 Y20\nG0 Z-5.0\nG1 X80 Y20 F1200\nM2".to_string());
                        self.active_tab = BenchTab::Safety;
                    }
                    DashboardAction::LoadPrinterCalibration => {
                        self.active_profile = ActiveProfile::Ender3Klipper;
                        self.set_gcode("G90\nG21\nM104 S205\nM140 S60\nG0 Z0.3 F3000\nG1 X20 Y20 F1500\nG1 X120 Y20 E4.0\nG1 X120 Y120 E8.0\nG1 X20 Y120 E12.0\nG1 X20 Y20 E16.0\nG0 Z20\nM104 S0\nM140 S0\nM2".to_string());
                        self.status_msg = Self::status_text("loaded_klipper_frame", &[]);
                    }
                    DashboardAction::SelectCncProfile => {
                        self.active_profile = ActiveProfile::Cnc3018;
                        self.analyze();
                    }
                    DashboardAction::SelectPrinterProfile => {
                        self.active_profile = ActiveProfile::Ender3Klipper;
                        self.analyze();
                    }
                    DashboardAction::RunLint => {
                        self.analyze();
                        self.active_tab = BenchTab::Safety;
                    }
                    DashboardAction::OpenPreview => self.active_tab = BenchTab::Preview,
                    DashboardAction::OpenWorkshop => self.active_tab = BenchTab::Workshop,
                    DashboardAction::OpenInstruments => self.active_tab = BenchTab::Instruments,
                    DashboardAction::OpenChat => self.chat.open = true,
                    DashboardAction::OpenVienna => self.active_tab = BenchTab::ViennaBuying,
                    DashboardAction::None => {}
                }
            }
            BenchTab::Telemetry => telemetry_page::telemetry_page_ui(ui, self.estop),
            BenchTab::Catalog => {
                let active = self.pack_skin.as_ref().map(|s| s.choice.clone());
                if let Some(choice) = self.catalog.ui(ui, active.as_ref()) {
                    self.use_pack_skin(Some(choice));
                }
            }
            BenchTab::Mill => {
                if let Some(program) = self.mill.ui(ui, &self.dxf_calc.dxf_path) {
                    self.set_gcode(program);
                    self.active_tab = BenchTab::Preview;
                }
            }
            BenchTab::NewProject => {
                if let Some(dir) = self.new_project.ui(ui) {
                    self.project_tab.dir_input = dir.display().to_string();
                    self.project_tab.scan();
                    self.active_tab = BenchTab::Project;
                    self.status_msg = Self::status_text("created_project", &[("path", &dir.display().to_string())]);
                }
            }
            BenchTab::Workshop => {
                egui::ScrollArea::vertical().id_salt("workshop_scroll").show(ui, |ui| {
                    big_heading(ui, "Maker's Workshop & ESD Workbench");
                    body_text(
                        ui,
                        "Click any machine, bench instrument, or the E-Stop mushroom button to inspect or probe.",
                    );
                    ui.add_space(6.0);
                    let avail_w = ui.available_width().max(680.0);
                    match draw_workshop_panorama(ui, avail_w, self.estop, self.selected_station) {
                        WorkshopAction::SelectHardware(kind) => {
                            self.selected_station = Some(kind);
                            self.status_msg = Self::status_text("selected", &[("name", kind.title())]);
                        }
                        WorkshopAction::ToggleEstop => {
                            self.estop = !self.estop;
                            self.status_msg = if self.estop {
                                Self::status_text("estop_latched", &[])
                            } else {
                                Self::status_text("estop_cleared", &[])
                            };
                        }
                        WorkshopAction::None => {}
                    }
                    ui.add_space(10.0);
                    if let Some(kind) = self.selected_station {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                draw_hardware_diagram(
                                    ui,
                                    kind,
                                    egui::vec2(260.0, 145.0),
                                    self.estop,
                                    TEAL,
                                );
                                ui.vertical(|ui| {
                                    ui.strong(kind.title());
                                    ui.label(kind.subtitle());
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        match kind {
                                            HardwareKind::Printer3d => {
                                                if ui.button("Probe Klipper (Moonraker)").clicked() {
                                                    self.run_command(
                                                        "printer_live",
                                                        Command::PrinterLive { url: String::new() },
                                                    );
                                                }
                                            }
                                            HardwareKind::CncRouter => {
                                                if ui.button("Probe GRBL (Serial)").clicked() {
                                                    self.run_command(
                                                        "cnc_probe",
                                                        Command::CncProbe { port: String::new() },
                                                    );
                                                }
                                            }
                                            HardwareKind::Oscilloscope => {
                                                if ui.button("Live SCPI *IDN?").clicked() {
                                                    self.run_command(
                                                        "scope_idn",
                                                        Command::ScopeIdn { addr: String::new() },
                                                    );
                                                }
                                            }
                                            HardwareKind::LogicAnalyzer => {
                                                if ui.button("Sample 4-Pin").clicked() {
                                                    self.run_command(
                                                        "logic_capture",
                                                        Command::LogicCapture {
                                                            port: String::new(),
                                                            hz: 1000,
                                                            samples: 32,
                                                        },
                                                    );
                                                }
                                            }
                                            HardwareKind::BusPirate if ui.button("Probe Bus Pirate").clicked() => {
                                                self.run_command(
                                                    "bus_probe",
                                                    Command::BusProbe { port: String::new() },
                                                );
                                            }
                                            _ => {}
                                        }
                                        let src_id = match kind {
                                            HardwareKind::Oscilloscope => Some("oscilloscope"),
                                            HardwareKind::LogicAnalyzer => Some("logic-analyzer"),
                                            HardwareKind::BusPirate => Some("bus-pirate"),
                                            HardwareKind::Multimeter => Some("multimeter"),
                                            HardwareKind::FunctionGenerator => Some("function-generator"),
                                            HardwareKind::SpectrumAnalyzer => Some("spectrum-analyzer"),
                                            HardwareKind::JtagSwd => Some("jtag-swd"),
                                            HardwareKind::Printer3d | HardwareKind::CncRouter => None,
                                        };
                                        if let Some(id) = src_id {
                                            if ui.button("Capture Demo JSON").clicked() {
                                                let dir = std::env::temp_dir()
                                                    .join("makercraft-captures")
                                                    .to_string_lossy()
                                                    .to_string();
                                                self.run_command(
                                                    &format!("instrument_capture({id})"),
                                                    Command::InstrumentCapture {
                                                        source: id.to_string(),
                                                        dir,
                                                    },
                                                );
                                            }
                                        }
                                    });
                                });
                            });
                        });
                    }
                    if !self.last_probe_json.is_empty() {
                        ui.add_space(6.0);
                        ui.strong("Last Probe / Capture Output");
                        egui::ScrollArea::vertical()
                            .id_salt("workshop_probe_json")
                            .max_height(140.0)
                            .show(ui, |ui| {
                                ui.monospace(&self.last_probe_json);
                            });
                    }
                });
            }
            BenchTab::Preview => {
                big_heading(ui, if self.preview_3d { "3D Part & Toolpath Viewer" } else { "2D Toolpath Preview" });
                body_text(
                    ui,
                    if self.preview_3d {
                        "Drag to orbit, wheel to zoom. Drop any .gcode or .stl file onto the window to load."
                    } else {
                        "Top-down XY. Teal = feed cut, red = rapid travel. Wheel zooms, drag pans."
                    },
                );
                ui.horizontal_wrapped(|ui| {
                    if ui.selectable_label(self.preview_3d, "3D Orbit").clicked() {
                        self.preview_3d = true;
                    }
                    if ui.selectable_label(!self.preview_3d, "2D XY").clicked() {
                        self.preview_3d = false;
                    }
                    ui.separator();
                    if ui.button("Fit / Reset").clicked() {
                        self.preview_zoom = 1.0;
                        self.preview_pan = egui::Vec2::ZERO;
                        self.viewer_3d.reset();
                    }
                    if !self.preview_3d {
                        if ui.button("Zoom -").clicked() {
                            self.preview_zoom = (self.preview_zoom / 1.25).clamp(0.25, 8.0);
                        }
                        if ui.button("Zoom +").clicked() {
                            self.preview_zoom = (self.preview_zoom * 1.25).clamp(0.25, 8.0);
                        }
                    }
                    if ui.button("Sample 3D STL").clicked() {
                        self.stl_mesh = Some(sample_calibration_part_stl());
                        self.preview_3d = true;
                    }
                    if self.stl_mesh.is_some() && ui.button("Clear STL").clicked() {
                        self.stl_mesh = None;
                    }
                    if let Some(r) = &self.lint_report {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} segs | {:.0}mm | ~{:.1}min",
                                r.segment_count, r.travel_distance_mm, r.estimated_minutes
                            ))
                            .size(15.0)
                            .color(skin_bridge::ink(ui.ctx()).heading),
                        );
                    }
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.show_grid, "Bed Grid");
                    ui.checkbox(&mut self.show_rapids, "Rapids (G0)");
                    ui.checkbox(&mut self.z_filter_enabled, "Z-Layer Filter");
                    if self.z_filter_enabled {
                        ui.add(
                            egui::Slider::new(&mut self.z_filter_max, -10.0..=250.0)
                                .text("Max Z mm"),
                        );
                    }
                    if let Some(m) = &self.stl_mesh {
                        ui.small(format!("STL: {} ({} tris)", m.name, m.triangles.len()));
                    }
                });
                ui.add_space(4.0);
                if self.preview_3d {
                    let (rect, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 440.0),
                        egui::Sense::hover(),
                    );
                    let toolpath = MakerEngine::preview_segments(&self.gcode_buffer).ok();
                    let prof = self.profile();
                    self.viewer_3d.draw(
                        ui,
                        rect,
                        &prof,
                        toolpath.as_ref(),
                        self.stl_mesh.as_ref(),
                        Viewer3dOpts {
                            show_grid: self.show_grid,
                            show_rapids: self.show_rapids,
                            z_filter_enabled: self.z_filter_enabled,
                            z_filter_max: self.z_filter_max,
                        },
                    );
                } else {
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 420.0),
                    egui::Sense::click_and_drag(),
                );
                let wheel = ui.input(|i| i.smooth_scroll_delta.y);
                if response.hovered() && wheel != 0.0 {
                    let factor = (1.0_f32 + wheel * 0.0015).clamp(0.8, 1.25);
                    self.preview_zoom = (self.preview_zoom * factor).clamp(0.25, 8.0);
                }
                if response.dragged() {
                    self.preview_pan += response.drag_delta();
                }
                let painter = ui.painter();
                painter.rect_filled(rect, 6.0, INK_BG);
                painter.rect_stroke(
                    rect,
                    6.0,
                    egui::Stroke::new(1.5, LINE_BRIGHT),
                    egui::StrokeKind::Inside,
                );
                match MakerEngine::preview_segments(&self.gcode_buffer) {
                    Ok(path) if !path.segments.is_empty() => {
                        let span_x = (path.max_x_mm - path.min_x_mm).max(1.0);
                        let span_y = (path.max_y_mm - path.min_y_mm).max(1.0);
                        let base = (rect.width() as f64 / span_x)
                            .min(rect.height() as f64 / span_y)
                            * 0.85;
                        let scale = (base * self.preview_zoom as f64) as f32;
                        let cx = (path.min_x_mm + path.max_x_mm) / 2.0;
                        let cy = (path.min_y_mm + path.max_y_mm) / 2.0;
                        let to_screen = |x: f64, y: f64| {
                            egui::pos2(
                                rect.center().x + ((x - cx) as f32 * scale) + self.preview_pan.x,
                                rect.center().y - ((y - cy) as f32 * scale) + self.preview_pan.y,
                            )
                        };
                        // Bed outline + optional 20mm grid for the active profile.
                        let p = self.profile();
                        if self.show_grid {
                            let grid_stroke =
                                egui::Stroke::new(0.7, egui::Color32::from_rgb(24, 34, 52));
                            let mut gx = 0.0;
                            while gx <= p.bed_x_mm {
                                painter.line_segment(
                                    [to_screen(gx, 0.0), to_screen(gx, p.bed_y_mm)],
                                    grid_stroke,
                                );
                                gx += 20.0;
                            }
                            let mut gy = 0.0;
                            while gy <= p.bed_y_mm {
                                painter.line_segment(
                                    [to_screen(0.0, gy), to_screen(p.bed_x_mm, gy)],
                                    grid_stroke,
                                );
                                gy += 20.0;
                            }
                        }
                        let bed = [
                            to_screen(0.0, 0.0),
                            to_screen(p.bed_x_mm, 0.0),
                            to_screen(p.bed_x_mm, p.bed_y_mm),
                            to_screen(0.0, p.bed_y_mm),
                            to_screen(0.0, 0.0),
                        ];
                        painter.add(egui::Shape::line(
                            bed.to_vec(),
                            egui::Stroke::new(1.8, GOLD),
                        ));
                        for seg in &path.segments {
                            if seg.rapid && !self.show_rapids {
                                continue;
                            }
                            if self.z_filter_enabled && seg.to_z_mm > self.z_filter_max {
                                continue;
                            }
                            let a = to_screen(seg.from_x_mm, seg.from_y_mm);
                            let b = to_screen(seg.to_x_mm, seg.to_y_mm);
                            let stroke = if seg.rapid {
                                egui::Stroke::new(1.4, ROSE)
                            } else {
                                egui::Stroke::new(2.4, TEAL)
                            };
                            painter.line_segment([a, b], stroke);
                        }
                        if let (Some(first), Some(last)) =
                            (path.segments.first(), path.segments.last())
                        {
                            painter.circle_filled(
                                to_screen(first.from_x_mm, first.from_y_mm),
                                6.0,
                                OK_GREEN,
                            );
                            painter.circle_filled(
                                to_screen(last.to_x_mm, last.to_y_mm),
                                6.0,
                                egui::Color32::WHITE,
                            );
                        }
                    }
                    _ => {
                        painter.text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "No motion commands - see G-code tab",
                            egui::FontId::proportional(18.0),
                            MIST,
                        );
                    }
                }
                }
                ui.add_space(6.0);
                body_text(ui, "Green = start, white = end. Red rapids must stay above safe Z.");
            }

            BenchTab::Safety => {
                big_heading(ui, "Safety Lint");
                ui.horizontal(|ui| {
                    body_text(ui, &format!("Profile: {}", self.profile().name));
                    if ui.button("Re-analyze").clicked() {
                        self.analyze();
                    }
                });
                if let Some(r) = &self.lint_report {
                    ui.add_space(4.0);
                    if r.passes_safety {
                        ui.group(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "PASS - {} lines, {} segs, {:.1}mm, ~{:.1}min",
                                    r.total_lines,
                                    r.segment_count,
                                    r.travel_distance_mm,
                                    r.estimated_minutes
                                ))
                                .size(19.0)
                                .strong()
                                .color(skin_bridge::ink(ui.ctx()).ok),
                            );
                        });
                    } else {
                        ui.group(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "FAIL - {} errors (fix before running job)",
                                    r.errors.len()
                                ))
                                .size(19.0)
                                .strong()
                                .color(skin_bridge::ink(ui.ctx()).danger),
                            );
                        });
                    }
                    if !r.errors.is_empty() {
                        ui.label(egui::RichText::new("Errors").size(19.0).strong().color(skin_bridge::ink(ui.ctx()).danger));
                        egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                            for e in &r.errors {
                                ui.label(egui::RichText::new(format!("! {e}")).size(17.0).color(skin_bridge::ink(ui.ctx()).danger));
                            }
                        });
                    }
                    if !r.warnings.is_empty() {
                        ui.label(egui::RichText::new("Warnings").size(19.0).strong().color(skin_bridge::ink(ui.ctx()).warn));
                        egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
                            for w in &r.warnings {
                                ui.label(egui::RichText::new(format!("- {w}")).size(17.0));
                            }
                        });
                    }
                    ui.add_space(4.0);
                    body_text(ui, &format!(
                        "Z range {:.1}..{:.1}mm | Reference rig: {}",
                        r.min_z_mm,
                        r.max_z_mm,
                        MakerEngine::reference_rig()
                    ));
                } else {
                    body_text(ui, "No report yet - press Re-analyze.");
                }
            }

            BenchTab::Project => {
                self.project_tab.ui(ui);
                if let Some(stl_path) = self.project_tab.pending_stl_preview.take() {
                    if let Ok(bytes) = std::fs::read(&stl_path) {
                        let name = std::path::Path::new(&stl_path)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("part.stl");
                        match parse_stl(name, &bytes) {
                            Ok(mesh) => {
                                self.stl_mesh = Some(mesh);
                                self.preview_3d = true;
                                self.active_tab = BenchTab::Preview;
                                self.status_msg = Self::status_text("stl3d_loaded", &[("name", name)]);
                            }
                            Err(e) => {
                                self.status_msg = Self::status_text("stl_load_failed", &[("error", &e.to_string())]);
                            }
                        }
                    }
                }
            }

            BenchTab::DxfCalc => {
                self.dxf_calc.ui(ui);
            }

            BenchTab::Embedded => {
                self.embedded_tab
                    .ui(ui, &self.bench_cfg, &self.gcode_buffer, self.estop);
            }

            BenchTab::Machines => {
                egui::ScrollArea::vertical().id_salt("machines_scroll").show(ui, |ui| {
                    big_heading(ui, "Machines & Safety Interlock");
                    body_text(ui, MakerEngine::reference_rig());
                    ui.add_space(6.0);
                    ui.group(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong("Bench Profile:");
                            for preset in ["Apartment", "Home Den", "Happylab Wien", "Metalab"] {
                                if ui
                                    .selectable_label(self.bench_cfg.active_location == preset, preset)
                                    .clicked()
                                {
                                    self.bench_cfg.apply_location_preset(preset);
                                    self.status_msg = Self::status_text(
                                        "bench_location",
                                        &[
                                            ("location", &self.bench_cfg.active_location.to_string()),
                                            ("tier", self.bench_cfg.gear_tier.label()),
                                        ],
                                    );
                                }
                            }
                            ui.separator();
                            for tier in GearTier::all() {
                                ui.selectable_value(
                                    &mut self.bench_cfg.gear_tier,
                                    *tier,
                                    tier.label(),
                                );
                            }
                            if ui.small_button("Scan COM Ports").clicked() {
                                let v = dispatch(Command::ListPorts);
                                self.detected_ports = v
                                    .get("ports")
                                    .and_then(|a| a.as_array())
                                    .map(|arr| {
                                        arr.iter()
                                            .filter_map(|p| {
                                                p.get("port_name")
                                                    .and_then(|s| s.as_str())
                                                    .map(String::from)
                                            })
                                            .collect()
                                    })
                                    .unwrap_or_default();
                                self.last_probe_json =
                                    serde_json::to_string_pretty(&v).unwrap_or_default();
                                self.status_msg = Self::status_text(
                                    "ports",
                                    &[("count", &self.detected_ports.len().to_string())],
                                );
                            }
                            if ui.small_button("Save Bench").clicked() {
                                match self.bench_cfg.save(&BenchConfig::default_path()) {
                                    Ok(()) => {
                                        self.status_msg = Self::status_text("bench_saved", &[]);
                                    }
                                    Err(e) => {
                                        self.status_msg = Self::status_text("save_failed", &[("error", &e.to_string())]);
                                    }
                                }
                            }
                        });
                        ui.small(self.bench_cfg.gear_tier.summary());
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Printer URL:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.bench_cfg.printer_url)
                                    .desired_width(170.0)
                                    .hint_text("http://192.168.1.40:7125"),
                            );
                            ui.label("GRBL Port:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.bench_cfg.grbl_port)
                                    .desired_width(85.0)
                                    .hint_text("COM4"),
                            );
                            ui.label("Bus Port:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.bench_cfg.bus_pirate_port)
                                    .desired_width(85.0)
                                    .hint_text("COM5"),
                            );
                            if !self.detected_ports.is_empty() {
                                ui.label("Found:");
                                for p in self.detected_ports.clone() {
                                    if ui.small_button(&p).clicked() {
                                        self.bench_cfg.grbl_port = p;
                                    }
                                }
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if self.estop {
                            if ui.button("Reset ESTOP").clicked() {
                                self.estop = false;
                                self.status_msg = Self::status_text("estop_cleared", &[]);
                            }
                            ui.colored_label(skin_bridge::ink(ui.ctx()).danger,"ESTOP ACTIVE - all motion cut");
                        } else if ui.button("Emergency Kill All Spindles").clicked() {
                            self.estop = true;
                            self.status_msg = Self::status_text("estop_cut", &[]);
                        }
                        if ui.button("Probe Klipper (Moonraker)").clicked() {
                            self.run_command(
                                "printer_live",
                                Command::PrinterLive {
                                    url: self.bench_cfg.printer_url.clone(),
                                },
                            );
                        }
                        if ui.button("Probe GRBL (Serial)").clicked() {
                            self.run_command(
                                "cnc_probe",
                                Command::CncProbe {
                                    port: self.bench_cfg.grbl_port.clone(),
                                },
                            );
                        }
                        if ui.button("Probe Bus Pirate").clicked() {
                            self.run_command(
                                "bus_probe",
                                Command::BusProbe {
                                    port: self.bench_cfg.bus_pirate_port.clone(),
                                },
                            );
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.group(|ui| {
                            ui.strong("Printer Firmware Probe");
                            ui.horizontal(|ui| {
                                for (idx, label) in [
                                    (0usize, "Moonraker"),
                                    (1, "OctoPrint"),
                                    (2, "PrusaLink"),
                                    (3, "Marlin"),
                                ] {
                                    ui.selectable_value(&mut self.printer_firmware_idx, idx, label);
                                }
                                if ui.button("Probe Printer").clicked() {
                                    match self.printer_firmware_idx {
                                        0 => self.run_command(
                                            "printer_live",
                                            Command::PrinterLive {
                                                url: self.bench_cfg.printer_url.clone(),
                                            },
                                        ),
                                        1 => self.run_command(
                                            "printer_octoprint",
                                            Command::PrinterOctoprint {
                                                url: self.bench_cfg.printer_url.clone(),
                                                api_key: self.bench_cfg.printer_api_key.clone(),
                                            },
                                        ),
                                        2 => self.run_command(
                                            "printer_prusalink",
                                            Command::PrinterPrusalink {
                                                url: self.bench_cfg.printer_url.clone(),
                                                api_key: self.bench_cfg.printer_api_key.clone(),
                                            },
                                        ),
                                        _ => self.run_command(
                                            "printer_marlin",
                                            Command::PrinterMarlin {
                                                port: self.bench_cfg.printer_port.clone(),
                                            },
                                        ),
                                    }
                                }
                            });
                        });
                        ui.group(|ui| {
                            ui.strong("GRBL Jog & Work Zero");
                            if self.estop {
                                self.jog_armed = false;
                            }
                            ui.horizontal(|ui| {
                                for step in [0.1_f64, 1.0, 5.0, 10.0] {
                                    ui.selectable_value(&mut self.jog_step_mm, step, format!("{step} mm"));
                                }
                                ui.add_enabled(!self.estop, egui::Checkbox::new(&mut self.jog_armed, "Arm live jog"));
                            });
                            ui.add_enabled_ui(!self.estop, |ui| {
                                ui.horizontal(|ui| {
                                    let confirm = self.jog_armed && !self.estop;
                                    let step = self.jog_step_mm;
                                    let port = self.bench_cfg.grbl_port.clone();
                                    for (lbl, axis, sign) in [
                                        ("X-", "X", -1.0_f64),
                                        ("X+", "X", 1.0),
                                        ("Y-", "Y", -1.0),
                                        ("Y+", "Y", 1.0),
                                        ("Z-", "Z", -1.0),
                                        ("Z+", "Z", 1.0),
                                    ] {
                                        if ui.small_button(lbl).clicked() {
                                            self.run_command(
                                                &format!("grbl_jog({lbl})"),
                                                Command::GrblJog {
                                                    port: port.clone(),
                                                    axis: axis.to_string(),
                                                    step_mm: step * sign,
                                                    feed_mm_min: 600.0,
                                                    confirm,
                                                },
                                            );
                                        }
                                    }
                                    if ui.small_button("Work Zero (G92)").clicked() {
                                        self.run_command(
                                            "grbl_jog(ZERO)",
                                            Command::GrblJog {
                                                port,
                                                axis: "ZERO".to_string(),
                                                step_mm: 0.0,
                                                feed_mm_min: 600.0,
                                                confirm,
                                            },
                                        );
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        for kind in [HardwareKind::Printer3d, HardwareKind::CncRouter, HardwareKind::BusPirate] {
                            ui.group(|ui| {
                                ui.set_width(290.0);
                                ui.strong(kind.title());
                                ui.small(kind.subtitle());
                                draw_hardware_diagram(ui, kind, egui::vec2(274.0, 150.0), self.estop, TEAL);
                            });
                        }
                    });
                    if !self.last_probe_json.is_empty() {
                        ui.add_space(8.0);
                        ui.strong("Last Probe / Command Output");
                        egui::ScrollArea::vertical()
                            .id_salt("machine_probe_json")
                            .max_height(160.0)
                            .show(ui, |ui| {
                                ui.monospace(&self.last_probe_json);
                            });
                    }
                });
            }

            BenchTab::Instruments => {
                egui::ScrollArea::vertical().id_salt("instruments_scroll").show(ui, |ui| {
                    big_heading(ui, "Electronics Bench & Test Instruments");
                    body_text(
                        ui,
                        "Pictorial bench studio for all 7 folded instruments. Capture writes a labelled DEMO JSON; live probes talk to SCPI/sigrok/Bus Pirate when attached.",
                    );
                    ui.add_space(8.0);
                    let pairs = [
                        ("oscilloscope", HardwareKind::Oscilloscope),
                        ("logic-analyzer", HardwareKind::LogicAnalyzer),
                        ("bus-pirate", HardwareKind::BusPirate),
                        ("multimeter", HardwareKind::Multimeter),
                        ("function-generator", HardwareKind::FunctionGenerator),
                        ("spectrum-analyzer", HardwareKind::SpectrumAnalyzer),
                        ("jtag-swd", HardwareKind::JtagSwd),
                    ];
                    ui.horizontal_wrapped(|ui| {
                        for (src_id, kind) in pairs {
                            let info = INSTRUMENT_SOURCES.iter().find(|s| s.id == src_id);
                            ui.group(|ui| {
                                ui.set_width(280.0);
                                ui.strong(kind.title());
                                ui.small(kind.subtitle());
                                draw_hardware_diagram(ui, kind, egui::vec2(264.0, 140.0), self.estop, GOLD);
                                if let Some(s) = info {
                                    ui.small(format!("{} ({})", s.role, s.former_repo));
                                }
                                ui.horizontal(|ui| {
                                    if ui.small_button("Capture Demo JSON").clicked() {
                                        let dir = std::env::temp_dir()
                                            .join("makercraft-captures")
                                            .to_string_lossy()
                                            .to_string();
                                        self.run_command(
                                            &format!("instrument_capture({src_id})"),
                                            Command::InstrumentCapture {
                                                source: src_id.to_string(),
                                                dir,
                                            },
                                        );
                                    }
                                    match src_id {
                                        "oscilloscope" if ui.small_button("Live SCPI *IDN?").clicked() => {
                                            self.run_command("scope_idn", Command::ScopeIdn { addr: String::new() });
                                        }
                                        "logic-analyzer" if ui.small_button("Sample 4-Pin").clicked() => {
                                            self.run_command(
                                                "logic_capture",
                                                Command::LogicCapture { port: String::new(), hz: 1000, samples: 32 },
                                            );
                                        }
                                        "bus-pirate" if ui.small_button("Probe Bus").clicked() => {
                                            self.run_command("bus_probe", Command::BusProbe { port: String::new() });
                                        }
                                        "multimeter" if ui.small_button("Live DMM SCPI").clicked() => {
                                            self.run_command("dmm_scpi", Command::DmmScpi { addr: String::new() });
                                        }
                                        "function-generator" if ui.small_button("Live Fgen SCPI").clicked() => {
                                            self.run_command("fgen_scpi", Command::FgenScpi { addr: String::new() });
                                        }
                                        _ => {}
                                    }
                                });
                            });
                        }
                    });
                    if !self.last_probe_json.is_empty() {
                        ui.add_space(8.0);
                        draw_instrument_hud(ui, &self.last_probe_json);
                        ui.strong("Last Instrument / Capture Output");
                        egui::ScrollArea::vertical()
                            .id_salt("instrument_probe_json")
                            .max_height(180.0)
                            .show(ui, |ui| {
                                ui.monospace(&self.last_probe_json);
                            });
                    }
                });
            }

            BenchTab::ViennaBuying => {
                render_vienna_and_buying_tab(ui, &mut self.buying_guide);
            }

            BenchTab::Gcode => {
                big_heading(ui, "G-code Editor");
                ui.horizontal(|ui| {
                    body_text(ui, &format!("Profile: {}", self.profile().name));
                    if ui.button("Analyze Toolpath Safety (F5)").clicked() {
                        self.analyze();
                    }
                    if ui.button("Open File...").clicked() {
                        self.file_modal_is_open = Some(true);
                    }
                    if ui.button("Save File...").clicked() {
                        self.file_modal_is_open = Some(false);
                    }
                });
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, wrap_width: f32| {
                        let is_dark = !skin_palette.is_light;
                        let mut job = highlight_gcode_job(buf.as_str(), is_dark);
                        job.wrap.max_width = wrap_width;
                        ui.fonts_mut(|f| f.layout_job(job))
                    };
                    ui.add(
                        egui::TextEdit::multiline(&mut self.gcode_buffer)
                            .desired_width(f32::INFINITY)
                            .desired_rows(24)
                            .font(egui::TextStyle::Monospace)
                            .layouter(&mut layouter),
                    );
                });
            }
            }
        });

        // Help Suite Windows
        render_shortcuts_window(ui.ctx(), &mut self.show_shortcuts);
        render_help_docs_window(
            ui.ctx(),
            &mut self.show_docs,
            &mut self.help_doc_tab,
            &mut self.selected_skill_idx,
        );
        render_licenses_window(ui.ctx(), &mut self.show_licenses);

        // Command Palette (Ctrl+K)
        if self.show_command_palette {
            let mut open = true;
            let mut close_palette = false;
            egui::Window::new("Command Palette (Ctrl+K)")
                .open(&mut open)
                .collapsible(false)
                .default_size([460.0, 320.0])
                .show(ui.ctx(), |ui| {
                    ui.text_edit_singleline(&mut self.palette_query)
                        .request_focus();
                    ui.separator();
                    let q = self.palette_query.to_lowercase();
                    let actions: &[(&str, &str)] = &[
                        ("dashboard", "Switch to Bench Dashboard & Project Kanban"),
                        ("workshop", "Switch to Workshop & ESD Workbench Panorama"),
                        ("lint", "Run G-code Safety Lint (F5)"),
                        ("preview", "Switch to 2D Preview"),
                        ("machines", "Switch to Machines & Pictorials"),
                        ("instruments", "Switch to Electronics Instruments"),
                        ("telemetry", "Switch to Hardware Telemetry"),
                        ("mill", "Switch to Milling (drawing to G-code)"),
                        ("catalog", "Switch to Catalog"),
                        (
                            "new_project",
                            "New Project (board, power, display, sensors, case)",
                        ),
                        ("sidebar", "Toggle Navigation Sidebar"),
                        ("vienna", "Switch to Vienna Makerspaces & Buying Guide"),
                        ("chat", "Toggle AI Bench Assistant Chat (Ctrl+J)"),
                        ("probe_printer", "Probe Klipper Printer (Moonraker)"),
                        ("probe_cnc", "Probe GRBL CNC (Serial)"),
                        ("probe_bus", "Probe Bus Pirate (Serial)"),
                        ("probe_scope", "Capture Oscilloscope (SCPI *IDN?)"),
                        ("probe_logic", "Capture Logic Analyzer (4-Pin)"),
                        ("docs", "Open Project Files, Docs & Skills"),
                        ("estop", "Latch Emergency Stop (Esc)"),
                    ];
                    let mut first_match: Option<&str> = None;
                    let mut run_id: Option<&str> = None;
                    for (id, label) in actions {
                        if q.is_empty() || label.to_lowercase().contains(&q) || id.contains(&q) {
                            if first_match.is_none() {
                                first_match = Some(*id);
                            }
                            if ui.button(*label).clicked() {
                                run_id = Some(*id);
                            }
                        }
                    }
                    if run_id.is_none() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        run_id = first_match;
                    }
                    if let Some(id) = run_id {
                        self.execute_palette_cmd(id);
                        self.palette_query.clear();
                        close_palette = true;
                    }
                });
            if !open || close_palette {
                self.show_command_palette = false;
            }
        }

        // Open / Save G-code File Modal
        if let Some(is_open) = self.file_modal_is_open {
            let title = if is_open {
                "Open G-code File"
            } else {
                "Save G-code File"
            };
            let mut keep_open = true;
            egui::Window::new(title)
                .open(&mut keep_open)
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label("File path:");
                    ui.text_edit_singleline(&mut self.file_path_input);
                    ui.horizontal(|ui| {
                        let btn = if is_open { "Load" } else { "Save" };
                        if ui.button(btn).clicked() {
                            if is_open {
                                match std::fs::read_to_string(&self.file_path_input) {
                                    Ok(contents) => {
                                        self.set_gcode(contents);
                                        self.active_tab = BenchTab::Preview;
                                        self.status_msg = Self::status_text(
                                            "loaded_file",
                                            &[("path", &self.file_path_input)],
                                        );
                                        self.file_modal_is_open = None;
                                    }
                                    Err(e) => {
                                        self.status_msg = Self::status_text(
                                            "open_failed",
                                            &[("error", &e.to_string())],
                                        );
                                    }
                                }
                            } else {
                                match std::fs::write(&self.file_path_input, &self.gcode_buffer) {
                                    Ok(()) => {
                                        self.status_msg = Self::status_text(
                                            "saved_file",
                                            &[("path", &self.file_path_input)],
                                        );
                                        self.file_modal_is_open = None;
                                    }
                                    Err(e) => {
                                        self.status_msg = Self::status_text(
                                            "save_failed",
                                            &[("error", &e.to_string())],
                                        );
                                    }
                                }
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.file_modal_is_open = None;
                        }
                    });
                });
            if !keep_open {
                self.file_modal_is_open = None;
            }
        }

        // Modal: Basic Auth Login
        if self.show_auth_modal {
            egui::Window::new("Machine Operator Auth")
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label("Authenticate for Live CNC / Laser Toolhead Fire:");
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("User:");
                        ui.text_edit_singleline(&mut self.auth_username);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Pass:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.auth_password_input)
                                .password(true),
                        );
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Confirm").clicked() && !self.auth_username.is_empty() {
                            self.is_authenticated = true;
                            self.show_auth_modal = false;
                            self.status_msg =
                                Self::status_text("signed_in", &[("name", &self.auth_username)]);
                            self.auth_password_input.clear();
                        }
                        if ui.button("Cancel").clicked() {
                            self.show_auth_modal = false;
                        }
                    });
                });
        }

        // Window: skin, card decoration and backdrop settings (shared craft-biz-ui card)
        if self.show_skin_settings {
            let mut open = true;
            egui::Window::new(tr("ui.skin_settings"))
                .open(&mut open)
                .resizable(true)
                .default_width(520.0)
                .show(ui.ctx(), |ui| {
                    craft_biz_ui::skins::skin_settings_card(ui, &mut self.skin);
                });
            self.show_skin_settings = open;
        }

        // Modal: Welcome Screen (First-Time User Studio Onboarding)
        match self.welcome.draw(
            ui.ctx(),
            &mut self.skin,
            &mut self.locale,
            &mut self.bench_cfg.gear_tier,
        ) {
            WelcomeAction::OpenProjectBuild => {
                self.active_tab = BenchTab::Project;
                if !self.project_tab.dir_input.trim().is_empty() {
                    self.project_tab.scan();
                }
                self.status_msg = Self::status_text("welcome_project", &[]);
            }
            WelcomeAction::OpenLaserWorkbench => {
                self.dxf_calc.laser.show_laser_mode = true;
                self.active_tab = BenchTab::DxfCalc;
                self.status_msg = Self::status_text("welcome_laser", &[]);
            }
            WelcomeAction::LaunchDemo3d => {
                self.active_profile = ActiveProfile::Cnc3018;
                self.set_gcode("G90\nG21\nG0 Z25.0 F3000\nG0 X80 Y50\nG1 Z-1.0 F300\nG2 X80 Y50 I-30 J0 F900\nG0 Z25\nM2".to_string());
                self.stl_mesh = Some(sample_calibration_part_stl());
                self.preview_3d = true;
                self.active_tab = BenchTab::Preview;
                self.status_msg = Self::status_text("welcome_demo", &[]);
            }
            WelcomeAction::EnterWorkspace | WelcomeAction::None => {}
        }

        // Modal: About Dialog
        if self.show_about_dialog {
            egui::Window::new("About MakerCraft")
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.heading("MakerCraft Studio");
                    ui.label("Sovereign digital fabrication, CNC, and 3D printing studio.");
                    ui.label("Version: v0.3.0");
                    ui.label("Control Port: 14130");
                    ui.separator();
                    ui.label("Real G-code parser: modal G0/G1, G90/G91, G20/G21, arcs noted, envelope + plunge + feed + temp gates.");
                    ui.label(format!("Reference rig: {}", MakerEngine::reference_rig()));
                    ui.add_space(8.0);
                    if ui.button("Close").clicked() {
                        self.show_about_dialog = false;
                    }
                });
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    if args.smoke {
        println!("[makercraft] Running headless smoke verification...");
        let printer = MakerEngine::get_printer_status();
        let report = MakerEngine::lint_gcode("G21\nG90\nG0 Z25.0\nG1 X10 Y10\nG1 Z-1.5")?;
        let preview = MakerEngine::preview_segments("G21\nG90\nG1 X10 Y10\nX20")?;
        let smoke_payload = json!({
            "app": "makercraft",
            "version": "0.3.0",
            "status": "ready",
            "control_port": 14130,
            "success": true,
            "printer_ready": printer.is_connected,
            "passes_safety": report.passes_safety,
            "segment_count": report.segment_count,
            "estimated_minutes": report.estimated_minutes,
            "preview_segments": preview.segments.len(),
            "reference_rig": MakerEngine::reference_rig(),
            "capabilities": ["KlipperGcodeStreaming", "GrblSpindleControl", "BusPirateLogicSniffing", "ZeroCollisionVerification", "ToolpathPreview2D", "MachineProfiles"]
        });
        println!("[makercraft] Smoke OK: {}", smoke_payload);
        return Ok(());
    }

    let app = MakerCraftApp::new();
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("MakerCraft - Digital Fabrication Studio"),
        ..Default::default()
    };

    eframe::run_native(
        "MakerCraft",
        native_options,
        Box::new(|_cc| Ok(Box::new(app))),
    )?;
    Ok(())
}

/// Held by tests that switch the process-wide active language, so they run one at a time.
#[cfg(test)]
pub(crate) static LANG_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use makercraft_core::i18n::{t, Lang};

    #[test]
    fn a_program_that_cannot_be_read_does_not_keep_the_last_result() {
        let mut app = super::MakerCraftApp::new();
        assert!(app.lint_report.as_ref().is_some_and(|r| r.passes_safety));
        app.gcode_buffer = "G0 X900\nM862.3 P \"MK4S\"\n".to_string();
        app.analyze();
        assert!(app.lint_report.is_none());
    }

    /// Every status id this file and the workbench panels ask for has an English and a German catalog row.
    #[test]
    fn every_status_message_has_catalog_rows() {
        // The call is written split in two here so this test does not find itself.
        let needle = ["status_text", "("].concat();
        let sources = [include_str!("main.rs"), include_str!("workbench_panels.rs")];
        let mut ids: Vec<&str> = sources
            .iter()
            .flat_map(|source| source.split(needle.as_str()).skip(1))
            .filter_map(|rest| rest.trim_start().strip_prefix('"'))
            .filter_map(|rest| rest.split('"').next())
            .collect();
        ids.sort_unstable();
        ids.dedup();
        assert!(ids.len() >= 30, "found only {} status ids", ids.len());
        let ids_seen = ids.clone();
        for id in ids {
            let key = format!("status.{id}");
            assert_ne!(t(Lang::En, &key), key, "no en row {key}");
            assert_ne!(t(Lang::De, &key), key, "no de row {key}");
        }
        assert_eq!(t(Lang::De, "status.bench_saved"), "bench.json gespeichert");
        assert!(
            ids_seen.contains(&"book_written"),
            "workbench panel ids not scanned"
        );
    }
}
