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
- [ ] `NOTICE`
- [ ] `ATTRIBUTION.md`
- [ ] `#![forbid(unsafe_code)]` in every crate (TIERED_PLAN says it is there; grep for
      `forbid(unsafe_code)` and `unsafe_code` in the crate roots and `Cargo.toml` found nothing)
- [x] clippy deny `unwrap_used` and `expect_used` (workspace lints and crate roots)
- [ ] clippy deny `panic`, `todo`, `unimplemented` (not checked)
- [x] 50 or more tests (58 pass, all simulated)
- [x] No sibling path dependencies in any `Cargo.toml`
- [x] No `D:\Dev\repos` or user-profile paths in Rust source or tests
- [ ] No machine paths in shipped docs (`docs/ORGANCRAFT.md` uses `D:\Dev\repos\organcraft\...`)
- [ ] No links into `mcp-central-docs` from shipped docs (PRD, TIERED_PLAN, AGENTS use
      `../../mcp-central-docs/...`)
- [ ] `xtask ci`
- [ ] `.github/workflows` with Windows, macOS and Linux (no workflow folder exists)
- [ ] `packaging/env.sh`
- [ ] `deny.toml` with the SPDX allowlist
- [ ] `rust-toolchain.toml`
- [ ] `SHA256SUMS.txt` on a published release (release script stages one; no release checked)
- [ ] README feature matrix honest and in one place (tool counts differ between README, PRD and
      TIERED_PLAN; Tier 11 is simulated only and should say so)

## Standalone gates (specific to this app)

- [ ] City content out of the source: 69 mentions of Vienna, Happylab, Metalab or Maker Austria
      in 10 source files. Move to a `city` pack; the app must be complete with no city loaded.
- [ ] Project content out of the source: organcraft or pedalboard in `calc.rs`, `project.rs`,
      `project_tab.rs`, `dxf_calc_tab.rs` and the core tests. Move to a `build` pack and neutral
      fixtures.
- [ ] Bench complete without the Python fleet servers: measurement, decode and export in Rust;
      optional peers clearly marked optional.
- [ ] External tools are user-installed and probed, with a clear "not installed" state: slicer
      CLI, sigrok-cli, SolidCraft or CADCraft CLI. None bundled.
- [ ] MCP read and write roots (path confinement), as BoardCraft has.
- [ ] Windows-only steps have macOS and Linux equivalents or are marked (Zadig/WinUSB, PowerShell
      install and release scripts, NSIS).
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
- [ ] Real dark and light screenshots in `assets/` (no `assets/` folder at the root)
- [ ] High-contrast light theme checked on every tab
- [ ] Ctrl+mouse-wheel zoom
- [ ] i18n on catalog rows over `craft-i18n` at the fleet's pinned rev (today: compile-time
      `enum I18nKey`, the retired model)
- [ ] First run ends with a configured bench and a first build (welcome screen exists; no bench
      interview, tool probe or LLM onboarding yet)
- [ ] Kanban cards derived from build state (today: free cards in SQLite)
- [ ] Knowledge catalog with each page marked: from sources, agent-checked, or done on a machine
- [ ] Skins as data with a contrast test
- [ ] Accessibility standard (not checked)
- [ ] App-agents standard (not checked)

## Release gates

- [x] `scripts\release.ps1`, plain `.exe` assets, per-user NSIS installer template
- [ ] macOS and Linux packaging
- [x] CHANGELOG present; version below 1.0

## Order of work

1. Repo gates that are pure housekeeping (NOTICE, ATTRIBUTION, forbid, xtask, CI on three
   platforms, toolchain file, deny.toml): about 1 day.
2. Pack system and moving Vienna and the pedalboard out of the source (roadmap E0): about 2 days.
3. Bench in Rust (roadmap E7): about 4 days.
4. Product layer (roadmap section 14): onboarding, build-driven kanban, catalog, chat, skins,
   i18n migration: about 14 days plus content.
5. Screenshots, naming and collision checks, PatternCraft decision, then submit.
