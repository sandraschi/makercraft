# Development notes

Decisions that are not visible in the code: which shared crates MakerCraft takes, at which
revision, and why. The fleet table is
`mcp-central-docs/standards/rust-artcraft/CRAFT_SHARED_CRATES.md`; a pin here is the pin there.

## Shared crates from craft-libs

Source: `https://github.com/storytold/craft-libs`, licence MIT OR Apache-2.0. Always an exact
`rev`, never a branch.

| Crate | Rev | Since | Used for |
|---|---|---|---|
| `craft-i18n` | `249a41bd9306a1b34330ac94e596a1a8b881378a` | 2026-12 | Translation catalog (`makercraft-core/src/i18n.rs`) |
| `craft-geom` | `408af927a87f8d3a399ecdff6d8a305883fe3887` | 2026-12-24 | Bezier paths, flattening |
| `craft-dxf` | same | 2026-12-24 | DXF reading (ASCII and binary, splines, ellipses, block inserts) and writing |
| `craft-svg` | same | 2026-12-24 | SVG reading (transforms, `<use>`, CSS, view box, units) and writing |
| `craft-pathops` | same | 2026-12-24 | Path offset for kerf compensation and tool-radius paths |
| `craft-nest` | same | 2026-12-24 | True-shape nesting and the skyline box packer |
| `craft-pdf` | same | 2026-12-24 | PDF pages as paths (feature `paths` only: no renderer, no writer) |

### The 2D kernel decision (2026-12-24)

The roadmap (`docs/ANALYSIS_AND_ROADMAP_40K.md` section 12.3) says "one 2D kernel, not two" for
the laser workbench (E12) and 2.5D CAM (E5), and prefers a shared crate over a kernel written
here. craft-libs has the geometry: import of both file formats, offset, nesting. So the kernel
in `makercraft-core/src/geom2d/` is a thin flat model (`Drawing`, `Path2`, millimetres, Y up)
with adapters over those crates, and MakerCraft does not carry its own DXF spline code, SVG
parser, polygon offset or packer.

What stays here, because craft-libs does not have it or it is domain code: removing doubled
whole paths, sorting paths into parts with holes, laser operations, cut order, the kerf journal,
the box generator.

Pilot: the crates were first built in a scratch crate, then adopted with tests that go through
them end to end (`geom2d` unit tests, `tests/laser_job_tests.rs`): DXF bulges and block inserts,
SVG units and transforms, offset areas checked against closed-form values, nesting checked for
margin and gap, written SVG and DXF read back.

Things to know:

- **Two revs of craft-libs.** `craft-i18n` stays on the fleet rev `249a41b`, which must not move
  for one app alone. The geometry crates need the newer rev because `craft-nest` and
  `craft-pathops` do not exist at `249a41b`. Cargo builds both revs side by side; they share no
  types.
- **Patched dependencies.** craft-libs builds `craft-pathops` against its own fixed copies of
  `linesweeper` 0.5.0 (sweep-line robustness) and `kurbo` 0.13.1 (stroke fix for degenerate
  cubics, which offsets depend on). Cargo does not inherit a dependency's `[patch]`, so the
  workspace `Cargo.toml` repeats both at the same rev, and the `hayro-*` crates `craft-pdf`
  reads with. `cargo tree -i kurbo` must show one
  kurbo, from craft-libs. These are craft-libs' copies taken as published, not a fork kept here.
- **Five crates in one step.** The fleet rule is one crate at a time. `craft-geom` and
  `craft-pathops` come together (one depends on the other); `craft-dxf`, `craft-svg` and
  `craft-nest` were taken in the same change because the laser job needs all of them to pass its
  acceptance test. Each has its own tests in `geom2d`.
- **No release tag.** craft-libs has not published 0.1.0; a minor version may break. Moving the
  rev means running the `geom2d` and laser tests again.
- **Workarounds in the adapters.** `craft_dxf::paths::import` drops layer and colour, so
  `geom2d/dxf_in.rs` walks the model and hands each entity to it as a one-entity drawing.
  `craft_svg::paths::import` refuses `<image>`, and editor bookkeeping (`<metadata>`,
  `<sodipodi:namedview>`), so `geom2d/svg_in.rs` strips and counts those first.
  `craft_pdf::paths::import_page` drops colour, which decides cut or engrave, so
  `geom2d/pdf_in.rs` implements the interpreter's `Device` trait itself. It merges the two
  calls of "fill and stroke" into one shape, or the outline would be cut twice.

### Milling: tabs and the finishing pass

The finishing loop is a different path from the roughing loop, so its tabs must be placed at the
roughing tabs, not spread again from its own start. `cam_finish::prepare_finish` does that. If
the two sets drift apart the finishing pass cuts through the tabs and the part comes loose. A
test covers a disc and a square with 3 and 5 tabs.

### Markdown in the Catalog reader

`markdown_view.rs` draws the events of `pulldown-cmark`, which was already in `Cargo.lock`. Only
`http` and `https` links open the browser; links inside packs stay in the reader.

## Machine facts are data

The colour convention the laser export writes (`LaserConvention::trotec_unconfirmed`: red cut,
blue score, black engrave, 0.01 mm lines) is general Trotec practice and is not confirmed for
any Vienna space; the Happylab machine pack lists the software path as unknown. The job card
prints it as UNCONFIRMED. When someone confirms it on site, it becomes a pack fact with source
and date, and the constructor goes away.

The same holds for cutting values. `cam_tools::builtin` carries chip load and stepdown per
stock class as rule-of-thumb starting values; `suggest` labels every result as untested, and
the estimate speeds of the laser job are assumptions. None of them came from a tool maker or
from a run. A value measured on a real machine belongs in the project's `cam_tools.toml` or in
a machine pack with source and date, not in the built-in table.
