# MakerCraft - Tiered Execution Plan

**Parent Standard:** [`RUST_ARTCRAFT_STANDARD.md`](../../mcp-central-docs/standards/RUST_ARTCRAFT_STANDARD.md)  
**Menu Bar Standard:** [`CRAFT_MENU_BAR_STANDARD.md`](../../mcp-central-docs/standards/rust-artcraft/CRAFT_MENU_BAR_STANDARD.md)  
**Architecture Model:** 4-Tier ArtCraft Incremental Delivery, then buildout tiers 13 to 17  
**Status:** Active  
**Last updated:** 2026-12-24

This file is the one place that says what is built and what comes next. Tiers 1 to 12 are the
foundation and are finished. Tiers 13 to 17 are the buildout: they group the extensions E0 to
E20 from [`ANALYSIS_AND_ROADMAP_40K.md`](ANALYSIS_AND_ROADMAP_40K.md) by the pathway each one
serves. The roadmap keeps the reasoning, budgets and acceptance checks; this file keeps the
status.

**Measured on 2026-12-28:** 56,013 lines of Rust under `crates/` (every `.rs` file, tests included), 458 passing
workspace tests, 92 MCP tools, release v0.4.0 (2026-12-21).

**How status was set:** for tiers 13 to 17 a ticked box means the roadmap's progress log or the
changelog records it and the module exists in the source today. Behaviour was not run again
for this update. An open box means it is in the extension's scope and no record of it was
found; a few of those may exist unrecorded.

---

## Architecture Flow

```
Tier 1: Core Engine ──> Tier 2: MCP / CLI ──> Tier 3: Desktop UI ──> Tier 4: Menu Bar, Help & Packaging
(makercraft-core)       (makercraft-mcp)       (makercraft-app)       (Hardened Workstation)
```

---

## Tier Specifications

### Tier 1 - Core Toolpath & Machine Engine (`makercraft-core`)
- [x] G-code modal parser (`G0/G1`, `G90/G91`, `G20/G21`, `G2/G3`).
- [x] Deterministic safety envelope linter (rapid plunge, CNC depth, over-temp).
- [x] Travel distance and time estimator.
- [x] Bench HAL drivers: Moonraker HTTP, GRBL serial, Bus Pirate, USBTMC scope, sigrok logic.
- [x] `#![forbid(unsafe_code)]` and zero-panic clippy lints.

### Tier 2 - Headless Driver & stdio MCP (`makercraft-mcp`)
- [x] Unified CLI `makercraft-cli` with `--json` output.
- [x] Stdio server communicating over JSON-RPC 2.0 (17 tools at the time, including `instrument.sources` and `instrument.capture`; 71 tools on 2026-12-24).
- [x] Hardware simulation and demo fallback testing without real benches in CI.
- [x] Headless `--smoke` verification without window initialization.

### Tier 3 - Desktop Workstation UI (`makercraft-app`)
- [x] Immediate-mode `egui` 0.37 / `wgpu` workstation.
- [x] 2D XY toolpath visualizer (feed vs rapid, bed outline, start/end).
- [x] Hardware status cards, scope waveform viewer, and logic trace HUD.
- [x] Machines tab lists the seven bench sources. The capture command is the CLI, not a button.

### Tier 4 - Craft Menu Bar Standard, Help Suite & Hardened Verification
- [x] Universal 8-menu bar (`File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`) with `MenuBar` `switch_on_hover`.
- [x] Mandatory 5-dialog Help suite (`Command Palette...`, `Keyboard Shortcuts...`, `Project Files & Docs...`, `Licenses & Notices...`, `About MakerCraft`) + `HELP.md`.
- [x] Headless `--smoke` parity validation.
- [x] Standalone release binary packaging and NSIS installer (re-cut after Tier 7): release v0.4.0 carries `makercraft.exe`, `makercraft-cli.exe`, `makercraft-mcp.exe`, `makercraft-0.4.0-setup.exe` and a portable zip.

### Tier 5 - Pictorial Hardware & Instrument Studio (`hardware_viz.rs`)
- [x] Vector technical diagrams rendered via `egui::Painter` for Ender-3 Printer, 3018 CNC, Oscilloscope, Logic Analyzer, Bus Pirate v4, Digital Multimeter, Function Generator, Spectrum Analyzer, and JTAG/SWD Probe.
- [x] Interactive `Machines` and `Instruments` tabs wired to `Command::dispatch` (`printer_live`, `cnc_probe`, `bus_probe`, `scope_idn`, `logic_capture`, `instrument_capture`).

### Tier 6 - Bundled Skills (`skills/`) & Local-First AI Chat Dock (`Ctrl+J`)
- [x] 8 embedded `SKILL.md` guides compiled into `makercraft-core::skills` (`workflow`, `klipper-printer`, `grbl-cnc`, `oscilloscope`, `logic-analyzer`, `bus-pirate`, `vienna-makerspaces`, `buying-guide`).
- [x] Served over MCP `resources/list` + `resources/read` (`skill://`), `makercraft_skill_read`, CLI `makercraft-mcp skills`, and `Help -> Project Files & Docs -> Skills`.
- [x] Local-first AI Chat Dock (`Ctrl+J`) supporting Ollama, LM Studio, and OpenAI-compatible endpoints with zero fake fallback text.

### Tier 7 - Vienna Makerspaces Reference & Machine Buying Guide
- [x] Dedicated `Vienna & Buying` tab with verified Vienna makerspaces (Metalab, Happylab, Maker Austria), prep checklist, and hardware buying guide.
- [x] Expanded printer firmware probes (`printer_octoprint`, `printer_prusalink`, `printer_marlin`), bench SCPI probes (`dmm_scpi`, `fgen_scpi`), confirm-gated `grbl_jog`, and read-only tool calling in the `Ctrl+J` AI Chat Dock (25 MCP tools).

### Tier 8 - Real Bench Setup, Gear Profiles & Live HUDs
- [x] Persistent `bench.json` with gear/location profiles ("Apartment", "Home Den", "Happylab Wien", "Metalab"), auto-detected COM ports (`serialport::available_ports()` / `list_ports`), saved LAN/serial endpoints, and makerspace machine profiles (`Prusa XL`, `Happylab Portal CNC`, `Happylab CO2 Laser`).
- [x] Live instrument HUDs (DMM readout, Fgen frequency/Vpp readout, multi-channel logic timing diagram) in `Instruments` tab.

### Tier 9 - Multi-Discipline Project Workspace, BOM & Batch STL Auditor
- [x] Open any hardware project folder (verified against `organcraft/hardware/pedalboard`: 11 STLs, 184 printed parts, 789.4 g PETG, 100% watertight & bed-fit) combining BOM CSV, `stl/`, `drawings/`, docs, and `firmware/`.
- [x] Interactive BOM / cut-list tracker (`wood`, `steel`, `printed`, `buy`) with status & location tags (`Home` / `Happylab` / `Metalab`) in `Project & BOM` tab.
- [x] Batch STL auditor (`project_inspect`, `batch_stl_audit`) with watertightness, volume, mass/cost, bed-fit, and one-click 3D preview.

### Tier 10 - 2D Fabrication (DXF/SVG) & Makerspace Export Packs
- [x] Native ASCII DXF 2D parser/viewer (`LINE`, `CIRCLE`, `ARC`, `LWPOLYLINE`) with hole-diameter audit and CNC/laser bed fit (`dxf_inspect`, verified against `base_layout_30.dxf`: 1134.0 x 780.0 mm, 90x Ø4.0 mm holes, fits Happylab Portal CNC).
- [x] Makerspace USB-stick export pack builder (`makerspace_pack`, `DXF & Calc` tab) generating `MAKERSPACE_CHECKLIST.md` + preflighted STLs/DXFs/BOM.

### Tier 11 - Embedded Bring-Up & Live Job Execution
- [x] Built-in USB-UART serial console (`serial_exchange`) + RP2040 UF2 / `probe-rs` / `elf2uf2-rs` / `picotool` / `esptool` probe (`mcu_probe`) and confirm-gated UF2 flasher (`mcu_flash_uf2` with `INFO_UF2.TXT` guard) in `Bring-Up & Jobs` tab.
- [x] Safety-linted, confirm-gated G-code upload to Moonraker/OctoPrint/PrusaLink (`printer_upload_gcode`) and line-by-line GRBL G-code streaming (`grbl_stream_gcode`).

### Tier 12 - Maker Calculators & Release Packaging
- [x] Feeds & speeds (`calc_feeds_speeds`), ISO metric/wood screw drill table (`calc_screw_drills`), LED/voltage-divider electronics helper, and Hall-magnet axial field B(z) (`calc_hall_magnet`).
- [x] Release NSIS installer + `.mcpb` bundle: both are assets of release v0.4.0 (`makercraft-0.4.0-setup.exe`, `makercraft-v0.4.0.mcpb`).

---

## Buildout tiers (extensions E0 to E20)

Scope, line budgets and the full acceptance check of each extension are in the roadmap,
sections 7 and 14.10. "Accepts when" below is that check in short. Nearly every extension has
its first slice; what none of the pathways has yet is a run to the end on real hardware.

### Tier 13 - Build spine and pedalboard to first key (pathway P1)

Ends with one pedalboard key built, measured and playing a note.

**E0 Pack system** - Partial. Accepts when: the app is complete with no pack, and adding a folder adds a city or a build with no Rust change.
- [x] Pack loader, manifest validation, layering (built in, user, project), fact files, `packs_list` / `pack_read`, first Vienna pack as data (slice 1).
- [x] Build manifests: `build.toml` and `assemblies/*.toml`, `build_show`; the pedalboard manifest loads from organcraft (slice 2).
- [ ] Vienna and pedalboard text still compiled into the Rust source and the bundled skill moves into packs.
- [x] The `Vienna & Buying` tab reads the pack. Now `Makerspaces & Buying`, for the home city.
- [x] Home city setting, no fallback to Vienna; `Find my city` search saved as an unconfirmed pack ([CITIES.md](CITIES.md) steps 1 and 2).
- [x] Prepared packs for London, Paris and New York ([CITIES.md](CITIES.md) step 3), desk review only.
- [x] Corrections marked as seen on site, packs shared as a folder ([CITIES.md](CITIES.md) step 4).
- [ ] Typed content for the `machine`, `material` and `recipe` pack kinds.

**E1 Build gates and project state** - Partial. Accepts when: changing one STL turns `printable` and everything after it stale.
- [x] Seven gates per assembly, append-only `journal/gates.jsonl` with input hashes, staleness (slice 1).
- [x] Checks for `geometry_ready`, `printable`, `toolpath_safe`, `sliced`, `fits`, `bring_up`; gate dashboard in the Project tab (slice 2 and the P1 wiring).
- [ ] A check for the `fabricated` gate.

**E2 Geometry source adapters** - Partial. Accepts when: a parameter change in a SolidCraft script regenerates the STL and re-audits it in one command.
- [x] `GeometrySource` trait with generator script, SolidCraft and CADCraft adapters, staleness, confirm-gated `geometry_regenerate` (slice 1).
- [x] SolidCraft adapter matches `solidcraft-cli` (2026-12-19).
- [x] StencilCraft adapter: `.stencilcraft` to DXF or a plotter file (2026-12-24).
- [ ] `cadcraft-cli` is found through its installed location, not only on PATH.
- [ ] Mesh adapters to codecad-mcp, freecad-mcp and qcad-mcp.
- [x] Regenerate and re-audit as one command: `geometry regenerate --audit` (2026-12-27; proven with a small Python generator, not with SolidCraft or the pedalboard).

**E3 Slicer orchestration** - Partial. Accepts when: the pedalboard yields N plate G-codes with real print hours, all through `gcode_check`.
- [x] PrusaSlicer and OrcaSlicer probe, plate packer (184 pedalboard parts on 4 plates), G-code metadata parser, confirm-gated `slice_stl` (slice 1).
- [x] Slicing per plate: bed and height from the machine profile, a slicer `.ini` for the rest, every G-code file through the safety check, `plates/plates.json` read by the `sliced` gate (2026-12-27; tested with a stand-in for the slicer).
- [ ] Material mapped to a slicer configuration; today it comes from the `.ini`.
- [x] A run with a real PrusaSlicer for the pedalboard (2026-12-28, version 2.9.8, on a copy): 184 parts on 4 plates, all through the safety check. 78.5 h with bare defaults; 25.5 h and 674 g PLA when sliced by hand with Prusa's MK4S profile.
- [x] The safety check reads files made with Prusa's own profiles (2026-12-28).
- [ ] `slicer plates` uses the printer profiles that PrusaSlicer brings along, so no exported `.ini` is needed.
- [x] The `sliced` gate goes stale when the G-code or the plate record changes, not only the parts (2026-12-27).

**E8 First article and metrology** - Partial. Accepts when: printing 28 spacers is blocked until one measured spacer is recorded as fitting the rod.
- [x] `journal/metrology.jsonl`, hole-shrink compensation hints, "one before many" guard (slice 1).
- [ ] Fit coupons requested through E2 parameters.
- [ ] One real measured part recorded.

**E10 Device test bench** - Partial. Accepts when: "press every pedal" ticks 30 notes on channel 4 and writes the result to the gate.
- [x] Tool probe, confirm-gated firmware build, 30-note MIDI note-map verifier, `journal/bring_up.jsonl` (slice 1).
- [ ] Live USB MIDI monitor.
- [ ] The run on the real pedalboard controller.

### Tier 14 - Model to printed part (pathway P2)

Shares E2 and E3 with Tier 13.

**E6 Job queue and machine sessions** - Partial. Accepts when: a plate goes from queue to "done" with a journal entry, on real hardware.
- [x] SQLite queue with outcome notes, confirm-gated pause and cancel (slice 1).
- [ ] Live progress from Moonraker, OctoPrint, PrusaLink and GRBL.
- [ ] Webcam snapshot where the printer offers one.
- [ ] One job on a real printer.

**E4 G-code engine v2** - Partial. Accepts when: per-layer time and material match the slicer's own numbers within a stated tolerance.
- [x] Per-layer statistics and G-code diff (slice 1).
- [x] R-form arcs, checked along the curve (2026-12-26).
- [ ] Firmware flavours (Klipper, Marlin, GRBL).
- [ ] 3MF and STEP bounding data.
- [ ] The comparison against a slicer's numbers.

### Tier 15 - Makerspace and laser day (pathway P4)

The pathway most other people will use: arrive at the makerspace with a file that works first time.

**E9 Capability planner on city packs** - Partial. Accepts when: the pedalboard produces a per-location plan with the briefings to book first, and a second city loads from data alone.
- [x] Part routing across the home bench and a city pack's spaces, briefings, USB files; checked on Vienna and a data-only second city (slice 1).
- [ ] Visit plan.
- [ ] Other cities: home city, search for makerspaces, prepared packs. Proposal: [CITIES.md](CITIES.md).
- [ ] Cost roll-up over all BOM categories.

**E12 Laser workbench** - Partial. Accepts when: a finger-joint box goes from SolidCraft or DXF to a Happylab-ready file and job card, a PVC job is refused, and the first cut fits.
- [x] Material allow and deny list, DXF and SVG preflight (bed fit, unconverted text, Trotec colours), one-page job card (slice 1).
- [x] SVG size read from the `svg` tag, so oversized SVGs are refused (2026-12-24).
- [x] Repair of the usual faults: doubled lines removed, loose segments joined and closed, units not stated and live text named, open outlines reported with where the gap is, stroke width set on export (`laser_job`, 2026-12-24).
- [x] Cut, score and engrave as named operations, decided from layer name, fill and colour; the colours a machine wants are data applied on export (2026-12-24).
- [x] Kerf and fit coupon, kerf journal per project, kerf compensation from the measured value (`laser_kerf_coupon`, `laser_kerf_record`, `laser_kerf_list`, 2026-12-24).
- [x] True-shape nesting of copies on a sheet size with margin, gap and optional rotation, over more sheets when needed; inner cuts before outer; time estimate with its assumptions, cost only from a price the user gives (2026-12-24).
- [x] Export of each sheet as SVG or DXF plus the job card; nothing written without confirm (2026-12-24).
- [x] Finger-joint box generator; the acceptance path (box, measured kerf, nested, written, read back) is a test; a PVC job is refused (2026-12-24).
- [x] PDF import, one page at a time, with size, colours and rotation kept; also for the preflight and milling (2026-12-24, checked on 80 PDFs found under the repos folder and one printed from a browser).
- [ ] Export convention confirmed for the Happylab lasers. The file uses the usual Trotec colours and the job card marks them UNCONFIRMED until someone checks on site.
- [ ] A first cut that fits, on a real machine.
- [ ] Interlock lamps subproject ([INTERLOCK_LAMPS.md](INTERLOCK_LAMPS.md)): plan only, nothing implemented.

**E5 2.5D CAM for DXF and SVG** - Partial. Accepts when: `base_layout_30.dxf` becomes a drilling program for the Happylab portal profile that passes lint.
- [x] Peck-drilling G-code from DXF circles, run through the linter; the acceptance file passes (slice 1).
- [x] Shared 2D kernel `geom2d` (import, clean-up, parts with holes, offset, nesting, export) over the craft-libs geometry crates, used by E12 and E5; decision and pins in [DEVELOPMENT.md](DEVELOPMENT.md) (2026-12-24).
- [x] Outside and inside profiles with holding tabs and a lead-in from the waste side, pockets with islands, holes of tool size drilled, openings before outlines, conventional or climb; one linted program, not written when the lint fails (`cam_mill`, 2026-12-24).
- [x] Tool library with stock classes and a project's own `cam_tools.toml`; feeds and speeds suggested from chip load and labelled as rule-of-thumb starting values (`cam_tools`, 2026-12-24).
- [x] `base_layout_30.dxf` run through `cam mill` with the 4 mm cutter: 90 holes drilled, outline profiled with 4 tabs, lint passed (2026-12-24, file written to a scratch folder only).
- [x] Ramp entry along the path (a helix on small rings), and a finishing pass at full depth that keeps the tabs (2026-12-24).
- [ ] Rest machining, V-carving.
- [ ] A program run on a real machine. Feeds and speeds are untested.
- [x] Milling page in the app: plan, write, open in the editor and preview (2026-12-24, headless render only).

**E11 Build book** - Partial. Accepts when: organcraft's pedalboard README section is generated, not hand-kept.
- [x] Markdown build book from manifest, gates, plate plan, metrology and bring-up records; preview and writer in the app.
- [ ] Photos.
- [ ] The organcraft README section generated from it.

### Tier 16 - Board to bring-up (pathway P3)

With BoardCraft. Also needs the STEP read from E4 (Tier 14) and E10 (Tier 13).

**E7 Bench in Rust** - Partial. Accepts when: a recipe file for the pedalboard controller passes or fails the `bring_up` gate.
- [x] Waveform measurements, UART and SPI decode, VCD and CSV export (slice 1).
- [x] I2C decode from samples or a VCD file: `bench i2c` (2026-12-27; synthetic captures only).
- [ ] SWD/JTAG through an existing crate.
- [ ] Hantek over `rusb` if the protocol allows.
- [ ] Bring-up recipes with pass or fail.

### Tier 17 - Product layer

**E13 Catalog engine** - Partial. Pack kinds `howto`, `cookbook`, `reference`, `workflow`, `skin`; browser, search, link checker.
- [x] Catalog over all loaded packs: pages, reference links, workflows and skins as entries with title, summary, tags and the level a page claims (`catalog_list`, 2026-12-24).
- [x] Search: every word has to match, titles and tags weigh more, matching lines returned with line numbers (`catalog_search`, 2026-12-24).
- [x] Checks per kind (how-to steps and level, cookbook sections, reference purpose and check date, workflow shape, skin contrast of at least 4.5) and a link checker for links inside a pack, between packs and, on request, on the web; dead links are reported and kept (`catalog_check`, exit 2 on errors, 2026-12-24).
- [x] Workflow packs join the workflow list and cannot replace a built-in workflow (2026-12-24).
- [x] Catalog page in the app: search, kind filter, reader, check report; 38 catalog rows, German machine translated (2026-12-24, headless render only).
- [x] First content: 3 how-tos, 1 cookbook (laser-cut boxes), 10 references, 1 workflow, 1 skin. All pages are at level "checked by an agent against the tools"; the 10 reference links answered on 2026-12-24.
- [x] The catalog check in CI on every push, and the web links once a week in `links.yml` (2026-12-24; the weekly run has not happened yet).
- [x] The app applies a skin pack and refuses one that cannot be read (2026-12-24, headless render only).
- [x] Markdown rendering in the reader: headings, tables, code with a copy button, links inside and between packs (2026-12-24, headless render only).
- [ ] The catalog itself: the roadmap's target is about 40 skills, 60 how-tos, 10 cookbooks, 150 references, and it needs a person at a real machine.

**E14 Onboarding** - Partial.
- [x] Host tool probe (CAD, slicers, embedded toolchain, sigrok, serial ports, city packs, LLM configuration) and its card on the dashboard (slice 1).
- [ ] LLM onboarding and the first-build helper.

**E15 Dashboard and build-driven kanban** - Partial.
- [x] Gate-locked kanban cards with next-action hints, board in the Project tab (slice 1).
- [x] Welcome page, navigation sidebar, project selector and project cards (2026-12-20 and 2026-12-21).
- [x] New Project page: board, case, power, display, sensors, actuators, audio, robot type, appendages, limits, decoration (2026-12-20).
- [x] Limits entered on the New Project page are judged against measurements of the finished thing: `build limits` and a panel in the Project tab (2026-12-27, not seen in a window yet). It does not block the assembly gates, because a limit belongs to the whole thing.

**E16 Agentic workflows** - Partial.
- [x] Four inspectable workflows with confirm checkpoints, `workflows_list` / `workflow_plan` (slice 1).
- [ ] Running a workflow step by step from the app.

**E17 Advanced chat** - Planned. The chat dock of Tier 6 and its read-only tool calling of Tier 7 exist.
- [ ] Not started.

**E18 Skins, contrast gate, zoom, bench mode** - Implemented.
- [x] Skins with an automated WCAG AA contrast test, `Ctrl` + wheel zoom, Workshop Bench large-target mode.
- [x] Shared skin engine after devcraft (2026-12-20).

**E19 i18n on `craft-i18n`** - Implemented; coverage Partial. Status table: [i18n.md](i18n.md).
- [x] Catalogs `en`, `de`, `en-XA`, `ar-XB` at 630 rows each.
- [x] Covered: menu bar, main tabs, skin and zoom controls, New Project page, G-code page, status messages, workbench panels.
- [ ] Not covered: most other page content (for example the 3D viewer page), text the core returns, files the app writes.
- [ ] German reviewed by a person; `fr`, `es`, `ja`, `ko`, `zh`.

**E20 README stack and in-app help center** - Planned. `HELP.md` and the five Help dialogs of Tier 4 exist.
- [ ] Not started.

---

## Carried over: improve before extending

From roadmap section 6. Not checked again for this update except where a number is given.

- [x] Tool counts in README, PRD, CLI docs, app and the `.mcpb` manifest held to `tools/list` by a test that can also rewrite them (2026-12-27). The dated number in this plan is written by hand.
- [x] Split the app's `main.rs` (717 lines) and the core's `lib.rs` (103) by workbench and command family (2026-12-27).
- [ ] Still over the 600-line mark on 2026-12-27: `makercraft-mcp/src/main.rs` (2,595), `project_new.rs` (1,218), `gates.rs` (1,195), `hardware_viz.rs` (1,084), `packs.rs` (967), `live.rs` (958), `chat_dock.rs` (885), and eleven more between 628 and 780.
- [ ] Read and write roots for the MCP server.
- [x] R-form arcs (2026-12-26, also listed under E4).
- [ ] One hardware session with whatever is physically available, written down as a dated record.

Open decisions for Sandra are in roadmap section 10 (slicer choice, reference rig, pedalboard CAD, PRD non-goals, 2D kernel, which laser problem).

---

## Next up

The roadmap's own caution (section 14.11): the repo has breadth; what it lacks is one path walked to the end on real hardware.

1. **Tier 13 on hardware.** Every P1 extension has code. Slice one pedalboard plate, print one key, measure it, flash the controller, press the pedal. This needs the printer and the controller, so it is Sandra's session with the app, not an agent's.
2. **Review of the 2D kernel adoption.** E12, E5 and the kernel were built on 2026-12-24 on five craft-libs geometry crates adopted in one change, and `craft-pdf` was added the same day; decision 7 was taken by the agent and is recorded in [DEVELOPMENT.md](DEVELOPMENT.md). Sandra has not reviewed it.
3. **Tier 15 at a machine.** One laser job and one milled plate, to replace the unconfirmed colour convention, the assumed speeds and the rule-of-thumb feeds with measured ones. Needs a person at Happylab.
4. **Tier 17, catalog content.** The engine is there with a first handful of pages; the cookbooks and how-tos are writing that mostly needs real machine time.
5. **Open code work an agent can do:** bring-up recipes with pass or fail (E7), a check for the `fabricated` gate (E1), fit coupons (E8), firmware flavours in the G-code check (E4), read and write roots for the MCP server, the split of `makercraft-mcp/src/main.rs`.
