# MakerCraft User Guide

Welcome to MakerCraft, a local-first digital fabrication bench and electronics instrument studio written in pure Rust. Preview G-code and STL files in 2D/3D, lint jobs against your machine limits, lay out laser and 2.5D milling parts, and inspect bench captures before you cut or print.

![MakerCraft 3D viewer showing calibration part and toolpath on a 3018 CNC bed](../../assets/screenshot-dark.png)

## Start here

1. [Getting started](getting-started.md): install MakerCraft, pick your machine profile, load a G-code file and run your first safety lint.
2. [G-code preview and safety linter](gcode-and-safety.md): 2D/3D toolpath viewer, machine envelopes, rapid-plunge checks, layer/diff analysis and CI exit codes.

## Fabrication and hardware bench

3. [Workshop, 3D printers and CNC machines](workshop-and-machines.md): the 2-bay Workshop panorama, Klipper/Moonraker, OctoPrint, PrusaLink, Marlin, GRBL CNC and confirm-gated motion safety.
4. [Laser workbench, 2.5D milling and slicing](laser-milling-and-slicing.md): kerf-compensated DXF/SVG/PDF laser nesting, 2.5D GRBL milling with tabs and pockets, PrusaSlicer plate packing and Makerspaces/Buying Guide.
5. [Bench instruments, DSP and bundled skills](bench-instruments-and-dsp.md): pure-Rust waveform measurement, UART/SPI/I2C decoding, VCD export, Bus Pirate, SCPI probes, Catalog packs and the `Ctrl+J` AI Chat Dock.

## Automation and help

6. [Working headless (CLI and MCP)](working-headless.md): `makercraft-cli` checks, `makercraft-mcp` 94-tool stdio server and exporting bundled skills.
7. [Troubleshooting, safety and shortcuts](troubleshooting-and-faq.md): E-stop rules, oscilloscope grounding, demo-capture labels, serial/USB permissions and keyboard shortcuts.

## About this guide

- Every chapter here focuses on practical user tasks. Deeper technical specs and roadmaps stay in `docs/` (including [docs/PACKS.md](../PACKS.md) and [docs/ORGANCRAFT.md](../ORGANCRAFT.md)).
- The same chapters also build the offline PDF and EPUB 3 Owner's Manual in `docs/booklet/`.
