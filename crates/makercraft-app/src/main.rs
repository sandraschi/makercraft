#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]
mod catalog_page;
mod chat_dock;
mod dashboard;
mod dxf_calc_tab;
mod embedded_tab;
mod gates_panel;
mod hardware_viz;
mod laser_job_panel;
mod limits_panel;
mod markdown_view;
mod mill_page;
mod new_project_page;
mod project_cards;
mod project_picker;
mod project_tab;
mod reference_views;
mod shell;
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
    dispatch, parse_stl, sample_calibration_part_stl, Command, FilamentMaterial, MachineProfile,
    MakerEngine, StlMesh, ToolpathLintReport, INSTRUMENT_SOURCES,
};
use project_tab::ProjectTabState;
use reference_views::{
    render_buying_matrices, render_help_docs_window, render_licenses_window,
    render_shortcuts_window, BuyingGuideState, GuideSubTab, HelpDocTab,
};
use serde_json::json;
use viewer3d::{Viewer3dOpts, Viewer3dState};
use welcome::{WelcomeAction, WelcomeState};

#[derive(Parser, Debug)]
#[command(name = "makercraft", about = "MakerCraft Digital Fabrication Studio")]
struct Args {
    #[arg(long)]
    smoke: bool,
    /// Open this page at the start, by its name in the command palette, such as gcode or preview.
    #[arg(long)]
    page: Option<String>,
    /// Start with a built-in skin matching this name (e.g. dark, light, paper, contrast).
    #[arg(long)]
    skin: Option<String>,
    /// A G-code file to open.
    file: Option<std::path::PathBuf>,
}

// Precision Lab / Industrial Slate palette.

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
    Makerspaces,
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
    (BenchTab::Makerspaces, "tab.makerspaces"),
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
    /// The name the core knows the machine by.
    fn id(self) -> &'static str {
        match self {
            Self::Cnc3018 => "cnc",
            Self::Ender3Klipper => "ender3",
            Self::PrusaMk4s => "mk4s",
            Self::BambuX1c => "x1c",
            Self::Voron24 => "voron",
        }
    }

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
    gcode_page: shell::page_gcode::GcodePage,
    path_cache: shell::path_cache::PathCache,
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
    makerspaces: shell::page_makerspaces::MakerspacesPage,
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
            gcode_page: Default::default(),
            path_cache: Default::default(),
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
            makerspaces: Default::default(),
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
            "gcode" => self.active_tab = BenchTab::Gcode,
            "machines" => self.active_tab = BenchTab::Machines,
            "instruments" => self.active_tab = BenchTab::Instruments,
            "telemetry" => self.active_tab = BenchTab::Telemetry,
            "new_project" => self.active_tab = BenchTab::NewProject,
            "sidebar" => self.show_sidebar = !self.show_sidebar,
            // "vienna" is what the page was called before it knew other cities.
            "makerspaces" | "vienna" => {
                self.active_tab = BenchTab::Makerspaces;
                self.buying_guide.sub_tab = GuideSubTab::Makerspaces;
            }
            "find_city" => {
                self.active_tab = BenchTab::Makerspaces;
                self.buying_guide.sub_tab = GuideSubTab::Makerspaces;
                self.makerspaces.search_open = true;
            }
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

impl eframe::App for MakerCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let skin_palette = self.apply_look(ui);

        self.chat.poll();
        if self.chat.busy {
            ui.ctx().request_repaint();
        }
        if matches!(self.active_tab, BenchTab::Workshop | BenchTab::Instruments) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(60));
        }

        self.load_dropped_files(ui);
        self.handle_shortcuts(ui);
        self.menu_bar(ui);
        self.top_bar(ui);
        self.sidebar(ui);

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
                BenchTab::Dashboard => self.page_dashboard(ui),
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
                        self.status_msg = Self::status_text(
                            "created_project",
                            &[("path", &dir.display().to_string())],
                        );
                    }
                }
                BenchTab::Workshop => self.page_workshop(ui),
                BenchTab::Preview => self.page_preview(ui),
                BenchTab::Safety => self.page_safety(ui),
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
                                    self.status_msg =
                                        Self::status_text("stl3d_loaded", &[("name", name)]);
                                }
                                Err(e) => {
                                    self.status_msg = Self::status_text(
                                        "stl_load_failed",
                                        &[("error", &e.to_string())],
                                    );
                                }
                            }
                        }
                    }
                }
                BenchTab::DxfCalc => {
                    self.dxf_calc.ui(ui);
                }
                BenchTab::Embedded => {
                    self.embedded_tab.ui(
                        ui,
                        &self.bench_cfg,
                        &self.gcode_buffer,
                        self.active_profile.id(),
                        self.estop,
                    );
                }
                BenchTab::Machines => self.page_machines(ui),
                BenchTab::Instruments => self.page_instruments(ui),
                BenchTab::Makerspaces => self.page_makerspaces_and_buying(ui),
                BenchTab::Gcode => self.page_gcode(ui),
            }
        });

        self.dialogs(ui);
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
            "version": env!("CARGO_PKG_VERSION"),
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

    let mut app = MakerCraftApp::new();
    if let Some(file) = &args.file {
        app.open_gcode(file);
        app.active_tab = BenchTab::Gcode;
    }
    if let Some(page) = &args.page {
        app.execute_palette_cmd(page);
    }
    if let Some(skin_arg) = args.skin {
        let needle = skin_arg.trim().to_ascii_lowercase();
        if let Some(found) = craft_biz_ui::skins::SkinId::ALL.iter().copied().find(|s| {
            let lbl = s.label().to_ascii_lowercase();
            let dbg = format!("{s:?}").to_ascii_lowercase();
            lbl == needle || dbg == needle || lbl.contains(&needle) || dbg.contains(&needle)
        }) {
            app.skin.select(found);
            app.builtin_skin = found;
            app.pack_skin = None;
        }
    }
    if args.file.is_some() || args.page.is_some() {
        app.welcome.open = false;
    }
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_title("MakerCraft - Digital Fabrication Studio"),
        ..Default::default()
    };

    eframe::run_native(
        "MakerCraft",
        native_options,
        Box::new(|cc| {
            craft_biz_ui::theme::install_fonts(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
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
        app.gcode_buffer = "G0 X900\nPRINT_START BED=60\n".to_string();
        app.analyze();
        assert!(app.lint_report.is_none());
    }

    /// Every status id this file, the shell and the workbench panels ask for has an English and a German catalog row.
    #[test]
    fn every_status_message_has_catalog_rows() {
        // The call is written split in two here so this test does not find itself.
        let needle = ["status_text", "("].concat();
        let sources = [
            include_str!("main.rs"),
            include_str!("workbench_panels.rs"),
            include_str!("shell/dialogs.rs"),
            include_str!("shell/frame.rs"),
            include_str!("shell/menu_bar.rs"),
            include_str!("shell/nav.rs"),
            include_str!("shell/page_check.rs"),
            include_str!("shell/page_gcode.rs"),
            include_str!("shell/page_machines.rs"),
            include_str!("shell/page_makerspaces.rs"),
            include_str!("shell/page_preview.rs"),
            include_str!("shell/page_workshop.rs"),
        ];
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
