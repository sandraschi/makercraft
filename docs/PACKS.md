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
  *.toml             fact files (any .toml other than pack.toml; not links.toml, workflow.toml
                     or skin.toml in a pack of that kind, see Catalog kinds)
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
journal rule is the first check on it, and the gates below are the second.

```powershell
makercraft-mcp build show --dir path\to\repo\hardware
makercraft-mcp build show pedalboard --dir path\to\repo\hardware --json
```

MCP: `build_show` (`dir`, `id`, both optional). With no id the build is chosen when exactly one
is loaded; otherwise the ids are listed. Folders named `target` and `node_modules` are never
listed or scanned.

### Gates

Each assembly has gates, in this order: `geometry_ready`, `printable`, `sliced`, `toolpath_safe`,
`fabricated`, `fits`, `bring_up`. An assembly has only the gates its parts call for: nothing is
`sliced` when nothing is printed, `bring_up` needs a solder or flash part, `toolpath_safe` needs
a milled, cut or turned part with a source file. `fabricated` and `fits` apply to every
assembly that makes anything, and `fits` to all of them.

```powershell
makercraft-mcp build gates --dir path\to\repo\hardware
makercraft-mcp build gate-run frame geometry_ready --dir path\to\repo\hardware
```

MCP: `build_gates` (read only) and `gate_run` (`assembly`, `gate`, `dir`, `id`).

The rules:

- **A gate passes only by running its check.** `gate_run` takes no result. It runs the check and
  writes what the check found, pass or fail. A gate with no check behind it is refused and
  writes nothing. Today only `geometry_ready` has one: every STL must be a closed mesh, every
  DXF must hold drawing entities. A geometry file of any other type (STEP, say) makes the run
  inconclusive, never a pass. The others arrive with the slicer step (`printable`, `sliced`),
  the CAM step (`toolpath_safe`), the first-article loop (`fabricated`, `fits`) and the device
  bench (`bring_up`).
- **A gate waits for the ones before it.** Running `printable` while `geometry_ready` is not
  passing is refused.
- **Every run is kept.** Records are appended to `journal/gates.jsonl` and never rewritten, so a
  failure stays in the history after a later pass.
- **Stale is not pass.** A record names the SHA-256 of the assembly file and of every source
  file the gate looks at, and the run of each earlier gate it was made after. Change one of those
  files, delete one, or run an earlier gate again, and the later gates show `stale`.
- **The history does not prove anything was made.** `journal/gates.jsonl` is not a record that
  something was built or measured, so it does not satisfy the rule that a status of
  `first-article` or `built` needs a journal entry.

The history file is plain text and a person can edit it. The guarantee is narrower than
tamper-proof: no command, MCP tool or screen of makercraft writes a pass without running the
check, and a hand-written line is judged by the same hash and chain rules, so it shows as stale
unless it matches the files exactly. A pass means the files were checked as described, nothing
more: it does not mean a part fits or prints.

## Catalog kinds

Five kinds are what a person reads or an agent follows. The catalog gathers them, with every
`.md` page of every other pack, into one list (`catalog list`, the Catalog page in the app).

| Kind | Must contain | Checked |
|---|---|---|
| `howto` | at least one `.md` page: one task from start to finish | a title, numbered steps, a `Level:` line |
| `cookbook` | `cookbook.md`: one type of project | the sections What you end up with, Skills, Equipment, Steps, Cost and time, Pitfalls, Starter build; a `Level:` line |
| `reference` | `links.toml` with `[[link]]` tables: `url`, `title`, `good_for`, `checked`, optional `licence`, `tags`, `dead` | http or https address, a purpose, a check date that is not in the future |
| `workflow` | `workflow.toml`: `id`, `title`, `summary`, `[[steps]]` with `tool`, `description`, `requires_confirm`, `stop_on_error` | at least one step, plain tool names |
| `skin` | `skin.toml`: `name`, `light`, `density`, `[colours]` background, panel, text, text_muted, accent, ok, warn, danger as `#rrggbb` | every text colour has contrast of at least 4.5 on both backgrounds |

A page states what it rests on in a line that starts with `Level:` and names one of: written
from published sources, checked by an agent against the tools, done on a real machine by a
person. A clause that says what was not done ("not yet done on a real machine") claims
nothing. A page without the line is listed as unstated.

A page may start with a block between two `---` lines giving `title`, `summary`, `tags`
(comma separated) and `level`.

Links in a page: a file of the same pack (`other.md`, `other.md#heading`, `#heading`), a file
of another pack (`pack:howto:makercraft-howtos/kerf-test.md#steps`), or a web address. A link
cannot leave its pack by path. A dead reference is marked `dead = true` and stays in the file.

A workflow pack joins the list `workflows_list` shows. It cannot replace a built-in workflow:
an id that is taken is left out. Nothing in a workflow is executed by MakerCraft; it is a plan
with confirmation points.

Skin packs can be worn. Open the skin on the Catalog page and press "Use this skin", or pick it
in the View menu under the pack skins. The choice is kept in `skin_pack.json` beside the bench
configuration. A skin whose text cannot be read on its backgrounds is refused and the current
one stays. Choosing one of the built-in skins takes the pack skin off again.

```powershell
makercraft-mcp catalog list --kind howto
makercraft-mcp catalog search kerf coupon
makercraft-mcp catalog check                 # exit 2 when a finding is an error
makercraft-mcp catalog check --online        # also opens each web address once
```

`--online` sends nothing but the address itself. A server that refuses or is unreachable is
reported as no answer, not as dead.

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
