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
  <sub>Sultanahmet, Dolmabahçe, Rumeli Hisarı and Kadıköy in Istanbul, Mevlâna in Konya, Anıtkabir in Ankara, Porto, Tower Bridge, the Statue of Liberty, Himeji Castle and the Forbidden City. Once the map is downloaded, a place takes 0.1-0.3 s to build; the two whole districts, Kadıköy and Porto with 3,400 buildings each, 1.7-2 s. Map data © OpenStreetMap contributors.</sub>
</p>

> **Status: complete.** v0.12.0 is the finished version of Fl0wers. It is kept working (fixes and
> security updates), but its maintainer adds no new features. The open work in
> [ROADMAP.md](ROADMAP.md) (Turkey's modern styles, learning style from street photos) is left to
> other contributors: pick it up, pull requests are welcome. Replies may take a while.

```sh
fl0wers build --place "Kızılay, Ankara" --radius 300 --terrain auto -o kizilay.glb
```

Or ask your AI agent:

> *Build a 250 m level around Sultanahmet Mosque and show me the courtyard.*

Opens in Unreal, Unity, Godot and Blender ([engines](docs/GUIDE.md#game-engines-unreal-first)).
Agents drive it through MCP: Claude, Cursor, Codex and any other MCP client
([setup](docs/GUIDE.md#use-it-from-an-ai-agent-mcp)).

![Ankara, nine 500 m tiles built by Fl0wers and opened as one World Partition level in Unreal Engine 5.7](docs/unreal_open_world_ankara.png)

*Ankara: nine 500 m tiles, opened as one open-world level in Unreal Engine 5.7.*

![Malatya, a jeweller's street. Left: the Mapillary street photo. Middle: Fl0wers from the map's rules alone. Right: Fl0wers with the photo as evidence: the right number of storeys, windows and shop fronts](docs/karsilastirma_kuyumcu.jpg)

*Malatya. Left: the street photo. Middle: the map alone. Right: the map plus the photo as
evidence, with its storeys, windows and shop fronts where they really are.*

## A real run

Measured on 23 December 2026, release build, one 2.3 GHz cloud CPU core, nothing tuned. The
made-up samples run with `--height-grid off` (they are not real places, so the satellite
heights under them mean nothing); Malatya runs with the defaults, its GEM-15 tiles already
cached:

| Place | What came out | Time |
| --- | --- | --- |
| Sample neighbourhood ([`examples/ornek_mahalle.osm`](examples/ornek_mahalle.osm)) | 72 buildings, 9 roads (3.4 km), 80 trees, 50,309 triangles, a 3.3 MB `.glb` | **21 ms** |
| Same, with `--interiors` | 67 buildings you can walk into: 281 floors, 1,704 rooms, shops fitted for their trade | 61 ms, an 11.2 MB `.glb` |
| Malatya, on the real ground ([`examples/malatya_pilot.osm`](examples/malatya_pilot.osm)) | 42 buildings, 58 roads (6.1 km), 175,240 triangles, 85 m of height, heights the map lacks measured from above | **79 ms** |
| Konak Square, İzmir, with props (19 December) | clock tower, two fountains, a sebil, a monument, a statue and a kiosk, each modelled with Sculta-TR | **6 ms** |

Building a whole city for a game (measured on 14 December): all of Malatya as one game scene went from **27 MB to 9.5 MB**. In Levent (1 km², 841
buildings), fitting out only the buildings within 150 m of the player took the level from
**1.16 M to 0.43 M triangles**.

## Pick the city's state

Same streets, years later. `--ruin aged|abandoned|apocalyptic` turns the real place into an older
or ruined one: faded walls, broken windows, ivy, collapsed upper storeys, potholes, rusting
cars and dolmuş minibuses across the lanes, barricades. Wrecks and rubble become cover for the
gameplay layer.

```sh
fl0wers build --place "Kızılay, Ankara" --radius 300 --ruin apocalyptic -o kizilay_2040.glb
```

| `--ruin apocalyptic` | In Unreal |
| --- | --- |
| ![Kızılay, post-apocalyptic](docs/ruin_apocalyptic_kizilay.png) | ![A ruined street in Unreal](docs/unreal_ruin_street.png) |

Also: `--season autumn|winter`, `--settled auto` (a district's age as a style hint),
`--built-by 1990` (leave out what was built later), `--tile i,j` (seamless 500 m tiles).

## Places everyone knows

![Nine places built from the map: Dolmabahçe, Mevlâna, Anıtkabir, Tower Bridge, the Statue of Liberty, the Eiffel Tower, Himeji Castle, Rumeli Hisarı and the Forbidden City](docs/famous_places.jpg)

A map knows where the Statue of Liberty stands, not what she looks like. Some thirty buildings no
tag can describe are drawn in their own shape, from published measures: Dolmabahçe and the
other palaces of the Bosphorus, Mevlâna's green dome, Anıtkabir, Rumeli Hisarı, the library of
Celsus, the Sydney Opera House, the Taj Mahal, Christ the Redeemer, the Hall of Prayer in
Beijing... What the map does describe (Tower Bridge, the Eiffel Tower, the Forbidden City) comes
from the map alone. `--no-known-landmarks` leaves all of them as mapped.

## What it draws

- **Buildings that look like their place.** Ottoman houses with upper storeys over the street,
  külliyes with domes and arcades, mosques with pointed arches and no balconies, gecekondu,
  TOKİ blocks, plazas, workshops with sawtooth roofs. Around Turkey, each country's own houses:
  Greek *polykatoikia*, Lebanese triple arches, Armenian tuff, Soviet panels. Every building tells
  you which style it got and why.
- **Insides you can walk into.** Rooms split by walls with a door into each one, stairs,
  furniture kept clear of doorways. Shops get their trade: a bakery has ovens, a barber has chairs.
  Ministries get a minister's office.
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

| | |
| --- | --- |
| ![İTÜ Stadium, Maslak, İstanbul: a marked pitch, goals and stepped stands](docs/preview_stadium_itu.png) | ![Tulga airfield, Malatya: runway thresholds, centre lines and a taxiway](docs/preview_airfield_malatya.png) |
| *İTÜ Stadium, Maslak, İstanbul* | *Tulga airfield, Malatya* |
| ![Blocks of flats on Kuzey Kuşak Yolu, Malatya: solar water heaters and tanks on the roofs, a pylon carrying a transmission line](docs/preview_roofs_malatya.png) | ![The Fevzipaşa–Kurtalan railway crossing Anayurt Bulvarı, Malatya: crossing signs, overhead line masts and wire](docs/preview_level_crossing_malatya.png) |
| *Kuzey Kuşak Yolu, Malatya, under a transmission line* | *Fevzipaşa–Kurtalan railway at Anayurt Bulvarı, Malatya* |

![Sultanahmet, built by an agent with one call](docs/sultanahmet_mcp.png)

## Commands

```text
fl0wers build --place "<name>" --radius 300      a level from a place name
fl0wers build area.osm -o level.glb -p level.png  from your own map extract, with a preview
fl0wers build ... --unreal out_ue                 an Unreal package with an editor menu
fl0wers build ... --interiors                     buildings you can walk into
fl0wers build ... --gameplay game.json            walk grid, cover, loot and spawn points
fl0wers build ... --styles-report why.json        which style every building got, and why
fl0wers --list-styles                             every building style it can draw
```

Agents get the same through MCP: `build_level`, `render_level`, `list_styles`, `define_style`,
`preview_style`. An agent can describe a style it has never seen, preview it and use it in one
conversation. Every option is in the [full guide](docs/GUIDE.md).

## What it won't do

- **It can't invent what nobody mapped.** Fl0wers is as good as OpenStreetMap is in that place.
  Where the map says too little, a building is drawn plain (no balconies or shop fronts that
  could be wrong), and the report says so. A few common things are guessed on purpose: Turkish
  blocks of flats the map leaves blank, the heaters on their roofs, lane paint and sidewalks on
  streets, crossing and speed limit signs, airfield paint, fuel pumps, what stands in a
  substation yard, switch machines, and houses or warehouses for buildings measured low from
  above. Each guess is counted apart in the report and has a switch
  to turn it off (`--no-guessed-styles`, `--no-lane-markings`,
  `--no-sidewalks`, `--no-guessed-crossing-signs`, `--no-guessed-speed-signs`,
  `--no-guessed-airfield-markings`, `--no-guessed-fuel-stations`,
  `--no-guessed-substations`, `--no-guessed-switch-machines`,
  `--no-closed-gaps`, `--no-guessed-minarets`, `--no-guessed-paving`, `--no-guessed-big-roofs`, `--no-known-leans`, `--no-known-landmarks`, `--no-nearby-storeys`, `--no-nearby-roofs`, `--no-row-roofs`, `--no-guessed-dormers`, `--no-guessed-shop-fronts`, `--no-guessed-tables`, `--no-guessed-stalls`, `--no-guessed-park-trees`, `--no-guessed-mosques`, `--no-guessed-gardens`, `--no-guessed-house-details`).
- **Heights it can't see, it measures from above.** Where the map gives a building no height,
  Google's GEM-15 grid (15 m, satellite surface minus terrain, CC BY 4.0) does: on by default,
  credited in the output, `--height-grid off` to leave it out. With no network, the map's
  heights and the guesses are used.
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

One small binary (about 5 MB), nothing else to install. For street photos, get a free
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
