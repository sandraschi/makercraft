# MakerCraft outside Vienna

Proposal, 2026-12-28. **All four steps were built the same day.**

## The short version

Yes to both ideas, and they belong together:

1. **Find my city** in the first-run setup: type a city, get the makerspaces that public directories
   know, saved as a city pack on your own computer. Works anywhere, but knows little.
2. **Prepared city packs** for a few cities, in the same format, with machines, briefings and access
   checked against the spaces' own pages. Knows much, but needs work per city.

A found city can grow into a prepared one: the format is the same, only the facts get better.

## What the public directories know

Measured on 2026-12-28. OpenStreetMap was asked through GisCraft (`overpass-query`, tag
`leisure=hackerspace`), fablabs.io through its public list of 2,904 labs. The numbers are for a box around
each city.

| City | OpenStreetMap | with website | with opening hours | fablabs.io | of these marked active |
|---|---|---|---|---|---|
| Vienna | 4 | 4 | 1 | 2 | 2 |
| London | 7 | 6 | 2 | 5 | 2 |
| Paris | 27 | 18 | 10 | 22 | 15 |
| New York | 9 | 7 | 4 | 5 | 2 |
| Tokyo | not asked | | | 5 | 4 |
| Berlin | not asked | | | 5 | 3 |

What this shows:

- **OpenStreetMap** knows where the spaces are and usually their website. It says almost nothing about
  machines.
- **fablabs.io** has six kinds of machine per lab (3D printing, milling, laser, vinyl cutter, circuits,
  precision milling) and whether the lab still exists. The entries come from the labs and are often old.
- The two lists overlap only in part. In Vienna, OpenStreetMap has Metalab and fablabs.io does not.
- Neither has briefings, prices, booking rules, bed sizes or permitted materials. Those are the facts that
  make the Vienna pack useful, and they have to be read on each space's own page.

So a search can answer "where could I go?" for any city. It cannot answer "can I cut this part there?".

## What was Vienna-only before step 1

As written before the change. The assistant's introduction and the skill still are about Vienna.

- The pack format and the build planner are not: they read any city pack, and a test loads a second city
  from data alone.
- The app is. The "Vienna & Buying" page is written in code, not read from the pack. The build planner's
  panel starts with `vienna`. The assistant's introduction and one skill are about Vienna.
- With no city chosen, the planner takes the first pack it finds. In another city that is Vienna, which is
  wrong.

## Proposed steps

**1. Make the app follow a chosen city. Built.** A home city in the settings and in the first-run setup, also "none".
The page becomes "Makerspaces" and shows whatever pack is chosen, with the source, the date and the
confidence of each fact. Vienna's text moves into its pack; nothing is lost. The planner uses the home city
and never falls back to Vienna.

**2. Find my city. Built.** Type a name, pick the right place, see the spaces found. Each is saved with its source and
date as `unconfirmed`. Matching entries from both lists are merged; closed labs are shown as closed. Machine
kinds from fablabs.io appear as "the lab says so", and the planner words it as "ask first", not as "can do".
The search runs only when asked for and says which servers see the city name.

**3. Prepared packs. Built for London, Paris and New York.** First London, Paris and New York. For each, the three to five spaces that are open to the public
and have a laser, a mill or a wood shop, read from their own pages. Berlin would be a cheap fourth: it has
a Happylab, so the structure of the Vienna entry fits, but its facts still need checking.

**4. Let people send corrections. Built.** "I was there today" marks a fact as seen on site, with the date. A pack is a
folder of text files, so it can be shared as one.

### How corrections and sharing work

- Open "All facts" of a makerspace. **Still true** confirms a fact as seen on site on the day of your visit,
  **Correct** changes it, **Add something you saw** adds what the pack does not know, **Take back** undoes it.
- What you say never changes the pack. It goes into `packs/.corrections/<city>/<space>.toml` beside your settings
  and is laid over the pack when it is read. A new release or a new search leaves it alone.
- What was seen on site counts more than what a page says, in the planner too: a laser you found gone is not
  offered, one you found broken becomes "ask first". The page still shows what the pack says instead.
- **Share > Write this city to a folder** writes the pack with everything seen on site, your notes included.
  Hand the folder on as it is. An existing folder is never overwritten.
- **Share > Take in a shared city** first shows what the folder brings. A new city is copied. Of a city you have, only new
  makerspaces and what others saw on site are taken, marked as seen by someone else. What you saw yourself
  always stays; a newer word from someone else is only shown beside it. The page names what is left out, for example other published prices. Only text
  files are copied, and nothing in them is run.
- Places that came with a shared pack are in `packs/.corrections/<city>/shared/`, apart from what you saw yourself.
- Nobody checks who was really there. A shared pack is worth as much as the person who gave it to you.

### The prepared packs of 2026-12-28

| City | Spaces |
|---|---|
| London | South London Makerspace, London Hackspace, Blackhorse Workshop, BLOQS |
| Paris | Fab Lab of the Cité des sciences, Villette Makerz, FabLab La Verrière, Make ICI Montreuil, L'Établisienne |
| New York | MakerSpace NYC (Brooklyn and Staten Island), Fat Cat Fab Lab, NYC Resistor, Hack Manhattan |

- Every fact names the page it was read from, nearly always the space's own. One reader collected the facts,
  a second one compared each with its page, and what did not match was corrected. Some pages could
  only be read through a tool that summarises them. Nobody was there.
- Left out: Richmond MakerLabs (its wiki says it closed in December 2026), Electrolab in Nanterre (its lease ends
  on 31 December 2026 and it has no new address yet), Batch Space (no page of its own found), Bien Hecho
  Academy (courses only). WoMa in Paris is open, but its pages give no machine data.
- When a search finds two or more websites that a prepared pack knows, the app offers that pack.

### How the search works

- `Find my city` on the Makerspaces page and in the welcome window, `makercraft-mcp city find <name>`, or the
  tool `city_find`.
- The name goes to Photon (photon.komoot.io), which answers with places of that name. The area of the chosen
  place goes to an OpenStreetMap server (overpass-api.de). fablabs.io sends its whole list, so it does not learn
  the city.
- If one directory does not answer, the result says that the list is incomplete.
- A pack found this way has an id such as `found-berlin-r62422`, so it never replaces a prepared one. Searching
  the same city again updates it and keeps facts added or changed by a person. The version before a change stays
  beside the file, ending in `.old`.

Tried on 2026-12-28 with the real servers: Berlin 26 entries, New York 14, London 11, Vienna 5. The directories
also list places that are no workshops, such as a concept store in Berlin.

## GisCraft's part

GisCraft fits, and the search above already used it. It can find a city (Photon), ask OpenStreetMap, show the
spaces on a map, and tell how far one gets in 20 minutes on foot or by bike once a region's map data is
downloaded.

MakerCraft should not depend on it, because most people will not have both installed:

- MakerCraft asks the two directories itself. That is one web request each.
- With GisCraft installed, a button "Show on the map" hands the spaces over as a layer, and travel time can
  sort them.

One fault to fix in GisCraft first: its command line refuses a negative coordinate such as `--west -0.51` and
only takes `--west=-0.51`. That affects London, New York and everything else west of Greenwich.

## Open points

- **Licences.** OpenStreetMap data is under the ODbL: showing results needs the credit line, and a pack we ship
  that is made from it has to carry that licence. A search on the user's own computer is simpler than shipping
  copies. I found no licence statement for the fablabs.io list, so it should be asked for before any of it is
  shipped.
- **Not in either list:** university labs, libraries and commercial workshops are often missing. Vienna shows it:
  the robot club of the TU is in neither list.
- **Units.** New York works in inches. The check already reads inch programs; the New Project page asks
  for millimetres only.

Sources: [OpenStreetMap wiki on leisure=hackerspace](https://wiki.openstreetmap.org/wiki/Tag:leisure%3Dhackerspace),
[fablabs.io](https://www.fablabs.io/labs), [SpaceAPI](https://spaceapi.io/) (a third directory, mostly hackerspaces that publish
whether they are open now; not counted here).
