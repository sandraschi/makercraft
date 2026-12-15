# MakerCraft: analysis, gaps and the road to 40k lines

Date: 2026-12-13. Author: Claude (Fable 5.2, Claude app, working on Goliath through winops).
Scope: makercraft at `c35106d`, with boardcraft, organcraft `hardware/`, the installed SolidCraft
and CADCraft CLIs and the Python bench/CAD MCP repos as context.

What was run, not just read:

- `cargo test --workspace` in makercraft: 58 passed, 0 failed (all simulated, no hardware).
- `scripts\verify.ps1` in boardcraft: 154 passed, smoke OK, craft-floor ok.
- Everything else below comes from reading code and docs and from grep counts. Nothing was built
  for release and no machine or instrument was connected.

## 1. Verdict in short

MakerCraft is a wide and honest toolbox (38 MCP tools at the time of writing, 13,240 lines of Rust in four
crates) that is strong at one thing nobody else in the chain does: checking a build before it
leaves the house. It audits STLs, inspects DXFs, lints G-code, knows the makerspace machines and
packs a USB stick.

It has three structural holes:

1. **No link to CAD in code.** The source has zero references to SolidCraft, CADCraft,
   freecad-mcp, qcad-mcp or codecad-mcp. The connection is a folder convention (`stl/`,
   `drawings/`). The organcraft pedalboard STLs come from `cad/pedalboard.py` (trimesh and
   manifold3d), not from SolidCraft.
2. **No middle.** It audits an STL and it lints G-code, and nothing turns the first into the
   second. The same holds for DXF to CNC toolpath. Print time is therefore unknown, and the
   filament figure is volume times density.
3. **No spine.** BoardCraft has gates with staleness and history. MakerCraft has eleven tiers of
   tools and no project state that says where a build stands. "No false green" has nothing to
   attach to here yet.

Close those three and the agent chain from the Hacker News comment (model, CAD, printer) runs
through MakerCraft end to end, with the pedalboard as the first real proof.

## 2. How the pieces fit together

```
idea / spec
  |  LLM (any) writes scripts or drives MCP
  v
GEOMETRY SOURCES                               ELECTRONICS
  SolidCraft   solidcraft-cli run --param --out   BoardCraft: KiCad + bspice gates,
  CADCraft     cadcraft-cli (2D/DXF)              gerbers, BOM, preview.step
  codecad-mcp  build123d -> STEP
  freecad-mcp, qcad-mcp (Python MCP servers)
  generators   organcraft cad/*.py
  |  STL / 3MF / STEP / DXF                        |  BOM, board outline, STEP
  v                                                v
MAKERCRAFT today: project_inspect, batch_stl_audit, dxf_inspect, makerspace_pack
  |
  |  MISSING: slice (FDM) and CAM (CNC, laser)
  v
MAKERCRAFT today: gcode_lint/check/estimate/preview, printer_upload_gcode, grbl_stream_gcode
  |
  v
machine at home or in the makerspace
  |
  v
BRING-UP: mcu_probe, mcu_flash_uf2, serial_exchange, scope_usb, logic_usb, dmm_scpi, fgen_scpi
  and, outside MakerCraft, the Python bench servers: oscilloscope-mcp (PicoScope, Hantek),
  logic-analyzer-mcp (decode, VCD), multimeter-mcp, bus-pirate-mcp, jtag-swd-mcp,
  bench-orchestrator-mcp
```

MakerCraft's natural seat is the desk between design and machine: it owns preflight, job
preparation, the trip to the makerspace and bring-up. It should not model (SolidCraft does) and
should not design boards (BoardCraft does).

Two stacks overlap on the bench. The PRD says the bench lives in MakerCraft and `lib.rs` lists
`oscilloscope-mcp` as a former repo, but the Python servers cover hardware and functions the Rust
side does not: PicoScope and Hantek scopes, measurements (frequency, Vpp, duty, rise time),
UART/I2C/SPI decode, VCD export. MakerCraft's scope path is SCPI over LAN and Rigol-style USBTMC;
there is no `vcd` anywhere in its source. Decided 2026-12-13 (section 12): because MakerCraft is
meant for the Storytold community space, the bench is ported into Rust; the Python servers may
remain optional runtime peers and are never required.

## 3. Who this is for

| Who | What they need | Fit today |
|---|---|---|
| A. Makerspace member without machines at home (the pedalboard case) | Check parts at home, know which machine in which space makes which part, carry a pack | Best fit: Tiers 8 to 10 do this |
| B. Home bench owner (one printer, maybe a 3018, a scope) | One place to preflight and send jobs | Partly: lint and upload exist, slicing and a job queue do not |
| C. Agent-driven builder (model + SolidCraft + printer) | A closed loop from script to printed part with checks an LLM cannot talk past | Weak: no CAD adapter, no slicer step, no gates |
| D. Embedded bring-up after a board arrives | Flash, talk serial, measure, decode | Partly: flash and serial exist; measurement and decode live in the Python servers |
| E. Author of an open hardware project (organcraft pedalboard, clicker) | A reproducible build pack others can follow, with a build log | Partly: pack builder exists; no build journal, no first-article loop |
| F. Makerspace staff and course leaders | Machine profiles, induction checklists | Thin: two spaces as static text |

Not for: production shops, 4/5-axis work, anyone who wants a slicer or CAD replacement.

Recommended identity, in one line: **the gate desk for physical builds that span home and
makerspace**, sibling of BoardCraft's gate desk for boards. A and E are served now and are
Sandra's own case; C is the growth path and the reason to wire SolidCraft in.

## 4. What equipment one acquires

Rule: own what you touch weekly and what must sit next to the work (measuring, soldering, small
prints). Rent access to what is big, loud, dusty or dangerous (panel saw, thicknesser, portal CNC,
laser, lathe). Price bands are rough orders of magnitude from general knowledge, not checked
quotes; models are in the `makercraft-buying-guide` skill and age quickly.

| Stage | Acquire | Rough band | Why at this point |
|---|---|---|---|
| 0. Measure and hold | Digital calipers, steel rule, engineer's square, hex and screwdriver set, side cutters, deburring tool, clamps, safety glasses, hearing protection | 100 to 200 EUR | Nothing downstream can be checked without calipers |
| 1. Electronics bench | Multimeter with proper input protection, USB-C soldering iron with stand and fume extraction, helping hands, USB-UART adapter, 8-channel logic analyzer clone, Pico debug probe, small bench supply, breadboard stock | 250 to 450 EUR | Covers flashing, serial, I2C/SPI/shift-register debugging |
| 2. Printer | One reliable FDM printer that prints PETG, filament dryer or dry box, spare nozzles, build plates | 300 to 800 EUR | Small functional parts in quantity are the one thing a makerspace is slow at |
| 3. Scope | 4-channel 12-bit scope with LAN or USBTMC | 400 to 550 EUR | Needed once analog, power or timing problems appear; not before |
| 4. Makerspace membership | Happylab or Metalab access, plus the safety briefings | monthly fee, check current terms | Wood machining, portal CNC, laser, lathe, large format |
| 5. Own CNC (optional) | 3018 class for PCB isolation and small plastic or wood parts; anything rigid costs ten times more | 250 EUR to several thousand | Only if milled weekly; otherwise the portal mill in the space is better |
| Always | Consumables and safety: filament, felt, screws, solder, flux, isopropanol, dust mask, extraction | recurring | The usually forgotten third of the budget |

For the pedalboard specifically: stage 0 and 1 in full, stage 2 for 184 printed parts (789 g
PETG), stage 4 for the key strips, the base and `base_layout_30.dxf`. A scope is not needed; the
logic analyzer covers the shift-register chain and the multimeter covers the Hall switches.

Gap behind this section: the buying guide is static text. Extension E9 turns it into a computed
answer: what this project needs, what each of your benches has, what is missing.

## 5. Gap list (checked against the repo)

Structure and safety:

- **G1 No CAD adapters** (zero source references). `solidcraft-cli run` with `--param NAME=EXPR`
  and `--out part.stl|3mf|step` is installed on Goliath and is exactly the interface needed.
- **G2 No slicing and no CAM.** STL in, nothing out. DXF in, nothing out.
- **G3 No build state.** No gates, no staleness, no history.
- **G4 No path sandbox on the MCP side.** BoardCraft has `--automation-*-root`; makercraft has no
  equivalent (no hits for sandbox or root confinement), while `serial_exchange`,
  `mcu_flash_uf2`, `printer_upload_gcode` and `grbl_stream_gcode` are agent-callable. They are
  confirm-gated, which is good, but an agent can point them at any path or port.
- **G5 Arcs without I/J become straight lines.** I/J arcs are interpolated; R-form arcs fall back
  to a chord with a warning, so envelope and time are wrong for them.
- **G6 Hardware has never been touched.** All 58 tests are simulated. Streaming, flashing and
  upload from Tier 11 are the riskiest code and have no hardware-in-the-loop record.
- **G7 Laser is a profile without rules.** No kerf, no power/speed tables, no forbidden-material
  check (PVC and similar).

Function:

- **G8 STL only.** No 3MF or STEP reading; BoardCraft writes `preview.step` that MakerCraft
  cannot open, so the "mill the enclosure from the board's STEP" story in
  `boardcraft/docs/MAKERCRAFT_BRIDGE.md` does not close.
- **G9 G-code view has no per-layer numbers.** The 3D orbit view and the Z-layer filter exist
  (`viewer3d.rs`, `main.rs`), for G-code and STL. Missing are per-layer time and material, a
  travel/extrusion split and a comparison of two G-codes.
- **G10 No job queue, no live progress.** No websocket client; Moonraker is polled over HTTP.
- **G11 Bench capture is a labelled demo file.** Honest, but it means no measurement, decode or
  export in Rust.
- **G12 No first-article loop.** The pedalboard README says to check one spacer on the rod before
  printing 28 and to build one key first. Nothing records measured against nominal.
- **G13 Cost is filament only.** No wood, steel, bought parts or machine hours.
- **G14 No device test.** The pedalboard is a USB MIDI device; there is no MIDI code in the repo
  to verify 30 notes on channel 4.
- **G15 Firmware is detected, not built.** `mcu_flash_uf2` exists; build, flash and verify are
  not one step.

Docs and hygiene:

- Tool count: README says 38, which is right (a test holds it; my first count of 37 missed the
  app tool); PRD says 18 and TIERED_PLAN says 17 and 25, both stale. 40 since E0 slice 1.
- PRD says "No database"; `rusqlite` is a dependency and the app code refers to SQLite.
- PRD has the "HAL traits" heading twice and uses em dashes; README shows mojibake in its link
  row; TIERED_PLAN lists the NSIS installer as open while `installer/` and `dist/` exist.
- HELP.md names CADCraft as the model source, PRD names solidcraft, README names neither.
- `makercraft-app/src/main.rs` (2,122 lines) and `makercraft-core/src/lib.rs` (1,587 lines) are
  monoliths; app, hal and mcp crates have no `tests/` folder.
- HANDOVER still lists `scripts/install-craft.ps1` as untracked work to verify; two identical
  "HELP.md seven sections" commits sit at the top of the log.

## 6. Improve before extending (about 2 days, little net growth)

1. One truth for counts and status: generate the tool list in README, PRD and plan from
   `tools/list`, as a test that fails on drift.
2. Split `main.rs` and `lib.rs` by workbench and by command family; no behaviour change.
3. Add read and write roots for the MCP server, same flags as BoardCraft.
4. R-form arcs: compute the centre, interpolate, drop the fallback.
5. One hardware session with whatever is physically available, written down as a dated record:
   which calls were exercised on which device, what failed. Until then README should say
   "simulated only" next to Tier 11.
6. Decide the bench policy (section 9, decision 1) and say it in the PRD.

## 7. Extensions to 40k lines

Current: 13,240 lines. Budgets include tests. LOC is a size marker, not the goal; each extension
has an acceptance check that works as a gate.

| # | Extension | What it adds | Lines | Days | Accepts when |
|---|---|---|---|---|---|
| E0 | Pack system | Loader, manifest, validation and search path for data packs (section 12): city, machine, material, build, recipe, skill; built-in packs embedded, user and project packs override; Vienna and the pedalboard move out of Rust source into packs | 2,000 | 2 | The app starts with no pack and is still complete; adding a folder adds a city or a build with no Rust change |
| E1 | Build gates and project state | `project.json` beside the files; gates `geometry_ready`, `printable`, `sliced`, `toolpath_safe`, `fabricated`, `fits`, `bring_up`; input hashes, staleness, history; a gate passes only through its own tool run; gate dashboard; MCP gate tools | 2,500 | 2 | Changing one STL turns `printable` and everything after it stale |
| E2 | Geometry source adapters | Trait `GeometrySource`; SolidCraft (`solidcraft-cli run --param --out`, `eval` for mass), CADCraft CLI for DXF, generator scripts (`uv run ... cad/*.py`), mesh to codecad-mcp, freecad-mcp, qcad-mcp like BoardCraft's kicad mesh; "regenerate" and source-newer-than-output staleness | 3,000 | 3 | A parameter change in a SolidCraft script regenerates the STL and re-audits it in one command |
| E3 | Slicer orchestration | Probe PrusaSlicer or OrcaSlicer CLI; map machine profile and material to slicer config; plate packing for many small parts (184 for the pedalboard); slice per plate; read time and filament from the G-code; feed the result to the existing linter | 3,000 | 3 | The pedalboard yields N plate G-codes with real print hours, all through `gcode_check` |
| E4 | G-code engine v2 | R arcs, firmware flavours (Klipper, Marlin, GRBL), per-layer statistics on top of the existing 3D view and Z filter, diff of two G-codes, 3MF and STEP bounding data | 2,500 | 2 | Per-layer time and material match the slicer's own numbers within a stated tolerance |
| E5 | 2.5D CAM for DXF and SVG (mill) | Shared 2D kernel (import, clean-up, offset, ordering, nesting) used by E5 and E12; profile, pocket, drill, tabs, lead-in; tool library; feeds from `calc_feeds_speeds`; polyline offsetting through an existing crate (candidate `cavalier_contours`, check crates.io first); GRBL output through the linter | 3,500 | 3 | `base_layout_30.dxf` becomes a drilling program for the Happylab portal profile that passes lint |
| E6 | Job queue and machine sessions | Queue in SQLite; live progress (Moonraker websocket, OctoPrint, PrusaLink, GRBL); confirm-gated pause and cancel; job journal with outcome and failure reason; webcam snapshot where the printer offers one | 3,000 | 3 | A plate goes from queue to "done" with a journal entry, on real hardware |
| E7 | Bench in Rust | Measurements on captured waveforms (frequency, Vpp, duty, rise); UART, I2C, SPI decode on logic captures; CSV and VCD export; SWD/JTAG through an existing crate (candidate `probe-rs`, check crates.io first); Hantek over `rusb` if the protocol allows; PicoScope stays an optional peer (vendor SDK needs FFI, which `forbid(unsafe_code)` rules out); bring-up recipes with pass or fail | 4,500 | 4 | A recipe file for the pedalboard controller passes or fails the `bring_up` gate |
| E8 | First article and metrology | Fit coupons requested through E2 parameters, measured-vs-nominal log, per-printer compensation hints (hole shrink), "one before many" rule in the gates | 1,200 | 1 | Printing 28 spacers is blocked until one measured spacer is recorded as fitting the rod |
| E9 | Capability planner on city packs | Reads city and machine packs (loader is E0, Vienna content is data, section 9): project needs against home and space profiles; where each part gets made; what is missing; briefings to book; visit plan; cost roll-up over all BOM categories | 1,600 | 2 | The pedalboard produces a per-location plan with the briefings to book first; a second city loads from data alone, with no Rust change |
| E10 | Device test bench | Firmware build wrapper (cargo, elf to UF2), flash, serial check; USB MIDI monitor and note-map test through an existing crate (candidate `midir`, check crates.io first); HID later | 1,300 | 1 | "Press every pedal" ticks 30 notes on channel 4 and writes the result to the gate |
| E11 | Build book | From project state: Markdown build guide with BOM, plates, drawings, measured values and photos, for others to rebuild | 1,000 | 1 | organcraft's pedalboard README section is generated, not hand-kept |
| E12 | Laser workbench | The friendly front end the makerspace lasers lack (section 9): import SVG, DXF, PDF; fix the usual faults (units, open paths, duplicates, text not converted, stroke width); cut, score and engrave as named operations mapped to each machine's own convention; kerf and fit tests; nesting on real sheet sizes; time and cost estimate; material allow and deny list; export in the form the space's laser software takes, plus a one-page job card | 3,000 | 3 | A box with finger joints goes from SolidCraft or DXF to a Happylab-ready file and job card; a PVC job is refused; first cut fits without a second trip |
| | **Total** | | **32,100** | **30** | 13,240 + 32,100 = about 45,300; the 40k mark is passed before E11 and E4. If PatternCraft owns the 2D kernel (section 12), E5 and E12 shrink by roughly 2,500 and the total lands near 43k |

The day figures are agent working days with one agent in the repo; several can run in parallel
where crates do not overlap (E5 and E7, for example), so the calendar time is closer to two weeks.

### Pathways

- **P1 Pedalboard to first key** (Sandra's own, proves A and E): E0, E1, E2 (generator adapter
  first), E3, E8, E10. About 12 days. Ends with one key built, measured and playing a note.
- **P2 Model to printed part** (the Hacker News chain, proves C): E2 (SolidCraft), E3, E6.
  Shares E2 and E3 with P1.
- **P3 Board to bring-up** (with BoardCraft, proves D): E7, E10, plus STEP read from E4 so the
  board's `preview.step` gives an enclosure envelope.
- **P4 Makerspace and laser day** (proves A at Happylab, and is the one most other people will
  use): E9, E12, then E5, then the existing `makerspace_pack`. Sandra is not buying a laser; the
  spaces have them, so this pathway is entirely about arriving with a file that works first time.

Start with P1. It is a real build with a real end state, it forces the spine (E1) and the middle
(E3) into existence, and P2 falls out of it almost for free.

## 8. The pedalboard trajectory, step by step

| Step | Where | MakerCraft today | Missing |
|---|---|---|---|
| Set dimensions for your organ | home, `cad/pedalboard.py` | none | E2 generator adapter, staleness |
| Audit 11 STLs, 184 parts | home | `project_inspect`, `batch_stl_audit` (done 2026-12-03) | gate record (E1) |
| Print one spacer, one sensor mount, one guide block; check on the 8 mm rod | home printer | none | E3 slicing, E8 first article |
| Print the rest in plates | home or Happylab Prusas | upload exists | E3 plate packing and time, E6 queue |
| Key strips and base | Happylab wood shop (ASU Holz briefing first) | cut list tags, pack | E9 visit plan and cost |
| Drill base from `base_layout_30.dxf` | Happylab portal CNC | `dxf_inspect` fit check | E5 CAM, or paper template as fallback |
| Controller board, Hall switches, shift registers | Metalab or home | serial, logic capture | E7 decode and recipe |
| Build and flash firmware | home | `mcu_probe`, `mcu_flash_uf2` | E10 build wrapper |
| One key end to end | home | none | E10 MIDI test, E8 record |
| All 30 keys, then into OrganCraft on channel 4 | home | none | E10 note-map test, E11 build book |

Status today, in the words of the organcraft README: a design, not yet a built and tested
instrument. The fastest honest progress is one physical key, not more software; P1 is ordered so
that the software needed for that key comes first.

## 9. Vienna pack and the makerspace laser

Added after Sandra's note of 2026-12-13: MakerCraft should carry very extensive advice and
how-tos for the existing Vienna makerspaces, with other cities pluggable later, and should make
the makerspace lasers usable, because their own software is what keeps people away.

### What exists

`skills/makercraft-vienna-makerspaces/SKILL.md` is about 25 lines for three spaces, compiled into
the binary, and the `Vienna & Buying` tab shows the same. One laser profile exists
(`CO2 Laser 1600x1000 (Happylab)`), and its only rule is a Z-below-focus warning. That is a
placeholder, not advice.

### What the web says today (looked up 2026-12-13, to be re-checked on site)

- Happylab's laser briefing covers two machine families: Trotec and Thunderlaser, each with its
  own slides and wiki page. Trotec's customer story names a Speedy 400 and a Q500 at Happylab.
  Two families means two different software paths for the same drawing.
- Happylab's CNC courses are built on Vectric Cut2D and Cut3D.
- Happylab describes its laser cutters as its most popular machines and easy to use. That does
  not match "underused in a corner"; the complaint may fit other spaces better, or fit first-time
  users rather than regulars. Worth asking in each space before building for the wrong problem.
- Happylab Wien is closed from 24 Dec 2026 to 6 Jan 2027 (co-working stays open).
- The 1600 x 1000 mm bed in MakerCraft's laser profile was not confirmed by anything found today.
- Other Vienna spaces to cover beyond the three in the skill: TMW techLAB, Werksalon, Mz
  Baltazar's Laboratory, Vienna OpenLab. None of their machine lists was checked.

### Why these lasers feel hard

The typical Trotec path is: draw in a vector program, encode the operation in the stroke colour
(exact RGB values), make every cut line a hairline, print through a printer driver into the laser
software, pick a material entry, sort vectors, focus, start. The Thunderlaser path is a different
program with layers instead of print colours. A beginner fails on things no one mentions in the
room: wrong units after DXF import, a 0.1 mm stroke that engraves instead of cutting, doubled
lines that cut twice, text that was not converted, a drawing larger than the sheet, material the
space forbids. Each failure costs booked machine time.

MakerCraft cannot and should not replace the laser software on the space's PC. It can remove
every one of those failures before the visit:

1. **Operations, not colours.** The user says cut, score, engrave. The city pack knows that this
   machine wants this colour and this stroke, and the export writes it that way.
2. **Preflight with repair.** Units, scale, open and duplicate paths, text, stroke width, sheet
   fit, minimum feature size, parts that fall out of engraved areas.
3. **Fit before the trip.** Kerf value per machine and material from the pack, a kerf and
   finger-joint test coupon as the first job, compensation applied to the real parts.
4. **Sheet planning.** Nesting on the sheet sizes the space sells or allows, a cut order that
   keeps inner contours first, a time and cost estimate.
5. **Job card.** One printed or phone page: which machine, which material entry, focus, the steps
   on that machine's software in order, with the space's own wording, what to clean up after.
6. **Material rules.** Allow and deny per space (PVC and other chlorinated plastics refused
   everywhere), with the reason shown.

Sending jobs to a laser directly is a later question. Thunderlaser machines use Ruida
controllers, for which open tooling exists, but whether a space allows a foreign sender on its
machine is the space's decision. Not planned here.

### City pack format

Data, not Rust, so another city is a folder:

```
cities/vienna/
  city.toml               name, language, currency, last full review date
  spaces/happylab.toml    address, access model, briefings, booking, house rules, sources
  spaces/metalab.toml
  spaces/maker-austria.toml
  machines/*.toml         per machine: kind, envelope, software path, file convention,
                          operation mapping, materials allowed and refused, kerf table,
                          briefing required, each value with source and date checked
  howto/*.md              first visit, first laser job, first portal CNC job, first Prusa
                          job, wood shop, what to bring, what it costs, who to ask
```

Rules for the pack, in the spirit of "no false green":

- Every fact carries a source and a date. A value seen on site by a person outranks a web page.
- Anything older than twelve months, or never confirmed on site, is shown as unconfirmed in the
  app and on the job card.
- Prices, opening hours and membership terms are linked, not copied, because they change.
- The built-in Vienna pack ships with the app; a pack folder beside the config overrides it.

### How-to coverage for Vienna (target for the first pack)

Getting in (which space for which kind of work, tours, membership and briefings in the order they
must be booked), the laser (first job end to end on each machine family, materials and where to
buy sheet stock in Vienna, kerf and fit, engraving photos, living hinges, boxes), the portal CNC
(from DXF to Vectric and to MakerCraft's own toolpath once E5 exists, clamping, tools to bring),
printing on the space's Prusas (slicer profiles, what to bring, queue etiquette), the wood shop
(what the briefing covers, what cut lists should look like, what to have cut by a supplier
instead), electronics benches (what is there, what to bring), a realistic cost page per project
type, and a "day plan" template. Roughly 15 to 20 how-to pages. Most of this needs one or two
visits with a notebook; the first version should mark clearly which pages are written from the
spaces' own published material and which from a visit.

## 10. Decisions needed from Sandra

1. **Bench policy.** DECIDED 2026-12-13: port into Rust, Python servers optional peers only
   (section 12). Open sub-question: drop PicoScope or keep it as an optional peer.
2. **SQLite for jobs.** The PRD forbids a database until a job queue exists; E6 is that queue.
3. **Slicer.** PrusaSlicer or OrcaSlicer as the first supported CLI.
4. **Reference rig.** Which printer and CNC are physically available for the hardware session;
   the reference rig in the docs is Ender-3 class and 3018 class.
5. **Pedalboard CAD.** Keep the Python generator (works today) or re-author the printed parts as
   a SolidCraft script so the project shows the SolidCraft path.
6. **PRD non-goals.** "No slicer engine" stays true with E3 (orchestration only). "No CAD
   modeling" stays true with E2. E5 is a real CAM engine and needs the non-goal list amended.
7. **2D kernel.** Shared crate with PatternCraft (preferred), fold PatternCraft into MakerCraft,
   or keep both and limit MakerCraft to file preparation.
8. **Which laser problem.** Is the target the first-time user at Happylab (who has working but
   unfriendly software), or a space where the laser really sits unused? The answer decides
   whether file preparation is enough or a sender is wanted, and which space to visit first.

## 12. Structure decisions of 2026-12-13: packs, builds, ownership

Three instructions from Sandra after the first version of this document: MakerCraft is to go for
the Storytold community space; city-specific material must be a plugin type, with other plugin
types to follow; and specific projects such as the organ pedalboard must sit in well organized
subdivisions. She also pointed at RobotCraft and robotics-mcp as a further overlap.

### 12.1 Why this forces a pack system

A Storytold app must build from a fresh clone, alone, on three platforms, and be useful to a
stranger. Today the Rust source mentions Vienna, Happylab, Metalab or Maker Austria 69 times in
10 files and organcraft or the pedalboard in 5 files (including `calc.rs` and the core tests).
That is Sandra's city and Sandra's project compiled into a general tool. It has to become data.

Plugins here mean data packs, not loaded code: no dynamic libraries, nothing executed from a
pack, so `forbid(unsafe_code)` and the hostile-input rule both hold. A pack is a folder with a
manifest.

```
<pack>/pack.toml     kind, id, title, version, language, requires, reviewed (date), sources
```

| Kind | Holds | First instance |
|---|---|---|
| `city` | Spaces, access, briefings, booking, house rules, how-to pages | Vienna |
| `machine` | Envelope, software path, file convention, operation mapping, kerf and feed tables | Happylab lasers, portal CNC, Prusas; the reference rig |
| `material` | Density, price band, print and cut settings, allowed and refused processes | PETG, birch ply, acrylic |
| `build` | One physical project in subdivisions (12.2) | organ pedalboard |
| `recipe` | Bring-up and test procedures with expected values | pedalboard controller |
| `skill` | Agent guides, as the eight bundled today | existing `skills/` |

Search order: packs embedded in the binary (a small generic set, so the app is complete with
nothing installed), then the user's config folder, then the open project folder. Later wins. A
city pack may ship machine packs inside it. Later kinds that fit the same loader: supplier lists,
language packs, course material for makerspace staff.

For the Storytold pitch the Vienna pack is the worked example that proves the mechanism, in the
same way TravelCraft's cartridges do. It ships as a pack, visibly dated, not as text in the UI.

### 12.2 Builds in subdivisions

A build is one physical thing. It is divided into assemblies, an assembly into parts, and every
part names its process. The manifest maps onto files where they already are; nothing in
organcraft has to move.

```
hardware/pedalboard/              (stays in the organcraft repo, which owns the design)
  build.toml                      id, title, status: design | first-article | built, packs needed
  assemblies/
    frame.toml                    base board, cheeks, stop rail      -> saw, portal CNC
    keys.toml                     30 key strips, sharp blocks        -> wood shop
    pivot.toml                    rod, supports, spacers             -> buy, print
    sensing.toml                  magnets, carriers, sensor mounts   -> print, buy
    controller.toml               Pico, shift registers, case        -> solder, print
    firmware.toml                 crate path, target, test recipe
  cad/  stl/  drawings/  firmware/   (as today)
  journal/                        first-article measurements, job outcomes, photos
```

Each part line carries: name, quantity, process (`print`, `mill`, `laser`, `saw`, `turn`, `buy`,
`solder`, `flash`), source file, material, and optionally where it is to be made. Gates (E1) then
run per assembly, so "sensing is printable and first-article checked, keys are not cut yet" is a
state the app can show. A repo with several builds (organcraft has pedalboard and clicker) lists
them in a `builds.toml` at the `hardware/` level. The existing flat cut list CSV stays valid as
input; the manifest adds the grouping.

### 12.3 Who owns what

Checked on Goliath on 2026-12-13.

| Repo | Owns | Overlap found | Resolution |
|---|---|---|---|
| makercraft | Build format, gates, preflight, slicing and job desk, bench, packs | | |
| organcraft | The instrument; the pedalboard and clicker designs | none in code | Add `build.toml` there; MakerCraft reads it |
| boardcraft | Board design gates; `saschirob-pdu` electronics | STEP hand-over not consumed | STEP read in E4; PDU appears as an assembly of the Saschibot build |
| robotcraft (12,000 lines of Rust in four crates) | Robot studio: URDF, kinematics, simulation, tele-op; Saschibot design data | `docs/saschibot/` holds the physical build: `PLAN_HARDWARE_BUILD.md`, `KIT.md`, `BOX_FABRICATION_HAPPYLAB.md`; `assets/saschibot/fabrication/` holds 10 STLs and 4 DXFs; `saschibot.rs` has `bom` and `makerspace` subsystems | The build becomes a `build` pack in the robotcraft repo, same format as the pedalboard; RobotCraft keeps embodiment and drops its own BOM and makerspace answers in favour of the manifest |
| robotics-mcp (Python) | Fleet robotics server | One Saschibot file (`pipeline/09_saschibot_active_inference_arm_lift.py`); the build is not there. `rust-saschirob-mcp` is archived, its content ported into robotcraft | Nothing to do for MakerCraft |
| patterncraft (8,300 lines) | Vector to machine process: Pattern IR, SVG ingest, plotter, CNC, laser, embroidery output | Direct overlap with E5 (2D CAM) and E12 (laser workbench) | One 2D kernel, not two. Preferred: publish the Pattern IR and path operations as a crate on crates.io and use it from both apps, so neither has a sibling path dependency. MakerCraft then adds only what is specific to it: preflight for a named machine, city mapping, kerf coupons, job card |
| Python bench servers | Live instruments today | Same instruments as `makercraft-hal` | Port (decided); optional peers afterwards |
| reversecraft (13,100 lines in 14 crates) | Understanding an existing thing: binaries, sites, and a hardware lane | `reversecraft-board` does board triage from a photo (mock backend only, says so on every result). Parked ideas in its plan: netlist recovery, remake, bench comparison, table leg, figurine, bookcase. "Remake" and "bench comparison" reach into MakerCraft's ground | ReverseCraft owns finding out what a thing is; MakerCraft owns making it and owns the instruments. The hand-over is a `build` pack: a remake ends as a manifest MakerCraft can open. Bench comparison calls MakerCraft's bench over MCP when present |

Saschibot is therefore the second build after the pedalboard, and a harder test of the format:
printed and cut parts, a box made at Happylab, a KiCad board, a URDF. If one manifest format
describes both, the subdivision design is right.

### 12.4 Effect on the plan

E0 (pack system) is new and comes first. E7 grows because drivers are ported. E9 shrinks because
city content is data. E5 and E12 wait for the PatternCraft decision. The Storytold checklist is
in `docs/STORYTOLD_BETA_TODO.md`.

## 14. The product layer (added 2026-12-13, third round)

Sandra's brief: an extensive catalog of skills, how-tos, external references and cookbooks for
several types of maker project; very good onboarding and a first-time helper; dashboard and
kanban; extensive multilevel README and help; agentic workflows; advanced chat; LLM onboarding;
skinning; i18n. "A jewel in our crown."

### 14.1 What is already there

| Piece | State found |
|---|---|
| Welcome screen | `welcome.rs`, 281 lines, starter cards, show-on-startup preference |
| Dashboard and kanban | `dashboard.rs`, 478 lines: bench readiness, handholding guides, kanban in SQLite. Cards are free text, not tied to builds or gates |
| Chat dock | `chat_dock.rs`, 693 lines: Ollama, LM Studio, OpenAI-compatible; all eight skills assembled into the preprompt; read-only tool calls |
| Skills | 8 `SKILL.md` files, embedded, served over MCP |
| Help | `HELP.md`, 68 lines in seven sections; four sub-guides of about 1 kB each; owner's manual booklet |
| i18n | `i18n.rs`, 148 lines, compile-time `enum I18nKey`, seven locales declared. This is the model `CRAFT_I18N_STANDARD` (2026-12-12) retired in favour of catalog rows over upstream `craft-i18n` |
| Skins | Dark and light and a density setting in `main.rs`; no theme data, no zoom code found |

So most of the brief has a first version. What is missing is depth, and one idea that ties the
pieces together: everything the user reads or the agent follows is a pack, and everything on the
dashboard is derived from the state of a build.

### 14.2 Knowledge catalog

Four levels, each a pack kind, each linking down to the next:

| Level | Pack kind | Answers | Reader |
|---|---|---|---|
| Skill | `skill` | One technique: "measure kerf", "tune first layer", "read a shift-register chain" | agent, chat model, human |
| How-to | `howto` | One task on one machine from start to finish | human at the machine |
| Cookbook | `cookbook` | One type of project: what it takes, in what order, with which gates, and what goes wrong | human planning, agent planning |
| Build | `build` | One specific thing (pedalboard, Saschibot) | everyone |

plus `reference`: curated external links, each with what it is good for, licence note and the
date it was last checked. Links only, no copied text. A link checker runs in CI and marks dead
entries instead of deleting them.

Project types for the first cookbooks:

1. Printed functional parts and enclosures
2. Laser-cut boxes, panels and jigs
3. CNC-routed wood and plastic parts
4. Electronics assembly and board bring-up (with BoardCraft)
5. USB input devices: MIDI and HID (pedalboard, button boxes, controllers)
6. Small robots and mechatronics (Saschibot is the worked example)
7. Workshop furniture, fixtures and wood-shop work in a makerspace
8. Repair and remake of an existing object (with ReverseCraft)
9. Musical instrument building (with OrganCraft)
10. Sensor nodes and their housings

Each cookbook has the same parts: what you end up with, skills needed, equipment (owned or in a
space), steps with their gates, cost and time ranges, pitfalls, and a small starter build pack
that can actually be made.

Target for a first serious catalog: about 40 skills, 60 how-tos, 10 cookbooks, 150 references.
This is writing, not Rust, and it does not count toward the line total. Budget about 10 agent
days, and it is the part that most needs a human at a real machine. Every page states which of
three levels it has reached: written from published sources, checked by an agent against the
tools, or done on a real machine by a person. "No false green" applies to advice as well.

### 14.3 Onboarding and first-time helper

A first run that ends with a configured bench and something to make, in under ten minutes:

1. **Bench interview.** What do you own, what can you use elsewhere, what do you want to make.
   Produces the bench profile, picks a city pack if one matches, and names the first cookbook.
2. **Tool probe.** Slicer, CAD CLIs, sigrok, serial ports, printers on the LAN. Each is found,
   missing with an install hint, or not needed for what was chosen.
3. **LLM onboarding.** Detect Ollama and LM Studio, list the models present, recommend by the
   machine's memory following `CRAFT_LLM_PROVIDER_STANDARD`, run one test prompt and one tool-call
   test, and say plainly when no model is available. The app stays fully usable without one.
4. **First build.** A bundled small build (a calibration piece plus a fit coupon) so the gates,
   the plates and the job card are seen once on something harmless.
5. **Helper afterwards.** A "what next" strip derived from build state, and context help on every
   tab that opens the matching how-to.

### 14.4 Dashboard and kanban

Keep the kanban, change where cards come from. Cards are generated from build manifests: one per
assembly or per plate, per visit, per order. Gated columns move by gate result, not by dragging:
a card cannot sit in "done" while its gate is stale. Free cards stay possible for everything
else. The dashboard shows, in this order: next action, builds and their gates, job queue, bench
readiness, the next makerspace visit with what to bring.

### 14.5 Documentation

README stack as in `CRAFT_README_STACK_STANDARD` (root README, PRD, architecture, plan, HELP,
sub-guides), with counts generated from the code so they cannot drift again. In the app: a
searchable help center over all how-tos and skills, a generated MCP and CLI reference, and the
booklet built from the same sources.

### 14.6 Agentic workflows

Named, inspectable procedures as a `workflow` pack kind: an ordered list of MCP tools with
inputs, stop conditions and confirm points. First set: "geometry to checked plates", "fit test
by parameter sweep", "prepare a makerspace day", "board bring-up", "flash and verify a USB
device". Offered three ways: MCP prompts for outside agents, slash commands in the chat, buttons
in the app. Every workflow has a dry run. Anything that heats, moves, flashes or writes outside
the project stays behind the existing confirm gates; a workflow cannot pre-approve them.

### 14.7 Advanced chat

- Multi-turn with tool calling: read-only by default, actuation only through the confirm gates.
- Grounded in the open build: its manifest, gate state and last job outcomes are context.
- Skill retrieval instead of stuffing: with 40 skills and 60 how-tos the preprompt cannot hold
  them all, so the chat selects the few that match (a plain keyword ranking is enough to start).
- Answers point to the how-to or skill they rest on.
- Optional photo input for vision-capable models (a failed print, a solder joint), clearly
  marked as the model's opinion.
- History kept per build and exportable into the build journal.

### 14.8 Skins

Themes as data (`skin` pack: palette, fonts, density). A test computes contrast for every text
and background pair in every shipped skin and fails below a set ratio, which turns the "never
light grey on white" rule into a gate. Ctrl+mouse-wheel zoom. A bench mode with large targets for
a touch screen or dirty hands next to the machine.

### 14.9 i18n

Move from the enum model to catalog rows over `craft-i18n` at the pinned rev in
`CRAFT_SHARED_CRATES.md`, as the standard requires. Packs carry their own language field, so the
Vienna pack can exist in German and English without touching the app catalog. Check what the
seven declared locales really cover before listing them anywhere.

### 14.10 Extensions and budget

| # | Extension | Lines | Days |
|---|---|---|---|
| E13 | Catalog engine: pack kinds `howto`, `cookbook`, `reference`, `workflow`, `skin`; browser, search, link checker | 2,000 | 2 |
| E14 | Onboarding, tool probe, LLM onboarding, first build | 1,800 | 2 |
| E15 | Dashboard and build-driven kanban | 1,500 | 2 |
| E16 | Agentic workflows | 1,800 | 2 |
| E17 | Advanced chat | 2,200 | 2 |
| E18 | Skins, contrast gate, zoom, bench mode | 1,000 | 1 |
| E19 | i18n migration to `craft-i18n` | 1,200 | 2 |
| E20 | README stack and in-app help center | 800 | 1 |
| | **Product layer** | **12,300** | **14** |
| | Catalog content (not Rust) | | about 10 |

With section 7 this comes to 13,240 + 32,100 + 12,300 = about 57,600 lines and about 44 agent
days plus content. The 40k target is passed well before the end; it should be read as a floor.

### 14.11 A caution on order

The list above is broad, and breadth is what the repo already has. What it lacks is one path
that has been walked to the end on real hardware. A jewel is judged by that. Suggested order:
first the pedalboard path to one playing key (section 7, P1), then the product layer wrapped
around a path that is known to work, with the first cookbook written from that experience. E13
(the catalog engine) and E19 (i18n) can run in parallel from the start because they touch
different files.

## 16. Progress log

- 2026-12-13, E0 slice 1 (Claude, Fable 5.2): `makercraft-core::packs` with manifest parsing and
  validation, folder scanning, layering (built in, user folder, project), requirement checks,
  confined file reads, sourced and dated fact files with three confidence levels, and a per-pack
  count of what its facts rest on. Commands `packs.list` and `pack.read`, MCP tools `packs_list`
  and `pack_read`, CLI `packs list` and `packs show`. First built-in packs as data under
  `packs/vienna/`. 37 new tests (34 core, 3 MCP); workspace at 95 passing, clippy and fmt clean.
  Format guide: [PACKS.md](PACKS.md).
- 2026-12-14, E0 slice 2 (Claude, Fable 5.2): build manifests. `makercraft-core::builds` reads
  `build.toml` and `assemblies/*.toml` of a build pack, with statuses design, first-article and
  built, eight processes, totals per process, and problems reported for a missing assembly, a
  missing source file, a part in two assemblies and a status no journal record backs. Command
  `build.show`, MCP tool `build_show`, CLI `build show`. The pedalboard manifest is written in
  the organcraft repo (six assemblies) and loads with no problems: 184 printed pieces in 11
  lines, as in the cut list. 30 new tests; workspace at 125 passing. The manifest uses
  `pack.toml` plus `build.toml`, where section 12.2 sketched `build.toml` alone, so that a
  build is found by the same scan as every other pack.
- 2026-12-14, E1 slice 1 (Claude, Sonnet 5.5): gates. `makercraft-core::gates` holds the seven
  gates per assembly, applicable by what the parts are, an append-only history in
  `journal/gates.jsonl` with SHA-256 input hashes and the upstream run each record followed,
  and staleness from changed files, deleted files, a changed assembly file or a later run of an
  earlier gate. `run_gate` is the only writer and takes no outcome. Only `geometry_ready` has a
  check (closed STL mesh, DXF with entities; other types are inconclusive). The other six are
  refused until their tools exist (E3 slicer, E5 CAM, E8 first article, E10 bench). Commands
  `build.gates` and `gate.run`, MCP tools `build_gates` and `gate_run`, CLI `build gates` and
  `build gate-run`. The gate history no longer counts as a journal record for the status rule.
  22 new tests; workspace at 147 passing. On a copy of the pedalboard, `geometry_ready` passes
  for frame, keys, pivot and sensing; the controller assembly was not run. Two mutations
  (ignore file changes, ignore re-runs of earlier gates) each made the matching tests fail.
- 2026-12-14, E1 slice 2 + E2 slice 1 (AGY):
  - E1 slice 2: implemented `printable` (closed STL, >= 0.4 mm thickness, bed envelope fit with 90 deg XY rotation, optional `--profile`) and `toolpath_safe` (G-code safety lint against machine profile; raw DXF/SVG stays `inconclusive`) in `makercraft-core::gates`, plus the Build Gates Dashboard (`crates/makercraft-app/src/gates_panel.rs`) embedded in the Project Workspace tab via `dispatch`.
  - E2 slice 1: `makercraft-core::geometry_source` with `GeometrySource` trait (`GeneratorScriptAdapter`, `SolidCraftAdapter`, `CadCraftAdapter`), CLI probing (`uv`, `solidcraft-cli`, `cadcraft-cli`), source-newer-than-output staleness, and confirm-gated `regenerate_geometry`. Commands `geometry.sources` and `geometry.regenerate`, MCP tools `geometry_sources` and `geometry_regenerate` (catalog 45), CLI `geometry sources` and `geometry regenerate`. Verified live against `organcraft/hardware/pedalboard` (detected `cad/pedalboard.py`, 13 outputs, `stale_source_newer`, `uv` and `solidcraft-cli` available on PATH). 7 new tests; workspace at 154 passing.
- 2026-12-15, E18 + E19 + P1 (E3 slice 1, E8 slice 1) (AGY):
  - E18: `makercraft-core::skins` (Dark Studio, High-Contrast Light, Workshop Bench large-target mode, TOML loader, automated WCAG 2.1 AA `>= 4.5:1` contrast test gate), global `Ctrl`+wheel UI zoom in `makercraft-app`, and `makercraft-core::llm_config` (`~/.craft/ai_config.json` persistence, BUG-030 fix, live Test button in `chat_dock.rs`).
  - E19: migrated `makercraft-core::i18n` from retired compile-time enum to pinned `craft-i18n` (`249a41bd9306a1b34330ac94e596a1a8b881378a`) with `@id` TSV catalogs (`en`, `de` with real umlauts, `en-XA`, `ar-XB`) and `docs/i18n.md`.
  - E3 slice 1: `makercraft-core::slicer` (PrusaSlicer/OrcaSlicer probe, 2D shelf plate packer verified on 184 OrganCraft pedalboard parts -> 4 Prusa MK4S plates, G-code metadata parser, confirm-gated `slice_stl`).
  - E8 slice 1: `makercraft-core::metrology` (append-only `journal/metrology.jsonl`, per-printer XY hole-shrink compensation hints, "one before many" batch guard). MCP catalog now 50 tools; workspace at 167 passing tests.
- 2026-12-15, P1 E10 slice 1 + wired `sliced`/`fits`/`bring_up` gates (AGY):
  - Wired `GateId::Sliced` (slicer G-code metadata + safety lint), `GateId::Fits` (E8 one-before-many metrology guard), and `GateId::BringUp` (`journal/bring_up.jsonl`) in `makercraft-core::gates` and enabled Run buttons in `gates_panel.rs`.
  - E10 slice 1: `makercraft-core::device_bench` (`probe_device_bench_tools`, confirm-gated Cargo `build_firmware` verified dry-run on `organcraft/hardware/pedalboard/firmware`, 30-note MIDI ch 4 note-map verifier + `journal/bring_up.jsonl`). MCP catalog now 53 tools; workspace at 171 passing tests.
- 2026-12-15, E11 Build Book + E9 slice 1 Capability Planner (AGY):
  - E11: `makercraft-core::build_book` (`build.book`, `build_book`, CLI `build book`) generating Markdown build books from manifest, live gates, plate plan, metrology, and bring-up records; verified live on `organcraft/hardware/pedalboard` (6 assemblies, 774 pieces).
  - E9 slice 1: `makercraft-core::planner` (`build.plan`, `build_plan`, CLI `build plan`) routing parts across Home Bench and any loaded `city` pack's `spaces/*.toml` with safety briefings and USB files; verified on Vienna (`ASU Holz`, `unresolved_parts: []`) and a second data-only city (`graz`). MCP catalog now 55 tools; workspace at 173 passing tests.
- 2026-12-15, E12 slice 1 Laser Workbench + E15 slice 1 Build-Driven Kanban (AGY):
  - E12 slice 1: `makercraft-core::laser` (`laser.material_check`, `laser.preflight`, MCP `laser_material_check` / `laser_preflight`, CLI `laser check-material|preflight`) with hard allow/deny material safety list (refuses PVC, ABS, PC, FR4, PTFE, foam), DXF/SVG bed fit + unconverted `<text>` + Trotec RGB checks, and one-page Markdown job card.
  - E15 slice 1: `makercraft-core::kanban` (`build.kanban`, MCP `build_kanban`, CLI `build kanban`) deriving gate-locked cards (`backlog`, `in_progress`, `blocked_or_stale`, `done`) with `next_action` hints; stale/failing gates block `done`. MCP catalog now 58 tools; workspace at 176 passing tests.
- 2026-12-15, E16 slice 1 Workflows + E14 slice 1 Onboarding Probe + E4 slice 1 G-code v2 (AGY):
  - E16 slice 1: `makercraft-core::workflows` (`workflows_list`, `workflow_plan`, CLI `workflows list|plan`) with 4 inspectable workflows and non-bypassable confirm checkpoints.
  - E14 slice 1: `makercraft-core::onboarding` (`onboarding_probe`, CLI `onboarding probe`) probing CAD, slicers, embedded toolchain, sigrok, serial ports, city packs, and redacted LLM config.
  - E4 slice 1: `makercraft-core::gcode_v2` (`gcode_layers`, `gcode_diff`) computing per-layer stats and structural G-code diffs. Fixed Windows 1 MB debug main-thread stack overflow in `makercraft-mcp`. MCP catalog now 63 tools; workspace at 179 passing tests.
- 2026-12-15, E5 slice 1 2.5D CAM + E6 slice 1 SQLite Job Queue (AGY):
  - E5 slice 1: `makercraft-core::cam25d` (`cam_drill_dxf`, CLI `cam drill-dxf`) generating nearest-neighbor TSP GRBL 1.1h peck-drilling G-code from DXF circles and immediately running `lint_gcode_with_profile`. Verified live on `organcraft/hardware/pedalboard/drawings/base_layout_30.dxf` (90 holes, 731 lines, `lint_passed: true` on `Portal CNC 1300x2500 (Happylab)`).
  - E6 slice 1: `makercraft-core::job_queue` (`job_queue_add`, `job_queue_list`, `job_queue_update`, CLI `jobs list`) persisting jobs and outcome notes in SQLite (`journal/jobs.sqlite`) with confirm-gated `paused`/`cancelled`. MCP catalog now 67 tools; workspace at 181 passing tests.
- 2026-12-15, E7 slice 1 Bench DSP + Storytold Beta repo housekeeping (AGY):
  - E7 slice 1: `makercraft-core::bench_dsp` (`bench_measure_waveform`, `bench_decode_uart`, `bench_decode_spi`, `bench_export_vcd`) computing Vpp/Vrms/freq/duty/rise-time, 8N1 UART and Mode 0 SPI decodes, and IEEE 1364 VCD/CSV exports.
  - Housekeeping: `#![forbid(unsafe_code)]` + `[lints] workspace = true` across all 4 crates (zero Cargo/clippy warnings), `NOTICE`, `ATTRIBUTION.md`, `rust-toolchain.toml`. MCP catalog now 71 tools; workspace at 184 passing tests.
- Not done in slice 1: the existing Vienna and pedalboard text is still compiled into the Rust
  source and the bundled skill; the app's `Vienna & Buying` tab does not read the pack yet;
  `build`, `machine` and the other kinds have a manifest but no typed content beyond fact files.

## 15. BoardCraft notes from the same session

- `verify.ps1` passes (154 tests, smoke OK: 3 demos, 5 gates each, none green before a tool run).
- STEP export exists (`adapters/kicad.rs` `export_step`, written as `preview.step` by
  `pcb_preview.rs`), but its result is discarded (`let _ =`), so a failed export is silent, and
  nothing consumes the file yet.
- `demo-pcb-01`: CHANGELOG 0.4.0 says its DRC errors were fixed and it passes; HANDOVER line 43
  still says it stays red on purpose. Stale text, not a false green. README's feature matrix is
  still headed v0.3.2 and HANDOVER's state block still describes v0.3.1.
