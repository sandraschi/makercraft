# CLI Reference & 38-Tool MCP Server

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

## MCP `2026-07-28` Stdio Server (38 Tools)

- Launch via `makercraft-mcp mcp` (JSON-RPC 2.0 over stdio) with `skill://` resource support.
- Covers printer probes (Klipper/Moonraker, OctoPrint, PrusaLink, Marlin), confirm-gated GRBL jog & streaming, SCPI instrument probes, serial console & RP2040/MCU flasher, project/BOM/batch-STL inspection, DXF preflight, and Makerspace USB-stick pack building.
