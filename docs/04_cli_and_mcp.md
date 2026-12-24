# CLI Reference & 76-Tool MCP Server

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

- `laser job` reads DXF and SVG, repairs doubled lines and loose segments, and names what a
  person must check: units not stated, live text, open outlines, a forbidden material, parts
  larger than the sheet.
- Kerf comes from `--kerf-mm`, else the newest measurement in the project, else a typical value
  for the material; the report says which. `--no-compensate` cuts as drawn.
- `--no-rotate` keeps every part in its drawn orientation, for material with grain.
- `--format dxf` writes DXF instead of SVG. With `--confirm` the sheets and the job card go to
  `--out-dir`, or a `laser` folder next to the drawing.
- The colours written (red cut, blue score, black engrave) are general Trotec practice and are
  not confirmed for any Vienna space; the job card says so. Time estimates use assumed speeds
  unless `--cut-mm-s` is given. Cost appears only with `--price-per-minute`.
- Writes files only. MakerCraft never sends a job to a laser.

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

## MCP `2026-07-28` Stdio Server (76 Tools)

- Launch via `makercraft-mcp mcp` (JSON-RPC 2.0 over stdio) with `skill://` resource support.
- Covers printer probes (Klipper/Moonraker, OctoPrint, PrusaLink, Marlin), confirm-gated GRBL jog & streaming, SCPI instrument probes, serial console & RP2040/MCU flasher, project/BOM/batch-STL inspection, DXF preflight, and Makerspace USB-stick pack building.
