---
title: Measure the kerf
tags: laser, kerf, fit
---
# Measure the kerf

Level: checked by an agent against the tools; not yet done on a real machine.

The kerf is the width of material the laser removes. Parts come out smaller and holes larger
by that much, so a slot drawn at the material thickness is loose. Measure it once per
material, thickness and machine, and MakerCraft uses the measurement from then on.

## Steps

1. Write the coupon: `makercraft-mcp laser kerf-coupon --thickness-mm 3 --out-dir laser --confirm`.
   It holds a 20 mm square and a comb of nine slots around the material thickness, each
   0.05 mm wider than the last.
2. Cut the coupon with the settings you will use for the real job.
3. Measure the cut-out square with calipers, in both directions, and take the mean. Push an
   offcut of the same sheet into the comb and note the first slot it enters with a firm push;
   slot 1 is the narrowest, next to the cut-off corner.
4. Record it:
   `makercraft-mcp laser kerf-record . --material "birch plywood" --thickness-mm 3 --machine "<the laser>" --measured-square-mm 19.82 --slot 4 --confirm`
   The square in this example is 0.18 mm short of 20, so the kerf is 0.18 mm.
5. List what is recorded with `makercraft-mcp laser kerf-list .`.

## Notes

- The record is one line in `journal/laser_kerf.jsonl` in the project. Nothing is overwritten;
  the newest matching line is used.
- Kerf changes with focus, lens condition and the sheet. Measure again when a fit that used to
  work stops working.

Next: [From a drawing to laser sheets](laser-job.md#steps).
