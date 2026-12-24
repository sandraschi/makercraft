# CLI Reference & 71-Tool MCP Server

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

## MCP `2026-07-28` Stdio Server (71 Tools)

- Launch via `makercraft-mcp mcp` (JSON-RPC 2.0 over stdio) with `skill://` resource support.
- Covers printer probes (Klipper/Moonraker, OctoPrint, PrusaLink, Marlin), confirm-gated GRBL jog & streaming, SCPI instrument probes, serial console & RP2040/MCU flasher, project/BOM/batch-STL inspection, DXF preflight, and Makerspace USB-stick pack building.
