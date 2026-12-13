# Data packs

A pack is a folder of data that MakerCraft loads: a city and its makerspaces, a machine, a
material, a build, a recipe, and so on. Packs are how content that is specific to a place or a
project stays out of the Rust source. Nothing in a pack is executed.

State: first slice (2026-12-13). The loader, the manifest, fact files and two built-in packs
exist. The app's tabs do not read packs yet; use the CLI or the MCP tools.

## Layout

```
<pack-id>/
  pack.toml          the manifest; the folder name must equal the id
  *.toml             fact files (any .toml other than pack.toml)
  howto/*.md         pages for people
  <subfolder>/<other-pack-id>/pack.toml     a pack nested inside this one
```

## Manifest

```toml
kind = "city"            # city, machine, material, build, recipe, skill, howto, cookbook,
                         # reference, workflow, skin
id = "vienna"            # 1 to 64 of a-z, 0-9 and '-', not starting or ending with '-'
title = "Vienna makerspaces"
version = "0.1.0"
language = "en"          # optional, default "en"
description = "..."      # optional
requires = ["city:vienna"]   # optional, kind:id of packs this one needs
reviewed = "2026-12-13"  # optional, date of the last full review
sources = ["https://..."]    # optional
```

Unknown fields are refused, so a typo such as `reviwed` is an error and not a silently ignored
line. A manifest larger than 64 kB is refused.

`reviewed` gives the pack a review state: `current` (within 365 days), `stale` (older) or
`unreviewed` (missing, or dated in the future). `current` is about the date only. It does not
mean anyone stood in front of the machine.

## Fact files

Every statement in a fact file names where it comes from, when it was checked, and how sure it
is:

```toml
title = "Happylab Wien"

[[fact]]
key = "laser_families"
value = "Trotec and Thunderlaser."
source = "https://happylab.at/en_vie/workshops/einschulungen/laser-cutter"
checked = "2026-12-13"
confidence = "published"     # published | on-site | unconfirmed
note = "optional"
```

- `published`: read on a page the source itself published.
- `on-site`: seen or done there by a person.
- `unconfirmed`: carried over without a checked source. Treat as a question, not an answer.

A fact without a source, with an unparseable date or with another confidence word makes the
whole file invalid. `packs list` shows, per pack, how many facts sit at each level, so a pack
that is all desk research cannot look confirmed.

## Layers

Later wins, by kind and id:

1. Packs built into the binary (`packs/` in this repository).
2. The user's folder: `MAKERCRAFT_PACKS_DIR` if set, otherwise `packs` next to `bench.json`
   (`%APPDATA%\makercraft\packs` on Windows, `~/.config/makercraft/packs` elsewhere).
3. A project or pack folder given with `--dir` (CLI) or `dir` (MCP).

A pack that replaces another is listed under `shadowed`. A folder whose manifest does not load is
listed under `problems` and never hides the packs that are fine. A `requires` entry that no
loaded pack satisfies is listed under `unmet_requires`. With no pack at all the app still works.

## Commands

```powershell
makercraft-mcp packs list
makercraft-mcp packs list --dir path\to\my-packs --json
makercraft-mcp packs show city vienna spaces/happylab.toml
```

MCP: `packs_list` (`dir` optional) and `pack_read` (`kind`, `id`, `file`, `dir` optional). File
paths are relative to the pack, use forward slashes, and cannot leave the pack folder.

## Adding a city

Copy `packs/vienna/` as a pattern into your user folder under a new id, replace the facts with
ones you can source, and set each `confidence` honestly. Nothing in the Rust code needs to
change.
