# MakerCraft

**Check a job before you cut or print it.** Preview G-code and STL files in 3D, lint them against your machine's limits, and lay out laser parts with the kerf included.

**[Download for Windows](https://github.com/sandraschi/makercraft/releases/latest)** (free, open source, no account; the `setup.exe` needs no admin rights)

![MakerCraft 3D viewer in dark theme: calibration part and toolpath on a 3018 CNC bed](assets/screenshot-dark.png)

*The built-in sample part and toolpath, v0.4.0 (dark theme; [light theme screenshot](assets/screenshot-light.png)).*

![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)
![Rust 1.90+](https://img.shields.io/badge/rust-1.90%2B-orange?logo=rust)
![MCP stdio](https://img.shields.io/badge/MCP-stdio-purple)
![ArtCraft harness](https://img.shields.io/badge/ArtCraft-harness-green)

> **User Guide & Owner's Manual**: Start with the task-oriented [**User Guide**](docs/guide/index.md), or download the offline [**EPUB 3 e-book**](docs/booklet/makercraft-manual-v0.3.0.epub) (Apple Books, Kindle, Kobo, Calibre) · [**Print-Ready A5 PDF**](docs/booklet/makercraft-manual-v0.3.0.pdf) · [`.designcraft`](docs/booklet/makercraft-manual-v0.3.0.designcraft)
>
> **Sub-Guides**: [Workshop & Machines](docs/01_workshop_and_machines.md) · [G-Code Safety & Preview](docs/02_gcode_safety_and_preview.md) · [Bench Instruments & Skills](docs/03_bench_instruments_and_skills.md) · [CLI & 92-Tool MCP](docs/04_cli_and_mcp.md)

## Install

Tell Claude, Cursor, Antigravity, or OpenCode: **Install makercraft from github sandraschi.**

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\install-craft.ps1
```

Installs the Windows app and the CLI (Start Menu shortcut, CLI on the user PATH). `-RegisterClients` also registers the MCP exe with the IDEs that are installed. `-Clients cursor,claude-desktop` limits that list. `-Mcpb` installs the Claude Desktop extension bundle.

### macOS and Linux (build from source)

Windows-specific tooling (`scripts/install-craft.ps1`, NSIS installer, Zadig/WinUSB drivers) applies only on Windows. On macOS and Linux, build the workspace directly with Rust 1.90+:

```bash
cargo build --release --workspace
./target/release/makercraft          # native desktop GUI
./target/release/makercraft-cli status
./target/release/makercraft-mcp mcp  # JSON-RPC 2.0 stdio MCP server
```

- **Serial & USB access (Linux):** add your user to `dialout` (Debian/Ubuntu) or `uucp` (Arch) and install `udev` rules for USBTMC/sigrok devices instead of Zadig/WinUSB.
- **Serial & USB access (macOS):** USB-serial devices appear under `/dev/cu.usb*`; install optional CLI tools (`prusa-slicer`, `sigrok-cli`, `uv`) via Homebrew.

## Feature Matrix (v0.4.0)

| Area | Status | Notes |
|---|---|---|
| G-code parser, 2D/3D preview & safety linter | **Real** | Modal G0/G1/G2/G3, envelope/plunge/feed/temp gates; tested in CI |
| 3D print plate packing & PrusaSlicer CLI | **Real (slicer verified)** | Run against PrusaSlicer on 2026-12-28; not yet physically printed |
| Laser workbench & 2.5D milling CAM | **Files only** | Generates nested sheets, kerf coupons, linted GRBL; not cut on live hardware yet |
| Bench DSP (waveform, UART/SPI/I2C, VCD) | **Real (in Rust)** | Pure-Rust decode/measure/export; `instrument-capture` writes labelled demo files (Tier 11 simulated only) |
| Live printer/CNC/SCPI probes & GRBL jog | **Real (confirm-gated)** | Motion/uploads require explicit `confirm: true`; CI runs offline/demo only |
| MCP server (`makercraft-mcp`) | **Real (94 tools)** | Full MCP 2026-07-28, explicit tool annotations, folder lock, `--compact` core mode |
| Desktop UI, skins, i18n & accessibility | **Real** | 7 locales (`en/de/fr/es/ja/ko/zh`) + CJK fonts, WCAG AA skins, `Ctrl`+wheel & `Ctrl+=/-` zoom, Bench Mode |

**MakerCraft** is an ArtCraft-tier local-first digital fabrication bench and instrument studio connecting 3D printers, CNC routers, and hardware protocol debuggers into a unified desktop and agentic interface.

Features:
- **Real G-code Parser**: Modal G0/G1, G90/G91 absolute/relative, G20/G21 units, G2/G3 arc notice, `;` + `(...)` comments.
- **Safety Linter with Teeth**: Envelope gates, rapid-plunge errors, depth limits, feedrate + nozzle-temp gates. `passes_safety` is real.
- **Machine Profiles**: 3018-class CNC (300x180x45, GRBL 1.1h) and Ender-3-class printer (220x220x250, Klipper) - the declared reference rig.
- **2D Toolpath Preview**: Top-down XY, feed vs rapid coloring, wheel zoom + drag pan, bed outline, start/end dots.
- **Klipper / Moonraker 3D Printing**: Direct feedrate, temperature, and kinematic monitoring.
- **GRBL CNC Router Control**: Toolhead coordinates, spindle speed, sub-zero plunge safety linting.
- **Bus Pirate Protocol Bridge**: Real-time pin logic level and pullup voltage monitoring.
- **Bench capture**: `makercraft-mcp instrument-capture` writes a labelled demo file for the oscilloscope, logic analyzer, multimeter, function generator, spectrum analyzer, JTAG/SWD adapter, and Bus Pirate. It does not drive hardware.
- **Pictorial Hardware & Workshop Studio**: Interactive **Workshop** panorama (`Workshop` tab) depicting the 2-bay Maker's Workshop (Fabrication Bench with Ender-3, 3018 CNC, HEPA vac, and clickable E-stop + ESD Electronics Workbench with pegboard, scope, function generator, spectrum analyzer, logic analyzer, Bus Pirate, DMM, and JTAG/SWD), plus individual device cards in **Machines** and **Instruments** wired to `Command::dispatch`.
- **Bundled Skills & Local-First AI Chat (`Ctrl+J`)**: 8 embedded `SKILL.md` guides (`workflow`, `klipper-printer`, `grbl-cnc`, `oscilloscope`, `logic-analyzer`, `bus-pirate`, `vienna-makerspaces`, `buying-guide`) served over MCP `resources/list`, `makercraft_skill_read`, CLI `skills`, and used as the preprompt for the in-app AI Chat Dock (Ollama / LM Studio / OpenAI-compatible).
- **Laser workbench**: a DXF, SVG or PDF page becomes nested sheets and a job card, with kerf from the project's own measurements, a kerf coupon and a finger-joint box generator. Files only; nothing was cut on a machine yet and the colour convention is unconfirmed.
- **2.5D milling**: outside and inside profiles with holding tabs and lead-in, pockets with islands, drilled holes, ramp entry and an optional finishing pass, one linted GRBL program from DXF, SVG or PDF; tool library with rule-of-thumb feeds, and a Milling page in the app. Not run on a machine yet.
- **Catalog**: how-tos, a cookbook, outside references, workflows and skins as packs, with a Catalog page that shows formatted pages and applies skins, search, per-kind checks and a link checker (`makercraft-mcp catalog list|search|check`). Three how-tos, one cookbook and ten references ship; every page states what it rests on.
- **Makerspaces & Buying Guide**: the **Makerspaces & Buying** page shows the makerspaces of your home city with source and date of every fact. Correct what you find different on site and share a city as a folder. Vienna, London, Paris and New York are prepared; **Find my city** looks up any other city in OpenStreetMap and fablabs.io. Plus practical hardware buying advice.
- **Craft Menu Bar & 5-Item Help Suite**: Universal 8-menu bar (`File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`) with `Command Palette...` (`Ctrl+K`), `Keyboard Shortcuts...` (`F1`), `Project Files & Docs...` (with Skills viewer & `HELP.md`), `Licenses & Notices...`, and `About MakerCraft`.
- **MCP**: `makercraft-mcp mcp` speaks JSON-RPC 2.0 on stdin and stdout (94 tools + `skill://` resources, including data packs, build manifests, build gates, build book, city-pack capability planner, gate-locked build kanban, CO2 laser workbench, 2.5D CAM DXF peck-drilling, SQLite job queue, bench waveform/UART/SPI DSP & VCD export, inspectable agentic workflows, onboarding tool probe, G-code v2 layer/diff analysis, geometry source adapters, slicer orchestration, first-article metrology, and device test bench (`packs_list`, `pack_read`, `build_show`, `build_gates`, `gate_run`, `build_book`, `build_plan`, `build_kanban`, `laser_material_check`, `laser_preflight`, `cam_drill_dxf`, `job_queue_add`, `job_queue_list`, `job_queue_update`, `bench_measure_waveform`, `bench_decode_uart`, `bench_decode_spi`, `bench_export_vcd`, `workflows_list`, `workflow_plan`, `onboarding_probe`, `gcode_layers`, `gcode_diff`, `geometry_sources`, `geometry_regenerate`, `slicer_probe`, `slicer_pack`, `slicer_slice`, `metrology_record`, `metrology_report`, `device_bench_probe`, `firmware_build`, `midi_verify`; see [docs/PACKS.md](docs/PACKS.md)), OctoPrint/PrusaLink/Marlin printer probes, DMM/Fgen SCPI probes, confirm-gated GRBL jog & streaming, safety-linted printer G-code upload, serial console & RP2040/MCU flasher, project/BOM/batch-STL inspection, DXF preflight, Makerspace USB-stick pack builder, and maker engineering calculators). The window label `14130` is not a listening server.

Reference rig (all lint bounds are tested against this):
`Ender-3 class Klipper/Moonraker 220x220x250 + 3018 class GRBL 1.1h 300x180x45 + Bus Pirate v4 @3.3V`

---

## Workspace Architecture

> **Operator Guide:** See [`HELP.md`](HELP.md) for the quickstart tour, keyboard shortcuts, CLI/MCP cheatsheet, and safety rules.

1. [`crates/makercraft-hal`](crates/makercraft-hal/README.md): Hardware abstraction interfaces for Klipper, GRBL, Bus Pirate, SCPI/USBTMC scopes, and sigrok logic analyzers.
2. [`crates/makercraft-core`](crates/makercraft-core/README.md): Real G-code parser, safety linter, machine profiles, job estimation, and 8 embedded skills (`skills.rs`).
3. [`crates/makercraft-mcp`](crates/makercraft-mcp/README.md): CLI plus the stdio MCP server (`makercraft-mcp`, 94 tools + `skill://` resources).
4. [`crates/makercraft-app`](crates/makercraft-app/README.md): Native GUI (`eframe`/`egui`, tabs: Workshop / Preview / Safety / Machines / Instruments / G-code / Makerspaces & Buying, plus `Ctrl+J` AI Chat Dock) and CLI (`makercraft-cli`).

---

## Verification & Usage

```powershell
# Run test suite
cargo test

# Headless smoke test
./target/debug/makercraft.exe --smoke

# CLI Telemetry + lint (CNC default, --profile printer for Ender-3)
./target/debug/makercraft-cli.exe status
./target/debug/makercraft-cli.exe lint sample.gcode
./target/debug/makercraft-cli.exe check sample.gcode   # exit 2 when unsafe (CI gate)
./target/debug/makercraft-cli.exe estimate sample.gcode --profile printer
./target/debug/makercraft-mcp.exe instrument-sources
./target/debug/makercraft-mcp.exe instrument-capture oscilloscope --dir $env:TEMP\makercraft-captures
./target/debug/makercraft-mcp.exe skills list
./target/debug/makercraft-mcp.exe skills export --to .cursor\skills
```

## Status (v0.4.0 - 30 December 2026)

**Does today:** G-code lint, printer probes (Moonraker/Klipper, OctoPrint, PrusaLink, Marlin), GRBL CNC probe & confirm-gated jog/zero, scope/DMM/function-generator SCPI probes, logic & Bus Pirate probes, demo capture files for seven bench sources (simulated only), pure-Rust bench DSP (waveform, UART/SPI/I2C, VCD export), Universal 8-menu bar + 5-item Help suite (`HELP.md`), pictorial vector diagrams for all 9 hardware devices, 8 bundled skills (`skill://` MCP resources + `makercraft_skill_read`), local-first AI Chat Dock (`Ctrl+J`) with read-only tool calling, full 7-locale i18n with CJK fonts, WCAG AA skins + Bench Mode, and the Makerspaces + Buying Guide tab (Vienna, London, Paris, New York built-in packs + OpenStreetMap/fablabs.io city lookup).

**Added on 27 December 2026:** slicing a whole project plate by plate through PrusaSlicer, regenerating geometry with an audit of what changed, checking the size, weight and runtime limits of a build, and I2C decode from a VCD capture. Slicing was run with a real PrusaSlicer on 28 December; nothing has been printed yet. Current status per tier: [docs/TIERED_PLAN.md](docs/TIERED_PLAN.md).

**Still open:** live hardware readings inside the capture file for the spectrum analyzer and JTAG adapter; Tier 8+ bench config, project/BOM/batch-STL workspace, DXF/SVG 2D viewer, serial monitor, and re-cutting the release NSIS installer.

**Non-goals:** no hardware in CI. Heaters, spindles, and motion stay behind a confirm gate. `instrument-capture` does not drive an output or flash a chip.

## Companion hardware - OrganCraft

[OrganCraft](https://github.com/sandraschi/organcraft) carries two open hardware designs meant to be built in a Vienna makerspace with MakerCraft as the bench: a DIY MIDI pedalboard (`hardware/pedalboard/`) and a key clicker for sampling real organs (`hardware/clicker/`). `makercraft-mcp project-inspect <folder>` audits their cut lists, STLs, drawings and firmware. See [docs/ORGANCRAFT.md](docs/ORGANCRAFT.md) for the commands, the current results and the makerspace split.

## Lineage - the Storytold craft-app pattern

Storytold ArtCraft ([storytold/artcraft](https://github.com/storytold/artcraft) - "the IDE for artists") was the starting point. The 16 craft apps in the Storytold stable each ship one binary that is both the human CLI and the agent MCP server (stdio), headless-first, with `run.json` + report artifacts. That modus operandi and harness is what this repo implements; the code here is independent, the pattern is shared.
