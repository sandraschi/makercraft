# `makercraft-app` (L3 Native egui Studio & CLI)

Native pure-Rust digital fabrication workstation (`eframe`/`egui`) plus `makercraft-cli`.

## Tabs & Modules

- **Workshop & Hardware Studio (`dashboard.rs`, `hardware_viz.rs`)**: 2-bay Maker's Workshop panorama (Ender-3, 3018 CNC, HEPA vac, clickable E-stop, ESD workbench with 7 bench instruments) and interactive device cards wired to `Command::dispatch`.
- **2D Toolpath Preview & 3D Viewer (`viewer3d.rs`)**: Feed vs rapid coloring, wheel zoom + drag pan, bed outline, start/end markers.
- **Safety Lint, Machines, Instruments, G-code & Buying (`reference_views.rs`, `welcome.rs`)**: Deterministic lint viewer, makerspaces of the home city (`shell/page_makerspaces.rs`; Vienna is prepared: Metalab, Happylab, Maker Austria), and hardware buying guide.
- **Local-First AI Chat Dock (`chat_dock.rs`, `Ctrl+J`)**: Grounded in the 8 embedded `SKILL.md` guides.
- **Universal 8-Menu Bar & 5-Item Help Suite**: `Ctrl+K` Command Palette, `F1` Shortcuts, `Project Files & Docs...` (`HELP.md` + Skills viewer), `Esc` E-stop.

```powershell
cargo run -p makercraft-app -- --smoke
```
