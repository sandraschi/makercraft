# Interlock lamps (puzzle lamps) - subproject

**Status:** plan v0.1, 2026-12-21. Nothing implemented. Research basis:
`mcp-central-docs/projects/makercraft/research/LASER_PLYWOOD_KITS.md`, section 7 and 7.1.

## What this is

Puzzle lamps (also called jigsaw lamps or IQ lamps) are built from many identical flat,
springy elements that hook into each other and bend into a curved shell. The geometry is
determined entirely by which element connects to which and which way each one is flipped.
The sideline idea: design such lamps in makercraft, nest the flat parts for a cutter, and
generate good assembly instructions. The stretch goal is photo to lamp: a photo of the dog
goes through TRELLIS to a mesh, then to a lamp layout.

## Honest state of the art

- Disney Research Zurich (Skouras, Coros, Grinspun, Thomaszewski, SIGGRAPH Asia 2015) built a
  forward design tool: library of base shapes, merge and extrude operations, a Newton
  embedding solver, an angular-defect feasibility check and assembly instructions. Their
  built examples have 123 to 288 elements.
- Their paper proposes but does not build the inverse problem (fit a target mesh). That is
  the research part here. No code was released that I found; patents are unchecked.
- We implement from the published idea in our own code. Nothing is copied.

## Pipeline

1. Photo to mesh (TRELLIS, via splatcraft). Noisy, thin parts become lumps.
2. Mesh to coarse quad mesh (QuadriFlow or Instant Meshes style remeshing).
3. Quad mesh to an identical-element layout: long/short edge labels, binary flips, vertex
   defect limits. **Unsolved; research.** First attempt: simulated annealing over flips,
   merges and extrusions, scored by distance to target plus defect and embedding energy.
4. Layout to flat parts: one rhomboid with hooks and slots, kerf and material compensated.
5. Nesting and cut file (SVG or DXF, per machine convention).
6. Assembly instructions: closed shapes first, spiral numbering by layer, next element
   highlighted. Hand assembly of the real lamp is a chore, so this step is a first-class
   feature, not an afterthought.

## Phases (realistic AI-assisted timeline)

| Phase | Scope | Time |
|---|---|---|
| 0 | New workspace crate `crates/interlock` (pure Rust, no dependency on the rest). Half-edge quad mesh, long/short labelling, angular-defect checker. Tests on the paper's published shape types. | 1 day |
| 1 | Element geometry from l_a, l_b, alpha; flat part generator; nesting; SVG/DXF export; cardstock test card. | 2-3 days |
| 2 | Newton embedding solver and a 3D preview in the egui bench. Reproduce a sphere, an egg, then a bunny-class shape forward. | 3-4 days |
| 3 | Assembly instruction generator (layers, spiral numbering, step view). | 2 days |
| 4 | Inverse search on simple blobs, then stylized animals. Research, may fail. | open |
| 5 | Photo to lamp front end (TRELLIS, quad remesh). Only if phase 4 works. | 2 days |

Phases 0 to 3 are the safe part. Phase 4 is where it becomes a genuinely new project. Gates
are the repo gates in AGENTS.md; no stub is reported as done.

## Material and machine choice

The real lamp parts are thin plastic that bends elastically and does not stretch. Plywood is
not an option. Candidates, all untested:

- **Cardstock or paper:** cheapest prototype, cuts on the laser or the cutting plotter. Use
  this to prove hook and slot geometry before spending plastic.
- **Thin polymer sheet (PET, PETG, polypropylene):** the target material. Do not laser PVC
  (chlorine). Other plastics may melt, char or yellow on a CO2 laser, so test small and follow
  the space's material rules. Better cut with a knife or a small mill.
- **Knife cutting plotter:** Happylab has one (see the Vienna pack). Works for thin film;
  whether it cuts the chosen sheet thickness is a test, not an assumption.
- **CNC mill:** works for plastic per Happylab, but thin flexible sheet needs good
  hold-down, small cutters and a test of burrs and melting.

Rule for this subproject: the first physical step is a material and tool test card
(thickness, cut depth, edge quality, hook fit), recorded per machine, not a design.

## Vienna machines relevant here

Facts live in `packs/vienna` and each carries its own source, date and confidence:
`happylab-cutting-plotter` and `happylab-cnc-mills` (desk review of Happylab's published
equipment page, 2026-12-21; nothing confirmed on site). Wood work for the organ pedalboard
project stays in the existing wood workshop plan (docs/ORGANCRAFT.md). Metalab and other
spaces have not been checked for cutting plotters or CNC mills; ask on site.

## Open questions

1. Which sheet material and thickness did the original lamp use? Measure it (thickness, element
   size, hook geometry) from the lamp at home; that gives l_a, l_b, alpha for phase 1.
2. Patents on the interlocking-element design: check before any sale.
3. Name check for the crate and a possible standalone repo, before either is created.
4. Whether the plotter at Happylab can cut the chosen sheet (test card, not guesswork).
