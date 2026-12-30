# Workshop, 3D printers and CNC machines

The **Workshop** tab gives a visual overview of your bench, while **Machines** holds live telemetry and confirm-gated controls for each device.

![MakerCraft 2-bay Workshop panorama](../screenshots/01_makercraft_workshop.png)

## Reference rig and machine profiles

All built-in safety bounds are tested against the declared reference rig:
- **Ender-3 class 3D printer**: `220x220x250 mm`, Klipper / Moonraker.
- **3018 class CNC router**: `300x180x45 mm`, GRBL 1.1h.
- **Bus Pirate v4** at `3.3V` for bench protocol probing.

## 3D printer connections

MakerCraft supports read-only status probes and safety-linted uploads for:
- **Klipper / Moonraker** (`printer_live`)
- **OctoPrint** (`printer_octoprint`)
- **PrusaLink** (`printer_prusalink`)
- **Marlin** over serial (`printer_marlin`)

Every G-code upload (`printer_upload_gcode`) runs through the safety linter and requires explicit confirmation (`confirm: true`).

## GRBL CNC routers and confirm-gated motion

- **Read-only status**: `cnc_probe` queries GRBL status (`?`) without ever commanding motion.
- **Motion & streaming**: `grbl_jog` and `grbl_stream_gcode` move real hardware and require explicit confirmation. Always stand at the machine, verify clamps and clearance, and keep a hand near the physical E-stop. Pressing `Esc` in the desktop window latches the software E-stop immediately.
- **MCU & serial tools**: use the serial exchange and RP2040 UF2 flasher (`mcu_flash_uf2`) with the same confirm-gated safety posture.
