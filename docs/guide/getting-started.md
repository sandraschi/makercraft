# Getting started

This chapter takes you from installing MakerCraft to previewing and safety-linting your first G-code job in a few minutes.

## Install MakerCraft

- **Windows installer (recommended)**: download the per-user `setup.exe` from GitHub Releases (no administrator rights needed).
- **Scripted install from a checkout (Windows)**: run `scripts/install-craft.ps1` (add `-RegisterClients` to register `makercraft-mcp` with installed IDEs, or `-Mcpb` for Claude Desktop).
- **macOS and Linux (build from source)**:
  ```bash
  cargo build --release --workspace
  ./target/release/makercraft
  ```
  On Linux, add your user to `dialout` (Debian/Ubuntu) or `uucp` (Arch) for USB-serial access; on macOS, serial devices appear under `/dev/cu.usb*`.

## First 5-minute check

1. **Launch `makercraft.exe`**: the app opens with the built-in sample toolpath and live safety lint report.
2. **Pick your machine profile**: select **3018 CNC** (`300x180x45 mm`, GRBL 1.1h) or **Ender-3** (`220x220x250 mm`, Klipper) from the top bar or **Modify -> Switch Profile**. Always match the profile to your real machine before linting.
3. **Load G-code**: choose **File -> Open G-code... (`Ctrl+O`)**, edit directly in the **G-code** tab, or insert a test path with **Insert -> Insert Sample Square**.
4. **Run the safety linter**: press `F5` (or **Commands -> Run Safety Lint**) and open the **Safety Lint** tab to separate hard errors from warnings.
5. **Explore the 2-bay Workshop**: open the **Workshop** tab to inspect the Fabrication Bench (3D printer, 3018 CNC, HEPA vac, clickable E-stop) and the ESD Electronics Workbench, or press `Ctrl+J` for the skill-grounded **AI Chat Dock**.
