# Laser workbench, 2.5D milling and slicing

MakerCraft prepares fabrication files across laser cutting, 2.5D CNC milling and 3D print plate slicing, and keeps honest boundaries about what has been physically verified.

## Laser workbench (files only)

- Import a DXF, SVG or PDF page to lay out nested sheets and a job card.
- Apply kerf compensation from your own test measurements, generate a kerf test coupon, or build a finger-joint box.
- Check materials and preflight rules with `laser_material_check` and `laser_preflight`.
- *Note:* the laser workbench currently generates files only; cut a test coupon first and verify your venue's layer-color convention before running a live laser.

## 2.5D CNC milling (files only)

- Open the **Milling** page to generate a single linted GRBL program from DXF, SVG or PDF:
  - Outside and inside profiles with holding tabs and lead-in
  - Pockets with islands, ramp entry and optional finishing pass
  - Peck-drilled holes (`cam_drill_dxf`)
  - Built-in tool library with rule-of-thumb feeds and speeds (`calc_feeds_speeds`, `calc_screw_drills`)
- Always run the safety linter and air-cut above the stock before cutting real material.

## 3D print plate packing and PrusaSlicer

- Pack plates and slice a whole project through PrusaSlicer CLI (`slicer_probe`, `slicer_pack`, `slicer_slice`).
- Audit geometry regenerations (`geometry_regenerate`), check build size/weight/runtime gates (`build_gates`, `gate_run`), and record first-article measurements (`metrology_record`, `metrology_report`).

## Makerspaces, Catalog and Buying Guide

- **Makerspaces & Buying**: browse prepared city packs (Vienna, London, Paris, New York) with source and verification dates for every entry, or click **Find my city** to query OpenStreetMap and `fablabs.io`.
- **Catalog**: browse built-in how-tos, cookbooks, references, workflows and skins (`makercraft-mcp catalog list|search|check`).
- **USB-stick pack**: build a portable makerspace job folder with `makerspace_pack`.
