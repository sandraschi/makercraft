# Workshop Panorama, 3D Printers & CNC Routers

MakerCraft's **Workshop** tab renders a live 2-bay pictorial Maker's Workshop connecting digital fabrication machines and ESD test equipment through one `Command::dispatch` bus.

![MakerCraft Workshop](screenshots/01_makercraft_workshop.png)

## Reference Rig & Machine Profiles

- **3D Printer Profile**: Ender-3 class (`220 x 220 x 250 mm`, Klipper / Moonraker), plus live probes for OctoPrint, PrusaLink, and Marlin.
- **CNC Router Profile**: 3018-class desktop CNC (`300 x 180 x 45 mm`, GRBL 1.1h) with toolhead coordinates, spindle speed telemetry, and confirm-gated jog/zero.
- **Fabrication Bay**: Ender-3 printer, 3018 CNC, HEPA vac, and clickable E-stop wired directly into the safety state.

## Vienna Makerspaces & Buying Guide

- Dedicated **Vienna & Buying** tab covering **Metalab**, **Happylab**, and **Maker Austria** along with practical machine, laser, and bench-instrument buying advice.
- Includes companion open-hardware project inspection (`makercraft-mcp project-inspect`) for OrganCraft's DIY MIDI pedalboard and key clicker (`docs/ORGANCRAFT.md`).
