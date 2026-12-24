---
title: From a drawing to laser sheets
tags: laser, nesting, kerf, dxf, svg
---
# From a drawing to laser sheets

Level: checked by an agent against the tools; not yet done on a real machine.

Turn a DXF, SVG or PDF into nested sheets and a job card you can take to the laser. MakerCraft
writes files only. It never sends a job to a machine.

## Before you start

- The drawing is in millimetres. A file that does not state its units is read as millimetres
  and the report says so.
- Text is converted to paths in the drawing program. Text that is still text is counted and
  left out.
- You know the material and its thickness. PVC and other chlorinated plastics are refused.

## Steps

1. Measure the kerf for this material first: see [Measure the kerf](kerf-test.md). Without a
   measurement the job uses a typical value and says that it did.
2. Plan the job. Nothing is written yet:
   `makercraft-mcp laser job plate.dxf --material "birch plywood" --thickness-mm 3 --sheet 600x300 --project-dir .`
3. Read the findings. An error stops the job; a warning is yours to judge. Open outlines on a
   cut layer, doubled lines and parts larger than the sheet are the common ones.
4. Check which colour means what. The job card prints the convention it used, and marks it
   unconfirmed: the colours of the laser you will use are set in its own software.
5. Write the files by adding `--confirm`. You get one SVG per sheet and a job card.
6. Take the job card with you. It lists the sheets, the order (engrave, score, inner cuts,
   outer cuts) and the estimate.

## What can go wrong

- The estimate is built on assumed speeds. Treat it as a rough guide, not a booking length.
- Nesting keeps a gap between parts but knows nothing about grain direction or a damaged
  corner of your sheet.
- A kerf measured on another machine or another day is only a starting point.

More: [the cookbook for laser-cut boxes](pack:cookbook:laser-cut-boxes/cookbook.md).
