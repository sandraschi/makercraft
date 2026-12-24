---
title: Mill a plate from a drawing
tags: cnc, milling, gcode, tabs, dxf
---
# Mill a plate from a drawing

Level: checked by an agent against the tools; not yet done on a real machine.

Turn a DXF or SVG of a flat part into one GRBL program: holes, openings, pockets, then the
outline. The program is checked against the machine profile before it is written.

## Before you start

- Closed outlines only. An open path cannot be profiled and is left out with a note.
- Put shapes to be cleared out on a layer whose name contains `pocket`.
- A circle the size of the cutter is drilled. A smaller one is left out and listed.
- You have had the briefing for the machine. This page does not replace it.

## Steps

1. Look at the cutters and stock classes: `makercraft-mcp cam tools --tool em6 --stock plywood`.
   The feeds and speeds it suggests are rule-of-thumb starting values from chip load. They do
   not come from the tool maker and have not been tried on any machine.
2. Plan the program. Nothing is written yet:
   `makercraft-mcp cam mill plate.dxf --tool em6 --stock plywood --depth-mm 6`
3. Read the report: what is drilled, profiled and pocketed, what was skipped, how far the
   drawing was moved so the cutter stays on the table, and the linter's result.
4. Decide on tabs. Four per outline is the default. With `--tabs 0` the part comes loose on the
   last pass and has to be held another way.
5. Write the program by adding `--out plate.nc --confirm`. It is refused when the linter finds
   an error for the machine profile.
6. At the machine: zero X and Y at the lower left of the job and Z on top of the stock, as the
   program header says. Run it in the air first.

## What can go wrong

- Pockets plunge straight down. Use a centre-cutting end mill, or drill a start hole.
- The depth can be more than the cutting length of the tool. The report warns; the shank rubs.
- There is no finishing pass. The wall is as good as one full-width cut leaves it.
