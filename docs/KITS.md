# Self-assembly kits (plywood, later metal) - subproject

**Status:** v0.2, 2026-12-30. Core engines implemented in `makercraft-core` (`laser_waffle.rs` for STL-to-waffle/stacked plywood fretboards and `laser_kit.rs` for declarative tab-and-slot plates, living hinges, and true involute spur gears with `gear_clock` and `hinge_box` presets), exposed via MCP tools `laser_waffle_slice` and `laser_kit_generate`. Files only — not yet cut on a real laser. Research basis:
the laser plywood kits research notes.

## What this is

Flat sheet parts that lock together by geometry (tab and slot, press fit, living hinge) and
turn into a 3D model: clocks, cars and the other things that sell at Christmas markets. The
goal is our own designs, made by us on the makerspace machines, not copies of any commercial
kit. How the commercial makers design internally is not public; this follows the general,
documented method.

## What already exists in makercraft (do not rebuild)

The 2026-12-24 changelog entries describe a laser workbench: `laser_job` (drawing to nested
sheets with kerf growth, cut/score/engrave decisions, inner-before-outer ordering and a job
card), a kerf test and a box generator, with CLI and MCP tools. The kit module builds on
these: it generates the parts, `laser_job` prepares them for the machine. Read the code
before adding anything that overlaps.

## Phases

| Phase | Scope | Time |
|---|---|---|
| 0 | Review the existing kerf test and box generator against a real material card; machine and material profile per Vienna machine (see the Vienna pack); record measured fit per material and thickness. | 1 day |
| 1 | Parametric joints library: tab and slot with fit tolerance from the card, finger joints, living hinge patterns, with unit tests on geometry. Frames and plate structures. | 2 days |
| 2 | Gears and a simple gear train generator (module, teeth, pressure angle), a small gear-driven clock as the first benchmark kit. `for_the_love_of_gears` is a young crate: evaluate it, do not assume. | 2 days |
| 3 | Part numbering on the sheet, cut order, sheet and part count summary. | 1-2 days |
| 4 | Assembly instruction generator: step order, numbered parts, one picture per step. | 2-3 days |
| 5 | Sculptural mesh slicing into stacked plates (research, may not work well). | open |

Phases 0 to 2 are about 3 to 4 days of AI-assisted work. The first kit is a gear clock; a
rolling vehicle is second.

## Metal kits and bigger models

Yes, this extends to metal, with different rules.

- **Small thin-sheet kits exist** (Metal Earth, Metal Works style). They use thin flexible steel
  sheets that you pop out and bend by hand, with tab and slot joints and no glue. That works
  because the sheet is thin enough to bend with pliers.
- **Bigger models need thicker sheet**, and then hand-bent tabs stop being practical. The tab
  and slot stays as the alignment and locating feature, but the joint needs a mechanical
  fastener: bolts, rivets, split pins, wedges, or tack welds. Steel does not squeeze into a
  press fit the way plywood does, so the fit tolerance changes from "snug" to "controlled
  clearance".
- **Bending** needs a press brake and a bend allowance (K-factor) per material and thickness,
  plus relief cuts. Measure on test strips, do not guess.
- **Kerf and fit:** fiber lasers cut a much narrower line than CO2 lasers, so the kerf card must
  be redone per machine and per material. Never reuse the plywood numbers.
- **Practical issues:** sharp edges and burrs (deburring step), heat discoloration, weight,
  rust protection on mild steel (powder coat or galvanizing), and cost per sheet.
- **Machine:** Happylab lists a 1500 W fiber laser with a 1300 x 900 mm bed and requires metal
  laser training plus the metal workshop safety briefing. Parts bigger than the bed are split
  into several parts and joined, which is exactly what a kit already does. Bending equipment
  at the space has not been checked.

- **Laser or mill:** sheet parts (thin to medium steel or aluminium) are a fiber laser job:
  fast, no tool wear, good for many small slots and tabs. CNC milling is for thick plate,
  tight tolerances or true press fits, pockets, tapped holes and edges without a heat zone.
  Happylab lists four mills that work on metal, with no published metal limits; ask before
  planning. Expect laser for sheet parts, mill for the few thick or precise parts, bolts or
  rivets to join them.

The generator keeps one part model (outline, joints, bends, holes) and picks the joint family
and tolerances from a material profile, so plywood, thin steel and thick steel share most code.

## Open questions

1. Which makerspace machines and materials first? Plywood on the Happylab CO2 lasers is the
   default; metal waits until phase 2 works in wood.
2. Is there a press brake at a Vienna makerspace? Not checked.
3. Kit module inside makercraft (recommended) or a separate craft? Inside, for now.
4. Own designs only. No tracing or copying of commercial kits.
