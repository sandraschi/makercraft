# Working headless (CLI and MCP)

MakerCraft ships three binaries from one Rust workspace: `makercraft` (GUI), `makercraft-cli` (G-code and machine CLI) and `makercraft-mcp` (CLI + 94-tool stdio MCP server).

## GUI verification and Bench Mode

```powershell
makercraft.exe --smoke
```

Use `Ctrl + Mouse Wheel` or `Ctrl + = / -` to zoom the interface, switch between 7 locales (`en`, `de`, `fr`, `es`, `ja`, `ko`, `zh`), or toggle **Bench Mode** for high-contrast readability across the workshop.

## Command-line checks (`makercraft-cli` & `makercraft-mcp`)

```powershell
# Machine status and G-code safety gates (default CNC; add --profile printer for Ender-3)
makercraft-cli status
makercraft-cli lint sample.gcode
makercraft-cli check sample.gcode --profile printer
makercraft-cli estimate sample.gcode --profile printer

# Demo bench captures, skills and catalog checks
makercraft-mcp instrument-sources
makercraft-mcp instrument-capture oscilloscope --dir $env:TEMP\makercraft-captures
makercraft-mcp skills list
makercraft-mcp skills show grbl-cnc
makercraft-mcp catalog list
```

`makercraft-cli check` exits with code `2` whenever a file violates safety rules, making it safe to wire into automated pre-flight scripts.

## MCP server (`makercraft-mcp mcp`)

Run `makercraft-mcp mcp` (or `--compact` for the core tool subset) to speak JSON-RPC 2.0 over `stdio`:
- Exposes **94 tools** covering G-code linting/layers/diff, printer/CNC/SCPI probes, confirm-gated motion/upload, laser & 2.5D CAM, PrusaSlicer packing, bench DSP/VCD, SQLite job queue, build gates/kanban, metrology, and makerspace packs.
- Serves all 8 bundled guides as `skill://` MCP resources (`resources/list`, `resources/read`, and `makercraft_skill_read`).
- Full tool reference: [docs/04_cli_and_mcp.md](../04_cli_and_mcp.md) and [docs/PACKS.md](../PACKS.md).
