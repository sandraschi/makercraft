# CLI Reference & 81-Tool MCP Server

MakerCraft ships a shared L1/L2/L3 Rust workspace (`makercraft-hal`, `makercraft-core`, `makercraft-mcp`, `makercraft-app`) so human operators and AI agents drive the exact same command bus.

## CLI Quick Reference

```powershell
# Telemetry & G-code safety gate (exit 2 if unsafe)
makercraft-cli status
makercraft-cli lint sample.gcode
makercraft-cli check sample.gcode
makercraft-cli estimate sample.gcode --profile printer

# Bench sources & bundled skills
makercraft-mcp instrument-sources
makercraft-mcp skills list
makercraft-mcp skills export --to .cursor\skills
```

### Laser workbench

```powershell
# 1. Cut a coupon first: a 20 mm square and a comb of slots around the sheet thickness.
makercraft-mcp laser kerf-coupon --thickness-mm 4 --out-dir path\to\project\laser --confirm

# 2. Record what you measured: the square's size and the comb slot that held.
makercraft-mcp laser kerf-record path\to\project --material "birch plywood" --thickness-mm 4 --machine "Speedy 400" --measured-square-mm 19.82 --slot 4 --confirm

# 3. A finger-joint box at nominal size.
makercraft-mcp laser box --width-mm 100 --depth-mm 80 --height-mm 60 --thickness-mm 4 --out-dir path\to\project\laser --confirm

# 4. Plan the job: two copies on a 600 x 300 mm sheet. Leave out --confirm to see the report only.
makercraft-mcp laser job path\to\project\laser\box_100x80x60.svg --material "birch plywood" --thickness-mm 4 --machine "Speedy 400" --sheet 600x300 --copies 2 --project-dir path\to\project --confirm
```

- `laser job` reads DXF, SVG and PDF, repairs doubled lines and loose segments, and names what a
  person must check: units not stated, live text, open outlines, a forbidden material, parts
  larger than the sheet.
- Kerf comes from `--kerf-mm`, else the newest measurement in the project, else a typical value
  for the material; the report says which. `--no-compensate` cuts as drawn.
- `--no-rotate` keeps every part in its drawn orientation, for material with grain.
- A PDF is read one page at a time: `plan.pdf` is page 1, `"plan.pdf#page=2"` is page 2. Size,
  colours, page rotation and page unit are kept. White shapes (the sheet behind the page) and
  shapes outside the clip are left out, live text and images are named, and a shape the PDF
  only crops is read whole with a note. A PDF printed with "fit to page" is scaled, so compare
  the size in the report with the real part. `laser preflight` and `cam mill` read PDF too.
- `--format dxf` writes DXF instead of SVG. With `--confirm` the sheets and the job card go to
  `--out-dir`, or a `laser` folder next to the drawing.
- The colours written (red cut, blue score, black engrave) are general Trotec practice and are
  not confirmed for any Vienna space; the job card says so. Time estimates use assumed speeds
  unless `--cut-mm-s` is given. Cost appears only with `--price-per-minute`.
- Writes files only. MakerCraft never sends a job to a laser.

### 2.5D milling

```powershell
# What cutters and stock classes are known, and starting values for one pair.
makercraft-mcp cam tools --tool em6 --stock plywood

# Plan a program: prints the report and the G-code, writes nothing.
makercraft-mcp cam mill path\to\plate.dxf --tool em6 --stock plywood --depth-mm 6

# Write it. Refused when the linter finds an error for the machine profile.
makercraft-mcp cam mill path\to\plate.dxf --tool em6 --stock plywood --depth-mm 6 --out path\to\plate.nc --confirm
```

- Closed outlines are profiled on the outside, openings on the inside, and a circle of tool
  size is drilled. Closed paths on a layer whose name contains `pocket` are cleared as pockets;
  shapes inside a pocket are left standing. Openings are cut before outlines.
- Outlines get four holding tabs by default (`--tabs 0` cuts parts free and says so) and a
  lead-in from the waste side. Conventional milling unless `--climb`.
- The tool centre runs half a tool outside the part, so the drawing is moved when that would be
  off the table; the report gives the shift and the program header says where zero is.
- Feed, plunge, stepdown and spindle speed come from the library for the tool and stock unless
  given. They are rule-of-thumb starting values from chip load, not from a tool maker and not
  tested on any machine; the report repeats that.
- A project can keep its own cutters and stock classes in `cam_tools.toml` (`[[tools]]` and
  `[[stock]]` tables); an entry with a known id replaces the built-in one.
- The tool ramps into the cut along the path, at 3 degrees unless `--ramp-angle-deg` says
  otherwise; on a small ring that is a helix. `--plunge` goes straight down instead and needs a
  centre-cutting end mill.
- `--finish-mm 0.3` leaves 0.3 mm on the walls and takes it off in one last pass at full depth.
  At most a quarter of the tool diameter. The holding tabs stay.
- The Milling page of the app plans and writes the same program.
- Writes files only. MakerCraft never sends a program to a machine from here.

### Catalog

```powershell
makercraft-mcp catalog list                    # every entry, with counts by pack kind
makercraft-mcp catalog list --kind howto       # or --pack, --tag, --level
makercraft-mcp catalog search kerf coupon      # every word has to be found
makercraft-mcp packs show howto makercraft-howtos kerf-test.md   # read a page
makercraft-mcp catalog check                   # exit 2 when a finding is an error
makercraft-mcp catalog check --online          # also opens each web address once
```

- Entries are the `.md` pages of all loaded packs, the links of `reference` packs, the
  procedures of `workflow` packs and the palettes of `skin` packs. `--dir` adds a project's packs.
- Each page shows the level it claims: `sources`, `agent_checked`, `machine_done` or `unstated`.
- The check covers what each kind must contain and whether links lead anywhere. A dead web
  link is reported and stays in its file. What the kinds are: [PACKS.md](PACKS.md).
- MCP: `catalog_list`, `catalog_search`, `catalog_check`.

### Home city and makerspaces

```powershell
makercraft-mcp city list                       # city packs, and which one is home
makercraft-mcp city home vienna                # or none
makercraft-mcp city show                       # spaces, machines and facts of the home city
makercraft-mcp city find Lyon                  # places of that name
makercraft-mcp city find Lyon --pick 1         # makerspaces the directories know there
makercraft-mcp city find Lyon --pick 1 --confirm   # save them as a city pack
makercraft-mcp city seen metalab laser --confirm   # I was there today, the pack is right
makercraft-mcp city seen metalab laser --value "Two lasers" --date 2026-12-20 --confirm
makercraft-mcp city seen metalab laser --undo --confirm
makercraft-mcp city export D:\share --confirm      # write the home city as a folder
makercraft-mcp city import D:\share\vienna         # what would it bring? --confirm takes it in
```

- `city find` uses the network and names the servers it asks. Its entries are unconfirmed text from public
  directories.
- `build plan` uses the home city unless `--city` is given. An unknown city is an error.
- `city seen`, `city export` and `city import` only show what they would do until `--confirm` is given. How they
  work: [CITIES.md](CITIES.md).
- MCP: `city_list`, `city_show`, `city_set_home`, `city_find`, `city_seen`, `city_export`, `city_import`.

### Slicing a project plate by plate

```powershell
makercraft-mcp slicer plates path\to\project --profile prusa_mk4s            # plan: plates, parts, commands
makercraft-mcp slicer plates path\to\project --profile prusa_mk4s --config slicer/mk4s.ini --confirm
```

- Needs PrusaSlicer. OrcaSlicer has another command line and is not supported here.
- `--config` is a PrusaSlicer `.ini` inside the project, exported from your own printer setup. Without
  it nozzle, filament, temperatures and start code are PrusaSlicer's defaults; only the bed and the
  height come from the machine profile. Do not print such a file without looking at it.
- Quantities come from the build manifest, else from the parts list, else one of each STL.
- Writes `plates/plate_01.stl`, `gcode/plate_01.gcode` and so on, and `plates/plates.json`.
- Parts that are not closed, do not fit, are missing or have no clear quantity are left out, named,
  and make the result not ok. A build that cannot be read in full is not sliced at all.
- Never writes over a file it did not write itself. After an edit by hand, move that file away first.
- A run that was cut off can simply be repeated; files of unclear state are renamed to `*.kept`. Plates left from an earlier, larger run are removed,
  unless they were changed since.
- Hours are the slicer's own when it wrote them (`hours_from: slicer`).
- Without `--config`, PrusaSlicer uses bare defaults: slow, and without a filament. The weight is then
  the volume with the density of PLA (`filament_from: volume_as_pla`).

### Regenerate and audit

```powershell
makercraft-mcp geometry regenerate path\to\project cad/part.py --param height=30 --audit --confirm
```

- Lists every output as new, changed, unchanged or removed, with size and volume before and after.
- `--profile` picks the printer the parts have to fit.
- In a build, `geometry_ready` and `printable` run again for assemblies that use a changed file.
- A Python script gets its packages from a `# /// script` block at its top or from a
  `requirements.txt` next to it; `uv` downloads what is missing.

### Limits of a build

```powershell
makercraft-mcp build limits --dir path\to\project                                  # judge
makercraft-mcp build limits --dir path\to\project --weight-g 320 --runtime-h 9 --confirm   # record
```

- States: `pass`, `fail`, `at_risk`, `stale`, `unmeasured`. Parts alone can fail a limit or put it at
  risk, never pass it. The printed weight is an estimate at 55 percent fill.
- Measurements go to `journal/limits.jsonl` and count until a part or assembly file changes.

### I2C decode

```powershell
makercraft-mcp bench i2c capture.vcd                       # channels SCL and SDA
makercraft-mcp bench i2c capture.vcd --scl D0 --sda D1
```

- A level marked `x` (unknown) is reported and never counts as an acknowledge.
- Reads VCD from PulseView, GTKWave or `bench_export_vcd`. Names a missing device, a refused byte,
  swapped or unconnected lines and a capture that ends too early.

### StencilCraft documents (`.stencilcraft`)

```powershell
# DXF for the laser: writes dxf\label.dxf. Leave out --confirm to see the plan only.
makercraft-mcp geometry regenerate path\to\project cad/label.stencilcraft --confirm

# Job file for the Graphtec CE7000-130 at Happylab: name a .plt file as the output.
makercraft-mcp geometry regenerate path\to\project cad/label.stencilcraft --out-dir plt/label.plt --confirm
```

- Needs `stencilcraft-cli`, found on `PATH` or in `Program Files\StencilCraft`.
- Writes files only. MakerCraft never sends the job to a machine.
- A plotter design wider than 1270 mm (Happylab's published cutting width) is refused.
- A document with kerf switched on is refused: StencilCraft 0.1.0 makes a hole that is its own
  shape larger instead of smaller. Set kerf to 0 in StencilCraft.
- Circles become polylines in the DXF, so drill from the original DXF, not from this one.
- Not yet tried on the real plotter. Force and speed are set on its panel.

## MCP `2026-07-28` Stdio Server (92 Tools)

- Launch via `makercraft-mcp mcp` (JSON-RPC 2.0 over stdio) with `skill://` resource support.
- Covers printer probes (Klipper/Moonraker, OctoPrint, PrusaLink, Marlin), confirm-gated GRBL jog & streaming, SCPI instrument probes, serial console & RP2040/MCU flasher, project/BOM/batch-STL inspection, DXF preflight, and Makerspace USB-stick pack building.

### Lock the server to folders

`makercraft-mcp --require-allow-path --allow-path D:/projects/robot mcp` lets a client read and write files
only inside that folder. `--allow-path` can be given several times. Put `mcp setup` behind the same options and
the client is registered with the lock. A client that is already registered with other options is left as it is, and
the command says so and fails; `--force` replaces or removes it.

- Relative paths, links and `..` are resolved before the check, and the tool gets the resolved path.
- A project folder with a link that leads outside is refused as a whole. `target`, `.git`, `node_modules` and `.venv`
  are not looked into.
- Arguments a tool does not list are refused.
- Places of MakerCraft's own are outside, unless you allow them. So `job_queue_*` and `instrument_capture` need `dir`,
  `makerspace_pack` needs `out_dir`, a confirmed `mcu_flash_uf2` needs `drive` (and that drive allowed), and `city_set_home` and confirmed city changes are refused.
- Without `dir`, reading the built-in packs and your own pack folder still works.
- The lock is about files. It does not limit serial ports or network addresses, and it does not hold back a
  project's own scripts or firmware build once you confirm running them.

### Confirm and failures

- `serial_exchange` with `send_line`, `makerspace_pack` and `instrument_capture` answer with a preview until
  `confirm=true`. The same commands on the command line run at once, as before.
- A call that did not do what it was asked is an error (`isError`), with its details, and stops a `batch`. A
  confirmed `grbl_jog` counts as done only when GRBL answered `ok`. A probe that finds no device is not an error.
- `logic_usb` starts `sigrok-cli`, or the program in `SIGROK_CLI`. A client cannot name another one.
