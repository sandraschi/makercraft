# Real G-Code Parser, Safety Linter & 2D Toolpath Preview

Every job passes through MakerCraft's deterministic G-code parser and envelope safety linter before touching hardware.

## G-Code Parser & 2D Preview

- **Modal Parsing**: Supports `G0`/`G1` linear moves, `G90`/`G91` absolute/relative coordinates, `G20`/`G21` inch/mm units, `G2`/`G3` arc notices, and both `;` and `(...)` comments.
- **2D Toolpath Preview**: Top-down XY canvas with feed vs. rapid color differentiation, wheel zoom, drag pan, machine bed outline, and start/end markers.

## Safety Linter with Teeth

- Enforces machine envelope bounds, rapid-plunge errors, sub-zero depth limits, feedrate caps, and nozzle-temperature gates (`passes_safety` is real and CI-gateable via `makercraft-cli check sample.gcode`, which exits with code `2` when unsafe).
- Every word on a line is read, joined or not, as a controller does. A move behind a line number or a mode word is checked like any other.
- A program fails when it contains movement the linter cannot follow: G53, G10 or G92 that moves the origin, canned cycles, probing, splines, arcs outside the XY plane, G90.1, an axis given twice, or two moves on one line.
- A file that cannot be read or parsed fails with exit code `2`. Nothing is checked in its place.
- **Not covered:** clamps, tool length, stock position and work offsets (G54 to G59). The envelope assumes that work zero is the corner of the bed. A pass is not permission to leave the machine alone.
- **Non-Negotiable Safety Rule**: Heaters, spindles, and axis motion remain behind explicit confirm gates.
