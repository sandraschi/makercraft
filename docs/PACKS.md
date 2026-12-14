# Data packs

A pack is a folder of data that MakerCraft loads: a city and its makerspaces, a machine, a
material, a build, a recipe, and so on. Packs are how content that is specific to a place or a
project stays out of the Rust source. Nothing in a pack is executed.

State: second slice (2026-12-14). The loader, the manifest, fact files, two built-in packs and
build manifests exist. The app's tabs do not read packs yet; use the CLI or the MCP tools.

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

## Build packs

A build is one physical thing: a pedalboard, a robot, an enclosure. It is a pack of kind `build`
that usually lives in the repository of the thing itself, beside the files it is made from.

```
<build-id>/
  pack.toml               kind = "build"
  build.toml              status and the ordered list of assemblies
  assemblies/<id>.toml    one file per assembly
  stl/ drawings/ firmware/ ...   whatever is already there; nothing has to move
  journal/                records of what was made and measured
  facts/*.toml            optional fact files (in a build, only these count as facts)
```

```toml
# build.toml
status = "design"          # design | first-article | built
summary = "..."            # optional
assemblies = ["frame", "keys", "controller"]
```

```toml
# assemblies/keys.toml
title = "Keys"             # optional, defaults to the id
summary = "..."            # optional

[[part]]
name = "spring_seat"
qty = 60
process = "print"          # print | mill | laser | saw | turn | buy | solder | flash
source = "stl/spring_seat.stl"   # optional; a file in the build folder
material = "PETG"          # optional
size = "..."               # optional
place = "home"             # optional: where it is meant to be made
note = "..."               # optional
optional = false           # optional: true for parts the build works without
```

Refused outright: a build with no assemblies or one listed twice, an assembly with no parts, a
part with quantity 0 or no name, a source path that leaves the folder, unknown fields.

Reported as problems, without hiding the rest: an assembly file that is missing or invalid, a
part whose source file is not there, a part named in two assemblies, and a status of
`first-article` or `built` while `journal/` is empty. The status is the author's claim; the
journal rule is the first check on it, and gates will follow.

```powershell
makercraft-mcp build show --dir path\to\repo\hardware
makercraft-mcp build show pedalboard --dir path\to\repo\hardware --json
```

MCP: `build_show` (`dir`, `id`, both optional). With no id the build is chosen when exactly one
is loaded; otherwise the ids are listed. Folders named `target` and `node_modules` are never
listed or scanned.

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
