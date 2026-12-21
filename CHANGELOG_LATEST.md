# MakerCraft 0.4.0 (2026-12-21)

A month of work since the 0.1.0 alpha. Windows x64. Install with the setup exe (per user, no
admin rights) or run the plain exes.

## New

- **Project cards.** The Project page opens on cards for every build and idea (15), grouped by
  area, each with a status and a Details view; projects with a folder open in the workspace.
- **New Project page.** Start a project from a form: size and weight, drive, actuators, audio,
  decoration.
- **Build gates.** Each project tracks its steps (geometry ready, printable, sliced, fits,
  brought up) and marks later steps stale when an earlier input changes.
- **Packs.** Places, machines and builds are data folders, not code. The Vienna pack lists
  makerspaces and their machines, now including Happylab's cutting plotter and CNC mills.
- **Workbenches.** First slices of a laser workbench (material safety, file preflight, job card),
  DXF drilling programs, a job queue, a build book generator, a bench for captured signals, and a
  device test bench.
- **Look and navigation.** Left sidebar, Telemetry page, shared skins with readable light themes.
- **Installer.** Setup now asks you to close MakerCraft if it is running, instead of failing to
  replace the program file.

## Known limits

- Many workbenches are first slices; see `docs/ANALYSIS_AND_ROADMAP_40K.md` for what is planned.
- Nothing here has been checked against real hardware by an independent tester.
