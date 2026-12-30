# `makercraft-mcp` (L2 CLI & MCP Stdio Server)

Dual-mode headless CLI and Model Context Protocol (`stdio`) server for **MakerCraft** (94 tools + `skill://` MCP resources).

```powershell
# Start MCP server over stdio (pure JSON-RPC 2.0 on stdout)
makercraft-mcp mcp

# The same, but a client may only touch files in one folder (details: docs/04_cli_and_mcp.md)
makercraft-mcp --require-allow-path --allow-path D:\projects\robot mcp

# Bench instrument sources, demo captures, and bundled skills
makercraft-mcp instrument-sources
makercraft-mcp instrument-capture oscilloscope --dir $env:TEMP\makercraft-captures
makercraft-mcp skills list
makercraft-mcp skills export --to .cursor\skills
```
