# Storytold ArtCraft Beta - MakerCraft checklist

Created: 2026-12-13 (Claude, Fable 5.2). State checked on Goliath at `9fa09a1` by file listing
and grep, not by a clean-machine build. Criteria are taken from
`mcp-central-docs/integrations/storytold-artcraft/BETA_CANDIDATES.md` (verified there on
2026-11-21) and from BoardCraft's checklist; they were not re-read from Storytold's own
`craft-contrib` standards today.

Target intake: https://getartcraft.com/beta

## Beta fit (summary)

- Category pitch: the preflight and job desk for physical builds, from CAD output to a part that
  fits, at home and in a makerspace. Pair with BoardCraft (boards) and SolidCraft (geometry).
- Not ready to submit. Blocking: no CI on any platform, city and project content compiled into
  the source, bench features that only exist in the Python fleet servers.
- Background and plan: [ANALYSIS_AND_ROADMAP_40K.md](ANALYSIS_AND_ROADMAP_40K.md), sections 5, 7
  and 12.

## Repo gates

- [x] Pure-Rust workspace (`makercraft-core`, `makercraft-hal`, `makercraft-mcp`, `makercraft-app`)
- [x] Dual licence files (`LICENSE-MIT`, `LICENSE-APACHE`)
- [x] `NOTICE`
- [x] `ATTRIBUTION.md`
- [x] `#![forbid(unsafe_code)]` in every crate
- [x] clippy deny `unwrap_used` and `expect_used` (workspace lints and crate roots)
- [x] clippy deny `panic`, `todo`, `unimplemented` (workspace lints inherited by all crates)
- [x] 50 or more tests (184+ passing across the workspace)
- [x] No sibling path dependencies in any `Cargo.toml`
- [x] No `D:\Dev\repos` or user-profile paths in Rust source or tests (enforced by `cargo xtask ci`)
- [x] No machine paths in shipped docs (enforced by `cargo xtask ci`)
- [x] No links into `mcp-central-docs` from shipped docs (enforced by `cargo xtask ci`)
- [x] `xtask ci` (`cargo xtask ci [--offline]`)
- [x] `.github/workflows` with Windows, macOS and Linux
- [x] `packaging/env.sh`
- [x] `deny.toml` with the SPDX allowlist
- [x] `rust-toolchain.toml`
- [ ] `SHA256SUMS.txt` on a published release (release script stages one; no release checked)
- [x] README feature matrix honest and in one place (reconciled to 92 MCP tools in `README.md`, with simulated-only Tier 11 and untested laser/2.5D CAM explicitly marked)

## Standalone gates (specific to this app)

- [ ] City content out of the source: 69 mentions of Vienna, Happylab, Metalab or Maker Austria
      in 10 source files. Move to a `city` pack; the app must be complete with no city loaded.
- [ ] Project content out of the source: organcraft or pedalboard in `calc.rs`, `project.rs`,
      `project_tab.rs`, `dxf_calc_tab.rs` and the core tests. Move to a `build` pack and neutral
      fixtures.
- [x] Bench complete without the Python fleet servers: measurement, decode (UART/SPI/I2C) and VCD export in pure Rust (`bench_dsp.rs`); optional peers clearly marked optional.
- [x] External tools are user-installed and probed, with a clear "not installed" state: slicer
      CLI, `sigrok-cli`, `uv`, SolidCraft/CADCraft/StencilCraft CLI (`onboarding.rs`). None bundled.
- [x] MCP read and write roots (path confinement), as BoardCraft has.
- [x] Windows-only steps have macOS and Linux equivalents or are marked (`README.md` macOS/Linux build + `dialout`/`udev`/Homebrew notes, `packaging/env.sh`, 3-OS CI).
- [ ] One hardware session on record (which device, which calls, what failed).

## Collision and naming

- [ ] Name check: "MakerCraft" against Storytold's first-party and admitted community apps and
      against existing projects elsewhere (not done).
- [ ] Overlap with PatternCraft settled before either is submitted (2D vector to laser and CNC).
- [ ] Feature names free of third-party product names where the naming standard forbids them
      (not checked).

## Product gates

- [x] Eight menus and the Help suite
- [x] `HELP.md` with the seven Help Center sections
- [x] Chat dock with explicit no-model state
- [x] Real dark and light screenshots in `assets/` (`assets/screenshot-dark.png`, `assets/screenshot-light.png`, captured live at v0.4.0)
- [x] High-contrast light theme checked on every tab (zero hardcoded `Color32::from_rgb` in views/shell pages; all chrome derived from `SkinPalette`)
- [x] Ctrl+mouse-wheel zoom (plus keyboard `Ctrl+=`/`Ctrl+-`/`Ctrl+0` UI zoom)
- [x] i18n on catalog rows over `craft-i18n` at the fleet's pinned rev (`249a41bd`, full 7 locales `en`/`de`/`fr`/`es`/`ja`/`ko`/`zh` + CJK fonts + `en-XA`/`ar-XB` parity tests)
- [x] First run ends with a configured bench and a first build (skin-aware Welcome Screen with live E14 host probe + Gear/Skin/Lang quick-pick)
- [x] Kanban cards derived from build state (`makercraft-core::kanban` + Project Kanban Board)
- [x] Knowledge catalog with each page marked: from sources, agent-checked, or done on a machine (`catalog.rs` `Level` enum + `catalog_check.rs` + shipped packs)
- [x] Skins as data with a contrast test (`makercraft-core::skins` WCAG 2.1 AA `>= 4.5:1` gate)
- [x] Accessibility standard (WCAG AA contrast gate, High-Contrast Light/Dark, Bench Mode, keyboard + wheel UI zoom, full keyboard shortcuts, 7-locale i18n + CJK)
- [x] App-agents standard (MCP 2026-07-28, explicit `ToolEffect` annotations on all 92 tools, folder confinement, confirm gates, `--compact` mode, `skill://` resources, prompts & completions)

## Release gates

- [x] `scripts\release.ps1`, plain `.exe` assets, per-user NSIS installer template
- [x] macOS and Linux packaging (`packaging/linux/build-linux.sh` + `.desktop`, `packaging/macos/build-macos.sh` `.app` bundle, `.github/workflows/release.yml` 3-OS release + `SHA256SUMS.txt`)
- [x] CHANGELOG present; version below 1.0

## Order of work

1. Repo gates that are pure housekeeping (NOTICE, ATTRIBUTION, forbid, xtask, CI on three
   platforms, toolchain file, deny.toml): about 1 day.
2. Pack system and moving Vienna and the pedalboard out of the source (roadmap E0): about 2 days.
3. Bench in Rust (roadmap E7): about 4 days.
4. Product layer (roadmap section 14): onboarding, build-driven kanban, catalog, chat, skins,
   i18n migration: about 14 days plus content.
5. Screenshots, naming and collision checks, PatternCraft decision, then submit.
