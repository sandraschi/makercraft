# G-code preview and safety linter

MakerCraft parses and checks G-code deterministically before any file touches an SD card, Moonraker upload or GRBL stream.

![MakerCraft 2D and 3D toolpath viewer](../screenshots/02_toolpath_viewer.png)

## Real modal G-code parser

- Understands modal `G0`/`G1` rapid and feed moves, `G90`/`G91` absolute/relative coordinates, `G20`/`G21` inch/mm units, `G2`/`G3` arc notices, and both `;` and `(...)` comments.
- Use the **2D Preview** / 3D viewer to inspect rapid vs. feed paths, bed outline, and start/end points: scroll the mouse wheel to zoom, drag to pan, and press `Ctrl+0` to fit the bed.

## Deterministic safety rules

Running **Commands -> Run Safety Lint (`F5`)** checks your program against the active machine profile:

- **Bed envelope gates**: rejects X, Y and Z coordinates outside the profile's travel limits.
- **Rapid plunge protection**: flags `G0` rapid moves plunging downward into material on CNC profiles.
- **Negative-Z protection**: blocks sub-zero Z moves on 3D printer profiles.
- **Feedrate and temperature bounds**: warns or fails on out-of-range feedrates and nozzle temperatures.

## Layer inspection, diffs and CI gates

- Inspect multi-layer 3D print files with `gcode_layers` and compare revisions with `gcode_diff`.
- Run `makercraft-cli check job.gcode --profile printer` in scripts or pre-flight checklists: it exits with code `2` whenever a file fails safety checks so pipelines stop automatically.
