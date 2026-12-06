# OrganCraft hardware on the MakerCraft bench

[OrganCraft](https://github.com/sandraschi/organcraft) is the fleet's virtual pipe organ. It carries
two open hardware projects that are meant to be built in a Vienna makerspace, with MakerCraft as the
fabrication bench:

| Project | Folder in the organcraft repo | What it is |
|---|---|---|
| DIY MIDI pedalboard | `hardware/pedalboard/` | 30-note (or 32-note) pedalboard: hardwood keys on a steel pivot rod, one Hall switch per key, a Raspberry Pi Pico as USB MIDI device, optional swell shoe and toe studs. Plays OrganCraft's pedal on MIDI channel 4. |
| Key clicker | `hardware/clicker/` | RP2040-driven rig that presses the keys of a real organ one by one while OrganCraft records them, for building sample sets. |

Both are **designs, not yet built and tested instruments**. Drawings, printed parts and firmware are
generated and checked in software; no key has been pressed yet. The build guide, the BDO/AGO
background and the makerspace notes live in the organcraft repo (`hardware/pedalboard/README.md`,
`hardware/pedalboard/ELECTRONICS.md`, `docs/HARDWARE.md` and the `organcraft-diy-building` skill).
This page covers the MakerCraft side.

## Inspect the project before the makerspace visit

Each folder has the layout `project-inspect` expects: a BOM or cut-list CSV under `drawings/`,
STLs under `stl/`, DXF/SVG drawings and a Rust firmware crate.

```powershell
makercraft-mcp project-inspect D:\Dev\repos\organcraft\hardware\pedalboard
makercraft-mcp project-inspect D:\Dev\repos\organcraft\hardware\clicker --profile printer --material petg
```

From an assistant, the same call is the MCP tool `project_inspect` with `dir`, `profile` and
`material`. With both apps connected, one assistant can read the cut list from OrganCraft's docs,
audit the parts here, pick the makerspace profile (`Happylab Wien`, `Metalab`) in the bench config
and plan the visit.

## Results on 2026-12-03 (Ender-3 class profile, PETG)

| | Pedalboard | Clicker |
|---|---|---|
| BOM rows | 24 (cut list) | from `drawings/bom.csv` |
| STL files / printed parts | 11 / 184 | 11 / 16 |
| All parts fit the bed | yes | yes |
| All parts watertight | yes | **no** at first, yes after the fix (see below) |
| Printed volume | 1133 cm3 | 392 cm3 |
| Filament estimate | 789 g, about 19 EUR | 274 g, about 7 EUR |
| Firmware detected | Rust embedded | Rust embedded |

The cut list's wooden and steel parts come out tagged for the makerspace (Happylab or the
Werksalon for the key strips and base, a metal saw or supplier cut for the 8 mm rod); the printed
parts are tagged for a home printer or Happylab's Prusas.

### Clicker: two parts fail the watertight check

MakerCraft's check is strict: every edge must be shared by exactly two triangles, with vertices
compared exactly.

- `crank_disc.stl`: 4 degenerate triangles and 4 edges used by four triangles each. A real,
  small non-manifold defect from the generator. Slicers usually repair it silently, but it should
  be fixed in `hardware/clicker/cad/clicker.py` (weld vertices and drop degenerate faces before
  export).
- `module_plate.stl`: clean once vertices are welded at 0.00001 mm, so the mesh has seam vertices
  that differ only by float noise. Harmless for printing; welding on export fixes it as well.

The organcraft clicker README says every STL is checked to be one closed solid; that holds with the
generator's own (tolerant) check, not with MakerCraft's exact one. Open follow-ups:

- [x] organcraft: weld vertices and remove degenerate faces in `clicker.py`, regenerate, re-run
      `project-inspect`.
- [x] makercraft: report degenerate faces and non-manifold edges separately from open edges, and
      weld with a small tolerance (as slicers do) before calling a mesh open.
- [x] makercraft: show the `topology` counts in the Project tab of the app, not only in the JSON
      (2026-12-07: the Manifold column reads "Closed", "Closed (4 slivers)" or "Open: 3 open
      edges, 2 non-manifold", with a tooltip explaining the terms).

### Update 2026-12-03 evening: both follow-ups done

- organcraft `90105a1`: `clicker.py` snaps vertices to a 0.1 micron grid, welds them and drops
  degenerate faces before export, then re-reads each written STL and fails on any open,
  non-manifold or degenerate edge. `project-inspect hardware\clicker` now reports all 11 parts
  watertight.
- makercraft: `project-inspect` reports a `topology` block per part (`degenerate_triangles`,
  `open_edges`, `non_manifold_edges`). Sliver triangles are counted but no longer make a closed part
  "not watertight", the same way slicers drop them; open and non-manifold edges still do. The old
  `crank_disc.stl` now reads watertight with 4 degenerate triangles.
- Correction to the text above: MakerCraft never compared vertices exactly; it welds on a 1e-3 mm
  grid. `module_plate.stl` failed because a few seam vertices straddled a grid boundary, and its
  "edges used four times" on `crank_disc.stl` were the sliver triangles' edges.

## Makerspace split for the pedalboard

- **Happylab Wien** (Schönngasse 15-17, 1020): panel saw, jointer and thicknesser, CNC portal mill
  for `base_layout_30.dxf` and `sharp_block.dxf`, Prusa printers. The wood workshop needs the
  "ASU Holz" safety briefing first.
- **Metalab** (Rathausstraße 6, 1010): electronics benches for the Pico, Hall switches and the
  controller board.
- Home: printing and firmware flashing.

Prices, opening hours and membership terms change; check the makerspaces' own sites before a visit.
