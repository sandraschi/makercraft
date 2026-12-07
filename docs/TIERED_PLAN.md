# MakerCraft — Tiered Execution Plan

**Parent Standard:** [`RUST_ARTCRAFT_STANDARD.md`](../../mcp-central-docs/standards/RUST_ARTCRAFT_STANDARD.md)  
**Menu Bar Standard:** [`CRAFT_MENU_BAR_STANDARD.md`](../../mcp-central-docs/standards/rust-artcraft/CRAFT_MENU_BAR_STANDARD.md)  
**Architecture Model:** 4-Tier ArtCraft Incremental Delivery  
**Status:** Active  

---

## Architecture Flow

```
Tier 1: Core Engine ──> Tier 2: MCP / CLI ──> Tier 3: Desktop UI ──> Tier 4: Menu Bar, Help & Packaging
(makercraft-core)       (makercraft-mcp)       (makercraft-app)       (Hardened Workstation)
```

---

## Tier Specifications

### Tier 1 — Core Toolpath & Machine Engine (`makercraft-core`)
- [x] G-code modal parser (`G0/G1`, `G90/G91`, `G20/G21`, `G2/G3`).
- [x] Deterministic safety envelope linter (rapid plunge, CNC depth, over-temp).
- [x] Travel distance and time estimator.
- [x] Bench HAL drivers: Moonraker HTTP, GRBL serial, Bus Pirate, USBTMC scope, sigrok logic.
- [x] `#![forbid(unsafe_code)]` and zero-panic clippy lints.

### Tier 2 — Headless Driver & stdio MCP (`makercraft-mcp`)
- [x] Unified CLI `makercraft-cli` with `--json` output.
- [x] Stdio server communicating over JSON-RPC 2.0 (17 tools, including `instrument.sources` and `instrument.capture`).
- [x] Hardware simulation and demo fallback testing without real benches in CI.
- [x] Headless `--smoke` verification without window initialization.

### Tier 3 — Desktop Workstation UI (`makercraft-app`)
- [x] Immediate-mode `egui` 0.37 / `wgpu` workstation.
- [x] 2D XY toolpath visualizer (feed vs rapid, bed outline, start/end).
- [x] Hardware status cards, scope waveform viewer, and logic trace HUD.
- [x] Machines tab lists the seven bench sources. The capture command is the CLI, not a button.

### Tier 4 — Craft Menu Bar Standard, Help Suite & Hardened Verification
- [x] Universal 8-menu bar (`File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`) with `MenuBar` `switch_on_hover`.
- [x] Mandatory 5-dialog Help suite (`Command Palette...`, `Keyboard Shortcuts...`, `Project Files & Docs...`, `Licenses & Notices...`, `About MakerCraft`) + `HELP.md`.
- [x] Headless `--smoke` parity validation.
- [ ] Standalone release binary packaging and NSIS installer (re-cut after Tier 7).

### Tier 5 — Pictorial Hardware & Instrument Studio (`hardware_viz.rs`)
- [x] Vector technical diagrams rendered via `egui::Painter` for Ender-3 Printer, 3018 CNC, Oscilloscope, Logic Analyzer, Bus Pirate v4, Digital Multimeter, Function Generator, Spectrum Analyzer, and JTAG/SWD Probe.
- [x] Interactive `Machines` and `Instruments` tabs wired to `Command::dispatch` (`printer_live`, `cnc_probe`, `bus_probe`, `scope_idn`, `logic_capture`, `instrument_capture`).

### Tier 6 — Bundled Skills (`skills/`) & Local-First AI Chat Dock (`Ctrl+J`)
- [x] 8 embedded `SKILL.md` guides compiled into `makercraft-core::skills` (`workflow`, `klipper-printer`, `grbl-cnc`, `oscilloscope`, `logic-analyzer`, `bus-pirate`, `vienna-makerspaces`, `buying-guide`).
- [x] Served over MCP `resources/list` + `resources/read` (`skill://`), `makercraft_skill_read`, CLI `makercraft-mcp skills`, and `Help -> Project Files & Docs -> Skills`.
- [x] Local-first AI Chat Dock (`Ctrl+J`) supporting Ollama, LM Studio, and OpenAI-compatible endpoints with zero fake fallback text.

### Tier 7 — Vienna Makerspaces Reference & Machine Buying Guide
- [x] Dedicated `Vienna & Buying` tab with verified Vienna makerspaces (Metalab, Happylab, Maker Austria), prep checklist, and hardware buying guide.
- [x] Expanded printer firmware probes (`printer_octoprint`, `printer_prusalink`, `printer_marlin`), bench SCPI probes (`dmm_scpi`, `fgen_scpi`), confirm-gated `grbl_jog`, and read-only tool calling in the `Ctrl+J` AI Chat Dock (25 MCP tools).

### Tier 8 — Real Bench Setup, Gear Profiles & Live HUDs
- [x] Persistent `bench.json` with gear/location profiles ("Apartment", "Home Den", "Happylab Wien", "Metalab"), auto-detected COM ports (`serialport::available_ports()` / `list_ports`), saved LAN/serial endpoints, and makerspace machine profiles (`Prusa XL`, `Happylab Portal CNC`, `Happylab CO2 Laser`).
- [x] Live instrument HUDs (DMM readout, Fgen frequency/Vpp readout, multi-channel logic timing diagram) in `Instruments` tab.

### Tier 9 — Multi-Discipline Project Workspace, BOM & Batch STL Auditor
- [x] Open any hardware project folder (verified against `organcraft/hardware/pedalboard`: 11 STLs, 184 printed parts, 789.4 g PETG, 100% watertight & bed-fit) combining BOM CSV, `stl/`, `drawings/`, docs, and `firmware/`.
- [x] Interactive BOM / cut-list tracker (`wood`, `steel`, `printed`, `buy`) with status & location tags (`Home` / `Happylab` / `Metalab`) in `Project & BOM` tab.
- [x] Batch STL auditor (`project_inspect`, `batch_stl_audit`) with watertightness, volume, mass/cost, bed-fit, and one-click 3D preview.

### Tier 10 — 2D Fabrication (DXF/SVG) & Makerspace Export Packs
- [x] Native ASCII DXF 2D parser/viewer (`LINE`, `CIRCLE`, `ARC`, `LWPOLYLINE`) with hole-diameter audit and CNC/laser bed fit (`dxf_inspect`, verified against `base_layout_30.dxf`: 1134.0 x 780.0 mm, 90x Ø4.0 mm holes, fits Happylab Portal CNC).
- [x] Makerspace USB-stick export pack builder (`makerspace_pack`, `DXF & Calc` tab) generating `MAKERSPACE_CHECKLIST.md` + preflighted STLs/DXFs/BOM.

### Tier 11 — Embedded Bring-Up & Live Job Execution
- [x] Built-in USB-UART serial console (`serial_exchange`) + RP2040 UF2 / `probe-rs` / `elf2uf2-rs` / `picotool` / `esptool` probe (`mcu_probe`) and confirm-gated UF2 flasher (`mcu_flash_uf2` with `INFO_UF2.TXT` guard) in `Bring-Up & Jobs` tab.
- [x] Safety-linted, confirm-gated G-code upload to Moonraker/OctoPrint/PrusaLink (`printer_upload_gcode`) and line-by-line GRBL G-code streaming (`grbl_stream_gcode`).

### Tier 12 — Maker Calculators & Release Packaging
- [x] Feeds & speeds (`calc_feeds_speeds`), ISO metric/wood screw drill table (`calc_screw_drills`), LED/voltage-divider electronics helper, and Hall-magnet axial field B(z) (`calc_hall_magnet`).
- [ ] Release NSIS installer + `.mcpb` bundle.
