---
title: Laser-cut boxes, panels and jigs
tags: laser, box, finger joints, plywood, acrylic
---
# Laser-cut boxes, panels and jigs

Level: checked by an agent against the tools; not yet done on a real machine.

Flat parts cut from sheet and joined at their edges: enclosures, drawers, front panels,
drilling and gluing jigs.

## What you end up with

A set of flat panels with finger joints that press together into a box, or a single panel or
jig, cut from one sheet. From MakerCraft you get the drawings, the nested sheets and a job
card. The cutting is done by you at the laser.

## Skills

- Drawing closed outlines in a 2D program, in millimetres, with text converted to paths.
- Measuring with calipers to a tenth of a millimetre.
- The laser briefing of the space you cut in. Nothing here replaces it.

## Equipment

- A laser cutter with a bed at least as large as your sheet, and its briefing.
- Sheet material the space allows. Never PVC or any other chlorinated plastic.
- Calipers. Wood glue for plywood if the joints are not a press fit.

## Steps

1. Measure the kerf for your material on that machine:
   [Measure the kerf](pack:howto:makercraft-howtos/kerf-test.md). Gate: a kerf record exists
   for this material and thickness.
2. Draw the box, or generate one:
   `makercraft-mcp laser box --width-mm 100 --depth-mm 80 --height-mm 60 --thickness-mm 4 --finger-mm 12 --out-dir laser --confirm`.
   Sizes are outside sizes. Fingers are at least twice the material thickness wide.
3. Add your own openings, holes and engraving to the drawing.
4. Plan and write the job:
   [From a drawing to laser sheets](pack:howto:makercraft-howtos/laser-job.md). Gate: the job
   reports no error and every part is placed on a sheet.
5. Cut one corner joint from an offcut before the whole sheet, and try the fit.
6. Cut, then assemble dry before any glue.

## Cost and time

Not stated. Machine time and material prices differ between spaces and change; read them on
the space's own page. The job card gives an estimate of cutting time from assumed speeds, to
be corrected by the first real cut.

## Pitfalls

- Joints too loose: the kerf was not compensated, or was measured on other material.
- Joints too tight: plywood thickness varies along a sheet. Measure the sheet you cut, not
  the label.
- Parts fall through the bed or tip and get cut twice. Leave small parts until last, which is
  the order the job card already uses (inner cuts before outer cuts).
- Scorch marks on the face. Masking tape or the space's advice for that material helps; this
  cookbook has no tested setting to offer.
- A warped sheet is out of focus in places and does not cut through.

## Starter build

A lidless tray, 100 by 80 by 60 mm, from 4 mm plywood: the command in step 2 as it stands. It
fits on a small sheet and shows whether your kerf record gives a good joint.
