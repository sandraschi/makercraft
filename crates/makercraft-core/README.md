# `makercraft-core` (L1 G-code Parser, Safety Linter & Embedded Skills)

Core fabrication domain engine for **MakerCraft**:

- **Modal G-code Parser**: `G0`/`G1`, `G90`/`G91` absolute/relative, `G20`/`G21` units, `G2`/`G3` arc notices, `;` and `(...)` comments.
- **Deterministic Safety Linter**: Enforces 3018 CNC (`300x180x45`, GRBL 1.1h) and Ender-3 (`220x220x250`, Klipper) bed envelopes, rejects rapid plunges (`G0` into material), blocks negative-Z moves on 3D printers, and checks feedrate/nozzle-temperature bounds.
- **Job Estimation & i18n (`i18n.rs`)**: Print/mill duration and travel-distance estimation.
- **8 Embedded Skills (`skills.rs`)**: `workflow`, `klipper-printer`, `grbl-cnc`, `oscilloscope`, `logic-analyzer`, `bus-pirate`, `vienna-makerspaces`, and `buying-guide`.
