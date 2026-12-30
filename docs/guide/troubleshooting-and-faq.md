# Troubleshooting, safety and shortcuts

## Critical workshop safety rules

- **Physical E-stop first**: `grbl_jog`, `grbl_stream_gcode`, `printer_upload_gcode` and `mcu_flash_uf2` act on real hardware. Stand at the machine, check clamps and clearance, and keep a hand near the physical E-stop. Pressing `Esc` in MakerCraft latches the software E-stop.
- **Match the machine profile**: safety limits come from the active profile (`3018 CNC` vs `Ender-3`). Linting a CNC job against a printer profile (or vice versa) checks the wrong bounds.
- **Oscilloscope ground clips**: desktop scopes have earth-referenced ground clips. Never clip a probe ground to a non-ground-referenced circuit node or you will short it through the scope.
- **Demo captures are labelled**: files written by `instrument-capture` are simulated demo data; never treat them as live bench measurements.

## Common setup issues

- **Serial port permission denied on Linux**: add your user to `dialout` (Debian/Ubuntu) or `uucp` (Arch), install `udev` rules for USBTMC/sigrok devices, and log out/in.
- **PrusaSlicer or sigrok not found**: install `prusa-slicer` and `sigrok-cli` on your `PATH`, then verify with `slicer_probe` or `onboarding_probe`.
- **Confirm gate refused a motion command**: live motion, uploads and flashing intentionally require explicit confirmation (`confirm: true` / `--confirm`).

---

## Keyboard and mouse shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + O` | Open G-code file |
| `F5` | Run Safety Lint |
| `Esc` | Latch software Emergency Stop (E-stop) |
| `Ctrl + K` or `Ctrl + Shift + P` | Open Command Palette |
| `Ctrl + J` | Toggle skill-grounded AI Chat Dock |
| `F1` or `Ctrl + /` | Open Keyboard Shortcuts |
| `Ctrl + 0` | Fit bed in 2D Preview |
| `Ctrl + Mouse Wheel` or `Ctrl + = / -` | Zoom UI |
| `Mouse Wheel` / Drag (in Preview) | Zoom / Pan toolpath canvas |
