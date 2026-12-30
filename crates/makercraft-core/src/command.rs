//! The command bus: command names and the typed [`Command`] every transport builds.
//!
//! CLI subcommands, MCP `tools/call` and the app all run [`crate::dispatch`] on it.

use crate::*;

/// How many tools the MCP server offers. A test in makercraft-mcp holds it to `tools/list`.
pub const MCP_TOOL_COUNT: usize = 94;

/// Canonical string IDs exposed over MCP `tools/list` and the CLI.
pub const CMD_STATUS: &str = "status";
pub const CMD_PRINTER_STATUS: &str = "printer.status";
pub const CMD_CNC_STATUS: &str = "cnc.status";
pub const CMD_BUS_PINS: &str = "bus.pins";
pub const CMD_GCODE_LINT: &str = "gcode.lint";
pub const CMD_GCODE_PREVIEW: &str = "gcode.preview";
pub const CMD_GCODE_CHECK: &str = "gcode.check";
pub const CMD_GCODE_ESTIMATE: &str = "gcode.estimate";
pub const CMD_PRINTER_LIVE: &str = "printer.live";
pub const CMD_CNC_PROBE: &str = "cnc.probe";
pub const CMD_BUS_PROBE: &str = "bus.probe";
pub const CMD_SCOPE_IDN: &str = "scope.idn";
pub const CMD_LOGIC_CAPTURE: &str = "logic.capture";
pub const CMD_SCOPE_USB: &str = "scope.usb";
pub const CMD_LOGIC_USB: &str = "logic.usb";
pub const CMD_INSTRUMENT_SOURCES: &str = "instrument.sources";
pub const CMD_INSTRUMENT_CAPTURE: &str = "instrument.capture";
pub const CMD_PRINTER_OCTOPRINT: &str = "printer.octoprint";
pub const CMD_PRINTER_PRUSALINK: &str = "printer.prusalink";
pub const CMD_PRINTER_MARLIN: &str = "printer.marlin";
pub const CMD_DMM_SCPI: &str = "dmm.scpi";
pub const CMD_FGEN_SCPI: &str = "fgen.scpi";
pub const CMD_GRBL_JOG: &str = "grbl.jog";
pub const CMD_LIST_PORTS: &str = "ports.list";
pub const CMD_PROJECT_INSPECT: &str = "project.inspect";
pub const CMD_BATCH_STL_AUDIT: &str = "stl.batch_audit";
pub const CMD_DXF_INSPECT: &str = "dxf.inspect";
pub const CMD_MAKERSPACE_PACK: &str = "makerspace.pack";
pub const CMD_CALC_FEEDS: &str = "calc.feeds_speeds";
pub const CMD_CALC_HALL: &str = "calc.hall_magnet";
pub const CMD_CALC_SCREWS: &str = "calc.screw_drills";
pub const CMD_SERIAL_EXCHANGE: &str = "serial.exchange";
pub const CMD_MCU_PROBE: &str = "mcu.probe";
pub const CMD_MCU_FLASH_UF2: &str = "mcu.flash_uf2";
pub const CMD_PRINTER_UPLOAD: &str = "printer.upload_gcode";
pub const CMD_GRBL_STREAM: &str = "grbl.stream_gcode";
pub const CMD_PACKS_LIST: &str = "packs.list";
pub const CMD_PACK_READ: &str = "pack.read";
pub const CMD_BUILD_SHOW: &str = "build.show";
pub const CMD_BUILD_GATES: &str = "build.gates";
pub const CMD_GATE_RUN: &str = "gate.run";

/// Bounded command bus. New capability = new variant + dispatch arm + test.
#[derive(Debug, Clone)]
pub enum Command {
    Status,
    PrinterStatus,
    CncStatus,
    BusPins,
    GcodeLint {
        gcode: String,
        profile: String,
    },
    GcodePreview {
        gcode: String,
    },
    GcodeCheck {
        gcode: String,
        profile: String,
    },
    GcodeEstimate {
        gcode: String,
        profile: String,
    },
    PrinterLive {
        url: String,
    },
    CncProbe {
        port: String,
    },
    BusProbe {
        port: String,
    },
    ScopeIdn {
        addr: String,
    },
    LogicCapture {
        port: String,
        hz: u32,
        samples: usize,
    },
    ScopeUsb {
        vid: u16,
        pid: u16,
    },
    LogicUsb {
        driver: String,
        hz: u32,
        samples: usize,
        cli: String,
    },
    InstrumentSources,
    InstrumentCapture {
        source: String,
        dir: String,
    },
    PrinterOctoprint {
        url: String,
        api_key: String,
    },
    PrinterPrusalink {
        url: String,
        api_key: String,
    },
    PrinterMarlin {
        port: String,
    },
    DmmScpi {
        addr: String,
    },
    FgenScpi {
        addr: String,
    },
    GrblJog {
        port: String,
        axis: String,
        step_mm: f64,
        feed_mm_min: f64,
        confirm: bool,
    },
    ListPorts,
    ProjectInspect {
        dir: String,
        profile: String,
        material: String,
    },
    BatchStlAudit {
        dir: String,
        profile: String,
        material: String,
    },
    DxfInspect {
        path: String,
        profile: String,
    },
    MakerspacePack {
        project_dir: String,
        out_dir: String,
        printer_profile: String,
        cnc_profile: String,
        material: String,
    },
    CalcFeedsSpeeds {
        material: String,
        tool_dia_mm: f64,
        flutes: u32,
        rpm: f64,
    },
    CalcHallMagnet {
        diameter_mm: f64,
        thickness_mm: f64,
        br_mt: f64,
        gap_mm: f64,
    },
    CalcScrewDrills,
    SerialExchange {
        port: String,
        baud: u32,
        send_line: String,
        read_ms: u64,
    },
    McuProbe,
    McuFlashUf2 {
        uf2_path: String,
        drive: String,
        confirm: bool,
    },
    PrinterUploadGcode {
        firmware: String,
        url: String,
        api_key: String,
        filename: String,
        gcode: String,
        /// The printer the file is checked for; empty means the Ender-3 class.
        profile: String,
        start_print: bool,
        confirm: bool,
    },
    GrblStreamGcode {
        port: String,
        gcode: String,
        confirm: bool,
    },
    /// Data packs in effect: built in, then the user's folder, then `dir` if not empty.
    PacksList {
        dir: String,
    },
    /// One file of one pack as text. `file` is relative to the pack and cannot leave it.
    PackRead {
        kind: String,
        id: String,
        file: String,
        dir: String,
    },
    /// One build pack with its assemblies, totals per process and problems. An empty `id`
    /// selects the build when exactly one is loaded.
    BuildShow {
        dir: String,
        id: String,
    },
    /// Gate state of one build: per assembly, each gate it has, pass, fail, stale or unrun.
    BuildGates {
        dir: String,
        id: String,
    },
    /// Run one gate of one assembly and append the record it produced to the gate history.
    /// The caller cannot supply an outcome; a gate with no check behind it is refused.
    GateRun {
        dir: String,
        id: String,
        assembly: String,
        gate: String,
        profile: String,
    },
    /// Discover parametric geometry source scripts (cad/*.py, SolidCraft *.sc/*.solidcraft, *.cadcraft, *.stencilcraft)
    /// and check source-newer-than-output staleness.
    GeometrySources {
        dir: String,
    },
    /// Plan or confirm-gated regenerate geometry from a parametric source script.
    GeometryRegenerate {
        dir: String,
        script: String,
        params: std::collections::BTreeMap<String, String>,
        out_dir: String,
        confirm: bool,
    },
    /// Probe installed PrusaSlicer / OrcaSlicer CLIs (E3).
    SlicerProbe,
    /// Deterministically pack a project's STL parts onto build plates (E3).
    SlicerPack {
        dir: String,
        profile: String,
    },
    /// Plan (dry-run) or execute (confirm=true) STL slicing and lint output G-code (E3).
    SlicerSlice {
        dir: String,
        stl: String,
        out_gcode: String,
        profile: String,
        layer_height_mm: f64,
        infill_pct: u8,
        confirm: bool,
    },
    /// Record a measured-vs-nominal first-article metrology reading (E8).
    MetrologyRecord {
        dir: String,
        assembly: String,
        part: String,
        printer: String,
        material: String,
        kind: String,
        nominal_mm: f64,
        measured_mm: f64,
        tolerance_mm: f64,
        fits: Option<bool>,
        note: String,
    },
    /// Read metrology records and per-printer hole-shrink compensation hints (E8).
    MetrologyReport {
        dir: String,
    },
    /// Probe embedded firmware/flash toolchain (cargo, elf2uf2-rs, picotool, probe-rs) (E10).
    DeviceBenchProbe,
    /// Plan (dry-run) or execute (confirm=true) Cargo firmware build inside a project (E10).
    FirmwareBuild {
        dir: String,
        firmware_dir: String,
        confirm: bool,
    },
    /// Verify MIDI Note-On events against a note-map plan and optionally record journal/bring_up.jsonl (E10).
    MidiVerify {
        dir: String,
        assembly: String,
        channel: u8,
        start_note: u8,
        count: u8,
        events: Vec<device_bench::MidiEvent>,
    },
    /// Generate a Markdown Build Book from a build pack, gates, plates, and journals (E11).
    BuildBook {
        dir: String,
        id: String,
        profile: String,
        out_rel: String,
        confirm: bool,
    },
    /// Produce a capability & makerspace visit plan from a build pack and city pack (E9).
    BuildPlan {
        dir: String,
        id: String,
        city: String,
        gear_tier: String,
    },
    /// City packs in effect, and which one is the home city.
    CityList {
        dir: String,
    },
    /// One city pack with its makerspaces; the home city when `id` is empty.
    CityShow {
        id: String,
        dir: String,
    },
    /// Make a city pack the home city. `none` works without one.
    CitySetHome {
        id: String,
    },
    /// Look up a city's makerspaces in public directories (uses the network). `pick` 0 lists the
    /// places the name can mean; `confirm` saves the result as a city pack.
    CityFind {
        name: String,
        pick: usize,
        confirm: bool,
    },
    /// Keep what the user saw at a makerspace, or take it back with `undo`. An empty `city` is the
    /// home city. Without `confirm` nothing is written.
    CitySeen {
        city: String,
        sighting: crate::city_seen::Sighting,
        undo: bool,
        confirm: bool,
    },
    /// Write a city pack with everything seen on site as a new folder, to give it to someone.
    CityExport {
        id: String,
        out_dir: String,
        confirm: bool,
    },
    /// Take in a city pack from a folder someone shared.
    CityImport {
        path: String,
        confirm: bool,
    },
    /// Derive a gate-locked Kanban board from a build pack's assemblies and gate states (E15).
    BuildKanban {
        dir: String,
        id: String,
    },
    /// Check a material against the CO2 laser safety allow/deny list (E12).
    LaserMaterialCheck {
        material: String,
    },
    /// Run CO2 laser preflight on a DXF/SVG file and generate a makerspace job card (E12).
    LaserPreflight {
        file: String,
        material: String,
        thickness_mm: f64,
        profile: String,
    },
    /// List named inspectable agentic workflows (E16).
    WorkflowsList,
    /// Dry-run plan for one agentic workflow showing confirm checkpoints (E16).
    WorkflowPlan {
        id: String,
        dir: String,
    },
    /// Comprehensive read-only first-run onboarding tool & environment probe (E14).
    OnboardingProbe,
    /// Per-layer G-code statistics (Z height, extrusion/travel mm, filament, time) (E4).
    GcodeLayers {
        gcode: String,
    },
    /// Structural diff between two G-code programs (E4).
    GcodeDiff {
        gcode_a: String,
        gcode_b: String,
    },
    /// Generate GRBL 1.1h peck-drilling G-code from DXF circles and lint against CNC profile (E5).
    CamDrillDxf {
        file: String,
        profile: String,
        depth_mm: f64,
        peck_mm: f64,
        safe_z_mm: f64,
        plunge_feed_mm_min: f64,
        spindle_rpm: u32,
        out_gcode: String,
        confirm: bool,
    },
    /// Enqueue a fabrication job in SQLite (E6).
    JobQueueAdd {
        dir: String,
        machine: String,
        title: String,
        file_path: String,
    },
    /// List fabrication jobs from the SQLite queue (E6).
    JobQueueList {
        dir: String,
        state: String,
    },
    /// Update a fabrication job's state (paused/cancelled require confirm=true) (E6).
    JobQueueUpdate {
        dir: String,
        job_id: i64,
        state: String,
        note: String,
        confirm: bool,
    },
    /// Measure Vmin, Vmax, Vpp, Vmean, Vrms, frequency, duty cycle, and rise time on an analog waveform (E7).
    BenchMeasureWaveform {
        samples: Vec<f64>,
        sample_rate_hz: f64,
    },
    /// Decode 8N1 idle-high UART bytes from digital logic samples (E7).
    BenchDecodeUart {
        samples: Vec<u8>,
        sample_rate_hz: f64,
        baud: u32,
    },
    /// Decode SPI Mode 0 MSB-first bytes from SCK/MOSI/(optional CS) logic samples (E7).
    BenchDecodeSpi {
        sck: Vec<u8>,
        mosi: Vec<u8>,
        cs: Option<Vec<u8>>,
    },
    /// Decode I2C transfers from SCL and SDA, as samples or from a VCD file (E7).
    BenchDecodeI2c {
        params: Box<i2c::I2cParams>,
    },
    /// Judge the `[limits]` of a build; measured values are recorded first (E15).
    BuildLimits {
        dir: String,
        id: String,
        measured: limits_check::Measured,
        confirm: bool,
    },
    /// Regenerate geometry, compare and check every output, run its gates again (E2).
    GeometryRegenerateAudit {
        params: Box<regen_audit::RegenAuditParams>,
    },
    /// Slice a project plate by plate and check every G-code file (E3).
    SlicerPlates {
        params: Box<plate_slicing::PlateParams>,
    },
    /// Export multi-channel digital logic captures to IEEE 1364 VCD (E7).
    BenchExportVcd {
        channels: Vec<(String, Vec<u8>)>,
        sample_rate_hz: f64,
    },
    /// Plan a laser job: repair, operations, kerf, nesting, estimate, export, job card (E12).
    LaserJob {
        params: Box<laser_job::LaserJobParams>,
    },
    /// Finger-joint box panels for the laser (E12).
    LaserBox {
        params: laser_box::BoxParams,
        out_dir: String,
        confirm: bool,
    },
    /// Slice an STL mesh into interlocking waffle ribs or stacked plywood contour plates.
    LaserWaffle {
        stl_file: String,
        params: laser_waffle::WaffleParams,
        out_dir: String,
        confirm: bool,
    },
    /// Compile a declarative plywood kit spec (tab-and-slot, living hinge, involute gears) or preset.
    LaserKit {
        preset: String,
        spec_json: String,
        out_dir: String,
        confirm: bool,
    },
    /// Kerf and fit test coupon for a sheet thickness (E12).
    LaserKerfCoupon {
        thickness_mm: f64,
        out_dir: String,
        confirm: bool,
    },
    /// Record a measured kerf in the project's journal (E12).
    LaserKerfRecord {
        project_dir: String,
        measurement: laser_kerf::KerfMeasurement,
        confirm: bool,
    },
    /// List the kerf measurements of a project (E12).
    LaserKerfList {
        project_dir: String,
    },
    /// Mill a DXF, SVG or PDF: profiles with tabs and lead-in, pockets, drilled holes (E5).
    CamMill {
        params: Box<cam_mill::MillParams>,
    },
    /// The CAM tool library, with a feed and speed suggestion for a tool and stock (E5).
    CamTools {
        project_dir: String,
        tool: String,
        stock: String,
        max_feed_mm_min: f64,
    },
    /// Browse the catalog: pages, links, workflows and skins of the loaded packs (E13).
    CatalogList {
        dir: String,
        kind: String,
        pack: String,
        tag: String,
        level: String,
    },
    /// Search the catalog; every word of the query has to be found (E13).
    CatalogSearch {
        dir: String,
        query: String,
        kind: String,
        limit: usize,
    },
    /// Check what each pack kind must contain and whether links lead anywhere (E13).
    /// `online` opens the web links too.
    CatalogCheck {
        dir: String,
        online: bool,
    },
}
