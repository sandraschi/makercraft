# MakerCraft build log

Running record of release builds: failures, regressions and their fixes.

## 2026-12-21 - v0.4.0

- **Pre-build audit** against `mcp-central-docs/standards/TAURI_PRODUCTION_PITFALLS.md`. Most of
  the checklist is about Tauri apps with a Python backend and does not apply to this plain Rust
  app. Item I (a running app keeps its exe locked, so the installer stalls or fails) did apply:
  the vendored `installer/craft-installer.nsi` had no running-app check. Fixed here and in the
  fleet template: setup and uninstall ask the user to close the app first (no forced kill).
- Gates, build, smoke and packaging: see the release run below.

- **Release run 1** failed: makercraft-mcp.exe was running from target\release (held by Antigravity). Re-run with CARGO_TARGET_DIR=target\rel.
- **Release run 2** failed at the MCP smoke: Windows PowerShell 5.1 prefixes piped stdin with a UTF-8 byte-order mark, so the server answered with a JSON parse error. The server itself is fine (PowerShell 7 pipe returns a proper initialize result). Fixed in scripts\release.ps1 and the fleet template by setting [Console]::InputEncoding and $OutputEncoding to UTF-8 without BOM before the pipe.
