# MakerCraft build log

Running record of release builds: failures, regressions and their fixes.

## 2026-12-21 - v0.4.0

- **Pre-build audit** against `mcp-central-docs/standards/TAURI_PRODUCTION_PITFALLS.md`. Most of
  the checklist is about Tauri apps with a Python backend and does not apply to this plain Rust
  app. Item I (a running app keeps its exe locked, so the installer stalls or fails) did apply:
  the vendored `installer/craft-installer.nsi` had no running-app check. Fixed here and in the
  fleet template: setup and uninstall ask the user to close the app first (no forced kill).
- Gates, build, smoke and packaging: see the release run below.
