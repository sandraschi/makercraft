//! MakerCraft MCP Server (L2)
//!
//! CLI-first binary: humans run subcommands, MCP clients run `mcp` stdio.
//! Both construct a [`makercraft_core::Command`] and pass it to
//! [`makercraft_core::dispatch`], so CLI and MCP can never disagree.
//!
//! Stdio invariant: in `mcp` mode `stdout` is 100% pure line-delimited
//! JSON-RPC (`MCP 2026-07-28`). Every diagnostic goes to `stderr`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::panic)]
#![deny(clippy::unimplemented)]
#![deny(clippy::todo)]
// The tool catalog is one `json!` array; with 40 entries it passes the default expansion depth.
#![recursion_limit = "256"]

use clap::{CommandFactory, Parser, Subcommand};
use craft_biz::confine::Confinement;
use craft_biz::mcp::ParamCheck;
use craft_biz::mcp_setup::{run_setup, ClientKind, ServerEntry, SetupAction, SetupOptions};
use makercraft_core::{dispatch, Command};
use serde_json::{json, Value};
use std::path::PathBuf;

mod mcp_app;
mod mcp_guard;
mod mcp_host;
mod tools_ext;

#[derive(Parser, Debug)]
#[command(
    name = "makercraft-mcp",
    about = "MakerCraft Digital Fabrication Bench (CLI + MCP stdio / HTTP)",
    version = env!("CARGO_PKG_VERSION")
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
    /// Compact Core tool mode (13 tools: 4 meta-tools + 9 core tools; cuts token cost)
    #[arg(long, global = true)]
    compact: bool,
    /// List all 92 tools explicitly (overrides MAKERCRAFT_MCP_COMPACT)
    #[arg(long, global = true)]
    all_tools: bool,
    /// Include structuredContent on every tool reply (for programmatic clients)
    #[arg(long, global = true)]
    structured: bool,
    /// Argument validation level: off (default), warn, or strict
    #[arg(long, global = true, default_value = "off")]
    param_check: String,
    /// Allow MCP file tools to reach DIR (repeatable)
    #[arg(long = "allow-path", global = true)]
    allow_paths: Vec<PathBuf>,
    /// Fail at startup if no usable --allow-path is given
    #[arg(long, global = true)]
    require_allow_path: bool,
    /// Serve MCP Streamable HTTP on loopback HOST:PORT (e.g. 127.0.0.1:8765)
    #[arg(long, global = true)]
    http: Option<String>,
    /// Write Streamable HTTP {url, token, pid} metadata JSON to PATH (required for generated tokens)
    #[arg(long, global = true)]
    http_info_file: Option<PathBuf>,
    /// Read explicit Streamable HTTP Bearer token from PATH (or set MAKERCRAFT_MCP_TOKEN)
    #[arg(long, global = true)]
    http_token_file: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
enum McpAction {
    /// Atomically configure installed AI clients (Antigravity, Claude, Cursor, OpenCode, Codex, ...)
    Setup {
        /// Preview changes without writing any client config file
        #[arg(long)]
        dry_run: bool,
        /// Target only one client (antigravity, claude-desktop, claude-code, cursor, opencode, codex, gemini, windsurf, vscode, copilot, zed)
        #[arg(long)]
        client: Option<String>,
        /// Overwrite existing custom entries
        #[arg(long)]
        force: bool,
        /// Remove managed MakerCraft entries instead of adding them
        #[arg(long)]
        remove: bool,
    },
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Bench status + capability catalog (JSON)
    Status,
    /// Klipper printer telemetry (JSON)
    PrinterStatus,
    /// GRBL CNC telemetry (JSON)
    CncStatus,
    /// Bus Pirate pin levels (JSON)
    BusPins,
    /// Lint a G-code file (JSON report)
    Lint {
        path: String,
        #[arg(long, default_value = "cnc")]
        profile: String,
    },
    /// Check a file; exit 2 when unsafe (CI gate)
    Check {
        path: String,
        #[arg(long, default_value = "cnc")]
        profile: String,
    },
    /// Estimate time + travel for a G-code file (JSON)
    Estimate {
        path: String,
        #[arg(long, default_value = "cnc")]
        profile: String,
    },
    /// Preview motion segments for a G-code file (JSON)
    Preview { path: String },
    /// Live Klipper telemetry via Moonraker (Demo oracle when unreachable)
    PrinterLive {
        #[arg(long, default_value = "")]
        url: String,
    },
    /// Probe a GRBL controller over serial with `?` (read-only, Demo when missing)
    CncProbe {
        #[arg(long, default_value = "")]
        port: String,
    },
    /// Identify a Bus Pirate over serial (read-only, Demo when missing)
    BusProbe {
        #[arg(long, default_value = "")]
        port: String,
    },
    /// Identify a SCPI instrument over TCP with `*IDN?` (Demo when unreachable)
    ScopeIdn {
        #[arg(long, default_value = "")]
        addr: String,
    },
    /// Sample 4 logic pins (Demo pattern until SUMP lands in v3)
    LogicCapture {
        #[arg(long, default_value = "")]
        port: String,
        #[arg(long, default_value_t = 1000)]
        hz: u32,
        #[arg(long, default_value_t = 32)]
        samples: usize,
    },
    /// Identify a USB scope via USBTMC (Demo when missing; needs WinUSB via Zadig)
    ScopeUsb {
        #[arg(long, default_value_t = 0)]
        vid: u16,
        #[arg(long, default_value_t = 0)]
        pid: u16,
    },
    /// List the seven bench instruments folded into this app
    InstrumentSources,
    /// Write a labelled capture file for one instrument. Does not drive hardware.
    InstrumentCapture {
        source: String,
        #[arg(long, default_value = "")]
        dir: String,
    },
    /// Capture with a USB logic analyzer via sigrok-cli (DOWN receipt when absent)
    LogicUsb {
        #[arg(long, default_value = "")]
        driver: String,
        #[arg(long, default_value_t = 1000)]
        hz: u32,
        #[arg(long, default_value_t = 32)]
        samples: usize,
        #[arg(long, default_value = "")]
        cli: String,
    },
    /// Probe OctoPrint HTTP API (read-only, Demo when unreachable)
    PrinterOctoprint {
        #[arg(long, default_value = "")]
        url: String,
        #[arg(long, default_value = "")]
        api_key: String,
    },
    /// Probe PrusaLink HTTP API (read-only, Demo when unreachable)
    PrinterPrusalink {
        #[arg(long, default_value = "")]
        url: String,
        #[arg(long, default_value = "")]
        api_key: String,
    },
    /// Probe Marlin printer over serial M105/M115 (read-only, Demo when missing)
    PrinterMarlin {
        #[arg(long, default_value = "")]
        port: String,
    },
    /// Probe a SCPI digital multimeter (*IDN?, MEAS:VOLT:DC?; Demo when unreachable)
    DmmScpi {
        #[arg(long, default_value = "")]
        addr: String,
    },
    /// Probe a SCPI function generator (*IDN?, FREQ?, VOLT?; Demo when unreachable)
    FgenScpi {
        #[arg(long, default_value = "")]
        addr: String,
    },
    /// Send a confirm-gated GRBL relative jog ($J=G91 ...) or G92 zero
    GrblJog {
        #[arg(long, default_value = "")]
        port: String,
        #[arg(long, default_value = "X")]
        axis: String,
        #[arg(long, default_value_t = 1.0)]
        step_mm: f64,
        #[arg(long, default_value_t = 600.0)]
        feed_mm_min: f64,
        #[arg(long, default_value_t = false)]
        confirm: bool,
    },
    /// Enumerate locally attached serial/COM ports without opening them
    ListPorts,
    /// Inspect a multi-discipline hardware project folder (BOM CSV, STLs, drawings, firmware)
    ProjectInspect {
        dir: String,
        #[arg(long, default_value = "printer")]
        profile: String,
        #[arg(long, default_value = "petg")]
        material: String,
    },
    /// Audit all STL files in a folder for watertightness, volume, mass, and bed fit
    BatchStlAudit {
        dir: String,
        #[arg(long, default_value = "printer")]
        profile: String,
        #[arg(long, default_value = "petg")]
        material: String,
    },
    /// Inspect an ASCII DXF 2D drawing (dimensions, hole diameters, machine fit)
    DxfInspect {
        path: String,
        #[arg(long, default_value = "happylab-cnc")]
        profile: String,
    },
    /// Build a portable Makerspace USB-Stick Job Pack from a project folder
    MakerspacePack {
        project_dir: String,
        #[arg(long, default_value = "")]
        out_dir: String,
        #[arg(long, default_value = "printer")]
        printer_profile: String,
        #[arg(long, default_value = "happylab-cnc")]
        cnc_profile: String,
        #[arg(long, default_value = "petg")]
        material: String,
    },
    /// Calculate CNC feeds & speeds for wood/plywood/acrylic/aluminum
    CalcFeedsSpeeds {
        #[arg(long, default_value = "plywood")]
        material: String,
        #[arg(long, default_value_t = 6.0)]
        tool_dia_mm: f64,
        #[arg(long, default_value_t = 2)]
        flutes: u32,
        #[arg(long, default_value_t = 18000.0)]
        rpm: f64,
    },
    /// Calculate axial magnetic field B(z) in mT for a disc magnet + DRV5023AJ verdict
    CalcHallMagnet {
        #[arg(long, default_value_t = 4.0)]
        diameter_mm: f64,
        #[arg(long, default_value_t = 2.0)]
        thickness_mm: f64,
        #[arg(long, default_value_t = 1300.0)]
        br_mt: f64,
        #[arg(long, default_value_t = 17.2)]
        gap_mm: f64,
    },
    /// Show ISO metric M2-M8 tap/clearance drills and wood screw pilot hole table
    CalcScrewDrills,
    /// Bounded serial console exchange (optional send line + read timeout)
    SerialExchange {
        #[arg(long, default_value = "")]
        port: String,
        #[arg(long, default_value_t = 115200)]
        baud: u32,
        #[arg(long, default_value = "")]
        send_line: String,
        #[arg(long, default_value_t = 300)]
        read_ms: u64,
    },
    /// Probe installed MCU flashers (probe-rs, elf2uf2-rs, picotool, esptool) and RPI-RP2 UF2 drives
    McuProbe,
    /// Confirm-gated RP2040/RP2350 UF2 flasher (requires INFO_UF2.TXT on target drive)
    McuFlashUf2 {
        uf2_path: String,
        #[arg(long, default_value = "")]
        drive: String,
        #[arg(long, default_value_t = false)]
        confirm: bool,
    },
    /// Safety-linted, confirm-gated G-code upload to Moonraker, OctoPrint, or PrusaLink
    PrinterUploadGcode {
        #[arg(long, default_value = "moonraker")]
        firmware: String,
        #[arg(long, default_value = "")]
        url: String,
        #[arg(long, default_value = "")]
        api_key: String,
        #[arg(long, default_value = "makercraft_job.gcode")]
        filename: String,
        #[arg(long, default_value = "")]
        path: String,
        /// The printer the file is checked for, such as mk4s; without it the Ender-3 class
        #[arg(long, default_value = "")]
        profile: String,
        #[arg(long, default_value_t = false)]
        start_print: bool,
        #[arg(long, default_value_t = false)]
        confirm: bool,
    },
    /// Safety-linted, confirm-gated line-by-line GRBL G-code streamer
    GrblStreamGcode {
        #[arg(long, default_value = "")]
        port: String,
        #[arg(long, default_value = "")]
        path: String,
        #[arg(long, default_value_t = false)]
        confirm: bool,
    },
    /// Manage bundled MakerCraft skills (list, show, export)
    Skills {
        #[command(subcommand)]
        action: SkillAction,
    },
    /// Data packs: city, machine, material, build and other content loaded as data
    Packs {
        #[command(subcommand)]
        action: PackAction,
    },
    /// Builds: one physical thing divided into assemblies and parts
    Build {
        #[command(subcommand)]
        action: BuildAction,
    },
    /// Geometry source discovery, staleness check, and confirm-gated regeneration (E2)
    Geometry {
        #[command(subcommand)]
        action: GeometryAction,
    },
    /// Slicer CLI probe, 2D plate packing, and confirm-gated slicing (E3)
    Slicer {
        #[command(subcommand)]
        action: SlicerAction,
    },
    /// First-article metrology log and hole-shrink compensation hints (E8)
    Metrology {
        #[command(subcommand)]
        action: MetrologyAction,
    },
    /// Embedded firmware build wrapper & MIDI note-map verifier (E10)
    Bench {
        #[command(subcommand)]
        action: BenchAction,
    },
    /// CO2 laser material safety allow/deny list & DXF/SVG/PDF preflight job card (E12)
    Laser {
        #[command(subcommand)]
        action: LaserAction,
    },
    /// Inspectable agentic workflows with explicit confirm checkpoints (E16)
    Workflows {
        #[command(subcommand)]
        action: WorkflowsAction,
    },
    /// First-run onboarding tool & environment probe (E14)
    Onboarding {
        #[command(subcommand)]
        action: OnboardingAction,
    },
    /// 2.5D CAM DXF peck-drilling G-code generator (E5)
    Cam {
        #[command(subcommand)]
        action: CamAction,
    },
    /// Catalog of how-tos, cookbooks, references, workflows and skins (E13)
    Catalog {
        #[command(subcommand)]
        action: CatalogAction,
    },
    /// Home city, city packs, and a search for the makerspaces of any city
    City {
        #[command(subcommand)]
        action: CityAction,
    },
    /// SQLite fabrication job queue & journal (E6)
    Jobs {
        #[command(subcommand)]
        action: JobsAction,
    },
    /// Run the MCP 2026-07-28 server (stdio or --http) or `mcp setup` to configure AI clients
    Mcp {
        #[command(subcommand)]
        action: Option<McpAction>,
    },
}

#[derive(Subcommand, Debug)]
enum CityAction {
    /// List the city packs and which one is home
    List {
        #[arg(long, default_value = "")]
        dir: String,
    },
    /// Show a city's makerspaces with every fact, its source and date (default: the home city)
    Show {
        #[arg(default_value = "")]
        id: String,
        #[arg(long, default_value = "")]
        dir: String,
    },
    /// Choose the home city by pack id, or `none`
    Home { id: String },
    /// Look up a city's makerspaces in OpenStreetMap and fablabs.io (sends the name to them)
    Find {
        name: String,
        /// Which of the listed places is meant; without it the places are listed
        #[arg(long, default_value_t = 0)]
        pick: usize,
        /// Save the result as a city pack of your own
        #[arg(long)]
        confirm: bool,
    },
    /// Say what you saw at a makerspace: `city seen happylab laser` confirms what the pack says,
    /// `--value` corrects it. It wins over the pack until you take it back with `--undo`
    Seen {
        /// Makerspace id from `city show`
        space: String,
        /// Name of the fact, such as laser, opening_hours or pricing
        key: String,
        /// What you saw; without it the pack is right
        #[arg(long, default_value = "")]
        value: String,
        #[arg(long, default_value = "")]
        note: String,
        /// Day of the visit, like 2026-12-28 (default: today)
        #[arg(long, default_value = "")]
        date: String,
        /// City pack id (default: the home city)
        #[arg(long, default_value = "")]
        city: String,
        /// Take back what you said about this
        #[arg(long)]
        undo: bool,
        /// Save it; without this it is only shown
        #[arg(long)]
        confirm: bool,
    },
    /// Write a city pack with everything you saw as a new folder, to give it to someone
    Export {
        /// The new folder goes in here
        out_dir: String,
        /// City pack id (default: the home city)
        #[arg(long, default_value = "")]
        id: String,
        #[arg(long)]
        confirm: bool,
    },
    /// Take in a city pack that someone shared as a folder
    Import {
        path: String,
        #[arg(long)]
        confirm: bool,
    },
}

#[derive(Subcommand, Debug)]
enum CatalogAction {
    /// List entries, optionally of one pack kind, pack, tag or level
    List {
        #[arg(long, default_value = "")]
        dir: String,
        /// Pack kind: howto, cookbook, reference, workflow, skin, city ...
        #[arg(long, default_value = "")]
        kind: String,
        #[arg(long, default_value = "")]
        pack: String,
        #[arg(long, default_value = "")]
        tag: String,
        /// sources, agent_checked, machine_done or unstated
        #[arg(long, default_value = "")]
        level: String,
    },
    /// Find entries that contain every word
    Search {
        #[arg(required = true)]
        query: Vec<String>,
        #[arg(long, default_value = "")]
        dir: String,
        #[arg(long, default_value = "")]
        kind: String,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Check pack content and links (exit 2 on errors); --online opens web links
    Check {
        #[arg(long, default_value = "")]
        dir: String,
        #[arg(long)]
        online: bool,
    },
}

#[derive(Subcommand, Debug)]
enum CamAction {
    /// Generate safety-linted GRBL peck-drilling G-code from DXF circles
    DrillDxf {
        file: String,
        #[arg(long, default_value = "happylab_cnc")]
        profile: String,
        #[arg(long, default_value_t = 6.0)]
        depth_mm: f64,
        #[arg(long, default_value_t = 2.0)]
        peck_mm: f64,
        #[arg(long, default_value = "")]
        out: String,
        #[arg(long)]
        confirm: bool,
    },
    /// Mill a DXF, SVG or PDF: profiles with tabs and lead-in, pockets, holes; linted G-code
    Mill {
        file: String,
        #[arg(long, default_value = "happylab_cnc")]
        profile: String,
        /// Tool id from the library (see `cam tools`)
        #[arg(long, default_value = "em6")]
        tool: String,
        /// Stock class or material, for the suggested feeds
        #[arg(long, default_value = "plywood")]
        stock: String,
        #[arg(long, default_value = "")]
        project_dir: String,
        #[arg(long, default_value_t = 6.0)]
        depth_mm: f64,
        /// 0 takes the suggestion for tool and stock
        #[arg(long, default_value_t = 0.0)]
        stepdown_mm: f64,
        #[arg(long, default_value_t = 0.0)]
        feed_mm_min: f64,
        #[arg(long, default_value_t = 0.0)]
        plunge_mm_min: f64,
        #[arg(long, default_value_t = 0)]
        spindle_rpm: u32,
        /// Holding tabs per outline; 0 cuts parts free
        #[arg(long, default_value_t = 4)]
        tabs: usize,
        #[arg(long, default_value_t = 6.0)]
        tab_width_mm: f64,
        #[arg(long, default_value_t = 1.5)]
        tab_height_mm: f64,
        /// 0 takes the tool diameter
        #[arg(long, default_value_t = 0.0)]
        lead_in_mm: f64,
        #[arg(long, default_value_t = 0.45)]
        stepover: f64,
        #[arg(long)]
        climb: bool,
        /// Plunge straight down instead of ramping in along the path
        #[arg(long)]
        plunge: bool,
        /// Ramp angle in degrees, 0.5 to 30
        #[arg(long, default_value_t = 3.0)]
        ramp_angle_deg: f64,
        /// Stock left on walls for one full-depth finishing pass; 0 cuts to size directly
        #[arg(long, default_value_t = 0.0)]
        finish_mm: f64,
        #[arg(long, default_value = "pocket")]
        pocket_layer: String,
        #[arg(long, default_value = "")]
        out: String,
        #[arg(long)]
        confirm: bool,
    },
    /// The tool library; with --tool and --stock, suggested feeds and speeds
    Tools {
        #[arg(long, default_value = "")]
        project_dir: String,
        #[arg(long, default_value = "")]
        tool: String,
        #[arg(long, default_value = "")]
        stock: String,
        #[arg(long, default_value_t = 0.0)]
        max_feed_mm_min: f64,
    },
}

#[derive(Subcommand, Debug)]
enum JobsAction {
    /// List queued and historical fabrication jobs
    List {
        #[arg(long, default_value = "")]
        dir: String,
        #[arg(long, default_value = "")]
        state: String,
    },
}

#[derive(Subcommand, Debug)]
enum WorkflowsAction {
    /// List available agentic workflows
    List,
    /// Show dry-run execution plan and confirm checkpoints for a workflow
    Plan {
        id: String,
        #[arg(long, default_value = "")]
        dir: String,
    },
}

#[derive(Subcommand, Debug)]
enum OnboardingAction {
    /// Probe CAD CLIs, slicers, embedded toolchain, sigrok, serial ports, city packs, and LLM config
    Probe,
}

#[derive(Subcommand, Debug)]
enum LaserAction {
    /// Check whether a material is allowed or forbidden in a CO2 laser (refuses PVC, ABS, PC, FR4, PTFE)
    CheckMaterial { material: String },
    /// Preflight a DXF, SVG or PDF for a makerspace CO2 laser and emit a job card
    Preflight {
        file: String,
        #[arg(long)]
        material: String,
        #[arg(long, default_value_t = 3.0)]
        thickness_mm: f64,
        #[arg(long, default_value = "happylab_laser")]
        profile: String,
    },
    /// Plan a laser job: repair, operations, kerf, nesting, estimate; --confirm writes sheets and job card
    Job {
        file: String,
        #[arg(long)]
        material: String,
        #[arg(long, default_value_t = 3.0)]
        thickness_mm: f64,
        #[arg(long, default_value = "")]
        machine: String,
        /// Sheet size as WIDTHxHEIGHT in mm, for example 600x300; without it the layout is kept
        #[arg(long, default_value = "")]
        sheet: String,
        #[arg(long, default_value_t = 5.0)]
        margin_mm: f64,
        #[arg(long, default_value_t = 2.0)]
        gap_mm: f64,
        #[arg(long, default_value_t = 1)]
        copies: usize,
        /// Keep every part in its drawn orientation (material with grain)
        #[arg(long)]
        no_rotate: bool,
        #[arg(long)]
        kerf_mm: Option<f64>,
        /// Cut as drawn, without growing parts by half the kerf
        #[arg(long)]
        no_compensate: bool,
        #[arg(long, default_value = "")]
        project_dir: String,
        #[arg(long)]
        cut_mm_s: Option<f64>,
        #[arg(long)]
        price_per_minute: Option<f64>,
        #[arg(long, default_value = "svg")]
        format: String,
        #[arg(long, default_value = "")]
        out_dir: String,
        #[arg(long)]
        confirm: bool,
    },
    /// Finger-joint box panels; --confirm writes an SVG into --out-dir
    Box {
        #[arg(long, default_value_t = 100.0)]
        width_mm: f64,
        #[arg(long, default_value_t = 80.0)]
        depth_mm: f64,
        #[arg(long, default_value_t = 60.0)]
        height_mm: f64,
        #[arg(long, default_value_t = 4.0)]
        thickness_mm: f64,
        #[arg(long, default_value_t = 12.0)]
        finger_mm: f64,
        #[arg(long)]
        lid: bool,
        #[arg(long, default_value = "")]
        out_dir: String,
        #[arg(long)]
        confirm: bool,
    },
    /// Kerf and fit test coupon; --confirm writes an SVG into --out-dir
    KerfCoupon {
        #[arg(long)]
        thickness_mm: f64,
        #[arg(long, default_value = "")]
        out_dir: String,
        #[arg(long)]
        confirm: bool,
    },
    /// Record a measured kerf in the project's journal (--confirm to write)
    KerfRecord {
        project_dir: String,
        #[arg(long)]
        material: String,
        #[arg(long)]
        thickness_mm: f64,
        #[arg(long, default_value = "")]
        machine: String,
        /// The 20 mm coupon square as measured
        #[arg(long)]
        measured_square_mm: Option<f64>,
        #[arg(long)]
        kerf_mm: Option<f64>,
        /// Comb slot that held, 1 to 9
        #[arg(long)]
        slot: Option<usize>,
        #[arg(long, default_value = "")]
        note: String,
        #[arg(long)]
        confirm: bool,
    },
    /// List the kerf measurements of a project
    KerfList { project_dir: String },
}

#[derive(Subcommand, Debug)]
enum BenchAction {
    /// Probe cargo, rustup, elf2uf2-rs, picotool, probe-rs
    Probe,
    /// Decode I2C transfers from a VCD capture file
    I2c {
        vcd_file: String,
        /// Channel name of the clock line
        #[arg(long, default_value = "SCL")]
        scl: String,
        /// Channel name of the data line
        #[arg(long, default_value = "SDA")]
        sda: String,
    },
    /// Plan (dry-run) or execute (--confirm) Cargo firmware build
    FirmwareBuild {
        dir: String,
        #[arg(long, default_value = "firmware")]
        firmware_dir: String,
        #[arg(long)]
        confirm: bool,
    },
}

#[derive(Subcommand, Debug)]
enum SlicerAction {
    /// Probe installed PrusaSlicer / OrcaSlicer CLIs
    Probe,
    /// Slice a project plate by plate and check every G-code file (dry-run without --confirm)
    Plates {
        dir: String,
        #[arg(long, default_value = "printer")]
        profile: String,
        /// PrusaSlicer config (.ini) inside the project
        #[arg(long, default_value = "")]
        config: String,
        #[arg(long)]
        layer_height_mm: Option<f64>,
        #[arg(long)]
        infill_pct: Option<u8>,
        #[arg(long)]
        confirm: bool,
    },
    /// Pack all STLs in a project folder onto build plates
    Pack {
        dir: String,
        #[arg(long, default_value = "printer")]
        profile: String,
    },
}

#[derive(Subcommand, Debug)]
enum MetrologyAction {
    /// Show recorded first-article measurements and per-printer compensation hints
    Report { dir: String },
}

#[derive(Subcommand, Debug)]
enum GeometryAction {
    /// Discover parametric CAD source scripts and report source-newer-than-output staleness
    Sources {
        /// Project or build directory to scan
        dir: String,
    },
    /// Plan (dry-run) or execute (--confirm) geometry regeneration from a source script
    Regenerate {
        /// Project or build directory
        dir: String,
        /// Relative path to script inside dir (e.g. cad/pedalboard.py)
        script: String,
        /// Optional relative output directory inside dir
        #[arg(long, default_value = "")]
        out_dir: String,
        /// Optional key=value parameter overrides (may be repeated)
        #[arg(long = "param")]
        params: Vec<String>,
        /// Compare and check every output afterwards, and run its geometry gates again
        #[arg(long)]
        audit: bool,
        /// Printer profile for --audit
        #[arg(long, default_value = "", requires = "audit")]
        profile: String,
        /// Actually execute the external generator CLI (otherwise dry-run)
        #[arg(long)]
        confirm: bool,
    },
}

#[derive(Subcommand, Debug)]
enum BuildAction {
    /// Show a build: assemblies, parts, totals per process, problems
    Show {
        /// Build id; may be left out when --dir holds exactly one build
        #[arg(default_value = "")]
        id: String,
        /// Folder that holds build packs, for example a repo's hardware folder
        #[arg(long, default_value = "")]
        dir: String,
        #[arg(long)]
        json: bool,
    },
    /// Show the gates of a build: per assembly, pass, fail, stale or unrun
    Gates {
        /// Build id; may be left out when --dir holds exactly one build
        #[arg(default_value = "")]
        id: String,
        #[arg(long, default_value = "")]
        dir: String,
        #[arg(long)]
        json: bool,
    },
    /// Judge the [limits] of a build; measured values are recorded with --confirm
    Limits {
        #[arg(default_value = "")]
        id: String,
        #[arg(long, default_value = "")]
        dir: String,
        #[arg(long)]
        length_mm: Option<f64>,
        #[arg(long)]
        width_mm: Option<f64>,
        #[arg(long)]
        height_mm: Option<f64>,
        #[arg(long)]
        weight_g: Option<f64>,
        #[arg(long)]
        runtime_h: Option<f64>,
        #[arg(long, default_value = "")]
        note: String,
        #[arg(long)]
        confirm: bool,
    },
    /// Run one gate of one assembly and record what the check found
    GateRun {
        /// Assembly id, for example frame
        assembly: String,
        /// Gate name, for example geometry_ready or printable
        gate: String,
        /// Build id; may be left out when --dir holds exactly one build
        #[arg(long, default_value = "")]
        id: String,
        #[arg(long, default_value = "")]
        dir: String,
        /// Optional machine profile for printable/toolpath_safe (e.g. ender3, prusa_mk4s, prusa_xl, happylab_cnc)
        #[arg(long, default_value = "")]
        profile: String,
    },
    /// Generate a Markdown Build Book from manifest, gates, plates, and journals (E11)
    Book {
        #[arg(default_value = "")]
        id: String,
        #[arg(long, default_value = "")]
        dir: String,
        #[arg(long, default_value = "prusa-mk4s")]
        profile: String,
        #[arg(long, default_value = "BUILD_BOOK.md")]
        out: String,
        /// Write BUILD_BOOK.md into the build folder (otherwise print preview)
        #[arg(long)]
        confirm: bool,
    },
    /// Route parts across Home Bench and a City Pack's makerspaces with briefings & USB files (E9)
    Plan {
        #[arg(default_value = "")]
        id: String,
        #[arg(long, default_value = "")]
        dir: String,
        /// City pack id; default is the home city
        #[arg(long, default_value = "")]
        city: String,
        #[arg(long, default_value = "home_den")]
        gear_tier: String,
    },
    /// Show gate-locked Kanban board derived from a build pack's assemblies and gate states (E15)
    Kanban {
        #[arg(default_value = "")]
        id: String,
        #[arg(long, default_value = "")]
        dir: String,
    },
}

#[derive(Subcommand, Debug)]
enum PackAction {
    /// List the packs in effect: built in, the user's folder, then --dir
    List {
        /// A project or pack folder to layer on top
        #[arg(long, default_value = "")]
        dir: String,
        #[arg(long)]
        json: bool,
    },
    /// Print one file of one pack, for example: packs show city vienna spaces/happylab.toml
    Show {
        kind: String,
        id: String,
        #[arg(default_value = "pack.toml")]
        file: String,
        #[arg(long, default_value = "")]
        dir: String,
    },
}

#[derive(Subcommand, Debug)]
enum SkillAction {
    /// List bundled skills
    List {
        #[arg(long)]
        json: bool,
    },
    /// Print one bundled skill to stdout
    Show { name: String },
    /// Export all bundled skills into a target directory
    Export {
        #[arg(long)]
        to: String,
        #[arg(long)]
        force: bool,
    },
}

/// Reads a G-code file, or ends the program: nothing may stand in for a file that is not there.
fn read_gcode(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("cannot read {path}: {e}");
        std::process::exit(2);
    })
}

fn run(cmd: Command) -> Value {
    dispatch(cmd)
}

fn show(value: &Value) {
    if let Ok(text) = serde_json::to_string_pretty(value) {
        println!("{text}");
    } else {
        println!("{value}");
    }
}

/// Pure catalog so tests exercise it without spawning processes.
#[must_use]
pub fn tools_list() -> Value {
    let mut list = json!({
        "tools": [
            {"name": "status", "description": "Bench status + capability catalog + reference rig", "inputSchema": {"type": "object", "properties": {}}},
            {"name": "printer_status", "description": "Klipper printer telemetry (mock until hardware-in-the-loop)", "inputSchema": {"type": "object", "properties": {}}},
            {"name": "cnc_status", "description": "GRBL CNC telemetry (mock until hardware-in-the-loop)", "inputSchema": {"type": "object", "properties": {}}},
            {"name": "bus_pins", "description": "Bus Pirate pin logic levels + pullups", "inputSchema": {"type": "object", "properties": {}}},
            {"name": "gcode_lint", "description": "Lint G-code: envelope + plunge + temp + feed gates. Args: gcode, profile (cnc|printer)", "inputSchema": {"type": "object", "properties": {"gcode": {"type": "string"}, "profile": {"type": "string"}}, "required": ["gcode"]}},
            {"name": "gcode_preview", "description": "Motion segments for 2D preview. Args: gcode", "inputSchema": {"type": "object", "properties": {"gcode": {"type": "string"}}, "required": ["gcode"]}},
            {"name": "gcode_check", "description": "Lint G-code for CI (same as lint, machine-readable passes_safety). Args: gcode, profile", "inputSchema": {"type": "object", "properties": {"gcode": {"type": "string"}, "profile": {"type": "string"}}, "required": ["gcode"]}},
            {"name": "gcode_estimate", "description": "Time + travel estimate. Args: gcode, profile", "inputSchema": {"type": "object", "properties": {"gcode": {"type": "string"}, "profile": {"type": "string"}}, "required": ["gcode"]}},
            {"name": "printer_live", "description": "Live Klipper telemetry via Moonraker (Demo when unreachable). Args: url (default MOONRAKER_URL or 127.0.0.1:7125)", "inputSchema": {"type": "object", "properties": {"url": {"type": "string"}}}},
            {"name": "cnc_probe", "description": "Probe GRBL with `?` over serial, read-only (Demo when missing). Args: port (default GRBL_PORT)", "inputSchema": {"type": "object", "properties": {"port": {"type": "string"}}}},
            {"name": "bus_probe", "description": "Identify Bus Pirate over serial, read-only (Demo when missing). Args: port (default BUS_PIRATE_PORT)", "inputSchema": {"type": "object", "properties": {"port": {"type": "string"}}}},
            {"name": "scope_idn", "description": "SCPI *IDN? over TCP for scopes/PSUs/DMMs (Demo when unreachable). Args: addr (default SCOPE_ADDR, ip:port)", "inputSchema": {"type": "object", "properties": {"addr": {"type": "string"}}}},
            {"name": "logic_capture", "description": "4-pin logic pattern (Demo until SUMP v3). Args: port, hz, samples", "inputSchema": {"type": "object", "properties": {"port": {"type": "string"}, "hz": {"type": "integer"}, "samples": {"type": "integer"}}}},
            {"name": "scope_usb", "description": "USB scope via USBTMC *IDN? + best-effort Rigol waveform (Demo when missing; needs WinUSB via Zadig). Args: vid, pid (decimals)", "inputSchema": {"type": "object", "properties": {"vid": {"type": "integer"}, "pid": {"type": "integer"}}}},
            {"name": "logic_usb", "description": "USB logic analyzer via sigrok-cli (DOWN receipt when absent). Args: driver, hz, samples", "inputSchema": {"type": "object", "properties": {"driver": {"type": "string"}, "hz": {"type": "integer"}, "samples": {"type": "integer"}}}},
            {"name": "instrument_sources", "description": "The seven bench instruments folded into MakerCraft", "inputSchema": {"type": "object", "properties": {}}},
            {"name": "instrument_capture", "description": "Write a labelled DEMO capture file. Does not drive hardware. Preview by default; pass confirm=true to write. Args: source, dir, confirm", "inputSchema": {"type": "object", "properties": {"source": {"type": "string"}, "dir": {"type": "string"}, "confirm": {"type": "boolean"}}, "required": ["source"]}},
            {"name": "printer_octoprint", "description": "Probe OctoPrint HTTP API (read-only, Demo when unreachable). Args: url, api_key", "inputSchema": {"type": "object", "properties": {"url": {"type": "string"}, "api_key": {"type": "string"}}}},
            {"name": "printer_prusalink", "description": "Probe PrusaLink HTTP API (read-only, Demo when unreachable). Args: url, api_key", "inputSchema": {"type": "object", "properties": {"url": {"type": "string"}, "api_key": {"type": "string"}}}},
            {"name": "printer_marlin", "description": "Probe Marlin over serial M105/M115 (read-only, Demo when missing). Args: port", "inputSchema": {"type": "object", "properties": {"port": {"type": "string"}}}},
            {"name": "dmm_scpi", "description": "Probe bench DMM via SCPI (*IDN?, MEAS:VOLT:DC?; Demo when unreachable). Args: addr", "inputSchema": {"type": "object", "properties": {"addr": {"type": "string"}}}},
            {"name": "fgen_scpi", "description": "Probe bench function generator via SCPI (*IDN?, FREQ?, VOLT?; Demo when unreachable). Args: addr", "inputSchema": {"type": "object", "properties": {"addr": {"type": "string"}}}},
            {"name": "grbl_jog", "description": "Confirm-gated GRBL relative jog ($J=G91) or G92 zero (axis=ZERO). Requires confirm=true to move.", "inputSchema": {"type": "object", "properties": {"port": {"type": "string"}, "axis": {"type": "string"}, "step_mm": {"type": "number"}, "feed_mm_min": {"type": "number"}, "confirm": {"type": "boolean"}}, "required": ["axis"]}},
            {"name": "list_ports", "description": "List locally attached serial/COM ports without opening them.", "inputSchema": {"type": "object", "properties": {}}},
            {"name": "project_inspect", "description": "Inspect a multi-discipline hardware project folder (BOM CSV, STL batch audit, DXF/SVG drawings, firmware). Args: dir, profile, material", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "profile": {"type": "string"}, "material": {"type": "string"}}, "required": ["dir"]}},
            {"name": "batch_stl_audit", "description": "Audit all STLs in a folder for manifold watertightness, volume, mass, and bed fit. Args: dir, profile, material", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "profile": {"type": "string"}, "material": {"type": "string"}}, "required": ["dir"]}},
            {"name": "dxf_inspect", "description": "Inspect an ASCII DXF 2D drawing for sheet dimensions, hole diameters, and CNC/laser bed fit. Args: path, profile", "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}, "profile": {"type": "string"}}, "required": ["path"]}},
            {"name": "makerspace_pack", "description": "Build a portable Makerspace USB-Stick Job Pack (STLs, DXFs, BOM, MAKERSPACE_CHECKLIST.md). Preview by default; pass confirm=true to write. Args: project_dir, out_dir, printer_profile, cnc_profile, material, confirm", "inputSchema": {"type": "object", "properties": {"confirm": {"type": "boolean"}, "project_dir": {"type": "string"}, "out_dir": {"type": "string"}, "printer_profile": {"type": "string"}, "cnc_profile": {"type": "string"}, "material": {"type": "string"}}, "required": ["project_dir"]}},
            {"name": "calc_feeds_speeds", "description": "CNC feeds & speeds calculator for plywood/hardwood/mdf/acrylic/aluminum. Args: material, tool_dia_mm, flutes, rpm", "inputSchema": {"type": "object", "properties": {"material": {"type": "string"}, "tool_dia_mm": {"type": "number"}, "flutes": {"type": "integer"}, "rpm": {"type": "number"}}}},
            {"name": "calc_hall_magnet", "description": "Axial magnetic field B(z) in mT for a cylindrical disc magnet + DRV5023AJ Hall switch verdict. Args: diameter_mm, thickness_mm, br_mt, gap_mm", "inputSchema": {"type": "object", "properties": {"diameter_mm": {"type": "number"}, "thickness_mm": {"type": "number"}, "br_mt": {"type": "number"}, "gap_mm": {"type": "number"}}}},
            {"name": "calc_screw_drills", "description": "ISO metric M2-M8 tap/clearance drill table and wood screw pilot holes.", "inputSchema": {"type": "object", "properties": {}}},
            {"name": "serial_exchange", "description": "Bounded USB-UART serial console exchange (optional send_line + read). Reading needs no confirm; a send_line is only sent with confirm=true, since it can move a machine. Args: port, baud, send_line, read_ms, confirm", "inputSchema": {"type": "object", "properties": {"confirm": {"type": "boolean"}, "port": {"type": "string"}, "baud": {"type": "integer"}, "send_line": {"type": "string"}, "read_ms": {"type": "integer"}}}},
            {"name": "mcu_probe", "description": "Probe installed MCU flashers (probe-rs, elf2uf2-rs, picotool, esptool) and mounted RPI-RP2 UF2 bootloader drives.", "inputSchema": {"type": "object", "properties": {}}},
            {"name": "mcu_flash_uf2", "description": "Confirm-gated RP2040/RP2350 UF2 flasher (requires INFO_UF2.TXT on target drive and confirm=true). Args: uf2_path, drive, confirm", "inputSchema": {"type": "object", "properties": {"uf2_path": {"type": "string"}, "drive": {"type": "string"}, "confirm": {"type": "boolean"}}, "required": ["uf2_path"]}},
            {"name": "printer_upload_gcode", "description": "Safety-linted, confirm-gated G-code upload to Moonraker, OctoPrint, or PrusaLink. Args: firmware, url, api_key, filename, gcode, profile (the printer it is checked for, such as mk4s; default Ender-3 class), start_print, confirm", "inputSchema": {"type": "object", "properties": {"firmware": {"type": "string"}, "url": {"type": "string"}, "api_key": {"type": "string"}, "filename": {"type": "string"}, "gcode": {"type": "string"}, "profile": {"type": "string"}, "start_print": {"type": "boolean"}, "confirm": {"type": "boolean"}}, "required": ["gcode"]}},
            {"name": "grbl_stream_gcode", "description": "Safety-linted, confirm-gated line-by-line GRBL G-code streamer (aborts on error:/ALARM:). Args: port, gcode, confirm", "inputSchema": {"type": "object", "properties": {"port": {"type": "string"}, "gcode": {"type": "string"}, "confirm": {"type": "boolean"}}, "required": ["gcode"]}},
            {"name": "makercraft_skill_read", "description": "List bundled MakerCraft skills or read a specific skill by name. Args: name (optional)", "inputSchema": {"type": "object", "properties": {"name": {"type": "string"}}}},
            {"name": "packs_list", "description": "List the data packs in effect (city, machine, material, build, recipe, skill, howto, cookbook, reference, workflow, skin): built in, then the user's pack folder, then dir if given. Shows review state, overridden packs, packs that failed to load and unmet requirements. Args: dir (optional)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}}}},
            {"name": "pack_read", "description": "Read one file of one data pack as text. The file path is relative to the pack and cannot leave it. Args: kind, id, file, dir (optional)", "inputSchema": {"type": "object", "properties": {"kind": {"type": "string"}, "id": {"type": "string"}, "file": {"type": "string"}, "dir": {"type": "string"}}, "required": ["kind", "id", "file"]}},
            {"name": "build_show", "description": "Show one build pack: status (design, first-article, built), assemblies with their parts (name, qty, process, source file, material), totals per process, and problems such as a missing source file or a status that no journal record backs. With no id the build is chosen when exactly one is loaded; otherwise the ids are listed. Args: dir (folder holding build packs, optional), id (optional)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "id": {"type": "string"}}}},
        {"name": "build_gates", "description": "Gate state of one build, per assembly. Gates, in the order they must pass: geometry_ready, printable, sliced, toolpath_safe, fabricated, fits, bring_up; an assembly has only the gates its parts call for. Each gate is unrun, pass, fail, inconclusive or stale (a file it looked at changed, or an earlier gate was run again). Read only. Args: dir (optional), id (optional)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "id": {"type": "string"}}}},
        {"name": "gate_run", "description": "Run one gate of one assembly and append the record to the build's journal/gates.jsonl. You cannot supply a result: the check runs and its finding is recorded, pass or fail. Refused, with nothing written, when an earlier gate is not passing, when the assembly has no such gate, or when no check exists for it yet (all but fabricated have one). Args: assembly, gate, dir (optional), id (optional), profile (optional machine profile for printable, sliced and toolpath_safe)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "id": {"type": "string"}, "assembly": {"type": "string"}, "gate": {"type": "string"}, "profile": {"type": "string"}}, "required": ["assembly", "gate"]}},
        {"name": "geometry_sources", "description": "Discover parametric geometry source scripts (cad/*.py, SolidCraft *.sc/*.solidcraft, *.cadcraft, *.stencilcraft) in a project folder, probe installed CAD/generator CLIs (uv, solidcraft-cli, cadcraft-cli, stencilcraft-cli), and report source-newer-than-output staleness. Read only. Args: dir", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}}, "required": ["dir"]}},
        {"name": "geometry_regenerate", "description": "Plan (dry-run by default) or execute (confirm=true) geometry regeneration from a parametric source script (Python generator via uv, SolidCraft, CADCraft, or StencilCraft). A .stencilcraft source writes a DXF, or a Graphtec CE7000-130 plotter file when out_dir names a .plt file; files with kerf switched on are refused and nothing is sent to a machine. Refuses paths escaping dir. Args: dir, script, params (optional key->value object), out_dir (optional), confirm (optional bool, default false)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "script": {"type": "string"}, "params": {"type": "object", "additionalProperties": {"type": "string"}}, "out_dir": {"type": "string"}, "confirm": {"type": "boolean"}}, "required": ["dir", "script"]}},
        {"name": "slicer_probe", "description": "Probe installed PrusaSlicer and OrcaSlicer CLIs on PATH and standard install locations. Read only.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "slicer_pack", "description": "Pack all STL parts in a hardware project folder onto 2D build plates for a target printer profile (allowing 90 deg XY rotation). Read only. Args: dir, profile (optional)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "profile": {"type": "string"}}, "required": ["dir"]}},
        {"name": "slicer_slice", "description": "Plan (dry-run by default) or execute (confirm=true) slicing one STL with the PrusaSlicer CLI, parse print time/filament, and safety-lint the output G-code. Args: dir, stl, out_gcode, profile (optional), layer_height_mm (optional), infill_pct (optional), confirm (optional bool)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "stl": {"type": "string"}, "out_gcode": {"type": "string"}, "profile": {"type": "string"}, "layer_height_mm": {"type": "number"}, "infill_pct": {"type": "integer"}, "confirm": {"type": "boolean"}}, "required": ["dir", "stl", "out_gcode"]}},
        {"name": "metrology_record", "description": "Append a measured-vs-nominal first-article metrology record to journal/metrology.jsonl (backs the one-before-many batch rule and hole-shrink hints). Args: dir, assembly, part, kind (hole_diameter|shaft_diameter|outer_dimension|slot_width|fit_check), nominal_mm, measured_mm, tolerance_mm (optional), printer (optional), material (optional), fits (optional bool), note (optional)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "assembly": {"type": "string"}, "part": {"type": "string"}, "printer": {"type": "string"}, "material": {"type": "string"}, "kind": {"type": "string"}, "nominal_mm": {"type": "number"}, "measured_mm": {"type": "number"}, "tolerance_mm": {"type": "number"}, "fits": {"type": "boolean"}, "note": {"type": "string"}}, "required": ["dir", "assembly", "part", "kind", "nominal_mm", "measured_mm"]}},
        {"name": "metrology_report", "description": "Read recorded first-article measurements from journal/metrology.jsonl and compute per-printer/material XY hole-shrink compensation hints. Read only. Args: dir", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}}, "required": ["dir"]}},
        {"name": "device_bench_probe", "description": "Probe embedded firmware/flash toolchain (cargo, rustup, elf2uf2-rs, picotool, probe-rs) on PATH. Read only.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "firmware_build", "description": "Plan (dry-run by default) or execute (confirm=true) Cargo release firmware build inside a project folder. Refuses paths escaping dir. Args: dir, firmware_dir (optional, default firmware), confirm (optional bool)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "firmware_dir": {"type": "string"}, "confirm": {"type": "boolean"}}, "required": ["dir"]}},
        {"name": "midi_verify", "description": "Verify captured MIDI Note-On events against a contiguous note-map plan (e.g. OrganCraft 30-key pedalboard ch 4, notes 36..=65) and append a bring_up journal record when dir and assembly are supplied. Args: channel, start_note, count, events ([{channel, note, velocity}]), dir (optional), assembly (optional)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "assembly": {"type": "string"}, "channel": {"type": "integer"}, "start_note": {"type": "integer"}, "count": {"type": "integer"}, "events": {"type": "array", "items": {"type": "object", "properties": {"channel": {"type": "integer"}, "note": {"type": "integer"}, "velocity": {"type": "integer"}}}}}, "required": ["channel", "start_note", "count", "events"]}},
        {"name": "build_book", "description": "Generate a Markdown Build Book from a build pack's manifest, live gate report, 3D print plate plan, metrology hints, and bring-up records. Dry-run preview by default; pass confirm=true to write BUILD_BOOK.md inside the build folder. Args: dir (optional), id (optional), profile (optional), out_rel (optional), confirm (optional bool)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "id": {"type": "string"}, "profile": {"type": "string"}, "out_rel": {"type": "string"}, "confirm": {"type": "boolean"}}}},
        {"name": "build_plan", "description": "Capability & makerspace visit planner on city packs (E9): routes every part of a build across Home Bench, local makerspaces from any loaded city pack, or Supplier/Buy, listing required briefings and USB files. Read only. Args: dir (optional), id (optional), city (optional pack id; default is the home city, and without one no makerspace is considered), gear_tier (optional: apartment|home_den|makerspace_commuter|full_lab)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "id": {"type": "string"}, "city": {"type": "string"}, "gear_tier": {"type": "string"}}}},
        {"name": "build_kanban", "description": "Derive a gate-locked Kanban board (backlog, in_progress, blocked_or_stale, done) from a build pack's assemblies and live gate states. A card cannot sit in done while any gate is stale or failing. Read only. Args: dir (optional), id (optional)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "id": {"type": "string"}}}},
        {"name": "laser_material_check", "description": "Check a material against the CO2 laser safety allow/deny list (refuses PVC, vinyl, ABS, polycarbonate, FR4, PTFE, foam; returns typical kerf for allowed materials). Read only. Args: material", "inputSchema": {"type": "object", "properties": {"material": {"type": "string"}}, "required": ["material"]}},
        {"name": "laser_preflight", "description": "Run CO2 laser preflight on a DXF, SVG or PDF file (material allow/deny check, bed fit, unconverted SVG <text> detection, Trotec RGB color-mapping check) and emit a one-page Markdown makerspace job card when safe. Read only. Args: file, material, thickness_mm (optional, default 3.0), profile (optional, default happylab_laser)", "inputSchema": {"type": "object", "properties": {"file": {"type": "string"}, "material": {"type": "string"}, "thickness_mm": {"type": "number"}, "profile": {"type": "string"}}, "required": ["file", "material"]}},
        {"name": "workflows_list", "description": "List named, inspectable agentic workflows (geometry_to_checked_plates, fit_test_first_article, prepare_makerspace_day, board_bring_up) with step and confirm-checkpoint counts. Read only.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "workflow_plan", "description": "Return a dry-run execution plan for one agentic workflow, naming every tool step, stop condition, and non-bypassable confirm checkpoint. Read only. Args: id, dir (optional)", "inputSchema": {"type": "object", "properties": {"id": {"type": "string"}, "dir": {"type": "string"}}, "required": ["id"]}},
        {"name": "onboarding_probe", "description": "Run a comprehensive read-only first-run environment probe: CAD CLIs (uv, solidcraft-cli, cadcraft-cli, stencilcraft-cli), slicers (PrusaSlicer, OrcaSlicer), embedded toolchain (cargo, elf2uf2-rs, picotool, probe-rs), sigrok-cli, serial ports, loaded city packs, and redacted LLM config status.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "gcode_layers", "description": "Compute per-layer G-code statistics: Z height, segment count, extrusion vs travel mm, filament extruded mm, and estimated duration per layer. Read only. Args: gcode", "inputSchema": {"type": "object", "properties": {"gcode": {"type": "string"}}, "required": ["gcode"]}},
        {"name": "gcode_diff", "description": "Structurally diff two G-code programs: layer count deltas, extrusion/travel/filament/time deltas, and first 20 differing motion lines. Read only. Args: gcode_a, gcode_b", "inputSchema": {"type": "object", "properties": {"gcode_a": {"type": "string"}, "gcode_b": {"type": "string"}}, "required": ["gcode_a", "gcode_b"]}},
        {"name": "cam_drill_dxf", "description": "2.5D CAM DXF peck-drilling generator (E5): extracts CIRCLE holes, orders by nearest-neighbor TSP, generates GRBL 1.1h peck-drilling G-code, and immediately verifies with gcode_lint. Dry-run by default; pass out_gcode + confirm=true to write. Args: file, profile (optional, default happylab_cnc), depth_mm (optional), peck_mm (optional), safe_z_mm (optional), plunge_feed_mm_min (optional), spindle_rpm (optional), out_gcode (optional), confirm (optional bool)", "inputSchema": {"type": "object", "properties": {"file": {"type": "string"}, "profile": {"type": "string"}, "depth_mm": {"type": "number"}, "peck_mm": {"type": "number"}, "safe_z_mm": {"type": "number"}, "plunge_feed_mm_min": {"type": "number"}, "spindle_rpm": {"type": "integer"}, "out_gcode": {"type": "string"}, "confirm": {"type": "boolean"}}, "required": ["file"]}},
        {"name": "job_queue_add", "description": "Add a fabrication job to the SQLite job queue (journal/jobs.sqlite). Args: title, machine (optional), file_path (optional), dir (optional)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "machine": {"type": "string"}, "title": {"type": "string"}, "file_path": {"type": "string"}}, "required": ["title"]}},
        {"name": "job_queue_list", "description": "List fabrication jobs from the SQLite job queue (journal/jobs.sqlite). Read only. Args: dir (optional), state (optional: queued|running|paused|done|failed|cancelled)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "state": {"type": "string"}}}},
        {"name": "job_queue_update", "description": "Update a fabrication job's state and outcome note in SQLite. Transitioning to paused or cancelled requires confirm=true. Args: job_id, state, note (optional), dir (optional), confirm (optional bool)", "inputSchema": {"type": "object", "properties": {"dir": {"type": "string"}, "job_id": {"type": "integer"}, "state": {"type": "string"}, "note": {"type": "string"}, "confirm": {"type": "boolean"}}, "required": ["job_id", "state"]}},
        {"name": "bench_measure_waveform", "description": "Measure Vmin, Vmax, Vpp, Vmean, Vrms, frequency (Hz), duty cycle (%), and 10-90% rise time (ns) on an analog waveform capture. Read only. Args: samples (array of numbers), sample_rate_hz", "inputSchema": {"type": "object", "properties": {"samples": {"type": "array", "items": {"type": "number"}}, "sample_rate_hz": {"type": "number"}}, "required": ["samples", "sample_rate_hz"]}},
        {"name": "bench_decode_uart", "description": "Decode 8N1 idle-high UART bytes and ASCII text from digital logic samples (0/1). Read only. Args: samples (array of 0/1), sample_rate_hz, baud", "inputSchema": {"type": "object", "properties": {"samples": {"type": "array", "items": {"type": "integer"}}, "sample_rate_hz": {"type": "number"}, "baud": {"type": "integer"}}, "required": ["samples", "sample_rate_hz", "baud"]}},
        {"name": "bench_decode_spi", "description": "Decode SPI Mode 0 (CPOL=0, CPHA=0, MSB-first) bytes from SCK, MOSI, and optional active-low CS logic captures. Read only. Args: sck, mosi, cs (optional)", "inputSchema": {"type": "object", "properties": {"sck": {"type": "array", "items": {"type": "integer"}}, "mosi": {"type": "array", "items": {"type": "integer"}}, "cs": {"type": "array", "items": {"type": "integer"}}}, "required": ["sck", "mosi"]}},
        {"name": "bench_export_vcd", "description": "Export multi-channel digital logic captures to IEEE 1364 VCD (Value Change Dump) for PulseView / GTKWave. Read only. Args: channels (object mapping channel_name -> [0/1]), sample_rate_hz", "inputSchema": {"type": "object", "properties": {"channels": {"type": "object", "additionalProperties": {"type": "array", "items": {"type": "integer"}}}, "sample_rate_hz": {"type": "number"}}, "required": ["channels", "sample_rate_hz"]}},
            mcp_app::tool_spec()
        ]
    });
    // Buildout tools go before the app tool, which stays last.
    if let Some(tools) = list.get_mut("tools").and_then(Value::as_array_mut) {
        let at = tools.len().saturating_sub(1);
        for (i, spec) in tools_ext::specs().into_iter().enumerate() {
            tools.insert(at + i, spec);
        }
    }
    list
}

fn arg_str(args: &Value, key: &str) -> String {
    args.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn arg_u32(args: &Value, key: &str, fallback: u32) -> u32 {
    args.get(key)
        .and_then(|v| v.as_u64())
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(fallback)
}

fn arg_usize(args: &Value, key: &str, fallback: usize) -> usize {
    args.get(key)
        .and_then(|v| v.as_u64())
        .and_then(|v| usize::try_from(v).ok())
        .unwrap_or(fallback)
}

fn arg_u16(args: &Value, key: &str, fallback: u16) -> u16 {
    args.get(key)
        .and_then(|v| v.as_u64())
        .and_then(|v| u16::try_from(v).ok())
        .unwrap_or(fallback)
}

fn arg_f64(args: &Value, key: &str, fallback: f64) -> f64 {
    args.get(key).and_then(|v| v.as_f64()).unwrap_or(fallback)
}

fn arg_bool(args: &Value, key: &str, fallback: bool) -> bool {
    args.get(key).and_then(|v| v.as_bool()).unwrap_or(fallback)
}

#[cfg(test)]
fn content_text(result: &Value) -> String {
    result
        .get("content")
        .and_then(|c| c.as_array())
        .and_then(|a| a.first())
        .and_then(|o| o.get("text"))
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string()
}

/// Pure raw tool dispatch returning the underlying JSON value without the MCP content wrapper.
#[must_use]
pub(crate) fn call_tool_value(name: &str, args: &Value) -> Value {
    if let Some(preview) = mcp_guard::needs_confirm(name, args) {
        return preview;
    }
    let profile = {
        let p = arg_str(args, "profile");
        if p.is_empty() {
            "cnc".to_string()
        } else {
            p
        }
    };
    match name {
        "status" => run(Command::Status),
        "printer_status" | "printer.status" => run(Command::PrinterStatus),
        "cnc_status" | "cnc.status" => run(Command::CncStatus),
        "bus_pins" | "bus.pins" => run(Command::BusPins),
        "gcode_lint" | "gcode.lint" => run(Command::GcodeLint {
            gcode: arg_str(args, "gcode"),
            profile,
        }),
        "gcode_preview" | "gcode.preview" => run(Command::GcodePreview {
            gcode: arg_str(args, "gcode"),
        }),
        "gcode_check" | "gcode.check" => run(Command::GcodeCheck {
            gcode: arg_str(args, "gcode"),
            profile,
        }),
        "gcode_estimate" | "gcode.estimate" => run(Command::GcodeEstimate {
            gcode: arg_str(args, "gcode"),
            profile,
        }),
        "printer_live" | "printer.live" => run(Command::PrinterLive {
            url: arg_str(args, "url"),
        }),
        "cnc_probe" | "cnc.probe" => run(Command::CncProbe {
            port: arg_str(args, "port"),
        }),
        "bus_probe" | "bus.probe" => run(Command::BusProbe {
            port: arg_str(args, "port"),
        }),
        "scope_idn" | "scope.idn" => run(Command::ScopeIdn {
            addr: arg_str(args, "addr"),
        }),
        "logic_capture" | "logic.capture" => run(Command::LogicCapture {
            port: arg_str(args, "port"),
            hz: arg_u32(args, "hz", 1000),
            samples: arg_usize(args, "samples", 32),
        }),
        "scope_usb" | "scope.usb" => run(Command::ScopeUsb {
            vid: arg_u16(args, "vid", 0),
            pid: arg_u16(args, "pid", 0),
        }),
        "instrument_sources" | "instrument.sources" => run(Command::InstrumentSources),
        "instrument_capture" | "instrument.capture" => run(Command::InstrumentCapture {
            source: arg_str(args, "source"),
            dir: arg_str(args, "dir"),
        }),
        "logic_usb" | "logic.usb" => run(Command::LogicUsb {
            driver: arg_str(args, "driver"),
            hz: arg_u32(args, "hz", 1000),
            samples: arg_usize(args, "samples", 32),
            // The program to start is chosen by the person (SIGROK_CLI), never by a client.
            cli: String::new(),
        }),
        "printer_octoprint" | "printer.octoprint" => run(Command::PrinterOctoprint {
            url: arg_str(args, "url"),
            api_key: arg_str(args, "api_key"),
        }),
        "printer_prusalink" | "printer.prusalink" => run(Command::PrinterPrusalink {
            url: arg_str(args, "url"),
            api_key: arg_str(args, "api_key"),
        }),
        "printer_marlin" | "printer.marlin" => run(Command::PrinterMarlin {
            port: arg_str(args, "port"),
        }),
        "dmm_scpi" | "dmm.scpi" => run(Command::DmmScpi {
            addr: arg_str(args, "addr"),
        }),
        "fgen_scpi" | "fgen.scpi" => run(Command::FgenScpi {
            addr: arg_str(args, "addr"),
        }),
        "grbl_jog" | "grbl.jog" => run(Command::GrblJog {
            port: arg_str(args, "port"),
            axis: arg_str(args, "axis"),
            step_mm: arg_f64(args, "step_mm", 1.0),
            feed_mm_min: arg_f64(args, "feed_mm_min", 600.0),
            confirm: arg_bool(args, "confirm", false),
        }),
        "list_ports" | "ports.list" => run(Command::ListPorts),
        "dxf_inspect" | "dxf.inspect" => run(Command::DxfInspect {
            path: arg_str(args, "path"),
            profile: {
                let p = arg_str(args, "profile");
                if p.is_empty() {
                    "happylab-cnc".to_string()
                } else {
                    p
                }
            },
        }),
        "makerspace_pack" | "makerspace.pack" => run(Command::MakerspacePack {
            project_dir: arg_str(args, "project_dir"),
            out_dir: arg_str(args, "out_dir"),
            printer_profile: {
                let p = arg_str(args, "printer_profile");
                if p.is_empty() {
                    "printer".to_string()
                } else {
                    p
                }
            },
            cnc_profile: {
                let p = arg_str(args, "cnc_profile");
                if p.is_empty() {
                    "happylab-cnc".to_string()
                } else {
                    p
                }
            },
            material: {
                let m = arg_str(args, "material");
                if m.is_empty() {
                    "petg".to_string()
                } else {
                    m
                }
            },
        }),
        "calc_feeds_speeds" | "calc.feeds_speeds" => run(Command::CalcFeedsSpeeds {
            material: arg_str(args, "material"),
            tool_dia_mm: arg_f64(args, "tool_dia_mm", 6.0),
            flutes: arg_u32(args, "flutes", 2),
            rpm: arg_f64(args, "rpm", 18000.0),
        }),
        "calc_hall_magnet" | "calc.hall_magnet" => run(Command::CalcHallMagnet {
            diameter_mm: arg_f64(args, "diameter_mm", 4.0),
            thickness_mm: arg_f64(args, "thickness_mm", 2.0),
            br_mt: arg_f64(args, "br_mt", 1300.0),
            gap_mm: arg_f64(args, "gap_mm", 17.2),
        }),
        "calc_screw_drills" | "calc.screw_drills" => run(Command::CalcScrewDrills),
        "serial_exchange" | "serial.exchange" => run(Command::SerialExchange {
            port: arg_str(args, "port"),
            baud: arg_u32(args, "baud", 115_200),
            send_line: arg_str(args, "send_line"),
            read_ms: u64::from(arg_u32(args, "read_ms", 300)),
        }),
        "mcu_probe" | "mcu.probe" => run(Command::McuProbe),
        "mcu_flash_uf2" | "mcu.flash_uf2" => run(Command::McuFlashUf2 {
            uf2_path: arg_str(args, "uf2_path"),
            drive: arg_str(args, "drive"),
            confirm: arg_bool(args, "confirm", false),
        }),
        "printer_upload_gcode" | "printer.upload_gcode" => run(Command::PrinterUploadGcode {
            firmware: {
                let f = arg_str(args, "firmware");
                if f.is_empty() {
                    "moonraker".to_string()
                } else {
                    f
                }
            },
            url: arg_str(args, "url"),
            api_key: arg_str(args, "api_key"),
            filename: arg_str(args, "filename"),
            gcode: arg_str(args, "gcode"),
            profile: arg_str(args, "profile"),
            start_print: arg_bool(args, "start_print", false),
            confirm: arg_bool(args, "confirm", false),
        }),
        "grbl_stream_gcode" | "grbl.stream_gcode" => run(Command::GrblStreamGcode {
            port: arg_str(args, "port"),
            gcode: arg_str(args, "gcode"),
            confirm: arg_bool(args, "confirm", false),
        }),
        "project_inspect" | "project.inspect" => run(Command::ProjectInspect {
            dir: arg_str(args, "dir"),
            profile: {
                let p = arg_str(args, "profile");
                if p.is_empty() {
                    "printer".to_string()
                } else {
                    p
                }
            },
            material: {
                let m = arg_str(args, "material");
                if m.is_empty() {
                    "petg".to_string()
                } else {
                    m
                }
            },
        }),
        "batch_stl_audit" | "stl.batch_audit" => run(Command::BatchStlAudit {
            dir: arg_str(args, "dir"),
            profile: {
                let p = arg_str(args, "profile");
                if p.is_empty() {
                    "printer".to_string()
                } else {
                    p
                }
            },
            material: {
                let m = arg_str(args, "material");
                if m.is_empty() {
                    "petg".to_string()
                } else {
                    m
                }
            },
        }),
        "packs_list" | "packs.list" => run(Command::PacksList {
            dir: arg_str(args, "dir"),
        }),
        "pack_read" | "pack.read" => run(Command::PackRead {
            kind: arg_str(args, "kind"),
            id: arg_str(args, "id"),
            file: arg_str(args, "file"),
            dir: arg_str(args, "dir"),
        }),
        "build_show" | "build.show" => run(Command::BuildShow {
            dir: arg_str(args, "dir"),
            id: arg_str(args, "id"),
        }),
        "build_gates" | "build.gates" => run(Command::BuildGates {
            dir: arg_str(args, "dir"),
            id: arg_str(args, "id"),
        }),
        "gate_run" | "gate.run" => run(Command::GateRun {
            dir: arg_str(args, "dir"),
            id: arg_str(args, "id"),
            assembly: arg_str(args, "assembly"),
            gate: arg_str(args, "gate"),
            profile: arg_str(args, "profile"),
        }),
        "geometry_sources" | "geometry.sources" => run(Command::GeometrySources {
            dir: arg_str(args, "dir"),
        }),
        "geometry_regenerate" | "geometry.regenerate" => {
            let mut params = std::collections::BTreeMap::new();
            if let Some(obj) = args.get("params").and_then(|v| v.as_object()) {
                for (k, v) in obj {
                    let val = v
                        .as_str()
                        .map(str::to_string)
                        .unwrap_or_else(|| v.to_string());
                    params.insert(k.clone(), val);
                }
            }
            run(Command::GeometryRegenerate {
                dir: arg_str(args, "dir"),
                script: arg_str(args, "script"),
                params,
                out_dir: arg_str(args, "out_dir"),
                confirm: args
                    .get("confirm")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
            })
        }
        "slicer_probe" | "slicer.probe" => run(Command::SlicerProbe),
        "slicer_pack" | "slicer.pack" => run(Command::SlicerPack {
            dir: arg_str(args, "dir"),
            profile: arg_str(args, "profile"),
        }),
        "slicer_slice" | "slicer.slice" => run(Command::SlicerSlice {
            dir: arg_str(args, "dir"),
            stl: arg_str(args, "stl"),
            out_gcode: arg_str(args, "out_gcode"),
            profile: arg_str(args, "profile"),
            layer_height_mm: args
                .get("layer_height_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.2),
            infill_pct: args
                .get("infill_pct")
                .and_then(|v| v.as_u64())
                .and_then(|n| u8::try_from(n).ok())
                .unwrap_or(20),
            confirm: args
                .get("confirm")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        }),
        "metrology_record" | "metrology.record" => run(Command::MetrologyRecord {
            dir: arg_str(args, "dir"),
            assembly: arg_str(args, "assembly"),
            part: arg_str(args, "part"),
            printer: arg_str(args, "printer"),
            material: arg_str(args, "material"),
            kind: arg_str(args, "kind"),
            nominal_mm: args
                .get("nominal_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0),
            measured_mm: args
                .get("measured_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0),
            tolerance_mm: args
                .get("tolerance_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.15),
            fits: args.get("fits").and_then(|v| v.as_bool()),
            note: arg_str(args, "note"),
        }),
        "metrology_report" | "metrology.report" => run(Command::MetrologyReport {
            dir: arg_str(args, "dir"),
        }),
        "device_bench_probe" | "device_bench.probe" => run(Command::DeviceBenchProbe),
        "firmware_build" | "firmware.build" => run(Command::FirmwareBuild {
            dir: arg_str(args, "dir"),
            firmware_dir: arg_str(args, "firmware_dir"),
            confirm: args
                .get("confirm")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        }),
        "midi_verify" | "midi.verify" => {
            let events: Vec<makercraft_core::device_bench::MidiEvent> = args
                .get("events")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            run(Command::MidiVerify {
                dir: arg_str(args, "dir"),
                assembly: arg_str(args, "assembly"),
                channel: args
                    .get("channel")
                    .and_then(|v| v.as_u64())
                    .and_then(|n| u8::try_from(n).ok())
                    .unwrap_or(4),
                start_note: args
                    .get("start_note")
                    .and_then(|v| v.as_u64())
                    .and_then(|n| u8::try_from(n).ok())
                    .unwrap_or(36),
                count: args
                    .get("count")
                    .and_then(|v| v.as_u64())
                    .and_then(|n| u8::try_from(n).ok())
                    .unwrap_or(30),
                events,
            })
        }
        "build_book" | "build.book" => run(Command::BuildBook {
            dir: arg_str(args, "dir"),
            id: arg_str(args, "id"),
            profile: arg_str(args, "profile"),
            out_rel: arg_str(args, "out_rel"),
            confirm: args
                .get("confirm")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        }),
        "build_plan" | "build.plan" => run(Command::BuildPlan {
            dir: arg_str(args, "dir"),
            id: arg_str(args, "id"),
            city: arg_str(args, "city"),
            gear_tier: arg_str(args, "gear_tier"),
        }),
        "build_kanban" | "build.kanban" => run(Command::BuildKanban {
            dir: arg_str(args, "dir"),
            id: arg_str(args, "id"),
        }),
        "laser_material_check" | "laser.material_check" => run(Command::LaserMaterialCheck {
            material: arg_str(args, "material"),
        }),
        "laser_preflight" | "laser.preflight" => run(Command::LaserPreflight {
            file: arg_str(args, "file"),
            material: arg_str(args, "material"),
            thickness_mm: args
                .get("thickness_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(3.0),
            profile: arg_str(args, "profile"),
        }),
        "workflows_list" | "workflows.list" => run(Command::WorkflowsList),
        "workflow_plan" | "workflow.plan" => run(Command::WorkflowPlan {
            id: arg_str(args, "id"),
            dir: arg_str(args, "dir"),
        }),
        "onboarding_probe" | "onboarding.probe" => run(Command::OnboardingProbe),
        "gcode_layers" | "gcode.layers" => run(Command::GcodeLayers {
            gcode: arg_str(args, "gcode"),
        }),
        "gcode_diff" | "gcode.diff" => run(Command::GcodeDiff {
            gcode_a: arg_str(args, "gcode_a"),
            gcode_b: arg_str(args, "gcode_b"),
        }),
        "cam_drill_dxf" | "cam.drill_dxf" => run(Command::CamDrillDxf {
            file: arg_str(args, "file"),
            profile: arg_str(args, "profile"),
            depth_mm: args.get("depth_mm").and_then(|v| v.as_f64()).unwrap_or(6.0),
            peck_mm: args.get("peck_mm").and_then(|v| v.as_f64()).unwrap_or(2.0),
            safe_z_mm: args
                .get("safe_z_mm")
                .and_then(|v| v.as_f64())
                .unwrap_or(10.0),
            plunge_feed_mm_min: args
                .get("plunge_feed_mm_min")
                .and_then(|v| v.as_f64())
                .unwrap_or(200.0),
            spindle_rpm: args
                .get("spindle_rpm")
                .and_then(|v| v.as_u64())
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(12000),
            out_gcode: arg_str(args, "out_gcode"),
            confirm: args
                .get("confirm")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        }),
        "job_queue_add" | "job_queue.add" => run(Command::JobQueueAdd {
            dir: arg_str(args, "dir"),
            machine: arg_str(args, "machine"),
            title: arg_str(args, "title"),
            file_path: arg_str(args, "file_path"),
        }),
        "job_queue_list" | "job_queue.list" => run(Command::JobQueueList {
            dir: arg_str(args, "dir"),
            state: arg_str(args, "state"),
        }),
        "job_queue_update" | "job_queue.update" => run(Command::JobQueueUpdate {
            dir: arg_str(args, "dir"),
            job_id: args.get("job_id").and_then(|v| v.as_i64()).unwrap_or(0),
            state: arg_str(args, "state"),
            note: arg_str(args, "note"),
            confirm: args
                .get("confirm")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        }),
        "bench_measure_waveform" | "bench.measure_waveform" => {
            let samples: Vec<f64> = args
                .get("samples")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let sample_rate_hz = args
                .get("sample_rate_hz")
                .and_then(|v| v.as_f64())
                .unwrap_or(100_000.0);
            run(Command::BenchMeasureWaveform {
                samples,
                sample_rate_hz,
            })
        }
        "bench_decode_uart" | "bench.decode_uart" => {
            let samples: Vec<u8> = args
                .get("samples")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let sample_rate_hz = args
                .get("sample_rate_hz")
                .and_then(|v| v.as_f64())
                .unwrap_or(1_000_000.0);
            let baud = args
                .get("baud")
                .and_then(|v| v.as_u64())
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(115_200);
            run(Command::BenchDecodeUart {
                samples,
                sample_rate_hz,
                baud,
            })
        }
        "bench_decode_spi" | "bench.decode_spi" => {
            let sck: Vec<u8> = args
                .get("sck")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let mosi: Vec<u8> = args
                .get("mosi")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default();
            let cs: Option<Vec<u8>> = args
                .get("cs")
                .and_then(|v| serde_json::from_value(v.clone()).ok());
            run(Command::BenchDecodeSpi { sck, mosi, cs })
        }
        "bench_export_vcd" | "bench.export_vcd" => {
            let mut channels = Vec::new();
            if let Some(obj) = args.get("channels").and_then(|v| v.as_object()) {
                for (name, val) in obj {
                    let bits: Vec<u8> = serde_json::from_value(val.clone()).unwrap_or_default();
                    channels.push((name.clone(), bits));
                }
            }
            let sample_rate_hz = args
                .get("sample_rate_hz")
                .and_then(|v| v.as_f64())
                .unwrap_or(1_000_000.0);
            run(Command::BenchExportVcd {
                channels,
                sample_rate_hz,
            })
        }
        "makercraft_skill_read" | "makercraft.skill_read" => {
            let skill_name = arg_str(args, "name");
            if skill_name.is_empty() {
                let items: Vec<Value> = makercraft_core::skills::skills_list()
                    .iter()
                    .map(|s| {
                        json!({
                            "name": s.name,
                            "description": s.description,
                            "uri": format!("skill://{}/SKILL.md", s.name),
                        })
                    })
                    .collect();
                json!({"skills": items})
            } else if let Some(s) = makercraft_core::skills::skill_by_name(&skill_name) {
                json!({
                    "name": s.name,
                    "description": s.description,
                    "uri": format!("skill://{}/SKILL.md", s.name),
                    "content": s.skill_md,
                })
            } else {
                json!({"error": format!("unknown skill: {skill_name}")})
            }
        }
        other => tools_ext::call(other, args)
            .unwrap_or_else(|| json!({"error": format!("unknown tool: {other}")})),
    }
}

/// Pure call so tests exercise it without pipes. Accepts `gcode.lint`
/// and `gcode_lint` spellings (strict hosts reject `.` in tool names).
#[must_use]
pub fn call_tool(name: &str, args: &Value) -> Value {
    let value = call_tool_value(name, args);
    let text = serde_json::to_string_pretty(&value)
        .unwrap_or_else(|e| format!("{{\"error\":\"encode: {e}\"}}"));
    json!({"content": [{"type": "text", "text": text}]})
}

fn build_mcp_config(cli: &Cli) -> Result<mcp_host::McpRunConfig, String> {
    let param_check = ParamCheck::parse(&cli.param_check)?;
    Ok(mcp_host::McpRunConfig {
        compact: cli.compact,
        all_tools: cli.all_tools,
        structured: cli.structured,
        param_check,
        allow_paths: cli.allow_paths.clone(),
        require_allow_path: cli.require_allow_path,
        http_bind: cli.http.clone(),
        http_info_file: cli.http_info_file.clone(),
        http_token_file: cli.http_token_file.clone(),
    })
}

/// The start options a client is registered with: the same ones `mcp setup` was given, so a
/// folder lock is not lost on the way.
fn client_args(cli: &Cli) -> Result<Vec<String>, String> {
    ParamCheck::parse(&cli.param_check)?;
    let mut args = vec!["mcp".to_string()];
    for (on, flag) in [
        (cli.compact, "--compact"),
        (cli.all_tools, "--all-tools"),
        (cli.structured, "--structured"),
        (cli.require_allow_path, "--require-allow-path"),
    ] {
        if on {
            args.push(flag.to_string());
        }
    }
    if cli.param_check != "off" {
        args.push("--param-check".to_string());
        args.push(cli.param_check.clone());
    }
    // Checked here, so a wrong folder is noticed now and not when the client starts.
    let lock = if cli.require_allow_path {
        Confinement::roots_required(&cli.allow_paths)?
    } else {
        Confinement::roots(&cli.allow_paths)?
    };
    for root in lock.0.unwrap_or_default() {
        args.push("--allow-path".to_string());
        args.push(root.display().to_string());
    }
    Ok(args)
}

fn run_mcp_setup(
    dry_run: bool,
    client: Option<String>,
    force: bool,
    remove: bool,
    args: Vec<String>,
) -> Result<(), String> {
    let filter = match client {
        Some(ref c) => Some(ClientKind::parse(c)?),
        None => None,
    };
    let exe = std::env::current_exe()
        .map(|p| craft_biz::confine::plain(p).display().to_string())
        .unwrap_or_else(|_| "makercraft-mcp".to_string());
    let entry = ServerEntry {
        server_name: "makercraft".to_string(),
        command: exe,
        args,
    };
    let opts = SetupOptions {
        dry_run,
        force,
        remove,
    };
    let mut report = Vec::new();
    let mut left = Vec::new();
    for res in run_setup(&entry, filter, &opts) {
        match res {
            Ok(out) => {
                if matches!(
                    out.action,
                    SetupAction::SkippedCustom | SetupAction::SkippedUnparseable
                ) {
                    left.push(out.client.to_string());
                }
                report.push(json!({
                    "server": entry.server_name,
                    "client": out.client,
                    "config_path": out.config_path,
                    "action": out.action,
                    "detail": out.detail,
                }));
            }
            Err(err) => {
                left.push(err.clone());
                report.push(json!({
                    "server": entry.server_name,
                    "error": err,
                }));
            }
        }
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({ "dry_run": dry_run, "results": report }))
            .unwrap_or_default()
    );
    if left.is_empty() {
        return Ok(());
    }
    Err(format!(
        "left as they were: {}. An entry with other options (such as another folder lock) is only replaced or removed with --force.",
        left.join(", ")
    ))
}

/// Live calls use sync I/O with timeouts (GUI-paint safe), so this binary
/// stays a plain sync `main`: `reqwest::blocking` panics inside a Tokio
/// runtime, and nothing here needs async.
fn main() {
    // Windows defaults the main-thread stack to 1 MB (vs 8 MB on Linux/macOS);
    // debug builds with a large clap CLI enum + dispatch match need an 8 MB stack.
    let handle = std::thread::Builder::new()
        .name("makercraft-mcp".to_string())
        .stack_size(8 * 1024 * 1024)
        .spawn(run_cli);
    match handle {
        Ok(h) => {
            let _ = h.join();
        }
        Err(_) => run_cli(),
    }
}

#[inline(never)]
fn run_cli() {
    let cli = Cli::parse();
    if cli.http.is_some() {
        if !matches!(cli.command, None | Some(Commands::Mcp { action: None })) {
            eprintln!(
                "--http cannot be combined with a CLI subcommand (use `makercraft-mcp mcp --http ...` or omit the subcommand)"
            );
            std::process::exit(2);
        }
        if let Err(e) = build_mcp_config(&cli).and_then(mcp_host::run_mcp) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }

    if let Some(Commands::Mcp { action }) = &cli.command {
        match action {
            Some(McpAction::Setup {
                dry_run,
                client,
                force,
                remove,
            }) => {
                // Given the same options, removing finds the entry. The locked folder may be gone by
                // now, so removing does not fail over it.
                let args = match client_args(&cli) {
                    Err(_) if *remove => Ok(vec!["mcp".to_string()]),
                    other => other,
                };
                let done = args.and_then(|args| {
                    run_mcp_setup(*dry_run, client.clone(), *force, *remove, args)
                });
                if let Err(e) = done {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
            None => {
                if let Err(e) = build_mcp_config(&cli).and_then(mcp_host::run_mcp) {
                    eprintln!("{e}");
                    std::process::exit(1);
                }
            }
        }
        return;
    }

    let Some(command) = cli.command else {
        let _ = Cli::command().print_help();
        eprintln!();
        std::process::exit(2);
    };

    match command {
        Commands::Status => show(&run(Command::Status)),
        Commands::PrinterStatus => show(&run(Command::PrinterStatus)),
        Commands::CncStatus => show(&run(Command::CncStatus)),
        Commands::BusPins => show(&run(Command::BusPins)),
        Commands::Lint { path, profile } => {
            show(&run(Command::GcodeLint {
                gcode: read_gcode(&path),
                profile,
            }));
        }
        Commands::Check { path, profile } => {
            let value = run(Command::GcodeCheck {
                gcode: read_gcode(&path),
                profile,
            });
            show(&value);
            // A report that is missing or says anything but true is a failure.
            if value.get("passes_safety").and_then(|v| v.as_bool()) != Some(true) {
                std::process::exit(2);
            }
        }
        Commands::Estimate { path, profile } => {
            show(&run(Command::GcodeEstimate {
                gcode: read_gcode(&path),
                profile,
            }));
        }
        Commands::Preview { path } => {
            show(&run(Command::GcodePreview {
                gcode: read_gcode(&path),
            }));
        }
        Commands::PrinterLive { url } => show(&run(Command::PrinterLive { url })),
        Commands::CncProbe { port } => show(&run(Command::CncProbe { port })),
        Commands::BusProbe { port } => show(&run(Command::BusProbe { port })),
        Commands::ScopeIdn { addr } => show(&run(Command::ScopeIdn { addr })),
        Commands::LogicCapture { port, hz, samples } => {
            show(&run(Command::LogicCapture { port, hz, samples }));
        }
        Commands::ScopeUsb { vid, pid } => show(&run(Command::ScopeUsb { vid, pid })),
        Commands::InstrumentSources => show(&run(Command::InstrumentSources)),
        Commands::InstrumentCapture { source, dir } => {
            show(&run(Command::InstrumentCapture { source, dir }));
        }
        Commands::LogicUsb {
            driver,
            hz,
            samples,
            cli,
        } => {
            show(&run(Command::LogicUsb {
                driver,
                hz,
                samples,
                cli,
            }));
        }
        Commands::PrinterOctoprint { url, api_key } => {
            show(&run(Command::PrinterOctoprint { url, api_key }));
        }
        Commands::PrinterPrusalink { url, api_key } => {
            show(&run(Command::PrinterPrusalink { url, api_key }));
        }
        Commands::PrinterMarlin { port } => {
            show(&run(Command::PrinterMarlin { port }));
        }
        Commands::DmmScpi { addr } => show(&run(Command::DmmScpi { addr })),
        Commands::FgenScpi { addr } => show(&run(Command::FgenScpi { addr })),
        Commands::GrblJog {
            port,
            axis,
            step_mm,
            feed_mm_min,
            confirm,
        } => {
            show(&run(Command::GrblJog {
                port,
                axis,
                step_mm,
                feed_mm_min,
                confirm,
            }));
        }
        Commands::ListPorts => show(&run(Command::ListPorts)),
        Commands::ProjectInspect {
            dir,
            profile,
            material,
        } => {
            show(&run(Command::ProjectInspect {
                dir,
                profile,
                material,
            }));
        }
        Commands::BatchStlAudit {
            dir,
            profile,
            material,
        } => {
            show(&run(Command::BatchStlAudit {
                dir,
                profile,
                material,
            }));
        }
        Commands::DxfInspect { path, profile } => {
            show(&run(Command::DxfInspect { path, profile }));
        }
        Commands::MakerspacePack {
            project_dir,
            out_dir,
            printer_profile,
            cnc_profile,
            material,
        } => {
            show(&run(Command::MakerspacePack {
                project_dir,
                out_dir,
                printer_profile,
                cnc_profile,
                material,
            }));
        }
        Commands::CalcFeedsSpeeds {
            material,
            tool_dia_mm,
            flutes,
            rpm,
        } => {
            show(&run(Command::CalcFeedsSpeeds {
                material,
                tool_dia_mm,
                flutes,
                rpm,
            }));
        }
        Commands::CalcHallMagnet {
            diameter_mm,
            thickness_mm,
            br_mt,
            gap_mm,
        } => {
            show(&run(Command::CalcHallMagnet {
                diameter_mm,
                thickness_mm,
                br_mt,
                gap_mm,
            }));
        }
        Commands::CalcScrewDrills => show(&run(Command::CalcScrewDrills)),
        Commands::SerialExchange {
            port,
            baud,
            send_line,
            read_ms,
        } => {
            show(&run(Command::SerialExchange {
                port,
                baud,
                send_line,
                read_ms,
            }));
        }
        Commands::McuProbe => show(&run(Command::McuProbe)),
        Commands::McuFlashUf2 {
            uf2_path,
            drive,
            confirm,
        } => {
            show(&run(Command::McuFlashUf2 {
                uf2_path,
                drive,
                confirm,
            }));
        }
        Commands::PrinterUploadGcode {
            firmware,
            url,
            api_key,
            filename,
            path,
            profile,
            start_print,
            confirm,
        } => {
            show(&run(Command::PrinterUploadGcode {
                firmware,
                url,
                api_key,
                filename,
                gcode: read_gcode(&path),
                profile,
                start_print,
                confirm,
            }));
        }
        Commands::GrblStreamGcode {
            port,
            path,
            confirm,
        } => {
            show(&run(Command::GrblStreamGcode {
                port,
                gcode: read_gcode(&path),
                confirm,
            }));
        }
        Commands::Skills { action } => match action {
            SkillAction::List { json } => {
                let skills = makercraft_core::skills::skills_list();
                if json {
                    let items: Vec<Value> = skills
                        .iter()
                        .map(|s| {
                            json!({
                                "name": s.name,
                                "description": s.description,
                                "uri": format!("skill://{}/SKILL.md", s.name),
                            })
                        })
                        .collect();
                    show(&json!({"skills": items}));
                } else {
                    for s in skills {
                        println!("{:<32} {}", s.name, s.description);
                    }
                }
            }
            SkillAction::Show { name } => {
                if let Some(s) = makercraft_core::skills::skill_by_name(&name) {
                    print!("{}", s.skill_md);
                } else {
                    eprintln!("unknown skill: {name}");
                    std::process::exit(1);
                }
            }
            SkillAction::Export { to, force } => {
                let dest = std::path::Path::new(&to);
                for s in makercraft_core::skills::skills_list() {
                    let dir = dest.join(s.name);
                    if let Err(e) = std::fs::create_dir_all(&dir) {
                        eprintln!("mkdir {}: {e}", dir.display());
                        std::process::exit(1);
                    }
                    let path = dir.join("SKILL.md");
                    if path.exists() && !force {
                        eprintln!("refusing to overwrite {} (pass --force)", path.display());
                        std::process::exit(1);
                    }
                    if let Err(e) = std::fs::write(&path, s.skill_md) {
                        eprintln!("write {}: {e}", path.display());
                        std::process::exit(1);
                    }
                    println!("{}", path.display());
                }
            }
        },
        Commands::Packs { action } => match action {
            PackAction::List { dir, json } => {
                let out = run(Command::PacksList { dir });
                if json {
                    show(&out);
                } else {
                    let empty = Vec::new();
                    for p in out["packs"].as_array().unwrap_or(&empty) {
                        println!(
                            "{:<10} {:<28} {:<8} {:<11} on-site {} / published {} / unconfirmed {}  {}",
                            p["kind"].as_str().unwrap_or(""),
                            p["id"].as_str().unwrap_or(""),
                            p["origin"].as_str().unwrap_or(""),
                            p["review_state"].as_str().unwrap_or(""),
                            p["facts"]["on_site"].as_u64().unwrap_or(0),
                            p["facts"]["published"].as_u64().unwrap_or(0),
                            p["facts"]["unconfirmed"].as_u64().unwrap_or(0),
                            p["title"].as_str().unwrap_or(""),
                        );
                    }
                    for p in out["problems"].as_array().unwrap_or(&empty) {
                        eprintln!(
                            "problem: {}: {}",
                            p["path"].as_str().unwrap_or(""),
                            p["message"].as_str().unwrap_or(""),
                        );
                    }
                    for u in out["unmet_requires"].as_array().unwrap_or(&empty) {
                        eprintln!(
                            "unmet: {} needs {}",
                            u["pack"].as_str().unwrap_or(""),
                            u["missing"].as_str().unwrap_or(""),
                        );
                    }
                }
            }
            PackAction::Show {
                kind,
                id,
                file,
                dir,
            } => {
                let out = run(Command::PackRead {
                    kind,
                    id,
                    file,
                    dir,
                });
                if let Some(content) = out["content"].as_str() {
                    print!("{content}");
                } else {
                    eprintln!("{}", out["error"].as_str().unwrap_or("pack read failed"));
                    std::process::exit(1);
                }
            }
        },
        Commands::Build { action } => match action {
            BuildAction::Show { id, dir, json } => {
                let out = run(Command::BuildShow { dir, id });
                if json {
                    show(&out);
                } else if let Some(err) = out["error"].as_str() {
                    eprintln!("{err}");
                    let empty = Vec::new();
                    for b in out["builds"].as_array().unwrap_or(&empty) {
                        eprintln!("  build: {}", b.as_str().unwrap_or(""));
                    }
                    std::process::exit(1);
                } else {
                    print_build(&out);
                }
            }
            BuildAction::Gates { id, dir, json } => {
                let out = run(Command::BuildGates { dir, id });
                if json {
                    show(&out);
                } else if let Some(err) = out["error"].as_str() {
                    eprintln!("{err}");
                    std::process::exit(1);
                } else {
                    print_gates(&out);
                }
            }
            BuildAction::Limits {
                id,
                dir,
                length_mm,
                width_mm,
                height_mm,
                weight_g,
                runtime_h,
                note,
                confirm,
            } => show(&run(Command::BuildLimits {
                dir,
                id,
                measured: makercraft_core::limits_check::Measured {
                    length_mm,
                    width_mm,
                    height_mm,
                    weight_g,
                    runtime_h,
                    note,
                },
                confirm,
            })),
            BuildAction::GateRun {
                assembly,
                gate,
                id,
                dir,
                profile,
            } => {
                let out = run(Command::GateRun {
                    dir,
                    id,
                    assembly,
                    gate,
                    profile,
                });
                if let Some(err) = out["error"].as_str() {
                    eprintln!("{err}");
                    std::process::exit(1);
                }
                let outcome = out["outcome"].as_str().unwrap_or("");
                println!(
                    "{} {}: {outcome} (run {})",
                    out["assembly"].as_str().unwrap_or(""),
                    out["gate"].as_str().unwrap_or(""),
                    out["seq"].as_u64().unwrap_or(0)
                );
                for d in out["detail"].as_array().map_or(&[][..], Vec::as_slice) {
                    println!("  {}", d.as_str().unwrap_or(""));
                }
                if outcome != "pass" {
                    std::process::exit(2);
                }
            }
            BuildAction::Book {
                id,
                dir,
                profile,
                out,
                confirm,
            } => {
                let res = run(Command::BuildBook {
                    dir,
                    id,
                    profile,
                    out_rel: out,
                    confirm,
                });
                if let Some(err) = res["error"].as_str() {
                    eprintln!("{err}");
                    std::process::exit(1);
                }
                if let Some(path) = res["written_path"].as_str() {
                    println!("Wrote {path}");
                } else if let Some(md) = res["markdown"].as_str() {
                    println!("{md}");
                }
            }
            BuildAction::Plan {
                id,
                dir,
                city,
                gear_tier,
            } => show(&run(Command::BuildPlan {
                dir,
                id,
                city,
                gear_tier,
            })),
            BuildAction::Kanban { id, dir } => show(&run(Command::BuildKanban { dir, id })),
        },
        Commands::Laser { action } => match action {
            LaserAction::CheckMaterial { material } => {
                show(&run(Command::LaserMaterialCheck { material }))
            }
            LaserAction::Preflight {
                file,
                material,
                thickness_mm,
                profile,
            } => show(&run(Command::LaserPreflight {
                file,
                material,
                thickness_mm,
                profile,
            })),
            other => show(&run(tools_ext::laser_command(other))),
        },
        Commands::Workflows { action } => match action {
            WorkflowsAction::List => show(&run(Command::WorkflowsList)),
            WorkflowsAction::Plan { id, dir } => show(&run(Command::WorkflowPlan { id, dir })),
        },
        Commands::Onboarding { action } => match action {
            OnboardingAction::Probe => show(&run(Command::OnboardingProbe)),
        },
        Commands::City { action } => {
            let answer = run(tools_ext::city_command(action));
            show(&answer);
            if answer["error"].is_string() {
                std::process::exit(1);
            }
        }
        Commands::Catalog { action } => {
            let is_check = matches!(action, CatalogAction::Check { .. });
            let answer = run(tools_ext::catalog_command(action));
            show(&answer);
            if is_check && answer["ok"] != true {
                std::process::exit(2);
            }
        }
        Commands::Cam { action } => match action {
            CamAction::DrillDxf {
                file,
                profile,
                depth_mm,
                peck_mm,
                out,
                confirm,
            } => show(&run(Command::CamDrillDxf {
                file,
                profile,
                depth_mm,
                peck_mm,
                safe_z_mm: 10.0,
                plunge_feed_mm_min: 200.0,
                spindle_rpm: 12000,
                out_gcode: out,
                confirm,
            })),
            other => {
                if let Some(cmd) = tools_ext::cam_command(other) {
                    show(&run(cmd));
                }
            }
        },
        Commands::Jobs { action } => match action {
            JobsAction::List { dir, state } => show(&run(Command::JobQueueList { dir, state })),
        },
        Commands::Geometry { action } => match action {
            GeometryAction::Sources { dir } => show(&run(Command::GeometrySources { dir })),
            GeometryAction::Regenerate {
                dir,
                script,
                out_dir,
                params,
                audit,
                profile,
                confirm,
            } => {
                let mut map = std::collections::BTreeMap::new();
                for kv in params {
                    if let Some((k, v)) = kv.split_once('=') {
                        map.insert(k.trim().to_string(), v.trim().to_string());
                    }
                }
                if audit {
                    show(&run(Command::GeometryRegenerateAudit {
                        params: Box::new(makercraft_core::regen_audit::RegenAuditParams {
                            dir,
                            script,
                            params: map,
                            out_dir,
                            profile,
                            confirm,
                        }),
                    }));
                    return;
                }
                show(&run(Command::GeometryRegenerate {
                    dir,
                    script,
                    params: map,
                    out_dir,
                    confirm,
                }));
            }
        },
        Commands::Slicer { action } => match action {
            SlicerAction::Probe => show(&run(Command::SlicerProbe)),
            SlicerAction::Plates {
                dir,
                profile,
                config,
                layer_height_mm,
                infill_pct,
                confirm,
            } => show(&run(Command::SlicerPlates {
                params: Box::new(makercraft_core::plate_slicing::PlateParams {
                    dir,
                    profile,
                    config,
                    layer_height_mm,
                    infill_pct,
                    confirm,
                }),
            })),
            SlicerAction::Pack { dir, profile } => show(&run(Command::SlicerPack { dir, profile })),
        },
        Commands::Metrology { action } => match action {
            MetrologyAction::Report { dir } => show(&run(Command::MetrologyReport { dir })),
        },
        Commands::Bench { action } => match action {
            BenchAction::Probe => show(&run(Command::DeviceBenchProbe)),
            BenchAction::I2c { vcd_file, scl, sda } => show(&run(Command::BenchDecodeI2c {
                params: Box::new(makercraft_core::i2c::I2cParams {
                    vcd_file,
                    scl_channel: scl,
                    sda_channel: sda,
                    ..Default::default()
                }),
            })),
            BenchAction::FirmwareBuild {
                dir,
                firmware_dir,
                confirm,
            } => show(&run(Command::FirmwareBuild {
                dir,
                firmware_dir,
                confirm,
            })),
        },
        Commands::Mcp { .. } => {}
    }
}

/// Human-readable form of a `build.gates` result.
fn print_gates(out: &Value) {
    let empty = Vec::new();
    println!("Gates of {}", out["id"].as_str().unwrap_or(""));
    for a in out["assemblies"].as_array().unwrap_or(&empty) {
        println!(
            "\n[{}] {}",
            a["id"].as_str().unwrap_or(""),
            a["title"].as_str().unwrap_or("")
        );
        for g in a["gates"].as_array().unwrap_or(&empty) {
            let reason = g["reason"].as_str().unwrap_or("");
            println!(
                "  {:<15} {:<13} {} run(s){}{}",
                g["gate"].as_str().unwrap_or(""),
                g["state"].as_str().unwrap_or(""),
                g["runs"].as_u64().unwrap_or(0),
                if reason.is_empty() { "" } else { "  - " },
                reason,
            );
        }
    }
    let problems = out["problems"].as_array().unwrap_or(&empty);
    if !problems.is_empty() {
        println!("\nProblems in the history:");
        for p in problems {
            println!("  - {}", p.as_str().unwrap_or(""));
        }
    }
}

/// Human-readable form of a `build.show` result.
fn print_build(out: &Value) {
    let empty = Vec::new();
    println!(
        "{} ({})  status: {}  pieces: {}",
        out["title"].as_str().unwrap_or(""),
        out["id"].as_str().unwrap_or(""),
        out["status"].as_str().unwrap_or(""),
        out["pieces"].as_u64().unwrap_or(0),
    );
    for a in out["assemblies"].as_array().unwrap_or(&empty) {
        println!(
            "\n[{}] {}",
            a["id"].as_str().unwrap_or(""),
            a["title"].as_str().unwrap_or("")
        );
        for p in a["parts"].as_array().unwrap_or(&empty) {
            println!(
                "  {:>4} x {:<44} {:<7} {}{}",
                p["qty"].as_u64().unwrap_or(0),
                p["name"].as_str().unwrap_or(""),
                p["process"].as_str().unwrap_or(""),
                p["source"].as_str().unwrap_or(""),
                if p["optional"].as_bool().unwrap_or(false) {
                    "  (optional)"
                } else {
                    ""
                },
            );
        }
    }
    println!("\nTotals:");
    for t in out["totals"].as_array().unwrap_or(&empty) {
        println!(
            "  {:<7} {:>3} lines {:>5} pieces",
            t["process"].as_str().unwrap_or(""),
            t["lines"].as_u64().unwrap_or(0),
            t["pieces"].as_u64().unwrap_or(0),
        );
    }
    let problems = out["problems"].as_array().unwrap_or(&empty);
    if problems.is_empty() {
        println!("\nNo problems found in the manifest.");
    } else {
        println!("\nProblems:");
        for p in problems {
            println!("  - {}", p.as_str().unwrap_or(""));
        }
    }
}

/// Pure MCP `resources/list` response for bundled skills.
#[must_use]
pub fn resources_list() -> Value {
    let mut resources: Vec<Value> = makercraft_core::skills::skills_list()
        .iter()
        .map(|s| {
            json!({
                "uri": format!("skill://{}/SKILL.md", s.name),
                "name": s.name,
                "description": s.description,
                "mimeType": "text/markdown",
            })
        })
        .collect();
    resources.push(mcp_app::resource_entry());
    json!({"resources": resources})
}

/// Pure MCP `resources/read` response; returns `-32002` when URI is unknown.
pub fn resources_read(uri: &str) -> Result<Value, (i32, String)> {
    if uri == mcp_app::APP_URI {
        return Ok(mcp_app::resource_read());
    }
    if let Some(s) = makercraft_core::skills::skill_by_uri(uri) {
        Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "text/markdown",
                "text": s.skill_md,
            }]
        }))
    } else {
        Err((-32002, format!("resource not found: {uri}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_lists_every_tool() {
        let catalog = tools_list();
        let tools = catalog
            .get("tools")
            .and_then(|t| t.as_array())
            .cloned()
            .unwrap_or_default();
        assert_eq!(tools.len(), makercraft_core::MCP_TOOL_COUNT);
    }

    #[test]
    fn gate_run_tool_refuses_an_unknown_gate_and_a_missing_build() {
        let unknown = content_text(&call_tool(
            "gate_run",
            &json!({"id": "pedalboard", "assembly": "frame", "gate": "launch"}),
        ));
        assert!(unknown.contains("unknown gate: launch"), "{unknown}");
        assert!(unknown.contains("geometry_ready"), "{unknown}");
        let missing = content_text(&call_tool(
            "gate_run",
            &json!({"id": "no-such-build-anywhere", "assembly": "frame", "gate": "fits"}),
        ));
        assert!(
            missing.contains("no such build: no-such-build-anywhere"),
            "{missing}"
        );
        assert!(!missing.contains("\"outcome\""), "{missing}");
        let gates = content_text(&call_tool(
            "build.gates",
            &json!({"id": "no-such-build-anywhere"}),
        ));
        assert!(gates.contains("no such build"), "{gates}");
    }

    #[test]
    fn every_tool_in_the_catalog_is_answered_by_call_tool() {
        let catalog = tools_list();
        let tools = catalog
            .get("tools")
            .and_then(|t| t.as_array())
            .cloned()
            .unwrap_or_default();
        for name in [
            "packs_list",
            "pack_read",
            "build_show",
            "build_gates",
            "gate_run",
            "geometry_sources",
            "geometry_regenerate",
            "slicer_probe",
            "slicer_pack",
            "slicer_slice",
            "metrology_record",
            "metrology_report",
            "device_bench_probe",
            "firmware_build",
            "midi_verify",
            "build_book",
            "build_plan",
            "city_list",
            "city_show",
            "city_set_home",
            "city_find",
            "city_seen",
            "city_export",
            "city_import",
            "build_kanban",
            "laser_material_check",
            "laser_preflight",
            "workflows_list",
            "workflow_plan",
            "onboarding_probe",
            "gcode_layers",
            "gcode_diff",
            "cam_drill_dxf",
            "job_queue_add",
            "job_queue_list",
            "job_queue_update",
            "bench_measure_waveform",
            "bench_decode_uart",
            "bench_decode_spi",
            "bench_export_vcd",
            "bench_decode_i2c",
            "build_limits",
            "geometry_regenerate_audit",
            "slicer_plates",
        ] {
            assert!(
                tools.iter().any(|t| t["name"] == name),
                "{name} missing from the catalog"
            );
            let text = content_text(&call_tool(name, &json!({})));
            assert!(!text.contains("unknown tool"), "{name} is not dispatched");
        }
    }

    #[test]
    fn build_show_tool_names_the_missing_build_instead_of_inventing_one() {
        let text = content_text(&call_tool(
            "build_show",
            &json!({"id": "no-such-build-anywhere"}),
        ));
        assert!(
            text.contains("no such build: no-such-build-anywhere"),
            "{text}"
        );
        assert!(!text.contains("assemblies"));
        let dotted = content_text(&call_tool(
            "build.show",
            &json!({"id": "no-such-build-anywhere"}),
        ));
        assert_eq!(text, dotted);
    }

    #[test]
    fn packs_list_tool_shows_the_builtin_vienna_pack() {
        let text = content_text(&call_tool("packs_list", &json!({})));
        assert!(text.contains("\"id\": \"vienna\""), "{text}");
        assert!(text.contains("review_state"));
        let dotted = content_text(&call_tool("packs.list", &json!({})));
        assert_eq!(text, dotted);
    }

    #[test]
    fn pack_read_tool_returns_a_fact_file_and_refuses_traversal() {
        let ok = content_text(&call_tool(
            "pack_read",
            &json!({"kind": "city", "id": "vienna", "file": "spaces/happylab.toml"}),
        ));
        assert!(ok.contains("Thunderlaser"), "{ok}");
        let bad = content_text(&call_tool(
            "pack_read",
            &json!({"kind": "city", "id": "vienna", "file": "../../Cargo.toml"}),
        ));
        assert!(bad.contains("error"));
        assert!(!bad.contains("[workspace]"));
    }

    #[test]
    fn skills_resources_and_tool_round_trip() {
        let list = resources_list();
        let arr = list
            .get("resources")
            .and_then(|r| r.as_array())
            .cloned()
            .unwrap_or_default();
        assert_eq!(arr.len(), makercraft_core::skills::skills_list().len() + 1);
        let ok = resources_read("skill://makercraft-workflow/SKILL.md");
        assert!(ok.is_ok());
        let missing = resources_read("skill://does-not-exist/SKILL.md");
        assert!(matches!(missing, Err((-32002, _))));
        let tool_res = content_text(&call_tool(
            "makercraft_skill_read",
            &json!({"name": "makercraft-vienna-makerspaces"}),
        ));
        assert!(tool_res.contains("Metalab"));
    }

    #[test]
    fn unknown_tool_becomes_error_content_not_panic() {
        let result = call_tool("nope.missing", &json!({}));
        assert!(content_text(&result).contains("unknown tool"));
    }

    #[test]
    fn lint_round_trip_through_call_tool() {
        let result = call_tool(
            "gcode_lint",
            &json!({"gcode": "G21\nG90\nG0 Z25\nG1 X10 Y10 F800\nM2"}),
        );
        let text = content_text(&result);
        assert!(text.contains("passes_safety"));
    }

    #[test]
    fn dotted_and_underscore_names_agree() {
        let a = content_text(&call_tool("gcode.lint", &json!({"gcode": "G21\nG90\nM2"})));
        let b = content_text(&call_tool("gcode_lint", &json!({"gcode": "G21\nG90\nM2"})));
        assert_eq!(a, b);
    }

    #[test]
    fn unsafe_gcode_reports_failure_without_panic() {
        let result = call_tool("gcode_check", &json!({"gcode": "G21\nG90\nG0 Z-5\nM2"}));
        let text = content_text(&result);
        assert!(text.contains("false"));
    }

    #[test]
    fn cli_and_mcp_share_dispatch() {
        let direct = dispatch(Command::Status);
        let via_tool = call_tool("status", &json!({}));
        assert!(content_text(&via_tool).contains("makercraft"));
        assert_eq!(
            direct.get("app").and_then(|v| v.as_str()),
            Some("makercraft")
        );
    }

    #[test]
    fn live_tools_demo_without_hardware() {
        for (tool, args) in [
            ("printer_live", json!({"url": "http://127.0.0.1:9"})),
            ("cnc_probe", json!({"port": "DEMO_DOES_NOT_EXIST_000"})),
            ("bus_probe", json!({"port": "DEMO_DOES_NOT_EXIST_000"})),
            ("scope_idn", json!({"addr": "127.0.0.1:9"})),
            (
                "logic_capture",
                json!({"port": "", "hz": 1000, "samples": 8}),
            ),
            ("scope_usb", json!({"vid": 65535, "pid": 65535})),
            ("logic_usb", json!({"driver": "saleae-logic8"})),
            ("printer_octoprint", json!({"url": "http://127.0.0.1:9"})),
            ("printer_prusalink", json!({"url": "http://127.0.0.1:9"})),
            ("printer_marlin", json!({"port": "DEMO_DOES_NOT_EXIST_000"})),
            ("dmm_scpi", json!({"addr": "127.0.0.1:9"})),
            ("fgen_scpi", json!({"addr": "127.0.0.1:9"})),
        ] {
            let text = content_text(&call_tool(tool, &args));
            assert!(text.contains("\"live\""), "{tool} must report live flag");
        }
        let bad_scope = content_text(&call_tool("scope_idn", &json!({"addr": "127.0.0.1:9"})));
        assert!(bad_scope.contains("\"live\": false"));
        // A program named by the caller is ignored, not started.
        let own = std::env::current_exe().unwrap_or_default();
        let named = content_text(&call_tool("logic_usb", &json!({"driver": "d", "cli": own})));
        assert_eq!(
            named,
            content_text(&call_tool("logic_usb", &json!({"driver": "d"})))
        );
    }
}

#[cfg(test)]
mod bug098_negotiate_tests {
    use super::*;
    use craft_biz::confine::Confinement;
    use craft_biz::mcp::{Server, ServerOptions, PROTOCOL_VERSION};

    #[test]
    fn initialize_echoes_a_supported_client_version() -> Result<(), String> {
        let mut srv = Server::new(
            mcp_host::MakerCraftHost::new(Confinement::unrestricted()),
            ServerOptions::default(),
        );
        let ask =
            |srv: &mut Server<mcp_host::MakerCraftHost>, params: Value| -> Result<String, String> {
                let req = json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": params
                });
                let resp = srv
                    .handle_value(&req)
                    .ok_or("missing initialize response")?;
                resp["result"]["protocolVersion"]
                    .as_str()
                    .map(str::to_string)
                    .ok_or_else(|| "missing protocolVersion".to_string())
            };
        assert_eq!(
            ask(&mut srv, json!({ "protocolVersion": "2024-11-05" }))?,
            "2024-11-05"
        );
        assert_eq!(
            ask(&mut srv, json!({ "protocolVersion": "2025-06-18" }))?,
            "2025-06-18"
        );
        assert_eq!(
            ask(&mut srv, json!({ "protocolVersion": "1999-01-01" }))?,
            PROTOCOL_VERSION
        );
        assert_eq!(ask(&mut srv, json!({}))?, PROTOCOL_VERSION);
        Ok(())
    }
}
