<p align="center">
  <img src="docs/logo.png" alt="Fl0wers: a tulip whose petals are buildings, growing from a map tile" width="260">
</p>

<h1 align="center">Fl0wers</h1>

<p align="center"><em>Dedicated to my flower,<br>
who turns every street we walk into a place worth remembering.<br>
Every city in here grew from you.</em></p>

<p align="center"><strong>Your city, in your game. In milliseconds.</strong><br>
A small program that turns any real place on OpenStreetMap into a game level: buildings at their
real footprints and heights, with windows, balconies, shop fronts and roofs, then roads, bridges,
trees, street furniture and the real ground under it all. No GPU, no editor, no 3D artist.</p>

<p align="center">
  <a href="https://github.com/cykaan/fl0wers/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/cykaan/fl0wers/actions/workflows/ci.yml/badge.svg"></a>
  <a href="#license"><img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue"></a>
  <a href="#made-in-türkiye"><img alt="Made in Türkiye" src="https://img.shields.io/badge/made%20in-T%C3%BCrkiye-e30a17"></a>
</p>

<p align="center">
  <img src="docs/fl0wers_demo.gif" alt="Fl0wers levels rendered straight from OpenStreetMap: Sultanahmet, Dolmabahçe, Rumeli Hisarı, Mevlâna, Anıtkabir, Kadıköy, Porto, Tower Bridge, the Statue of Liberty, Himeji Castle and the Forbidden City" width="480"><br>
  <sub>Sultanahmet, Dolmabahçe, Rumeli Hisarı and Kadıköy in Istanbul, Mevlâna in Konya, Anıtkabir in Ankara, Porto, Tower Bridge, the Statue of Liberty, Himeji Castle and the Forbidden City. Once its map is downloaded, a place takes a fraction of a second to build; a whole district like Kadıköy or Porto, about 3,400 buildings, a few seconds. Map data © OpenStreetMap contributors.</sub>
</p>

> **Status: complete.** v0.12.0 is the finished version of Fl0wers. It is kept working (fixes and
> security updates), but its maintainer adds no new features. The open work in
> [ROADMAP.md](ROADMAP.md) (Turkey's modern styles, learning style from street photos) is left to
> other contributors: pick it up, pull requests are welcome. Replies may take a while.

**On this page:** [Start here](#start-here) · [Places everyone knows](#places-everyone-knows) ·
[Ordinary streets](#ordinary-streets) · [How it works](#how-it-works) ·
[What it draws](#what-it-draws) · [Insides](#insides-you-can-walk-into) ·
[Seasons and ruins](#same-place-another-time) · [Into your game](#into-your-game) ·
[For AI agents](#for-ai-agents) · [Speed](#a-real-run) · [Commands](#commands) ·
[Limits](#what-it-wont-do) · [Install](#install)

## Start here

1. Download `fl0wers` for Windows, macOS or Linux from the
   [Releases](https://github.com/cykaan/fl0wers/releases) page and unpack it. It is one small
   program: no installer, no account, no graphics card needed.
2. Name a place:

   ```sh
   fl0wers build --place "Galata Tower, Istanbul" --radius 200 -o galata.glb -p galata.png
   ```

   It finds the place, downloads its map, builds the level and writes two files: `galata.glb`,
   the 3D level, and `galata.png`, a picture of it. The first run for a place takes some seconds,
   mostly for the download; the map is kept for a week.
3. Open `galata.glb` in Blender, Godot, Unity, Unreal or any glTF viewer.

Know the coordinates instead? `--at 41.0256,28.9742`. Want the real hills under the streets?
Add `--terrain auto`. Or don't type commands at all and [ask your AI agent](#for-ai-agents):

> *Build a 250 m level around Sultanahmet Mosque and show me the courtyard.*

## Places everyone knows

![Nine places in Türkiye: Dolmabahçe, Hagia Sophia, the Galata Tower, Rumeli Hisarı, the Maiden's Tower, Selimiye, Anıtkabir, Mevlâna and the library of Celsus](docs/famous_turkiye.jpg)

![Nine places in the world: the Eiffel Tower, the Colosseum, Tower Bridge, the Statue of Liberty, the Sydney Opera House, the Taj Mahal, Himeji Castle, the Forbidden City and the Sheikh Zayed Mosque](docs/famous_world.jpg)

A map knows where the Statue of Liberty stands, not what she looks like. So some thirty buildings
no tag can describe are drawn in their own shape, their main measures taken from published
sources:

- **Istanbul:** Dolmabahçe with its gates and clock tower, Çırağan and Beylerbeyi palaces, the
  Ortaköy mosque, Esma Sultan, the Küçüksu pavilion, Rumeli Hisarı, the Galata Tower.
- **Türkiye:** Anıtkabir, Mevlâna's green dome, Atakule, the library of Celsus, Hadrian's gate,
  the Red Tower of Alanya, İshak Paşa Palace.
- **The world:** the Statue of Liberty, Christ the Redeemer, the Sydney Opera House, the Taj Mahal,
  Burj Al Arab, the Golden Temple, the Hall of Prayer in Beijing, Wat Arun, Himeji and other
  Japanese keeps.

The rest comes from the map and general rules. The Colosseum, Tower Bridge and the Forbidden City
are there because people mapped them part by part. Fine details are drawn by eye, and
`--no-known-landmarks` leaves every famous building as mapped.

## Ordinary streets

![Kadıköy, Venice, Porto, Lisbon, Brooklyn and Santorini](docs/streets.jpg)

Most of a city is not famous, and that is where the work went. Buildings stand on their real
footprints. Roofs follow the street: ridges run along a row of houses, hips turn the corners,
dormers and chimneys sit where that country has them. Roofs and storeys change with the place: red
tiles in Lisbon, brownstone rows in Brooklyn, white terraces on Santorini, flat roofs in Mardin,
corrugated iron in Nairobi, sand instead of grass in Abu Dhabi.

## How it works

1. **The map.** OpenStreetMap gives footprints, roads, water, trees, shops and whatever else
   people have mapped, down to single benches.
2. **The heights.** From the map where it says. Where it does not, measured from satellite data
   (GEM-15, on by default), then judged by the neighbours.
3. **The style.** Each building gets one of 32 styles, from Ottoman house to Soviet panel block,
   by its tags, size, age and country. `--styles-report why.json` writes down which, how sure it is
   and why.
4. **The building.** Rules, not pictures, put windows, doors, balconies and shop fronts on the
   walls. The same place and options give the same level every time, and the recipe is
   stored inside the `.glb`.
5. **The level.** Out come a `.glb`, a preview and, if you ask, rooms, spawn points, cover, loot
   and a package for your engine.

Fl0wers runs no AI model and uses no textures: it is geometry and arithmetic on one CPU core.

## A real run

Measured on 24 December 2026, release build, on a 2.1 GHz cloud CPU without a graphics card.
Best of several runs, from a map file already on disk to a finished `.glb`:

| Place | What came out | File | Time |
| --- | --- | --- | --- |
| Sultanahmet, Istanbul | 81 buildings, 4.6 km of roads and paths, 83 trees, 148,000 triangles | 9 MB | **0.13 s** |
| Times Square, New York | 74 buildings up to 227 m, 6.6 km of roads and paths, 272,000 triangles | 16 MB | **0.24 s** |
| Colosseum, Rome | 83 buildings, 12.3 km of roads and paths, 129,000 triangles | 8 MB | **0.24 s** |
| Eiffel Tower, Paris | 64 buildings, 10.7 km of roads and paths, 515 trees, 284,000 triangles | 17 MB | **0.36 s** |
| Himeji Castle, Japan | 135 buildings, 9.2 km of roads and paths, 866 trees, 268,000 triangles | 17 MB | **0.36 s** |
| St Mark's Square, Venice | 184 buildings, 5.9 km of streets and paths, 259,000 triangles | 16 MB | **0.37 s** |
| Kadıköy, Istanbul: a whole district, 1.4 km across | 3,491 buildings, 62.6 km of roads and paths, 1.45 million triangles | 85 MB | **2.7 s** |
| Galata, Istanbul, with `--interiors` | 33 buildings you can walk into: 183 floors, 1,241 rooms, 13 shops fitted for their trade | 8 MB | **0.10 s** |

Too heavy for a phone? `--facade-detail low` keeps panes and balcony slabs only,
`--drop-flat-normals` makes the file about a quarter smaller, and `--interiors-near lat,lon,150`
fits out only the buildings round the player.

## What it draws

- **Buildings that look like their place.** Ottoman houses with upper storeys over the street,
  külliyes with domes and arcades, mosques with pointed arches and no balconies, gecekondu,
  TOKİ blocks, plazas, workshops with sawtooth roofs. Around Turkey, each country's own houses:
  Greek *polykatoikia*, Lebanese triple arches, Armenian tuff, Soviet panels. Every building tells
  you which style it got and why.
- **Everything else on the map.** Bridges and viaducts, footbridges, rail and tram lines, kiosks,
  bus stops, benches, lamps, signs, walls, parks, water, real trees by species and season.
- **Sport and play.** Stadiums with football markings, goals, tartan tracks and roofed stands
  (stepped seating beside the pitch); basketball and tennis courts; outdoor pools; playgrounds with
  swings, slides, seesaws and climbing frames.
- **Streets in detail.** Road surfaces, lane markings by road class, zebra crossings, sidewalks
  with kerb corners, speed limit signs where the limit changes, speed cameras, painted car park
  bays, multi-storey car parks with open decks, gates, boom barriers and turnstiles, fuel
  stations with pumps under their canopy.
- **Rail and air.** Raised platforms, level crossings with barriers, buffer stops, switches with
  their blades and point machines, overhead lines over electrified track, airfields with runways,
  taxiways, aprons and helipads in standard markings.
- **Power and industry.** Lattice pylons with sagging wires, fenced substation yards with
  transformers, canopies, silos and storage tanks.
- **Roofs of Turkish towns.** Solar water heaters in tidy rows, tanks and antennas on blocks of
  flats; blocks the map says nothing about get balconies, colour and 4 to 7 storeys.
- **The land around.** Sea, fields, orchards and vineyards in rows, cemeteries with headstones in
  rows, canals with concrete sides, piers on piles, open shelters; walls and roofs take their
  colour from `building:material` and `roof:material`.
- **What the map forgot.** Lamps, benches and signs that Mapillary located from many street
  photos, where the map is silent.
- **Props.** Fountains, statues, clock towers, ATMs, metro entrances, modelled with
  [Sculta-TR](https://github.com/cykaan/sculta-tr) and put where they stand. Statues get a real
  pose, height, plinth and material.
- **A level for a game, not just a picture.** Walkable grid, cover points along walls, loot at
  doors, spawn points, streamable rooms, data for Unreal PCG.

![İstanbul Airport, the San Siro stadium in Milan and a freeway in Los Angeles](docs/details.jpg)

*İstanbul Airport with its skylights and jet bridges, San Siro with its red roof beams, and the
freeway through downtown Los Angeles.*

## Insides you can walk into

![Rooms in Galata and Kadıköy with the upper storeys cut away](docs/interiors.jpg)

`--interiors` opens the doors. Behind them are rooms split by walls with a doorway into each, stairs
from floor to floor, and furniture that keeps clear of the way. Flats get kitchens and
bedrooms; shops get their trade: ovens in a bakery, chairs at a barber's. Ministries get a minister's
office. The picture is made with `--cutaway 2.7`, which cuts everything above that height off.

## Same place, another time

![Himeji Castle in summer, autumn and winter](docs/seasons.jpg)

`--season autumn|winter` turns the leaves by species: evergreens stay green.

![Galata today and after the end of the world](docs/ruin.jpg)

`--ruin aged|abandoned|apocalyptic` turns the real place into an older or ruined one: faded walls,
broken windows, ivy, collapsed upper storeys, potholes, rusting cars and dolmuş minibuses across
the lanes, barricades. `--ruin-level 0.5` goes half as far, `--ruin-seed 7` gives another ruin of
the same place. Wrecks and rubble become cover for the gameplay layer.

`--built-by 1990` goes the other way and leaves out what was built later.

## Into your game

| Engine | How | What you get |
| --- | --- | --- |
| **Unreal 5** | `--unreal out_ue`, then run the script in it, or use the Fl0wers menu in the editor | walkable level, PlayerStarts, cover, loot and rooms as tagged points, NavMesh volume, PCG data, World Partition tiles. Tested in 5.7 |
| **Godot 4** | `--godot out_godot` | collision, a baked navigation region, `Marker3D` nodes in groups. Run in 4.3 on every change |
| **Unity** | `--unity out_unity` | a menu that imports the level with the same markers (needs glTFast or UnityGLTF). Not yet tried in the editor |
| **Blender and others** | the `.glb` itself | standard glTF 2.0 with named parts and materials |

`--gameplay game.json` writes the same facts for any other engine: a walkable grid, cover points along
walls, loot at doors, spawn points. For worlds bigger than one level, `--tile i,j` builds squares
that meet edge to edge and `--chunk 250` splits a level into cells an engine can stream.
Details: [game engines](docs/GUIDE.md#game-engines-unreal-first).

## For AI agents

`fl0wers-mcp`, in the same download, lets Claude, Cursor, Codex or any other MCP client build levels in a
conversation. For Claude Desktop, put this in `claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "fl0wers": { "command": "C:\\tools\\fl0wers\\fl0wers-mcp.exe" }
  }
}
```

| Tool | What the agent does with it |
| --- | --- |
| `build_level` | builds a place and sees the picture |
| `render_level` | looks again: from above, from another side, close up |
| `list_levels` | finds the levels it has built |
| `list_styles`, `define_style`, `preview_style` | describes a building style it has never seen, checks it on a small street and uses it |

It writes only inside its own output folder. Other clients: [setup](docs/GUIDE.md#use-it-from-an-ai-agent-mcp).

## Commands

```text
fl0wers build --place "<name>" --radius 300       a level from a place name
fl0wers build --at 41.0256,28.9742 --radius 300   the same from coordinates
fl0wers build area.osm -o level.glb -p level.png  from your own map extract, with a preview
fl0wers build --recipe level.glb -o again.glb     the same level again, from its own recipe
fl0wers locate "<name>"                           the coordinates of a place
fl0wers --list-styles                             every building style it can draw
fl0wers --help                                    everything
```

The options people reach for first, all added to `fl0wers build`:

| Option | What it does |
| --- | --- |
| `--terrain auto` | the real ground: hills, slopes and steps (Copernicus, 30 m) |
| `--canopy` | trees the map lacks and the real height of every tree (Meta/WRI, 1 m) |
| `--footprints auto` | buildings the map lacks, from satellite pictures (Microsoft) |
| `--view iso:200`, `--focus lat,lon,80` | the preview from another side, close to a point |
| `--interiors`, `--gameplay game.json` | rooms; walk grid, cover, loot and spawn points |
| `--unreal`, `--godot`, `--unity <dir>` | a package for your engine |
| `--season`, `--ruin` | autumn, winter; aged, abandoned, apocalyptic |
| `--style <id>`, `--style-for <way>=<id>` | your choice of style for all buildings or one |
| `--facade-evidence photos.json` | windows and shop fronts where street photos show them |
| `--styles-report why.json` | which style each building got, and why |

Every option is in the [full guide](docs/GUIDE.md).

## What it won't do

- **It can't invent what nobody mapped.** Fl0wers is as good as OpenStreetMap is in that place.
  Where the map says too little, a building is drawn plain (no balconies or shop fronts that
  could be wrong), and the report says so. Some common things are guessed on purpose, because a
  street without them looks wrong. Each guess is counted apart in the report and has a switch:

  | Guessed | Leave it out with |
  | --- | --- |
  | Blocks of flats the map leaves blank, church towers | `--no-guessed-styles` |
  | Roof shapes, by the neighbours and by rows | `--no-roof-guess`, `--no-nearby-roofs`, `--no-row-roofs` |
  | Storeys, by the neighbours | `--no-nearby-storeys` |
  | Dormers; chimneys and garage doors; gardens | `--no-guessed-dormers`, `--no-guessed-house-details`, `--no-guessed-gardens` |
  | Shop fronts, café tables, market stalls | `--no-guessed-shop-fronts`, `--no-guessed-tables`, `--no-guessed-stalls` |
  | Lane paint, sidewalks, paving, park trees | `--no-lane-markings`, `--no-sidewalks`, `--no-guessed-paving`, `--no-guessed-park-trees` |
  | Speed and crossing signs, switch machines | `--no-guessed-speed-signs`, `--no-guessed-crossing-signs`, `--no-guessed-switch-machines` |
  | Airfield paint, fuel pumps, substations, units on big roofs | `--no-guessed-airfield-markings`, `--no-guessed-fuel-stations`, `--no-guessed-substations`, `--no-guessed-big-roofs` |
  | Domes and minarets of great mosques | `--no-guessed-mosques`, `--no-guessed-minarets` |
  | Famous buildings in their own shape, towers that lean, parts let down onto the roof below | `--no-known-landmarks`, `--no-known-leans`, `--no-closed-gaps` |

- **Heights it can't see, it measures from above.** Where the map gives a building no height,
  Google's GEM-15 grid (15 m, satellite surface minus terrain, CC BY 4.0) does: on by default,
  credited in the output, `--height-grid off` to leave it out. With no network, the map's
  heights and the guesses are used.
- **It isn't a photo.** Shapes and colours are clean and simple, without textures. Details nobody
  mapped (a carved door, graffiti) are not there.
- **It isn't a modelling tool.** Special objects come from [Sculta-TR](https://github.com/cykaan/sculta-tr);
  Fl0wers places them.
- **It isn't a game engine.** It writes standard `.glb` files and engine packages. Your engine
  runs the game.
- **It won't hide where the data came from.** Map, ground and photo credits are written into
  every level ([data credits](#data-credits)).

If something is drawn wrong in your city, [open an issue](https://github.com/cykaan/fl0wers/issues/new/choose)
with the place name. Regional building styles from your own city are the most welcome
contribution of all ([CONTRIBUTING.md](CONTRIBUTING.md)).

## Install

Download `fl0wers` for your system from the [Releases](https://github.com/cykaan/fl0wers/releases)
page, or build it:

```sh
cargo install --git https://github.com/cykaan/fl0wers fl0wers-cli
```

One small binary (about 10 MB), nothing else to install. For street photos, get a free
[Mapillary token](https://www.mapillary.com/dashboard/developers) and put it in
`~/.config/fl0wers/mapillary_token.txt` (Windows: `%APPDATA%\Fl0wers\mapillary_token.txt`),
outside any project you share.

## Data credits

OpenStreetMap data is © OpenStreetMap contributors, under the ODbL: levels built from it carry
that credit. Copernicus DEM GLO-30 is free to use with its credit line. Mapillary photos are
CC BY-SA 4.0. Fl0wers writes these credits into every level for you. Pictures in this repository:
[docs/CREDITS.md](docs/CREDITS.md).

## Standing on

[OpenStreetMap](https://www.openstreetmap.org), mapped street by street by people who never met.
[Mapillary](https://www.mapillary.com) street photos. [Copernicus](https://dataspace.copernicus.eu)
for the ground. [Natural Earth](https://www.naturalearthdata.com) for the country outlines.
And [Forma](https://github.com/wrong-nebula/sculta) (now sculta) by
[wrong-nebula](https://github.com/wrong-nebula), which showed that a heavy 3D tool can be a tiny
program an agent drives. Fl0wers started from that idea.

## Made in Türkiye

Made in Türkiye 🇹🇷 by [Kaan](https://github.com/cykaan) ([@themightybok](https://x.com/themightybok)),
who also makes [kımıltı](https://github.com/cykaan/kimilti) (motion for `.glb` scenes) and
[Sculta-TR](https://github.com/cykaan/sculta-tr) (3D modelling for agents, Turkish first).

The levels you make are yours. Credit is never required, but a "Made with Fl0wers" line makes my
day:

[![Made with Fl0wers](assets/made-with-fl0wers.svg)](https://github.com/cykaan/fl0wers)

Badge code and the dark version: [full guide](docs/GUIDE.md#kredi--credit).

## License

MIT OR Apache-2.0, at your option ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
Use it in any project, open or closed. The Fl0wers name and logo are not licensed with the code
([TRADEMARKS.md](TRADEMARKS.md)).

© 2026 Kaan and the Fl0wers contributors.
