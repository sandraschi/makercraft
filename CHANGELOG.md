# CHANGELOG - MakerCraft

## 2027-01-01 - Unreleased: `mcp setup` is careful with client files

- **Fixed: `mcp setup` could break a Codex `config.toml`** in which the server was written with quotes or in an inline table.
- **Fixed: on Linux and macOS a private client file stays private** and keeps its owner; a linked one stays a link.
- **Fixed: a mapped network drive is refused as `--allow-path` at once.** Before, it was registered and the server could open nothing in it.
- **Changed:** when an entry is left as it was, the message says what `--force` overwrites. Removing an entry that is not there succeeds, also in a file with comments.

## 2026-12-31 - v0.4.2: Task-oriented User Guide, Help -> User Guide wiring, and rebuilt manual

- **Added:** task-oriented 8-chapter User Guide under `docs/guide/` covering G-code safety, workshop machines, laser/2.5D milling/slicing, bench DSP, CLI/MCP, and troubleshooting.
- **Added:** `Help -> User Guide...` menu item in `makercraft-app` opening the local `docs/guide/index.md` (with GitHub fallback).
- **Updated:** rebuilt the offline PDF and EPUB 3 Owner's Manual (`docs/booklet/`) directly from `docs/guide/`.

## 2026-12-30 - v0.4.1: Storytold Community Beta readiness, plywood kit engines, and 8 starter builds

- **Fixed (BUG-141): fresh Windows startup and console flash.** Release builds on Windows now statically link the C runtime (`+crt-static` in `.cargo/config.toml`) so `VCRUNTIME140.dll` is not required on a clean Windows PC, and `makercraft.exe` uses `windows_subsystem = "windows"` in release builds so no black console window opens beside the app.
- **Added: 3D STL to interlocking plywood kit slicer (`laser_waffle.rs`, MCP tool `laser_waffle_slice`).** Slices any `.stl` into X/Y interlocking waffle ribs with kerf-compensated half-lap slots or Z-stacked contour slices with alignment dowel holes, packed onto plywood sheets with hairline SVG, R12 DXF, optional breakaway fret tabs, and an assembly guide.
- **Added: declarative parametric plywood kit generator (`laser_kit.rs`, MCP tool `laser_kit_generate`).** Compiles tab-and-slot plates, living-hinge bend zones, and true involute spur gears (with `gear_clock` and `hinge_box` presets) into kerf-compensated fretboards (94 MCP tools total).
- **Added: 8 starter build packs under `packs/`** linked from the Project page (`interlock-lamp`, `yahboom-dock`, `esp32-field-box`, `macro-pad`, `desk-weather-station`, `fume-extractor`, `filament-drybox`, `cnc-touch-probe`).
- **Added: Storytold Beta repo gates and cross-platform packaging.** Added `cargo xtask ci`, `deny.toml` SPDX allowlist, live dark and light screenshots (`assets/screenshot-dark.png`, `assets/screenshot-light.png`), `--skin` CLI flag, keyboard UI zoom (`Ctrl+=`/`Ctrl+-`/`Ctrl+0`), Linux `.tar.gz`/`.desktop` and macOS `.app` packaging scripts, and `.github/workflows/release.yml` with `SHA256SUMS.txt`.
- **Added: full 7-locale i18n (`en`, `de`, `fr`, `es`, `ja`, `ko`, `zh`) with CJK fonts** and unified `SkinPalette` chrome across all views.

## 2026-12-28 - MCP: the folder lock holds, sending needs a confirm

- **Fixed: the folder lock (`--allow-path`) leaked.** A path starting with `http://`, text after `#` in a file name, a
  relative output folder, or a tool's own default place could lead outside. All of these are now refused.
- **Fixed: `mcp setup` registered a client without the lock** and the other start options it was given.
- **Fixed: `logic_usb` started any program a client named.** Only `sigrok-cli` or `SIGROK_CLI` is started now.
- **Changed: three tools need `confirm=true`:** `serial_exchange` when it sends a line, `makerspace_pack` and
  `instrument_capture`. Without it they show what they would do.
- **Fixed: failures were reported as success,** so a batch went on after a failed machine step. A confirmed jog now
  counts only when GRBL answers `ok`, and streaming stops at the first line without one.
- **Fixed: listing the job queue created it.**

## 2026-12-28 - Makerspaces of any city

- **Added: a home city.** Chosen on the Makerspaces page, in the welcome window, with `city home <id>` or
  the tool `city_set_home`; "no city" is a choice too. The build planner uses it.
- **Changed: nothing falls back to Vienna any more.** Without a home city the planner sends no part to a
  makerspace and says so. **After the update, choose Vienna once** if that is your city.
- **Added: "Find my city".** Type a name, pick the place, see what OpenStreetMap and fablabs.io know, save it as
  your own city pack. Every entry is marked unconfirmed, closed and planned spaces are shown as such, and
  the planner says "ask first" for their machines.
- **Added: prepared packs for London, Paris and New York**, 14 makerspaces with machines, training, prices and laser
  material rules, each fact with its page and date. Read from web pages, not confirmed on site.
- **Added: corrections.** On the Makerspaces page you can say what is still true, correct it or add what you saw, with
  the day of your visit. It counts more than the pack, survives updates and searches, and can be taken back.
- **Added: sharing.** A city can be written to a folder and taken in from one. Before anything is taken in, the
  page shows what is new.
- **Changed: a machine someone found gone or broken** is not offered as available, even when a page of the
  makerspace still speaks of it.
- **Changed: "Vienna & Buying" is now "Makerspaces & Buying"** and shows the pack of the home city, with source,
  date and confidence of each fact. The page's Vienna text moved into the Vienna pack. It had been
  headed "Verified local workshops" with no source recorded, so it is marked unconfirmed there.
- **Added: seven tools**, `city_list`, `city_show`, `city_set_home`, `city_find`, `city_seen`, `city_export`,
  `city_import` (92 in total).
- **Changed: the Machines page** offers the spaces of the home city as locations, not a fixed Vienna list.

## 2026-12-28 - G-code page in plain words, a real slicer run, real Prusa files

- **Changed: the G-code page.** It now says what G-code is, where it comes from and what the page is
  for. The result of the safety check is a sentence, and a click
  on a problem goes to its line. The chosen line is explained word by word, in English and German.
  Files over 200 kB are shown for reading only and stay quick to scroll.
- **Added: start options.** `makercraft.exe plate.gcode` opens a file on the G-code page, `--page`
  picks any page. A file sliced for a Prusa MK4S selects that machine.
- **Fixed: files sliced with Prusa's own profiles were refused as unreadable.** Lines such as
  `M862.3 P "MK4S"`, `M84 E` and `M115 U6.5.3+12780` are read now, for these named commands only, and
  remain errors for mills and lasers. The MK4S may go 4 mm in front of its bed, where Prusa's start
  code cleans the nozzle, the XL 8 mm.
- **Fixed: ways a printer file could pass the safety check and still go somewhere else.** Printers
  run one command per line, so a second one is an error now (`M104 S0 G90`). After homing, probing,
  parking, a tool change, and at the start of a file, the place of the nozzle counts as unknown:
  relative moves, arcs and `G92` from there are errors until an absolute position is given. Mills and
  lasers keep their rules; `M84 X0 G0 X900` is now refused for them too.
- **Added: `printer-upload-gcode --profile`.** The upload was always checked for an Ender-3, so every
  MK4S file was refused. The app passes the chosen machine.
- **Fixed: `slicer plates` showed no weight** when the slicer has no filament density. It now takes
  the volume with the density of PLA and says so (`filament_from: volume_as_pla`): 812 g for the pedalboard.
- **Fixed: the preview read the whole program again for every picture.** It is read once. Above
  100,000 moves only every n-th layer is drawn, and the page says so.
- **Checked with PrusaSlicer 2.9.8:** `slicer plates` cut the pedalboard's 184 parts into 4 plates, all
  through the safety check: 78.5 h with the slicer's bare defaults. The same plates with Prusa's
  MK4S profile (0.20 mm SPEED, Generic PLA): 25.5 h and 674 g. **Not checked:** a real print.
- **Proposal:** MakerCraft for other cities, with measured numbers: [docs/CITIES.md](docs/CITIES.md).

## 2026-12-27 - Hardened MCP host on `craft-biz` + `craft-mcp-connect`

- **Changed: `makercraft-mcp` now runs on `craft-biz` + `craft-mcp-connect` (`77987aa`)** via
  `crates/makercraft-mcp/src/mcp_host.rs`, keeping the 8 MB Windows main-thread stack wrapper and
  purely synchronous execution (no Tokio runtime, `reqwest::blocking`-safe).
- **Added: MCP annotations on all 85 tools** (`ReadOnly`, `Edits`, `Files`), exact 85-tool
  default Full mode manifest parity (`makercraft_dashboard` last), `--compact` Core mode (13 tools:
  4 meta-tools + 9 core tools), `--all-tools`, `--structured`, `--param-check <off|warn|strict>`,
  `--allow-path` / `--require-allow-path` path confinement, `makercraft://status` resource,
  `makercraft://skill/{name}` + `makercraft://workflow/{id}` templates, `resources/subscribe`
  revision tracking, workflow prompts (`print-preflight`, `cnc-setup`, `bench-debug`), and
  `completion/complete`.
- **Added: loopback Streamable HTTP (`--http`, `--http-info-file`, `--http-token-file`)** and
  `makercraft-mcp mcp setup [--dry-run] [--client ...] [--force] [--remove]`.
- **Checked:** 391 workspace tests, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`
  on Rust 1.100.1 and 1.101.0, plus live stdio (Full + `--compact` + `--structured` + strict param
  check), Streamable HTTP (401/403/200/204), and `mcp setup --dry-run` probes.

## 2026-12-27 - Slicing plate by plate, regenerate and audit, limits check, I2C decode

- **Added: `slicer plates`** (`slicer_plates`). Takes the quantities from the build manifest or the
  parts list, packs the parts for the chosen printer, writes one STL per plate with every part in
  place, slices each with PrusaSlicer, runs every G-code file through the safety check and adds up
  print hours and filament. `plates/plates.json` records it, and the `sliced` gate reads that record:
  a changed part, a swapped G-code file or too few pieces is a fail.
- **Added: `geometry regenerate --audit`** (`geometry_regenerate_audit`). Says which output files a
  parameter change really touched, size and volume before and after, whether they are closed and
  fit the printer, and runs the geometry gates of the affected assemblies again.
- **Added: `build limits`** (`build_limits`) and a panel below the gates in the Project tab. The size,
  weight and runtime limits from the New Project page are now judged. Only a measurement of the
  finished thing can pass one, and it goes stale when a part changes.
- **Added: `bench i2c`** (`bench_decode_i2c`). Reads a VCD capture or sample arrays: 7 and 10 bit
  addresses, acknowledge of every byte, repeated start, clock, and what went wrong.
- **Fixed: the Run buttons of the gates panel never worked.** The panel read the assembly name from
  a field the report does not have. The `sliced` gate now also gets the chosen printer.
- **Fixed: Python generators could not use packages.** They ran in plain Python. Packages are now taken
  from a `# /// script` block in the script or a `requirements.txt` next to it.
- **Fixed: slicing with only OrcaSlicer installed** would have passed options it does not know. It now
  says that only PrusaSlicer is supported.
- **Fixed: tool counts.** The Claude Desktop bundle listed 15 tools, other places 18, 71 or 81. There
  are 85; a test compares all of them with the server's own list. The About box shows the real version.
- **Fixed: a passed `sliced` gate stayed passed** when the G-code was edited or replaced afterwards. It
  is now stale. Records from before this version do not know their G-code and count as stale: run that gate
  again.
- **Fixed: parts list quantities.** `arm.stl` could get the number of `arm_left.stl`. The row named
  after the file counts now; otherwise the only row that mentions it.
- **Fixed: a journal line cut off by a crash** also swallowed the next record. This held for the gate,
  metrology, bring-up, kerf and limits journals.
- **Changed:** `main.rs` of the app went from 2,415 to 717 lines and `lib.rs` of the core from 1,931 to
  103, moved into modules without code changes.
- **Checked:** 387 tests, slicing with a stand-in for the slicer. Independent review
  of the new modules in three rounds found 17 faults and a few smaller ones; all were fixed before the
  push. The pedalboard's 184 parts plan onto 4 plates of a Prusa MK4S. **Not checked:** a real slicer run (none is installed here), a real
  regeneration of the pedalboard (its Python packages are not installed), the new panel in a window,
  and any machine.

## 2026-12-26 - Safety: the G-code check reads every word, and a missing file is an error

- **Fixed: unsafe moves passed the check.** Only the first G or M word on a line was read, so
  `G90 G0 X900` or `N10 G0 X900` was ignored. Now every word counts: joined words (`G90G0X900`),
  repeated moves with extra words, moves before the first motion word, and text after a `;`
  inside brackets. The nozzle limit is checked wherever M104 or M109 stands on the line.
- **Fixed: a missing file was replaced by a built-in sample.** `check` then passed, and
  `grbl-stream-gcode --confirm` and `printer-upload-gcode --confirm` would have sent the sample to
  the machine. All commands that read a file now stop with exit code 2.
- **Fixed:** `check` ended with exit code 0 for a file it could not parse.
- **Changed: some programs that passed now fail.** Movement that cannot be followed is an error:
  G53, G10 and G92 when they move the origin, canned cycles (G81 and others), probing, splines,
  arcs outside the XY plane, G90.1, an axis given twice, and two moves on one line.
- **Fixed:** arcs given by radius are checked along the curve, and `G91.1` no longer switches to
  relative moves.
- **Fixed after an independent review:** the check now also refuses rapids sideways below Z0, a rapid
  plunge after homing, the point on the way home (`G28 Z-40`), bare `G92`, macros, scaling and
  rotation, M206 and similar offsets, bed temperatures above 130 C and arcs whose outermost point
  leaves the bed. An unknown machine profile is an error in the check, milling, drilling, laser,
  slicing and the gates; it used to mean the 3018 CNC. On a mill, a relative move or an arc that
  starts at the home position is refused, because that position is not known.
- **Fixed:** `grbl-stream-gcode` cut lines at a `;` inside a bracket comment and could lose a
  retract that the check had seen. It now sends exactly the checked text.
- **Fixed:** the app kept showing the last result for a program it could not read.
- **Checked:** 362 tests. **Not checked:** nothing was run on a machine.

## 2026-12-24 - PDF drawings, ramp and finishing pass, Milling page, Catalog reader and skins

- **Added: PDF import** for the laser job, the laser preflight and milling. One page at a time
  (`plan.pdf#page=2`), in millimetres, with colours, page rotation and page unit applied. White
  shapes and shapes outside the clip are left out; live text, images, gradients and cropped
  shapes are named. A shape that is filled and stroked counts once.
- **Added: ramp entry for milling**, on by default at 3 degrees, a helix on small rings;
  `--plunge` turns it off. **Changed:** programs that plunged before now ramp.
- **Added: finishing pass** (`--finish-mm`), one cut at full depth that keeps the holding tabs
  where the roughing cut left them.
- **Added: Milling page in the app**: plan, write into the project's `cam` folder, open in the
  editor and preview. The command palette also opens the Catalog now.
- **Added: formatted pages in the Catalog reader**, with links inside and between packs.
- **Added: skin packs are applied**, from the Catalog page or the View menu.
- **Added: `catalog check` in CI** on every push and a weekly check of the web links.
- **Fixed: milling did not report** live text and skipped entities of a drawing.
- **Checked:** 326 tests. A plate printed to PDF from a browser came back as 100.0 x 60.0 mm
  with cut and score lines apart. The page reader ran over 80 PDFs without a crash.
- **Not checked:** the new pages were drawn headless, not in a window. Nothing was run on a
  machine. The German rows (379 in all) are machine translated and unreviewed.
- MCP tools: 81, unchanged.

## 2026-12-24 - Catalog engine: browse, search, checks and a link checker

- **Added: the catalog.** Every `.md` page of every loaded pack, the links of `reference`
  packs, the procedures of `workflow` packs and the palettes of `skin` packs are entries with
  title, summary, tags and the level a page claims. `catalog_list` browses, `catalog_search`
  finds entries containing every word and returns the matching lines.
- **Added: `catalog_check`.** Per kind: numbered steps and a stated level in a how-to, the
  seven sections of a cookbook, purpose and check date of each reference link, a valid
  workflow, text contrast of at least 4.5 in a skin. Links inside a pack and between packs are
  resolved; web links are opened only with `online`, each address once, and a dead one is
  reported and kept. CLI `makercraft-mcp catalog check` exits 2 on errors.
- **Added: Catalog page in the app** with search, kind filter, reader and the check report.
  38 catalog rows; German is machine translated and unreviewed. Checked by a headless render,
  not in a window. Pages are shown as plain text, not rendered markdown.
- **Added: first content.** Three how-tos (laser job, kerf test, milling a plate), a cookbook
  for laser-cut boxes, ten outside references, the laser job as a workflow, one skin. Every
  page is at level "checked by an agent against the tools"; none was done at a machine. The
  ten reference links answered on 2026-12-24.
- **Changed: workflow packs join `workflows_list`**, each with its source. A pack cannot
  replace a built-in workflow.
- **Not done:** the app does not apply skin packs; the link check is not in CI.
- **Found by the online check:** one source of the Vienna city pack,
  `https://www.diezeitschrift.at/print/1857`, gave no answer on 2026-12-24. Left as it is.
- MCP tools: 81.

## 2026-12-24 - 2.5D milling: profiles, pockets, tabs, lead-in, tool library

- **Added: `cam_mill`.** One GRBL program from a DXF or SVG: outside profiles with holding tabs
  and a lead-in from the waste side, inside profiles in openings, pockets cleared in rings with
  islands left standing, circles of tool size drilled, openings before outlines, conventional
  or climb. The drawing is moved when the tool centre would leave the table, and the report
  gives the shift. The program is linted against the machine profile and is not written when
  the lint fails.
- **Added: `cam_tools`.** Cutters and stock classes, a project's own `cam_tools.toml` on top,
  and feed, plunge, stepdown and spindle speed suggested from chip load.
- **Not tested on a machine.** The suggested values are rule-of-thumb starting values and the
  report says so each time. Pockets plunge straight down; there is no ramp entry and no
  finishing pass.
- **Fixed: the G-code linter took `M30` for a spindle start.** It matched any line starting
  with `M3`, so every program ending in `M30` got the warning "spindle on without S speed". The
  M number is now read as a whole.
- **Checked on a real drawing:** organcraft's `base_layout_30.dxf` with the 4 mm cutter gives
  90 drilled holes and one outline with 4 tabs, lint passed. The file was written to a scratch
  folder, not into organcraft.
- **Added: laser job panel in the app** (in the laser workbench, below the material check):
  work folder and machine, kerf coupon and recording, box generator, and the job with its
  findings, kerf source, sheets, estimate and job card. 43 catalog rows; German is machine
  translated and unreviewed. Checked by a headless render in both languages, not in a window.
- **CLI:** `makercraft-mcp cam mill` and `cam tools`. MCP tools: 78.

## 2026-12-24 - Self-assembly kits subproject started (docs only)

- **New page:** `docs/KITS.md`, the plan for plywood tab-and-slot kits (clock first), built on
  the existing laser workbench, with a section on extending to metal (thicker sheet needs
  fasteners, bend allowance and a new kerf card). Nothing implemented yet.

## 2026-12-24 - Laser workbench: from drawing to nested sheets and job card

- **Added: `laser_job`.** One pass from a DXF or SVG to sheets for the machine: doubled lines
  are removed and loose segments joined; units not stated, live text, open outlines (with where
  the gap is), a forbidden material and parts larger than the sheet are named; cut, score and
  engrave are decided from layer name, fill and colour; cut parts are grown by half the kerf;
  copies are nested on the sheet size with margin, gap and optional rotation, on more sheets
  when needed; inner cuts run before outer ones; time is estimated with its assumptions printed,
  and cost only from a price per minute the user gives. Dry-run by default; with confirm it
  writes one SVG or DXF per sheet and the job card.
- **Added: kerf and fit test.** `laser_kerf_coupon` draws a 20 mm square and a comb of nine
  slots in 0.05 mm steps. `laser_kerf_record` keeps what was measured in the project's
  `journal/laser_kerf.jsonl`; `laser_job` uses the newest measurement for the material,
  thickness and machine before it falls back to a typical value, and says which it used.
- **Added: `laser_box`.** Finger-joint box panels, five or six with a lid, at nominal size.
- **Added: shared 2D kernel `geom2d`.** A flat model in millimetres with adapters over the
  craft-libs geometry crates (`craft-geom`, `craft-dxf`, `craft-svg`, `craft-pathops`,
  `craft-nest`, pinned at one rev). DXF import now reads binary files, splines, ellipses, block
  inserts and `$INSUNITS`, and keeps layer and colour. Decision, pins and caveats are in
  `docs/DEVELOPMENT.md`.
- **Not confirmed:** the colours the export writes (red cut, blue score, black engrave, 0.01 mm
  lines) are general Trotec practice, not checked for any Vienna space. The job card says so.
  Estimate speeds are assumptions. Nothing was cut on a machine.
- **CLI:** `makercraft-mcp laser job|box|kerf-coupon|kerf-record|kerf-list`. MCP tools: 76.
- **Tests:** 272 passing in the workspace (211 before), clippy and fmt clean. The acceptance
  path is a test: box generated, kerf from a recorded measurement, two copies nested on a
  600 x 300 mm sheet, written, read back; a PVC job writes nothing.

## 2026-12-24 - Tiered plan covers the extensions roadmap

- **Docs:** `docs/TIERED_PLAN.md` now has buildout tiers 13 to 17, which group the extensions
  E0 to E20 of the roadmap by pathway, each with done and open items, and a "Next up" order.
  Tiers 1 to 12 are kept; the two packaging boxes are ticked because release v0.4.0 carries the
  installer and the `.mcpb` bundle. Status comes from the progress log, the changelog and the
  modules present; behaviour was not run again.

## 2026-12-24 - Workbench panels in the translation catalog

- **Catalog rows:** the text of the Kanban board, the plan and build book panel, the laser
  workbench and the host tools and workflows card is 54 rows (`wb.*`) and follows the language
  picker. German is machine translated and unreviewed.
- **Still English:** what the core returns and the panels only show: error texts, a card's next
  action, material names, reasons and notes, the job card, the build book, workflow titles and
  step descriptions, and the quick material buttons.
- **Tests:** every `wb.*` id the panels use must have an English and a German row; a headless
  render of all the panels with results is checked in German and English. Tests that switch
  the language now take a shared lock so they cannot disturb each other.

## 2026-12-24 - Laser bed check for SVG, StencilCraft documents

- **Fixed: oversized SVGs passed the laser preflight.** The size was read from the text before
  the first `>`, so an `<?xml ?>` line, a doctype, single quotes or an earlier `stroke-width`
  hid it, and an unread size counted as fitting the bed. It is now read from the `<svg>` tag.
- **Added: StencilCraft source adapter.** `geometry sources` and `geometry regenerate` accept
  `.stencilcraft` files and write a DXF, or a Graphtec CE7000-130 job file when the output names
  a `.plt` file. Files only, nothing is sent to a machine. Designs wider than 1270 mm and
  documents with kerf switched on are refused. Not yet tried on the real plotter.
- **Tool lookup:** `stencilcraft-cli` is also found in `Program Files\StencilCraft`.

## 2026-12-24 - Build workbench status line in the translation catalog

- **Catalog rows:** the two messages under the Plan & Book buttons ("Wrote ..." and
  "Write failed: ...") are rows (`status.book_written`, `status.book_write_failed`) and follow
  the language picker. German is machine translated and unreviewed. The error detail inside the
  second message stays English. The rest of the workbench panels is still English.
- **Test:** the status row test now also reads `workbench_panels.rs`.

## 2026-12-23 - Top bar status messages in the translation catalog

- **Catalog rows:** the 35 messages the top bar status shows (file loaded or saved, STL loaded,
  lint result, emergency stop, bench settings, sign-in and so on) are rows (`status.*`) and
  follow the language picker. German is machine translated and unreviewed. A message keeps the
  language it was written in until the next one replaces it. Names inside a message (material,
  workshop station, gear tier) and error details from the system stay English.
- **Test:** every status id used in `main.rs` must have an English and a German row.

## 2026-12-23 - New Project refusal reasons in the translation catalog

- **Catalog rows:** the reasons a project is refused (missing name, missing choice, folder not
  empty, write failures) are now rows (`np.err.*`, 17 more) and follow the language picker.
  German is machine translated and unreviewed. The files a project gets stay English.
- **Shell:** the start status "Fabrication Bench Ready" in the top bar and the "Machine Profile"
  heading in the sidebar are catalog rows too (`ui.status_ready`, `ui.machine_profile`). Status
  messages that replace the start status are still English.

## 2026-12-22 - New Project page in the translation catalog

- **Catalog rows:** every label, hint, example and choice on the New Project page is now a row
  (`np.*`, 99 rows) in the four catalogs, so the page follows the language picker. German is
  machine translated and unreviewed. The files the page writes and the reasons it gives for
  refusing a project (for example a missing name) stay English.
- **Tests:** all four catalogs must hold the same ids; every choice has an English row equal to
  its label and a German row; the page is drawn headless in German and English.

## 2026-12-21 - v0.4.0 release; installer waits for a running app

- **Version 0.4.0:** first release since 0.1.0; notes in `CHANGELOG_LATEST.md`.
- **Installer:** setup and uninstall now check whether MakerCraft is running and ask the user to
  close it (Retry or Cancel) instead of failing on a locked program file. Same fix in the fleet
  template `mcp-central-docs/templates/craft-app/installer/craft-installer.nsi`.

## 2026-12-21 - Project page: project cards

- **Project cards:** the Project page opens on cards for every build and idea (15, from
  `crates/makercraft-app/catalog/projects.json`), grouped by area, with status, a Details view
  (description, folder, documents) and Open for projects that have a folder. The workspace has an
  "All projects" button back to the cards.

## 2026-12-21 - Interlock lamps subproject started (docs and data only)

- **New page:** `docs/INTERLOCK_LAMPS.md`, the plan for puzzle (interlocking-element) lamps:
  pipeline, phases 0 to 5, material and machine choice. Nothing implemented; the inverse step
  (fit a target mesh) is research and may not work.
- **Vienna pack:** two new machine packs from Happylab's published equipment page (desk review,
  not confirmed on site): `happylab-cutting-plotter` (Graphtec CE7000-130) and
  `happylab-cnc-mills` (four mills). Embedded in `packs.rs`.

## 2026-12-20 - New Project page: decoration

- **Decoration entry:** tick boxes for spray paint, outer shell, textile cover, decorative
  tiles and LED blinkenlights, and a field for others by name. The scaffold writes a
  `decoration` assembly after the case: primer, paint and clear coat; a printed shell;
  textile and fasteners; tiles and adhesive; an addressable LED strip with a level shifter.
  Anything typed by name becomes one part to buy.

## 2026-12-20 - New Project page: actuators, audio, robots, limits

- **New entries on the New Project page:** actuators (free list, like sensors), microphone
  and speaker, a runtime target next to the power supply, and size and weight limits (max
  length, width, height in mm, max weight in g).
- **Robot entry:** not a robot, wheeled, legged, or fixed in place. A wheeled robot picks a
  drive base (2-wheel differential, 4-wheel, mecanum, tracks), a legged one a number of
  legs. Every robot can have a mast (fixed, or a telescopic stalk) and up to 12 appendages
  ending in a hook, a gripper, a three-fingered hand or a humanoid hand.
- **What the scaffold writes for them:** assemblies `actuators`, `audio`, `drive`, `legs`,
  `base`, `appendages` and `mast` with a starting parts list each, and the limits as a
  `[limits]` table in `build.toml` and a "Limits" section in the README. Servo counts are a
  starting figure of three joints per leg or appendage. With a runtime set, the power
  part's note says how to size the battery from it.
- **`build.toml` takes an optional `[limits]` table** (`max_length_mm`, `max_width_mm`,
  `max_height_mm`, `max_weight_g`, `runtime_h`). The values are recorded; no gate checks
  them yet.

## 2026-12-20 - Welcome cards fit their text

- **Welcome screen:** the three starter cards are now as tall as their text needs, with the
  button right below it. Before, each card had a fixed minimum height and a button pinned
  to the bottom, which left an empty band in the middle. The cards still share one height,
  taken from the longest of the three texts. The window itself has a fixed width and takes
  its height from the content.

## 2026-12-20 - Project list with Saschibot, and a New Project page

- **Project list:** the selector on the Project page now shows a per-user list of projects,
  kept in `%APPDATA%\makercraft\projects.json`. On a first run it is filled with the fleet
  hardware projects whose folder is on disk: pedalboard, clicker and saschibot
  (`robotcraft\assets\saschibot`). `Browse...` and a successful scan add a folder,
  `Remove from list` takes one off (the folder is not touched). This replaces the ten-entry
  recent list in `recent_projects.json` and the separate "Builds" section.
- **Saschibot scans:** a project folder that is itself a build pack is now found as a build
  (before, only packs below the opened folder were), and STL and DXF/SVG files under
  `fabrication/stl` and `fabrication/dxf_svg` are picked up. Saschibot has no BOM CSV, so
  its BOM table stays empty; the parts are in its assemblies.
- **New Project page** (sidebar, Window menu, command palette): name and what it is,
  processor board (ESP32 variants, Raspberry Pi Pico / Zero 2 W / 5, Arduino Nano, STM32,
  other), power supply, display, sensors, case, notes. `Create project` writes a build pack
  folder (`pack.toml`, `build.toml`, one file per assembly, `drawings/bom.csv`, `README.md`,
  empty `stl/`, `firmware/`, `journal/`), default location
  `Documents\MakerCraft\projects`, adds it to the list and opens it on the Project page.
  Every part is a line to check; status is `design`.
- **Not done:** the form text is English only (only the page name is in the catalogs); the
  parts per choice are a starting list, not a checked design (no pin or current budget).

## 2026-12-20 - Shared skin engine and project selector

- **Skins:** the app now uses the shared craft-biz-ui skin engine (the one DevCraft uses,
  pinned at tag v0.3.8, rev `33fff49a`): eleven skins, card decoration and backdrops, saved
  per user in `%LOCALAPPDATA%\makercraft\skin.json`. The top bar has the skin cycle button
  and the daylight toggle; `View` lists every skin and opens `Skin, Cards & Backdrop...`.
  On a first run the backdrop starts at reduced strength, because most pages put plain text
  on it.
- **Bench mode:** the large-target Workshop Bench skin is now a separate switch
  (`View > Workshop Bench mode`) that works with any skin.
- **Cards and text:** project, gate and planner cards are skin cards; headings, status and
  error text in the main window take skin-safe colours instead of fixed dark-theme ones.
- **Project page:** new project selector (recent folders, build packs with a folder on disk)
  and a `Browse...` folder dialog. A folder that scans successfully is remembered in
  `%APPDATA%\makercraft\recent_projects.json` (ten newest) and reopened next start.
- **Not done:** fixed status colours remain in the dashboard, DXF, gates and reference
  pages; `makercraft_core::skins` (three skins, contrast gate) stays for packs and MCP but
  no longer drives the window.

## 2026-12-20 - Navigation sidebar and Telemetry page

- **Shell:** the page row at the top is replaced by a left navigation sidebar listing every
  page. The `Sidebar` button in the top bar (also `Window > Navigation Sidebar` and the
  command palette) switches it off; the pages then show as buttons in the top bar.
- **Telemetry:** the hardware readings (printer, CNC, Bus Pirate) moved from the fixed left
  panel to their own `Telemetry` page (`telemetry_page.rs`). The machine profile picker stays
  in the sidebar.
- **i18n:** new rows `tab.telemetry` and `ui.sidebar_toggle` in all four catalogs.

## 2026-12-19 - SolidCraft adapter matches solidcraft-cli

- **Fix (`geometry_source`):** SolidCraft sources are now `.sc` designs (and the older
  `.solidcraft`), checked against tangency-labs/solidcraft `d3be0141b8`. `.scad` (OpenSCAD) and
  `.solid` (no SolidCraft format) are no longer sent to `solidcraft-cli`.
- **Fix:** `solidcraft-cli run --out` takes a file whose extension picks the format, not a
  folder. The adapter now always passes a file: `<out>/<stem>.stl`, or `out` as given when it
  already ends in `.stl`/`.step`/`.stp`/`.3mf`/`.obj`; default `stl/<stem>.stl`.
- **Tests:** adapter plan cases for folder, file and default `--out`; extension mapping test.

## 2026-12-15 - Bench DSP (E7 slice 1) & Storytold Beta Repo Housekeeping

- **Bench in Rust (`makercraft-core::bench_dsp`, E7 slice 1):**
  - `measure_waveform`: computes `v_min`, `v_max`, `v_pp`, `v_mean`, `v_rms`, interpolated `frequency_hz`, `duty_cycle_pct`, and 10%-90% `rise_time_ns` on analog captures, plus `export_waveform_csv`.
  - `decode_uart` (8N1 idle-high with framing-error count + ASCII) and `decode_spi` (Mode 0 MSB-first with optional active-low CS, suitable for 74HC165 shift-register chains).
  - `export_vcd`: IEEE 1364 Value Change Dump exporter for PulseView / GTKWave.
  - Commands `bench.measure_waveform`, `bench.decode_uart`, `bench.decode_spi`, `bench.export_vcd`; MCP tools `bench_measure_waveform`, `bench_decode_uart`, `bench_decode_spi`, `bench_export_vcd` (catalog now **71 tools**).
- **Storytold Beta Repo Housekeeping:**
  - Enforced `#![forbid(unsafe_code)]` across all 4 crate roots and `[lints] workspace = true` across all 4 crate `Cargo.toml` manifests; removed unused `chrono` from `makercraft-hal` (zero Cargo/clippy warnings workspace-wide).
  - Added `NOTICE`, `ATTRIBUTION.md`, and `rust-toolchain.toml`.
- **Tests:** 3 new integration tests (`bench_dsp_tests.rs`), **184 passing** in the workspace; zero warnings, fmt clean, GUI `--smoke` OK.

## 2026-12-15 - 2.5D CAM DXF Drilling (E5 slice 1) & SQLite Job Queue (E6 slice 1)

- **2.5D CAM DXF Peck-Drilling (`makercraft-core::cam25d`, E5 slice 1):**
  - Extracts `CIRCLE` entities from ASCII DXF drawings, orders holes by nearest-neighbor TSP from `(0, 0)`, emits GRBL 1.1h peck-drilling G-code (`G21`, `G90`, `G17`, `M3`, safe Z retracts, `M5`, `M30`), and verifies every generated program through `MakerEngine::lint_gcode_with_profile` before returning or confirm-gated writing.
  - Verified live on `organcraft/hardware/pedalboard/drawings/base_layout_30.dxf`: 90 holes, 3,590.7 mm TSP rapid travel, 731 GRBL lines, `lint_passed: true` on `Portal CNC 1300x2500 (Happylab)`.
  - Command `cam.drill_dxf`, MCP tool `cam_drill_dxf`, CLI `cam drill-dxf <file> [--profile happylab_cnc]`.
- **SQLite Job Queue & Journal (`makercraft-core::job_queue`, E6 slice 1):**
  - Persists fabrication jobs and outcome notes in SQLite (`journal/jobs.sqlite` or `~/.makercraft/jobs.sqlite`), supporting `queued`, `running`, `paused`, `done`, `failed`, and `cancelled` states with `confirm=true` enforced on `paused` and `cancelled`.
  - Commands `job_queue.add`, `job_queue.list`, `job_queue.update`; MCP tools `job_queue_add`, `job_queue_list`, `job_queue_update` (catalog now **67 tools**); CLI `jobs list`.
- **Tests:** 2 new integration tests (`cam_jobs_tests.rs`), **181 passing** in the workspace; clippy and fmt clean.

## 2026-12-15 - Agentic Workflows (E16), Onboarding Probe (E14) & G-code v2 (E4 slice 1)

- **Agentic Workflows (`makercraft-core::workflows`, E16 slice 1):**
  - Four built-in inspectable procedures (`geometry_to_checked_plates`, `fit_test_first_article`, `prepare_makerspace_day`, `board_bring_up`) with explicit step ordering, stop conditions, and non-bypassable `requires_confirm` checkpoints.
  - Commands `workflows.list`, `workflow.plan`; MCP tools `workflows_list`, `workflow_plan`; CLI `workflows list|plan <id>`.
- **Onboarding Tool Probe (`makercraft-core::onboarding`, E14 slice 1):**
  - Read-only environment probe across CAD CLIs (`uv`, `solidcraft-cli`, `cadcraft-cli`), slicers (`prusa_slicer`, `orca_slicer`), embedded toolchain (`cargo`, `rustup`, `elf2uf2-rs`, `picotool`, `probe-rs`), `sigrok-cli`, serial ports, loaded city packs, and redacted `~/.craft/ai_config.json` status (`app_usable_without_llm: true`).
  - Command `onboarding.probe`, MCP tool `onboarding_probe`, CLI `onboarding probe`.
- **G-code Engine v2 (`makercraft-core::gcode_v2`, E4 slice 1):**
  - Per-layer statistics (`analyze_layers`: Z height, segment count, extrusion vs travel mm, filament extruded mm, estimated layer seconds) and structural G-code diff (`diff_gcode`: layer/extrusion/travel/filament/time deltas + first 20 differing motion lines).
  - Commands `gcode.layers`, `gcode.diff`; MCP tools `gcode_layers`, `gcode_diff` (catalog now **63 tools**).
- **Windows CLI stack fix:** `makercraft-mcp` runs `run_cli` on an 8 MB stack thread so debug builds on Windows (1 MB default main-thread stack) never overflow as the CLI grows.
- **Tests:** 3 new integration tests (`workflows_gcode_tests.rs`), **179 passing** in the workspace; clippy and fmt clean.

## 2026-12-15 - Laser Workbench (E12 slice 1) & Build-Driven Kanban (E15 slice 1)

- **Laser Workbench (`makercraft-core::laser`, E12 slice 1):**
  - Hard CO2 laser safety material allow/deny list (`check_laser_material`): refuses PVC, vinyl, faux leather, ABS, polycarbonate, FR4/fiberglass/epoxy, PTFE/Teflon, and meltable foams; provides typical kerf & notes for allowed stock (birch/poplar plywood, MDF, cast acrylic, cardboard, vegetable-tanned leather, cork, Delrin, anodized aluminum, natural felt); refuses unknown materials until verified.
  - `preflight_laser_file`: checks material safety first, validates DXF/SVG bed fit against machine profile (`happylab_laser`), catches unconverted SVG `<text>` elements and missing mm units, checks Trotec Ruby/JobControl RGB color-mapping conventions, and emits a one-page Markdown **Laser Job Card** with pre-fire checklist only when safe.
  - Commands `laser.material_check`, `laser.preflight`; MCP tools `laser_material_check`, `laser_preflight`; CLI `laser check-material <name>` and `laser preflight <file> --material <mat>`.
- **Build-Driven Kanban (`makercraft-core::kanban`, E15 slice 1):**
  - `derive_build_kanban` derives gate-locked cards (`backlog`, `in_progress`, `blocked_or_stale`, `done`) directly from a build pack's assemblies and live gate states with concrete `next_action` hints. Enforces §14.4: a card cannot sit in `done` while any gate is `stale` or `fail`.
  - Command `build.kanban`, MCP tool `build_kanban` (catalog now **58 tools**), CLI `build kanban [id] --dir <dir>`.
- **Tests:** 3 new integration tests (`laser_kanban_tests.rs`), **176 passing** in the workspace; clippy and fmt clean.

## 2026-12-15 - Build Book (E11) & City-Pack Capability Planner (E9 slice 1)

- **Build Book generator (`makercraft-core::build_book`, E11):**
  - Renders a complete Markdown Build Book from any build pack's manifest, process totals, live gate matrix, per-assembly BOM tables, 3D print plate plan, first-article metrology hints, and device bring-up records.
  - Dry-run preview by default; `confirm=true` writes confined `BUILD_BOOK.md` inside the build folder.
  - Command `build.book`, MCP tool `build_book`, CLI `build book [id] --dir <dir> [--confirm]`.
- **City-Pack Capability Planner (`makercraft-core::planner`, E9 slice 1):**
  - Reads `spaces/*.toml` from any loaded `PackKind::City` pack (built-in Vienna or any user/project city pack with zero Rust changes) and routes every part across Home Bench, local makerspaces, or Supplier/Buy given `GearTier`.
  - Extracts required safety briefings (e.g. Happylab `ASU Holz`) and USB transfer files; verified on `organcraft/hardware/pedalboard` with `unresolved_parts: []` and on a second synthetic city pack (`graz`) loaded purely from data.
  - Command `build.plan`, MCP tool `build_plan` (catalog now **55 tools**), CLI `build plan [id] --dir <dir> [--city vienna]`.
- **Tests:** 2 new integration tests (`planner_book_tests.rs`), **173 passing** in the workspace; clippy and fmt clean.

## 2026-12-15 - Pathway P1 E10 slice 1 (Device Bench) & wired `sliced`/`fits`/`bring_up` gates

- **Gates wired end-to-end (`makercraft-core::gates`, `makercraft-app::gates_panel`):**
  - `sliced` gate checks sliced G-code files (`gcode/<stem>.gcode` / `plates/<stem>.gcode`), parses PrusaSlicer/OrcaSlicer time & filament metadata, and safety-lints against the target printer profile (`inconclusive` if unsliced).
  - `fits` gate enforces the E8 "one before many" batch guard against `journal/metrology.jsonl` (blocking multi-qty printed parts until a measured first article passes `fits=true`).
  - `bring_up` gate reads `journal/bring_up.jsonl` for the assembly (`pass`/`fail`/`inconclusive`).
  - Enabled inline **Run** buttons for `sliced`, `fits`, and `bring_up` in the GUI Build Gates Dashboard.
- **Device test bench (`makercraft-core::device_bench`, E10 slice 1):**
  - `probe_device_bench_tools` (`cargo`, `rustup`, `elf2uf2-rs`, `picotool`, `probe-rs`), confirm-gated `build_firmware` (verified dry-run on `organcraft/hardware/pedalboard/firmware` -> `organcraft-pedalboard` / `thumbv6m-none-eabi`), and USB MIDI note-map verifier (`verify_midi_note_events`, `record_midi_bring_up` for 30-key ch 4 pedalboard C2=36..=F4=65).
  - Commands `device_bench.probe`, `firmware.build`, `midi.verify`; MCP tools `device_bench_probe`, `firmware_build`, `midi_verify` (catalog now **53 tools**); CLI `bench probe|firmware-build`.
- **Tests:** 4 new (1 gates, 3 device_bench), **171 passing** in the workspace; clippy and fmt clean.

## 2026-12-15 - Product conformance (E18 + E19) & Pathway P1 (E3 + E8 slice 1)

- **Skins, WCAG AA contrast gate, UI zoom & Bench Mode (`makercraft-core::skins`, E18):**
  - Data-driven `Skin` definitions (`dark_studio`, `light_high_contrast`, `workshop_bench` with large touch/dirty-hand targets) plus TOML skin loader `parse_skin_toml`.
  - Automated WCAG 2.1 AA contrast gate (`>= 4.5:1`) tested on every shipped skin (and verified to reject light-grey-on-white).
  - Global `Ctrl`+mouse-wheel UI zoom (`pixels_per_point` / `set_zoom_factor`, 80%-200%) and `View` menu Skin + UI Zoom controls.
- **LLM settings persistence (`makercraft-core::llm_config`, `chat_dock.rs`):**
  - Persists to shared `~/.craft/ai_config.json` per `CRAFT_LLM_PROVIDER_STANDARD` (canonical provider ids + alias resolution, preserves unknown fields from other Craft apps, password fields start empty on launch, key presence indicators).
  - Fixed fleet BUG-030 (`scan_local_models` never auto-picks `models[0]`) and added live `Test Live` completion button.
- **i18n migration to `craft-i18n` (`makercraft-core::i18n`, E19):**
  - Replaced retired compile-time `enum I18nKey` with pinned `craft-i18n` (`storytold/craft-libs` rev `249a41bd9306a1b34330ac94e596a1a8b881378a`).
  - Embedded `@id` TSV catalogs (`en`, `de` with real German umlauts, plus mandatory `en-XA` and `ar-XB` QA pseudo-locales); picker offers only complete, font-verified locales (`en`, `de`). Added `docs/i18n.md`.
- **Slicer orchestration (`makercraft-core::slicer`, E3 slice 1):**
  - `probe_slicers` (PrusaSlicer/OrcaSlicer), deterministic 2D shelf plate packer (`pack_plates` - verified on 184 OrganCraft pedalboard parts -> 4 Prusa MK4S plates, 0 oversized), PrusaSlicer/OrcaSlicer G-code metadata parser, and confirm-gated `slice_stl` feeding output into `lint_gcode_with_profile`.
  - Commands `slicer.probe`, `slicer.pack`, `slicer.slice`; MCP tools `slicer_probe`, `slicer_pack`, `slicer_slice`; CLI `slicer probe|pack`.
- **First-article metrology (`makercraft-core::metrology`, E8 slice 1):**
  - Append-only `journal/metrology.jsonl` measured-vs-nominal log, per-printer/material XY hole-shrink compensation hints, and "one before many" batch guard (`check_batch_readiness`).
  - Commands `metrology.record`, `metrology.report`; MCP tools `metrology_record`, `metrology_report` (catalog now **50 tools**); CLI `metrology report`.
- **Tests:** 13 new (3 skins, 2 llm_config, 3 i18n, 4 slicer, 1 metrology), **167 passing** in the workspace; clippy, fmt, and GUI `--smoke` clean.

## 2026-12-14 - Build gates slice 2 & geometry source adapters (roadmap E1 + E2 slice 1)

- **Gates slice 2 (`makercraft-core::gates`, `makercraft-app::gates_panel`):**
  - Implemented `printable` gate check: verifies every `Process::Print` STL is a closed manifold mesh, meets minimum 0.4 mm printable thickness on all axes, and fits the target printer's bed envelope (allowing 90 deg XY rotation). Supports `--profile` / `profile` arg (`ender3`, `prusa_mk4s`, `prusa_xl`, `bambu_x1c`, `voron_24`).
  - Implemented `toolpath_safe` gate check: runs `MakerEngine::lint_gcode_with_profile` on mill/laser/turn G-code sources (`.gcode`, `.nc`, `.ngc`, `.tap`, `.gco`) and returns `inconclusive` (never a false green) for raw DXF/SVG geometry before CAM. `geometry_ready` also validates G-code syntax when a part source is already a toolpath.
  - Added Build Gates Dashboard (`crates/makercraft-app/src/gates_panel.rs`) inside the Project Workspace tab with color-coded per-assembly gate badges, hover detail/staleness tooltips, and inline Run buttons routed through `dispatch`.
- **Geometry source adapters (`makercraft-core::geometry_source`, E2 slice 1):**
  - `GeometrySource` trait with `GeneratorScriptAdapter` (`uv run python`), `SolidCraftAdapter` (`solidcraft-cli run`), and `CadCraftAdapter` (`cadcraft-cli export`).
  - Source discovery, CLI availability probing, SHA-256 hashing, and source-newer-than-output staleness (`fresh`, `stale_source_newer`, `no_outputs`, `no_sources`).
  - Confirm-gated `regenerate_geometry` (dry-run by default, path-confined inside project folder).
  - Commands `geometry.sources`, `geometry.regenerate`; MCP tools `geometry_sources`, `geometry_regenerate` (catalog now 45); CLI `geometry sources <dir>` and `geometry regenerate <dir> <script> [--param k=v] [--confirm]`.
- **Tests:** 7 new (3 gates, 4 geometry_source), 154 passing in the workspace; clippy, fmt, and GUI `--smoke` clean.

## 2026-12-14 - Build gates, first slice (roadmap E1)

- **Gates (`makercraft-core::gates`):** `geometry_ready`, `printable`, `sliced`, `toolpath_safe`, `fabricated`, `fits`, `bring_up`, per assembly, only where the parts call for them, in a fixed order.
- **Only a run can pass a gate.** `gate_run` takes no result: it runs the check and records the finding. A gate with no check is refused and writes nothing; so is a gate whose earlier gates are not passing. Only `geometry_ready` has a check so far (closed STL mesh, DXF with entities; other file types are inconclusive, never a pass).
- **History and staleness:** records are appended to `journal/gates.jsonl`, never rewritten. Each names the SHA-256 of the assembly file and of every file it looked at, and the earlier run it followed. A changed or deleted file, an edited assembly file, or a later run of an earlier gate makes the record `stale`. Damaged lines are reported and the rest still count.
- **Journal rule:** `gates.jsonl` does not count as a record that something was made or measured, so it cannot back a `first-article` or `built` status.
- **Commands:** `build.gates`, `gate.run`; MCP tools `build_gates` and `gate_run` (catalog now 43); CLI `build gates` and `build gate-run <assembly> <gate>` (exit 2 when the gate does not pass).
- **New dependency:** `sha2` 0.10.
- **Tests:** 22 new (20 gates, 1 journal rule, 1 MCP), 147 in the workspace.

## 2026-12-14 - Build manifests (roadmap E0, slice 2)

- **Builds (`makercraft-core::builds`):** a build pack has a `build.toml` (status `design`, `first-article` or `built`, and the ordered assemblies) and one `assemblies/<id>.toml` per assembly; each part has a quantity, a process (`print`, `mill`, `laser`, `saw`, `turn`, `buy`, `solder`, `flash`) and optionally a source file, material, size, place and note. Totals per process.
- **Problems, not silence:** a missing or invalid assembly file, a part whose source file is not in the folder, a part named in two assemblies, and a status beyond `design` with an empty `journal/` are reported while the rest still loads.
- **Commands:** `build.show`; MCP tool `build_show` (catalog now 41); CLI `build show [id] --dir <folder>`.
- **Packs:** `target` and `node_modules` folders are never listed or scanned; source files are checked by path (`Pack::has_file`), not through the capped listing; in a build pack only `facts/*.toml` count as fact files.
- **First real build:** the organcraft pedalboard manifest (in the organcraft repo) loads with no problems: six assemblies, 184 printed pieces in 11 lines.
- **Tests:** 30 new (29 core, 1 MCP), 125 in the workspace.

## 2026-12-13 - Pack system, slice 1 (roadmap E0)

- **Data packs (`makercraft-core::packs`):** a pack is a folder with a `pack.toml` manifest; kinds city, machine, material, build, recipe, skill, howto, cookbook, reference, workflow, skin. Manifests are validated (id charset, unknown fields refused, 64 kB cap, review date, `requires` as `kind:id`). Folders are scanned with broken packs reported and not hiding good ones; layers are built in, user folder, project, later wins, overrides listed. File reads cannot leave the pack folder.
- **Fact files:** every fact carries source, check date and confidence (`published`, `on-site`, `unconfirmed`); a file with an unsourced fact is invalid. `packs list` counts facts per level, and the review state is called `current`, not confirmed, because it is about the date only.
- **Commands:** `packs.list` and `pack.read`; MCP tools `packs_list` and `pack_read` (catalog now 40); CLI `packs list` and `packs show`.
- **First packs as data:** `packs/vienna/` (city, three spaces, one how-to) and a nested machine placeholder for Happylab's Trotec lasers. Desk review only: 0 facts on site, 11 published, 9 unconfirmed.
- **Tests:** 37 new (34 core, 3 MCP), 95 in the workspace. New dependency `toml`.
- **Not yet:** Vienna and pedalboard text is still in the Rust source and the bundled skill; the app tabs do not read packs. Format guide in `docs/PACKS.md`.

## 2026-12-13 - Analysis and roadmap (docs only)

- **`docs/ANALYSIS_AND_ROADMAP_40K.md`:** who MakerCraft is for, an equipment ladder, a gap list checked against the code, twelve proposed extensions with line and day budgets, the pedalboard trajectory, and a plan for pluggable city packs (Vienna first) with a laser file-preparation workbench. No code change.
- **Structure decisions (same doc, section 12):** bench drivers are ported into Rust, the Python fleet servers stay optional peers; city, machine, material, build, recipe and skill content become data packs; builds are divided into assemblies; ownership table against organcraft, boardcraft, robotcraft and patterncraft.
- **Product layer (same doc, section 14):** knowledge catalog in four levels (skill, how-to, cookbook, build) plus references, ten project types, onboarding with tool probe and LLM onboarding, build-driven kanban, agentic workflows, advanced chat, skins with a contrast gate, i18n migration to `craft-i18n`; extensions E13 to E20 with budgets. ReverseCraft's hardware lane added to the ownership table.
- **`docs/STORYTOLD_BETA_TODO.md`:** readiness checklist for the Storytold community beta, with the state found on 2026-12-13.

## 2026-12-07 - Project tab shows mesh topology

- **Manifold column (`project_tab.rs`):** shows `MeshTopology::summary()` ("Closed", "Closed (4 slivers)", "Open: 3 open edges, 2 non-manifold") instead of Closed/Open!, with a tooltip on what the counts mean. Unit case for the summary text.

## 2026-12-03 - project-inspect: mesh topology

- **STL audit tells defects apart (`makercraft-core::project`):** new `mesh_topology` and `MeshTopology` count degenerate triangles, open edges and non-manifold edges after welding to 1e-3 mm, and each `StlPartAudit` carries them as `topology`. Sliver triangles no longer mark a closed part as open (slicers drop them too); open and non-manifold edges still do. Three new unit cases (hole, sliver, duplicate face).
- **OrganCraft hardware page (`docs/ORGANCRAFT.md`):** the DIY pedalboard and key clicker from the organcraft repo, how to inspect them, results and the Vienna makerspace split.

## 2026-11-20 - v0.3.0: 3D Orbit/STL Viewer, Multi-Printer Profiles, Buying Matrices & Expanded Help

- **Interactive 3D Orbit & STL Viewer (`viewer3d.rs`, `makercraft-core`):** Added rotatable 3D build-volume viewer (`3D Orbit` / `2D XY` toggle), ASCII/binary `.stl` mesh parser + drag-and-drop `.gcode`/`.stl` loading, Z-layer scrubber, and `G2/G3` circular arc tessellation.
- **Expanded 3D Printer Suite:** Added Prusa MK4S, Bambu Lab X1C/P1S, and Voron 2.4 350 profiles alongside Ender-3 Klipper and 3018 GRBL CNC, plus PLA/PETG/ABS/TPU material presets and `E`-word filament length/weight/cost estimation.
- **Polish & Kanban:** Industrial Slate palette, G-code syntax highlighting (`LayoutJob`), telemetry sparklines, animated Workshop oscilloscope/LEDs + DUT PCB Bezier cables, and 1-click Kanban `Run` actions.
- **Device Acquisition Matrices & 10-Item Help Menu:** Interactive fit-scored matrices for 3D printers, display-less & benchtop oscilloscopes, logic analyzers, and desktop CNCs; expanded Help menu with `Getting Started...`, `Usage...`, `Tips & Tricks...`, `Common Pitfalls & Safety...`, `Planned Extensions...`, and `Bundled Skills (8)...`.

## 2026-11-18 - Tiers 4-7: Craft Menu Bar, Pictorial Studio, Skills & AI Chat, Vienna & Buying Guide

- **Tier 4 (Menu Bar & Help Suite):** Implemented the universal 8-menu bar (`File`, `Edit`, `View`, `Insert`, `Modify`, `Commands`, `Window`, `Help`) with `egui::MenuBar` `switch_on_hover`, wired hotkeys (`Ctrl+K`, `Ctrl+J`, `F1`, `F5`, `Ctrl+N/O/S/Z/Y`, `Esc` E-stop), and the 5-item Help suite (`Command Palette...`, `Keyboard Shortcuts...`, `Project Files & Docs...`, `Licenses & Notices...`, `About MakerCraft`) backed by `HELP.md`.
- **Tier 5 (Pictorial Hardware & Workshop Studio):** Added `hardware_viz.rs` rendering vector technical diagrams via `egui::Painter` for all 9 devices (Ender-3 Printer, 3018 CNC, Oscilloscope, Logic Analyzer, Bus Pirate v4, Digital Multimeter, Function Generator, Spectrum Analyzer, JTAG/SWD Probe) across the `Machines` and `Instruments` tabs, plus an interactive **Workshop & ESD Workbench Panorama** (`Workshop` tab) with clickable stations and E-stop mushroom button wired to `Command::dispatch`.
- **Tier 6 (Bundled Skills & AI Chat Dock):** Added 8 `SKILL.md` guides under `skills/` embedded in `makercraft-core::skills`, exposed via MCP `resources/list` + `resources/read` (`skill://`), `makercraft_skill_read` (18 tools total), CLI `makercraft-mcp skills list|show|export`, and `Help -> Project Files & Docs -> Skills`. Added `chat_dock.rs` (`Ctrl+J`) for local-first Ollama / LM Studio / OpenAI-compatible chat with zero fake fallback text.
- **Tier 7 (Vienna Makerspaces & Buying Guide):** Added `reference_views.rs` and the `Vienna & Buying` tab covering Metalab, Happylab, and Maker Austria plus practical hardware buying advice.
- Verified with `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace --offline` (40 tests green: 1 core unit + 15 core integration + 16 hal + 8 mcp), `cargo fmt --all`, and `makercraft.exe --smoke`.

## 2026-11-13 - Bench instruments write a capture file

- `instrument.sources` lists the seven repos folded into this app: oscilloscope, logic-analyzer, multimeter, function-generator, spectrum-analyzer, jtag-swd, bus-pirate.
- `instrument.capture` writes one JSON file. `demo` is true and `live` is false. A function-generator file records `output_driven: false`. A jtag-swd file records `flashed: false`. An unknown source writes nothing. The directory is `--dir`, otherwise `MAKERCRAFT_CAPTURE_DIR`, otherwise the temp folder `makercraft-captures`.
- CLI and MCP: `makercraft-mcp instrument-sources` and `makercraft-mcp instrument-capture <source>`. The catalog is 17 tools. `makercraft-cli` is unchanged.
- The Machines tab lists the seven sources and names the live command when one exists.
- The Python servers are not deleted. Live scope, logic, and Bus Pirate probes stay on `scope.usb`, `logic.usb`, and `bus.probe`.
- Recount, same method as the old 3,570 (physical lines in the `.rs` files): 3,796. tokei code lines: 3,399. `cargo test --workspace --offline` passed 38 (15 core, 16 hal, 7 mcp). `test_dispatch_status_lists_all_commands` expects 17.

## 2026-11-06 - GRBL probe hardened via grbl-mcp oracle

- `cnc.probe` now drains the DTR-reset boot banner before asking, normalizes
  `Hold:x`/`Door:x` sub-states, and reports `machine_pos`/`work_pos` plus
  `$I` firmware identity (best-effort, never fails the probe).
- Cross-checked against the `grbl-mcp 0.1.0` crate source (state table + MPos
  parsing adopted; its `anyhow`/`unwrap`/motion-command architecture NOT adopted).

- 2 new Commands/MCP tools (15 total): `scope.usb` (USBTMC `*IDN?` + Rigol
  waveform over `rusb`, Demo when missing) and `logic.usb` (sigrok-cli capture,
  `engine: down` receipt when the binary is absent - Goliath has none).
- Decision: USB scopes/analyzers live in MakerCraft HAL. No `benchcraft` repo:
  one bench, one binary; a split would duplicate GUI+CLI+MCP for no seam benefit.
- Windows USB = WinUSB via Zadig per device, else `scope.usb` names the fix.
- 36 tests green (14 core + 15 hal + 7 mcp); `usbtmc 0.1.0` rejected (empty stub).

- 5 new Commands/MCP tools (13 total): `printer.live` (Moonraker HTTP),
  `cnc.probe` (GRBL `?` serial), `bus.probe` (Bus Pirate identity),
  `scope.idn` (SCPI `*IDN?` over TCP - oscilloscopes/PSUs/DMMs),
  `logic.capture` (4-pin Demo pattern until SUMP v3).
- Every live call is sync with timeouts and Demo fallback (`"live": false`);
  `cargo test` needs no hardware (27 tests green: 13 core + 7 hal + 7 mcp).
- Env precedence: explicit arg > `MOONRAKER_URL`/`GRBL_PORT`/`BUS_PIRATE_PORT`/`SCOPE_ADDR` > Demo.
- No motion, no heaters, no pin drive - motion/heat/pin-drive stay confirm-gated non-goals.

## 2026-11-06 - Command bus + stdio MCP (Tier 1 closing)

- Workspace `deny(unwrap_used, expect_used, panic, todo, unimplemented)` walls on.
- L1 `Command::dispatch` (8 commands) - CLI, MCP, and GUI share one code path.
- L2 `makercraft-mcp` is CLI-first + hand-rolled MCP 2026-07-28 stdio; stdout 100% JSON-RPC.
- `gcode.check` exits 2 when unsafe (CI gate); stdio probe green (initialize/tools-list/tools-call).
- 18 tests green (12 core incl. dispatch parity + 6 mcp incl. underscore/dotted aliases).
- Dropped unused `databasecraft-*` deps from the workspace (leaner lockfile, faster build).
- Hygiene: `justfile`, `AGENTS.md`, `docs/PRD.md`, current-user `installer/installer.nsi`.
