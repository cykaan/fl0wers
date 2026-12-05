# Fl0wers

**A tiny headless engine that builds game levels from real map data, made for AI agents.**

Fl0wers reads OpenStreetMap data and turns it into game-ready geometry in milliseconds:
buildings at their real footprints and heights, roads, trees at their real positions.
It exports binary glTF (`.glb`) that Unreal, Unity, Godot and Blender can import, and a
preview image so an agent can check its own work. No GPU, no network, no editor.

![Sample neighbourhood](docs/ornek_mahalle.png)

*Synthetic sample neighbourhood (`examples/ornek_mahalle.osm`), rendered by Fl0wers itself.*

| Mosque from parts | Village houses | Han with a courtyard |
| --- | --- | --- |
| ![](docs/yakin_cami.png) | ![](docs/yakin_evler.png) | ![](docs/yakin_han.png) |

Real data, Malatya centre: Mapillary photo (rectified) / rules only / with photo evidence

![](docs/karsilastirma_kuyumcu.jpg)

| Balconies | Shop fronts on the avenue |
| --- | --- |
| ![](docs/cephe_balkon.png) | ![](docs/cephe_bulvar.png) |

## Status

Early (v0.5). This is the first working slice:

- [x] OSM XML (`.osm`) reader
- [x] Local metre projection around the data's centre
- [x] Buildings at their real footprints (any polygon), height from `height`, else `building:levels` x storey height, else a default
- [x] Simple 3D Buildings: `building:part`, `min_height` / `building:min_level` (outlines with parts are drawn by their parts)
- [x] Roof shapes: flat, gabled, hipped, pyramidal, skillion, dome, onion, cone (gambrel, mansard and round map to the nearest shape), with `roof:height`, `roof:levels`, `roof:orientation`, `roof:direction`
- [x] Courtyards from multipolygon relations (inner rings)
- [x] `building:colour` and `roof:colour` (hex or common names)
- [x] Rule-based facades (OSM rarely maps them): windows with sills on every storey, an entrance door with a canopy, shop windows with awnings on the ground floor of shops, railed balconies on apartments; walls touching a neighbour stay blind. Deterministic per building. `--facade-detail low` keeps only panes and balcony slabs; `--no-facades` turns them off.
- [x] Facades from street photos: `--facade-evidence file.json` replaces the rules on walls that were seen in Mapillary panoramas (storey heights, windows per storey, spacing, sizes, shop fronts); storey counts from photos fill in missing `building:levels`. Attribution is written into the `.glb`. See `tools/mapillary-pilot`.
- [x] Real ground: `--terrain area.asc` (height grid in lat/lon, e.g. Copernicus GLO-30 cut with `tools/dem/make_asc.py`). The ground becomes a height mesh, each building stands on the lowest point of its footprint (the downhill side shows a plinth, the uphill side runs into the slope), roads and trees follow the ground. The data credit goes into the `.glb`.
- [x] Photo evidence at true positions: walls whose real plane was measured from several photos (and the photos agree) carry `"anchored": true`; their windows are placed where they were seen instead of being centred. Photo balconies (open or glazed, `"balconies": [{u, z, w, depth, glazed}]`) replace the rule balconies on that wall.
- [x] Roof guessing when OSM has no `roof:shape`: small houses hipped, minarets conical, mosques get a lead dome, the rest flat (`--no-roof-guess` turns it off)
- [x] Road ribbons with widths from `width` or `highway` type
- [x] Trees at `natural=tree` points
- [x] `.glb` export (one node and material per part, Y-up metres)
- [x] CPU preview renderer (`iso` and `top` views)
- [x] Deterministic output: same input, same bytes

Planned next: a short pipe language for agents (`fl0wers-lang`), facade rules that place
modular kit pieces, damage states, gameplay markers (cover, spawn, loot), an MCP server
(`fl0wers-mcp`), `.osm.pbf` input and an Unreal level manifest.

## Numbers (release build, one laptop-class CPU core)

| Measure | Result |
| --- | --- |
| Binary size | ~0.67 MB |
| 1 km2 synthetic grid, 2,304 buildings, no facades: build / with `.glb` | ~20 ms / ~30 ms |
| Same with full facades (1.38 M triangles, 79 MB `.glb`) | ~170 ms / ~0.7 s |
| Same with `--facade-detail low` (456 k triangles, 26 MB `.glb`) | ~67 ms / ~0.23 s |

## Usage

```sh
cargo build --release
./target/release/fl0wers build examples/ornek_mahalle.osm -o mahalle.glb -p mahalle.png
```

```
OK [1.8 ms build, 303.0 ms total] buildings=71 roads=9 (3.44 km) trees=80 tris=4180 size=480x342x42 m
heights: 20 from height tag, 43 from building:levels, 14 default
shapes: 6 parts (1 outlines drawn by their parts), 1 courtyards | roofs: cone=2 dome=5 flat=57 gabled=3 hipped=7 onion=1 pyramidal=1 skillion=1 | 17 from tag, 4 guessed, 1 simplified
facades: 3100 windows, 56 doors, 152 shop windows, 570 balconies, 27 blind party walls
```

With real ground (`--terrain`):

```sh
python tools/dem/make_asc.py Copernicus_DSM_COG_10_N38_00_E038_00_DEM.tif examples/malatya_pilot.osm examples/malatya_pilot_dem.asc
./target/release/fl0wers build examples/malatya_pilot.osm --terrain examples/malatya_pilot_dem.asc -o malatya.glb -p malatya.png
```

```
terrain: ground at the centre 975 m above sea level, 35.6 m relief across the level, 42 buildings on a slope
```

Options: `--view iso|top`, `--size <px>`, `--focus <lat,lon,r>` (close-up preview),
`--default-levels <n>`, `--level-height <m>`, `--tree-height <m>`, `--no-roof-guess`,
`--facade-detail <full|low>`, `--no-facades`, `--facade-evidence <file.json>`, `--terrain <file.asc>`, `--view iso:<bearing>`, `--json`. Run `fl0wers --help` for the full list.

## Layout

- `crates/fl0wers-core`: OSM reader, projection, building shapes and roofs (`roof.rs`), facades (`facade.rs`), GLB writer, preview renderer
- `crates/fl0wers-cli`: the `fl0wers` command

## Data licence note

OpenStreetMap data is © OpenStreetMap contributors and licensed under the ODbL.
Levels you build from OSM data carry that attribution requirement. Copernicus DEM GLO-30 is
free to use with its credit line (written next to the grid by `make_asc.py` and into the `.glb`).
Mapillary photos are CC BY-SA 4.0 (credit the photographers; the evidence file lists them).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for
inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed
as above, without any additional terms or conditions.
