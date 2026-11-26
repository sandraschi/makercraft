# `makercraft-hal` (L1 Hardware Abstraction Layer)

Hardware abstraction interfaces for **MakerCraft**: Klipper/Moonraker 3D printers (`printer_live`), GRBL 1.1h CNC routers (`cnc_probe`), Bus Pirate v4 (`bus_probe`), SCPI/USBTMC oscilloscopes (`scope_idn`, `scope_usb`), and sigrok/SUMP logic analyzers (`logic_usb`, `logic_capture`).

## Safety Boundary

- Zero live hardware required in CI; absent devices return clean structured probe receipts.
- Heaters, spindles, and motion commands stay behind explicit confirmation gates.
- `instrument_capture` writes labelled bench capture files and never drives an output or flashes a chip.
