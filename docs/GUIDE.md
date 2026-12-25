# Fl0wers — full guide

The short version is the [README](../README.md). This page has every option, format and engine detail.

**Real places, game-ready, in seconds.** Fl0wers turns OpenStreetMap data into game levels:
buildings at their real footprints and heights with windows, balconies, shop fronts and roofs,
roads, bridges, trees, street furniture and real terrain. It writes `.glb` files that Unreal,
Unity, Godot and Blender open, and ready-made packages for Unreal (with an editor menu),
Godot and Unity. It is a small headless program in Rust, made to be driven by people and by AI
agents alike. No GPU, no editor needed.

![Nine tiles of Ankara streamed as one World Partition level in Unreal Engine 5.7](unreal_open_world_ankara.png)

*Ankara, nine 500 m tiles built by Fl0wers and opened as one World Partition level in Unreal Engine 5.7.*

## Quick start

1. Download `fl0wers` for your system from the [Releases](https://github.com/cykaan/fl0wers/releases) page (or build it:
   `cargo install --git https://github.com/cykaan/fl0wers fl0wers-cli`).
2. Build a place:

   ```sh
   fl0wers build --place "Kızılay, Ankara" --radius 300 --terrain auto -o kizilay.glb -p kizilay.png
   ```

3. Open `kizilay.glb` in any 3D tool, or make an Unreal package instead:
   `fl0wers build --place "Kızılay, Ankara" --radius 300 --terrain auto --unreal kizilay_ue`
   and run its `fl0wers_unreal_import.py` in the Unreal editor (Tools > Execute Python Script),
   or install the Fl0wers editor menu (see [Game engines](#game-engines-unreal-first)).

Useful extras: `--canopy` (real trees from a 1 m canopy map), `--settled auto` (district age as a
style hint), `--ruin abandoned` (aged and post-apocalyptic cities), `--season autumn`,
`--tile i,j` for seamless 500 m tiles. `fl0wers --help` lists everything.

**Street photos (optional).** Fl0wers can place lamps, signs and benches that Mapillary located
from street photos. Get a free token at https://www.mapillary.com/dashboard/developers and put it
in `~/.config/fl0wers/mapillary_token.txt` (Windows: `%APPDATA%\Fl0wers\mapillary_token.txt`)
or the `FL0WERS_MAPILLARY_TOKEN` environment variable. Keep it outside any project you share.

**Contributing.** Fl0wers is built in the open and contributions are welcome: building styles
from your region, engine integrations, fixes, test places. See [CONTRIBUTING.md](../CONTRIBUTING.md).
Licence: MIT OR Apache-2.0; the levels it makes are yours, with their data credits.

## Gallery

![Sample neighbourhood](ornek_mahalle.png)

*Synthetic sample neighbourhood (`examples/ornek_mahalle.osm`), rendered by Fl0wers itself.*

| Mosque from parts | Village houses | Han with a courtyard |
| --- | --- | --- |
| ![](yakin_cami.png) | ![](yakin_evler.png) | ![](yakin_han.png) |

Real data, Malatya centre: Mapillary photo (rectified) / rules only / with photo evidence

![](karsilastirma_kuyumcu.jpg)

| Balconies | Shop fronts on the avenue |
| --- | --- |
| ![](cephe_balkon.png) | ![](cephe_bulvar.png) |

## Use it from an AI agent (MCP)

`fl0wers-mcp` is an MCP server: an agent such as Claude can build a level from any real
place in one call. It downloads the OpenStreetMap data itself (Overpass, or the OSM API as
a fallback), builds the level, writes `.glb` + `.png` and shows the agent the preview.

![Sultanahmet, built by an agent with one build_level call, then render_level close-up](sultanahmet_mcp.png)

Tools:

| Tool | What it does |
| --- | --- |
| `build_level` | `lat`, `lon`, `radius_m` (or `osm_path`), options (storeys, facade detail, photo evidence, styles). `terrain: "auto"` downloads the real ground (Copernicus GLO-30, 30 m) and caches it. Returns the report and the preview image. |
| `render_level` | Looks at a built level again: `view` (`iso`, `top`, `iso:<bearing>`), `focus` on a point, `size`. No rebuild. |
| `list_levels` | Levels built in this session and their files. |
| `list_styles` | The building styles Fl0wers can draw, what each looks like, and the JSON format for a new one. |
| `define_style` | Adds a style for the session from a JSON description (optionally saved as a file). |
| `preview_style` | Draws a style on a small made-up street and returns the picture. |

`build_level` takes `style` (every building in one style) or `style_for` (`{"<way id>": "<style>"}`).
An agent can describe a style it has never seen, check it and use it, all in one conversation:
[`tools/style-examples/safranbolu_house.json`](../tools/style-examples/safranbolu_house.json) was
written that way from a two-sentence description.

![A Safranbolu house style written by an agent, on the preview street](phase4_safranbolu_preview.png)

Claude Desktop (`claude_desktop_config.json`), with the binary from the
[releases page](https://github.com/cykaan/fl0wers/releases) or `cargo build --release`:

```json
{
  "mcpServers": {
    "fl0wers": { "command": "C:\\tools\\fl0wers\\fl0wers-mcp.exe" }
  }
}
```

Then ask, for example: *"Build a 250 m level around Sultanahmet Mosque and show me the courtyard."*
Levels are written to `./fl0wers-out`, or to a subfolder of it named by `out_dir`; a folder outside it is refused, and so is a `define_style` `save_path` that is not a `.json` file inside it. To use another folder, start the server with the `FL0WERS_OUT` environment variable set (in the MCP client's config), not through a tool call. The binary is about 2.8 MB.

## Status

Early (v0.8). This is the first working slice:

- [x] OSM XML (`.osm`) reader
- [x] Local metre projection around the data's centre
- [x] Buildings at their real footprints (any polygon), height from `height`, else `building:levels` x storey height, else a default
- [x] Simple 3D Buildings: `building:part`, `min_height` / `building:min_level` (outlines with parts are drawn by their parts)
- [x] Roof shapes: flat, gabled, hipped, pyramidal, skillion, dome, onion, cone, mansard, sawtooth (gambrel and round map to the nearest shape); right-angled L/T/U outlines get cross roofs, with `roof:height`, `roof:levels`, `roof:orientation`, `roof:direction`
- [x] Courtyards from multipolygon relations (inner rings)
- [x] Shops mapped as points: a building of no other kind with a shop, cafe, restaurant, bank, pharmacy or the like mapped inside it (or on its wall, within 2 m) gets shop fronts on its ground floor, as if the tag were on the building (not in historic quarters); the reason reads "N shops mapped inside"
- [x] Power lines: every `power=tower` is a steel lattice pylon (legs leaning in, X bracing, cross-arms, an earth-wire peak) turned square to its line, and the wires hang between neighbouring towers with a 3% sag; height from `height`, else by `voltage` (40 m from 220 kV, 30 m from 100 kV, 22 m below), three wires per circuit (`circuits`, `cables`)
- [x] Platforms beside tracks, above ground: a raised concrete slab (55 cm for trains, 30 cm for trams, 90 cm for surface metros, a kerb's height otherwise; `height` wins); underground ones (tunnel, layer or level below zero, indoor) are left out. Dug channels (`waterway=canal|ditch|drain`, unless `lining=no|earth|grass`) get concrete sides standing 35 cm above the ground; rivers and streams keep natural banks
- [x] Rooftops of Turkish blocks of flats (guessed, like the town blocks): on a flat-roofed apartment, town block, TOKİ block or shop-and-flats block in Turkey, about one solar water heater per 70 m² of roof (collector facing south, tank above; at most eight), heaters side by side in rows (see the tidy-rows line below), black water tanks behind them (or beside them on a roof one row deep), a TV antenna on most stairwell heads; kept off the roof edge and the stairwell head. `--no-guessed-styles` leaves them off, and so does `--no-facades` (bare massing has no roof things either); the PIAP export leaves them out. Malatya: 22,756 heaters, about 4.5% more file
- [x] Guessed town blocks: in Turkey, a building the map says nothing about (no type, no height, no satellite height), 250-1200 m², with 8 or more buildings within 60 m and outside historic quarters, is drawn `town_block` (a light apartment style: a balcony in every third bay at the front, more at the back, pastel render, no sills) at its default height. A deliberate exception to rule 2: GEM-15 puts 76% of such Malatya buildings at 3 storeys or more. The reason reads "guessed" in `--styles-report`; `--no-guessed-styles` draws them plain. Malatya: 5,292 buildings, about 10% more file
- [x] Cemeteries: their own grass and rows of headstones along the plot's long side (rows 2.6 m apart, a stone every 1.6 m, heights varying a little), none on the paths through them or the roads and sidewalks beside them (roads on the ground: one on a bridge over the plot or in a tunnel under it leaves the stones)
- [x] Playground equipment: swings, slides, seesaws and climbing frames in red, yellow and blue; a piece the map places (`playground=swing|slide|seesaw|climbingframe`, also `basketswing`, `baby_swing`, `climbing_frame`, and the generic `structure` drawn as a climbing frame) stands where it is mapped, and a `leisure=playground` area with none mapped inside gets about one piece per 60 m² (at most six, as many as fit; centres 3 m in from the edge, 5.5 m apart; kinds by seed) — inferred from the area being a playground, as fruit trees are from an orchard. PIAP: frames to celik, seats and slides to pano
- [x] Railway level crossings and buffer stops: what the map gives at a crossing (`crossing:barrier` half or full arms, `crossing:light` red lamps, `crossing:saltire` the St Andrew's cross) on each road approach (one on one-way roads), on the right of traffic and clear of every track; road crossings of a main line with no barriers mapped get the cross sign as a guess (it marks unguarded crossings in Turkey), counted apart and off with `--no-guessed-crossing-signs`; tram, light-rail and path crossings only what is mapped. `railway=buffer_stop`: a concrete block with two red buffers facing the track. None on bridges or underground. PIAP: posts to celik, signs and arms to pano, buffer blocks to beton
- [x] Roadside things the map puts on the road or the line: speed and red-light cameras (`highway=speed_camera`) (on their road, or beside it within 10 m) on a 6 m pole at the kerb, right of the traffic they watch (`direction`, else one-way, else the way's direction), the arm over the road and the camera facing the oncoming cars; tram stop signs (`railway=tram_stop`, on the track or within 6 m of it) on the platform mapped within 15 m, else 2 m right of the tram (its door side), counted apart; underground car park entrances (on their driveway or within 10 m; `parking=underground`, a level below zero, or a way below ground through the node) as a concrete portal with a dark mouth, opening towards the way down when the entrance is its end (centred otherwise), `maxheight` clear. Nothing on bridges or in tunnels. PIAP: poles and cameras to celik, signs to pano, portals to beton
- [x] Airfields: runways and taxiways along their line at `width` (else 45 m and 15 m), aprons and helipads over their outline (a helipad point: a 20 m disc), concrete unless `surface=asphalt`. The standard paint is a guess (approved), counted apart and off with `--no-guessed-airfield-markings`: dashed white runway centre line, white edge lines, threshold stripes at the runway's real ends (not where two runway ways join), a yellow taxiway centre line and a white H sized to each helipad. PIAP: concrete to beton, asphalt to yol; the paint is left out there, like road markings (the game textures its own)
- [x] Rooftop solar water heaters in tidy rows: side by side (2.3 m apart) in one block in the middle of the roof's longest row (of two equal stretches, the one nearer the roof's middle), further rows 3 m behind in the same columns, water tanks at the back (beside them on a roof one row deep), instead of scattered over the roof
- [x] Bad and stray points: a node whose `lat`/`lon` is no place on Earth (`nan`, `inf`, `1e308`, beyond ±90/±180) is dropped, and so are `<bounds>` like that; nodes more than three times as far from the map's middle as 95 in 100 nodes (and over half a degree) are left out with a warning (with `--whole-file` too), so one stray point cannot stretch the level over a continent and stall the build (Malatya's whole file: 375 points of a proposed railway and a region boundary, neither drawn)
- [x] Overhead lines over `electrified=contact_line` track (rail, light rail, tram, narrow gauge): the contact wire 5.5 m above the rails, on railways a messenger wire above it sagging between masts; masts at the usual spacing (map says the wire, not where its masts stand: 50 m on railways, 30 m on trams), 3 m to the clear side of the track (outside a double line), left out where no side is clear or the spot is on a road (a level crossing); an arm out over the track. Not on bridges, in tunnels or under roofs. Malatya: 25 km (counted in metres), 341 masts, .glb +2.6 MB (0.5%). PIAP: masts and wires to celik
- [x] Storeys of guessed town blocks (approved guess): a block drawn town_block with no height in the map or any dataset gets 4 storeys on a 250 m² footprint up to 7 on 1200 m², give or take half a storey shared by its 60 m square (a street's blocks stay alike) and a little of its own, instead of the town-wide 3. Counted apart in the heights line; `--no-guessed-styles` leaves them at the default. Malatya: 5224 blocks, .glb 572.6 → 640.9 MB (+12%, the extra storeys' windows), build 12.6 → 14.7 s
- [x] Speed limit signs (approved guess): where a road with a signed `maxspeed` begins and traffic comes onto it from a road with another limit (or none), a sign 15 m in (half way along a shorter road) on the right of that traffic, a white disc in a red ring with the limit in black seven-bar figures; one-way roads only where traffic enters, and only from roads that bring traffic to that end; limits by law (`maxspeed:type` like `TR:urban`) and mph limits get none, though Turkey's by-law names and mph compare by their km/h. Counted apart, off with `--no-guessed-speed-signs`. Malatya: 203 signs, Kadıköy 10, İzmir Konak 11. PIAP: pole to celik, sign to pano
- [x] `--drop-flat-normals` (off by default): parts whose normals are exactly the flat ones each triangle's winding gives (walls, windows, frames, slabs…) are written without NORMAL, which glTF viewers compute themselves; smooth parts (tree crowns, domes) and parts that do not pass keep theirs. Malatya: 640.9 → 431.5 MB (−33%), 188 of 223 parts, checked equal on all 8.8 M of their triangles
- [x] Faster: all of Malatya (31 678 buildings, grid off) in about 11 s instead of 15.7 s, by a profile (perf): the .glb buffers are sized up front (were grown byte by byte), the shared segment distance no longer calls `hypot` and the field rows compare squared distances, fuel stations skip buildings whose box is far. These left Malatya's .glb byte for byte the same (checked on that build; the distance change can move a value lying exactly on a threshold by its last bit, which did not happen there). Ground cover marks taken cells row by row (a scanline) instead of a test per cell, which also fixes two old mistakes: a wall seen from above (a triangle with no area) took its whole box, not its line, and roofs were not marked, so grass could grow inside buildings (Malatya: 1% of patches before, none now; 38 534 → 41 302 patches on open ground)
- [x] In Turkey's historic quarters a building of unknown type measured 4.5 storeys or more from above, among buildings measured as tall, is guessed a block of flats, not an old house (`--no-guessed-styles` turns it off): over 12 quarters, right about low or tall for 80% of the buildings with mapped storeys instead of 46%; none of the 15 old houses labelled from photos changed (tools/style-eval/quarter_heights.md)
- [x] The coastline is asked for from 2 km farther out than the rest: it is mapped in pieces, and where the piece in Kadıköy ended just past the level's edge the streets behind it were drawn as sea. A loose end far from the level no longer decides anything
- [x] A building of unknown type inside a park (`leisure=park`) is drawn plain, not as a block of flats: the galleries round Anıtkabir's court had balconies and a tiled roof
- [x] Islands in water, clearings in woods and other holes of a mapped area are left out of it (multipolygon inner rings): Venice's Piazza San Marco and all 1,120 islands of its lagoon stood under water
- [x] A level asked for by place is centred on that place, and whole peninsulas and straits are no longer downloaded: at Ortaköy the outline of the Balkans came along (37 MB, 411,000 points), put the level's middle in Greece, drew Greek blocks of flats and broke the sea; now 104 KB and Turkish houses
- [x] GEM-15 heights where the surface and terrain grids start at different corners (lined up by whole cells): Istanbul east of 29° E (the Bosphorus shore, Üsküdar, Kadıköy) had none; Ortaköy 0 -> 63 of 86 buildings. Data that cannot be read is now reported, only a missing network stays quiet
- [x] Building parts follow their outline: a tomb's or monument's columns are bare (Anıtkabir's 53 parts were blocks of flats with balconies), a museum's parts plain, an office's offices; town halls, ministries and museums on a building=yes are public buildings
- [x] Places of worship follow their religion: a church's parts are a church's (Messina's cathedral had 19 mosque parts, San Marco's 44), a synagogue is drawn plain, and an unknown one is guessed a mosque only in Turkey
- [x] The parts' bytes in the .glb are made on both cores, each part straight into its place in the chunk (no copies of the points first): all of Malatya 11.1 → 10.2 s (median of four), peak memory 1.74 → 1.58 GB, same bytes
- [x] The .glb goes straight into its file (CLI, MCP and engine packages: `glb::write_file`), not first into one more buffer as big as the level: all of Malatya peaks at 1.74 GB of memory instead of 2.37 GB, same bytes, same time
- [x] Faster still (Malatya, median of three alternating runs: 13.2 s → 12.1 s total; the .glb byte for byte the same): bridge decks keep a box each, so a building corner far from every bridge does not walk every deck segment (`deck_top` was 6% of the build), and the .glb's binary chunk is taken at its known size at once instead of growing
- [x] Buildings measured low, guessed by size (approved guess; `--no-guessed-styles`): in Turkey, outside historic quarters, where the land use is residential or not mapped (an industrial area's buildings are drawn industrial by its land use, no guess), a building the map gives neither type nor height but the GEM-15 grid measures under 3.5 storeys is drawn `house` under 250 m² and `industrial` (a warehouse or workshop) from 250 m², at confidence 0.5; none under 50 m² (sheds, kiosks). The grid's 3+ storeys yes/no is right 93% of the time on Malatya's mapped buildings; the type is the guess. The build summary lists every guessed style apart. Malatya: plain 9 254 → 1 957 (5 076 houses, 2 221 warehouses or workshops guessed)
- [x] The GEM-15 height grid is on by default (the owner's choice), in the CLI and the MCP server: `--height-grid off` (MCP `height_grid: false`) leaves it out; with no network, or a map with no nodes, the build goes on with the map's heights and the guesses (a note only when `--height-grid` was given). A recipe now always records the setting; an older recipe without it is rebuilt with the grid off, as it was made. CI and the docs build the made-up samples with `--height-grid off`. Malatya: 9 179 apartment blocks from measured heights (was 449), 9 254 plain (was 13 101). Its credit goes into the output's attribution as before
- [x] Small things on the map that were not drawn: picnic tables (`leisure=picnic_table`: a table with a bench along each long side), water taps (`man_made=water_tap`: a tap on a short post), charging points (`man_made=charge_point`, and `amenity=charging_station` where the ready-made `sarj` model is not used: a pillar with a green screen band), ticket validators (`amenity=ticket_validator`: a box on a post). Placed like the other street furniture (moved off buildings, to the kerb)
- [x] Railway switches (`railway=switch` at a plain turnout: three legs, two branches within 35° of each other; on the ground). From the map: tapered blades 6 m long against the inside of each running rail of both branches, and the frog where the branches' centre lines are a gauge apart. Guessed (`--no-guessed-switch-machines`): a point machine beside the switch on the side away from the turning branch, with its rod in to the blades, or a ground lever where the switch is worked by hand (`railway:local_operated=yes`, `railway:switch:electric=no`); none for trams. Slips and three-way switches are counted and left as the tracks draw them. Malatya: 112 of 120 switches, 4 not plain. PIAP: blades and frogs to celik, machines and levers to celik
- [x] Piers (`man_made=pier`, on the ground's layer): a deck on piles instead of a ground cover. An area is the deck's outline, a line a band `width` wide (else 2.5 m); deck 0.3 m thick and level, its top 0.35 m above the lowest ground under it (a step from the shore; a higher bank takes the deck into it, with no pile where the ground reaches the deck); wood for `surface=wood`/`decking`, else concrete; piles round the edge (0.3 m in from an area's, 0.2 m in from a band's), one every 3 m or less, from 1.5 m below the ground. Malatya: 6 park piers; Kadıköy: the ferry pier. PIAP: wooden decks to yol (as wooden bridge decks), concrete ones to beton, the piles keep their own name `pier_wood` (no wood section in the game, as `shelter_wood`)
- [x] Substation yards (`power=substation` areas with no building, not indoors or underground; closed ways or multipolygon relations, whose holes are kept clear of transformers), guessed (`--no-guessed-substations`): a 2.4 m wire fence round the outline (posts every 3 m or less, rails at the foot and top, seven wires; none where the outline has a `barrier` tag or lies mostly on a mapped fence or wall), and, where no `power=transformer` is mapped inside, transformers (plinth, tank, cooling fins, three bushings): one per 250 m² (1 to 6), in a row down the middle of the long side 6 m apart, each with its middle 3 m clear of the fence and of any hole (its plinth at least 1.4 m); a yard under 25 m² gets one, unfenced, where it fits inside. Counted apart. A substation with a building on it stays the building (17 of 18 in the test data)
- [x] Roofs with no walls (`building=roof`, mapped as a way) drawn as canopies on columns, like `man_made=canopy`, not as a closed building (underside at `min_height`, else 0.4 m under `height`, else 4.5 m; `height` is now read as the top for `man_made=canopy` too, as OSM means it, where it used to be the underside). Malatya: 26 fewer buildings, 38 canopies (was 12)
- [x] Fuel stations (`amenity=fuel`, point or area), guessed (`--no-guessed-fuel-stations`): a pump island (two-faced pump) at the foot of each column of the station's mapped canopy (inside its area, holding its point, or within 30 m of it, 30 to 2500 m² and not given another use: a bus stop's, a car park's); with none, a 16 x 9 m canopy with a coloured band, long side along the nearest road within 40 m, 3 m clear of the road and clear of every building (in the forecourt between the road and the point, which often marks the shop, else further back; down to two thirds size), an island under each column. Counted apart; a station with no room, or a point with no road within 40 m, is left out and counted. Malatya: 33 stations, 17 under their mapped canopy, 10 with a guessed one, 6 left out, 137 pumps
- [x] Godot navigation without edge merge errors: after baking, the package script welds corners that fall in one cell of the navigation map's merge grid (the baker can leave two a few centimetres apart) and drops the polygons that fold to nothing; `tools/godot-check/run_check.gd` fails on edges the map cannot merge, and CI runs it on Odunpazarı too (2 corners welded, 4 polygons dropped there, error gone)
- [x] Engine packages give no collision to parts nobody stands on or walks into: paint and patches lying on a walkable surface (lane, zebra, parking and pitch lines, airfield paint, field rows, grass patches), overhead and power wires, tree crowns (trunks keep theirs). The manifest lists them by part name (`no_collision`, without the `__<cell>` of a split level); the Unreal script switches their collision off, the Godot script gives them no shape, the Unity importer no MeshCollider (Unity not tried in its editor)
- [x] Farmed land: orchards, vineyards and fields get their own ground and rows along the plot's long side (tree rows 5.5 m apart, vine rows 2.5 m, furrows 3 m), stopping short of any road or path crossing the plot; a small orchard (up to 600 trees) gets its fruit trees on the rows, every 4.5 m; building sites and brownfield are bare earth
- [x] The sea, from the map's coastline (`natural=coastline`, land on its left): every point is put on one side by the nearest stretch of coast, and the shore is cut smoothly along it (not in grid steps); grass patches keep off it, and the game export takes it as water
- [x] A file cut for an area (with `<bounds>`, as Overpass and the OSM website export it) keeps to that area, a little wider, like a downloaded one: ferry routes, tram lines and long streets no longer stretch the level for kilometres; `--whole-file` keeps everything
- [x] Round joints where a road bends (more than 5 degrees) or meets another, so ribbons close up with no notches (8 sides, 12 on roads wider than 9 m; about 2% on a whole city)
- [x] Road surfaces: the map's `surface` first (asphalt, concrete, paving stones, sett and cobblestone, gravel, dirt, wood, steel deck), else by road type: footways, pedestrian streets and steps paved with stone slabs, paths, tracks and bridleways bare earth, the rest asphalt; each surface is its own part
- [x] Sidewalks: raised concrete strips (15 cm kerb, 2-3 m by road class or `sidewalk:width`) on the sides the map gives (`sidewalk=*`, `sidewalk:left|right|both=*`; `separate` and `no` draw none), and, where the map says nothing, on street sides lined with buildings with no mapped footway along them (a deliberate exception to rule 2: the build summary splits mapped from guessed, `--no-sidewalks` turns them off); they stop short of junctions, and bend cleanly (a ring piece on the outside of a bend, a mitre on the inside)
- [x] Lane markings: dashed centre lines and lane dividers, a double centre line on roads of four lanes or more, edge lines on motorways, trunk and primary roads; on main roads by default even when the map gives no lanes (a deliberate exception to rule 2: most maps leave lanes out; the build summary splits the paint into mapped and by-class, and `--no-lane-markings` turns it all off), on other roads only with a mapped `lanes` or `lane_markings=yes` (`lane_markings=no` turns them off); traffic keeps right; lines stop short of junctions and painted crossings
- [x] Ground cover on the open ground: patches of grass, dry grass and bare rock between everything mapped, placed by the ground's shape when terrain is given (steep ground rock, hollows grass, ridges dry grass or bare, rock where also steep) and by noise alone otherwise; off with `--no-ground-cover`, and left out of PIAP exports (too heavy for the game's city mesh)
- [x] Painted bays on surface car parks (`amenity=parking`, `parking=surface` or untagged): along the aisles the map draws through the car park, else in rows along its long side; never on its roads or buildings
- [x] Barriers on lines: boom barriers (`barrier=lift_gate`) with a red arm across the road, gates (`gate`, `swing_gate`) as two posts with the leaf standing open and an opening cut in the fence or wall, turnstiles and concrete blocks; street garbage containers (`amenity=waste_disposal`)
- [x] Zebra crossings painted on roads for vehicles at `highway=crossing` nodes the map marks (`crossing=zebra|marked|uncontrolled|traffic_signals` or `crossing:markings`); unmarked ones and footways are left bare
- [x] Outdoor swimming pools (`leisure=swimming_pool`, not `indoor` or `covered`) with a raised concrete rim round the water
- [x] Canopies (`man_made=canopy`: petrol stations, bus platforms) as a roof slab at `height` (else 4.5 m) on a row of columns; silos and storage tanks (`man_made=silo|storage_tank`, nodes or outlines) as cylinders with a low cone, sized by `diameter` / the outline and `height`
- [x] Open shelters (`amenity=shelter` with `shelter_type` picnic_shelter, gazebo, sun_shelter, public_transport or pavilion; `building=gazebo|pavilion`) are a roof on posts, also when the map calls them a building (they were drawn as a closed house with a door and windows): a gabled wooden roof 2.8 m up (`height` if mapped) over a near-rectangular one, else a flat roof on its outline, a post at each corner and every 4 m along the sides. Lean-tos and huts keep their walls, and so (for now) does a shelter mapped as a multipolygon relation. Malatya: 95. PIAP: `shelter_wood`, like `canopy_metal`, keeps its own name (no wood section in the game)
- [x] Grandstands (`building=grandstand`, or a stand mapped `building=stadium` beside the pitch rather than round it, like İTÜ Stadium's east and west stands) beside a mapped pitch are drawn as stepped seating rising away from it, under a canopy with a back wall when `covered=yes` or a roof shape is mapped; without a pitch in the map they stay a plain box
- [x] Football pitches (`leisure=pitch` + `sport=soccer`, of football proportions) get their lines (touch and goal lines, halfway line, centre circle, penalty and goal areas, spots and arcs, scaled down on small pitches) and goals; athletics tracks are red tartan under the pitch. Basketball courts (lines, three-point arcs, keys, hoops) and tennis courts (doubles and singles lines, service boxes, net) are marked too, and a pitch takes its colour from `surface`: clay (red-brown), asphalt / concrete / paved / paving_stones (grey), acrylic / hard (blue), tartan (red), sand; else grass green
- [x] `building:colour` and `roof:colour` (hex or common names); where they are missing, `building:material` and `roof:material` set the colour when they name a material with a usual one (brick, stone, concrete, glass, wood; roof tiles, slate, copper, ...)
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

- [x] Places of worship (also when drawn by `building:part`s inside a mosque outline): pointed-arch windows and a portal, no balconies or shop fronts
- [x] Building styles as data: each building gets a style (`apartment`, `house`, `shop_apartment`, `generic`, `mosque`, `plain`) with a confidence and a reason; when the map says too little it is drawn `plain` (no balconies or shop fronts that could be wrong). Styles are JSON packs (`crates/fl0wers-core/styles/`); add your own with `--style-pack`, see every decision with `--styles-report`. Windows can be rectangular, round-arched or pointed-arched.
- [x] Turkish historic fabric: `ottoman_house` (upper storeys projecting over the street, rows of tall narrow windows, small ground-floor windows, hipped tile roof with wide eaves, painted walls) and `kulliye` (cut stone, round-arched windows, portal, rows of small domes on the roof, an arcade round the courtyard). Chosen from timber material, historic tags, Ottoman monument names (medrese, hamam, türbe, han…) and, in Turkey, from being in a historic quarter (landmarks within 200 m). Measured on a hand-labelled set: `tools/style-eval`.
- [x] Modern Turkey: workshop halls (roller doors, sawtooth roofs), stores and malls, offices (ribbon windows), public buildings, gecekondu, TOKİ tower blocks. Buildings without a type take a style from the land-use area they stand in and the size of their neighbours. Measured with a hold-out test: `tools/style-eval`.
- [x] Around Turkey: outside it, everyday houses and blocks of flats take the country's own style — Levant/Iraq concrete blocks and flat-roofed courtyard houses (Syria, Iraq, Jordan, Arabia, Egypt), the Lebanese triple-arch house, Greek and Cypriot *polykatoikia* and whitewashed houses, Iranian brick, Armenian tuff, Caucasian houses with timber balconies, and Soviet panel blocks (Caucasus, Bulgaria). The country comes from rough Natural Earth outlines (public domain) built into Fl0wers.
- [x] World styles (chosen from tags such as `building:architecture`, or set by an agent): church (also picked for Christian places of worship), European city block, Soviet panel block, Mediterranean house, timber-frame house. Styles may set their own storey height and assumed storeys.
- [x] MCP server (`fl0wers-mcp`): agents build levels from real places, download included, and can define, preview and apply their own building styles

- [x] Gameplay layer (`--gameplay file.json`, MCP `gameplay: true`): a walkability grid (2 m cells: building, open ground, road, too steep; plus heights on real terrain), cover points every 4 m along walls (corners marked), loot points at doors by kind of building (shop, home, workshop, office, public, landmark), and spawn points spread over the open ground. `--gameplay-markers` shows them as coloured posts.

![Gameplay markers in Malatya: yellow cover, blue loot at a door, green spawn](gameplay_malatya.png)

- [x] Enterable buildings (`--interiors`, MCP `interiors: true`): doors stand open (the hole goes through the wall; shop fronts keep one bay open), and four-sided and L-shaped buildings get an inner wall lining, floor, ceiling and rooms split by partition walls, each with a doorway so every room can be reached. The layout follows what the building is: ministries and public offices (from `building=government/public/civic`, `office=government`, `government=*`, or names such as "...Bakanlığı", "...Müdürlüğü", "Ministry"), office blocks, schools, hospitals and hotels get a double-loaded corridor plan - a corridor down the middle, rooms on both sides with their doors on it, the entrance room (lobby with a security desk, reception, school hall) opening wide onto it, a stair room behind the lobby, a meeting room and toilets on every floor; a ministry's ground floor also holds a waiting room and an archive and its top floor the minister's office with a secretariat; hotel floors are guest rooms, hospital floors wards with a nurse station, school floors classrooms. Homes and shops keep the plans below. L-shaped buildings are laid out the way such plans usually are: the corner is the hub (entrance hall, and the stairs on blocks of several storeys; a large corner keeps a hall strip and gives the rest to rooms), the longer wing holds the day rooms (living room, kitchen; the shop floor on a shop) and the shorter wing the bedrooms and bathroom, each wing opening onto the hub. Four-sided buildings of two or more storeys that are deep enough get a stair hall behind the entrance (a straight flight per storey, a landing at the back, holes in the floors) and every floor fitted out, up to eight. Shops are fitted out for their trade: bakery (counter with display glass, ovens), grocery (shelf rows, till), café and restaurant (tables and chairs, counter), butcher (counter, cold room), pharmacy, clothes (rails, fitting room), hardware (tall racks), barber (mirror wall, chairs, waiting bench), phone/electronics (display tables), bank/office (service counter, desks). The trade comes from the map (`shop=*`, `amenity=*`, also shops mapped as points inside the building), else from a street photo (`--shop-file`, made by `tools/style-eval/photo_shops.py`), else Fl0wers picks one. Other rooms are furnished too, kept clear of every doorway: living room (sofa, TV unit, shelf, armchair, coffee table), kitchen (counter, fridge, table), bedroom (bed, wardrobe, desk), bathroom, storage racks, office desks, meeting table, classroom desks, ward beds, workbenches. Rooms are named by building kind (living room, kitchen, bedroom, bathroom; shop floor, storage; workshop; open office; hall, classroom). With `--gameplay`, rooms go into the gameplay file and each room gets a loot point. `--cutaway <m>` cuts the preview at a height to look inside. Each fitted building's insides are their own nodes in the `.glb` (`interior_<way id>_walls`, `_furniture`, `_floors`, `_ceilings`), so a game can stream them in and out by distance; `--interiors-near lat,lon,r` (MCP `interiors_near`) fits out only the buildings around a point - in Levent (1 km², 841 buildings) the level drops from 1.16 M to 0.43 M triangles with a 150 m radius.
- [x] Gaps under building parts closed (a guess, counted; `--no-closed-gaps` leaves them): a part whose `min_height` leaves it in the air over the building below it, like the main dome of Istanbul's Blue Mosque (from 52 m, over roofs of 30 to 39 m), gets a body under it in the colour of that building's walls; round flat towers half under such a dome's edge are built as the half domes that carry it. Left open: what is over a street or a yard, what stands on columns over a plinth, bridges held by towers at their sides, gaps of more than 15 m, and places where a height below is not mapped in metres
- [x] Buildings of which only a few parts are mapped (12 or fewer, covering less than half) are drawn whole, with the parts on them; before, such a building was missing but for its parts (50 of them round Venice's Piazza San Marco, and the Süleymaniye Mosque in Istanbul). Not where its height is that of its tallest part and it is a place of worship or taller than 30 m: how high the body is, the map does not say then. Round parts of a mosque with no `roof:shape` are domes (counted with the guessed roofs), and a dome part up on a building is all dome, down to its edge
- [x] Towers mapped as points (`towers.rs`): minarets, bell towers, towers of a town wall, chimneys and lighthouses, each in its own shape. Before, those beside a building were left out and the others were steel masts; many of Türkiye's mosques have their minarets as points (Edirne's Selimiye, Bursa's Ulu Cami). Minarets mapped as outlines get a foot, balconies and a lead cone too, unless those are parts of their own. Without a height in the map, a minaret is as high as usual for the size of its mosque (20 m in a neighbourhood, up to 70 m), a bell tower 1.6 times the walls it stands in; the others have a usual height
- [x] Mosques with a courtyard in the outline and no mapped dome get their dome over the hall beside it (counted with the guessed roofs; `--no-roof-guess`). The domes on a mosque are taken out of the height measured from above, which had made its walls too high, and a dome of unknown height stands on the roof below it.
- [x] Amphitheatres (`amphitheatre` style): tiers of open arches outside, seating stepping down to the arena inside, as wide as mapped or else two thirds of the shorter radius (the Colosseum). A solid block mapped over one is left out (the Arena of Verona). Mosques and churches get more rows of windows as their walls get taller; before, everything over the second row was blank
- [x] Open-air theatres (`theatres.rs`), ancient and new, mapped as buildings or as plain outlines (most of Türkiye's two hundred or so, which were not drawn at all): seating that steps up from the outline's straight side, the stage. With terrain they are dug into their hillside and rise with it (Taormina, Termessos). Without a `height`, a row rises 0.42 of its depth. Stage buildings are not drawn unless mapped
- [x] Palaces (`palace` style): few, very high storeys with tall round-arched windows, in place of rows of flats. For `building=palace`, `historic=palace`, `castle_type=palace`, a building named a palace that is also a museum or a sight, and buildings of no stated type in a palace's grounds (Topkapı's forty or so)
- [x] Slim round parts of a mosque that say nothing of their height or kind are taken for minarets (a guess, counted; `--no-guessed-minarets`): two to six of them, 1 to 4.5 m in radius (Ankara's Kocatepe)
- [x] Water has depth (`water.rs`): lakes, rivers and the sea are darker from 6 m and again from 20 m off the nearest bank, with a strip of bare shore round them. The map gives no depths; the colour follows the distance alone. On terrain the ground is let down under the water, so a lake's bed no longer comes up through it
- [x] Water below the street (`banks.rs`): on a level without terrain and up to about 2.4 km across, lakes, rivers, canals and the sea lie 0.9 m down, cut out of the ground along the bank, with stone quays where streets or buildings come within 7 m and earth banks elsewhere. The depth is the same everywhere; the map does not give it. Piles, bridge piers and walls in the water reach its bed. Streams under 3 m wide and the pools of fountains stay at street level. `--flat-water` keeps all water at street level
- [x] Landforms from the map (`landforms.rs`): cliffs (high on their left, as OpenStreetMap has it), bare rock and scree with stones, marshes with reeds, mud flats, breakwaters and groynes as mounds of stone, weirs and dams. The stones and reeds are scattered; where they grow or lie is the map's
- [x] Taking tree tops out of the terrain heights lowers the ground by no more than what stands there (20 m in a wood, a building's height and 10 m under it). Before, a wood over a whole mountain levelled it with its valley: up to 107 m at Uzungöl
- [x] Ground cover in large patches with smooth edges in place of round spots, following slopes and hollows where there is terrain. Woods get trees over all their ground: before, a large one stopped at 600, all on its southern side
- [x] buildings that are all roof (pyramids, spires, tents: `roof:height` as high as the building) have no walls under it; lean-to `building:part=roof` parts are open below (the arches of the Eiffel Tower); thin masts on towers; undersides of parts in the air; pure white toned down; no empty parts in the .glb
- [x] high-rises that are sights (Empire State Building, Burj Khalifa) and buildings with glass walls in the map get ribbon windows; a wall behind a lower part of its building, or behind a neighbour 30 m lower, has windows from where that ends (tower shafts over their foot, the drums of mosque domes)
- [x] lattice towers (`tower:construction=lattice`) drawn by their parts are steel trusses, with a back to their legs: the Eiffel Tower; a hut at the foot of a tower no longer takes the tower's height from the height grid, and a booth under 40 m² with no storeys in the map has one
- [x] suspension and cable-stayed bridges (`bridge:structure`) with towers in the map get their cables, a girder as wide as the cables stand apart and no pillars under the hung span; bridge towers given only as `bridge:support` are drawn (the Bosphorus, Fatih and Golden Gate bridges, the Haliç metro bridge)
- [x] rivers and harbours of which only some shores lie in the map area are closed at its edge (the Thames at Tower Bridge, Sydney)
- [x] landmarks by what the map says of them: `stone_tower` style for old towers (Galata), arches all round the Colosseum's walls, no windows where the map says so (Arc de Triomphe), pieces that begin in the air stay (Tokyo Tower's mast), `colour` on the whole building (Sydney's white shells), no grid heights at the edge of a cliff (the Acropolis)
- [x] ground: what lies on a square is drawn on it (Pisa's lawns), squares take the material of their `surface`, lawns on them an edging, `barrier=chain` hangs from posts, footways of asphalt are paler than roads; stone bands across paved squares and hard ground between close town buildings are guesses, counted (`--no-guessed-paving`)
- [x] sidewalks turn the corners of junctions and stop where two roads fork at a narrow angle; a concrete gutter along their kerbs
- [x] ventilation units and skylights on the large flat roofs of malls, stores, works and warehouses (a guess, counted; `--no-guessed-big-roofs`)
- [x] a church whose parts cover less than half of it is drawn with its body, however many they are, and parts that say no colour take the building's (the Sagrada Família); the printed building count includes those drawn by their parts (in the JSON summary these stay apart, as `outlines_hidden_by_parts`)
- [x] building parts thinner than a square metre (columns, capitals, piers, also many in one multipolygon) are drawn as shafts between their heights instead of dropped: the 267 of Pisa's tower
- [x] towers known to lean do so (Pisa: 3.97 degrees to the south; by `wikidata`, counted; `--no-known-leans`)
- [x] famous buildings whose form no tag can tell are drawn in their own shape, by `wikidata` (landmarks.rs): the sail of the Burj Al Arab, the gilded storey and dome of the Golden Temple, the mosque, minaret and gates of the İshak Paşa palace, the shells of the Sydney Opera House cut from balls of 75.2 m, the arches and the bulb of the Taj Mahal, the gallery and cone of the Galata Tower, titanium and limestone for the Guggenheim in Bilbao (counted apart; `--no-known-landmarks`)
- [x] a line with a `width` is a road only where it is a `highway` (the Yamuna beside the Taj Mahal was paved over); CSS colour names (`lightyellow`, `sandybrown`, ...); `building=basilica` is a church; the slopes of a domed mosque are lead
- [x] great Turkish mosques mapped as an outline with a court are laid out on the Ottoman plan (arcade with small domes, stepped hall, half domes, weight turrets) round the map's own court, dome and minarets: Selimiye, Süleymaniye, Fatih, Beyazıt, Şehzade, Yeni Cami, Çamlıca (a guess, counted; `--no-guessed-mosques`)
- [x] a great mosque laid out so and mapped with no minaret at all gets a pair at the hall's corners by the court (Fatih, Şehzade, Yeni Cami, Yavuz Selim; a guess, counted; `--no-guessed-minarets`)
- [x] a map from the fallback server is completed: the missing sides of buildings and waters that reach past the area are asked for, so they are no longer lost (the palace of Versailles)
- [x] great mosques of the first Ottoman century with no court (Bursa's Ulu Cami, Edirne's Eski Cami) have equal domes in rows instead of one over all (a guess by name or date, west of 33 degrees, counted; `--no-guessed-mosques`); no guessed dome in Turkey is wider than 32 m
- [x] hipped roofs on footprints of any shape, courtyards included (skeleton.rs, a straight skeleton); before, only four-sided and right-angled houses had them
- [x] small detached houses get their plots: lawn round them, a driveway to the street, a hedge or board fence half way to the neighbour, a small tree or two, bushes by the walls (a guess, counted apart, only in the lands of front lawns and only where such houses make up most of what is built; `--no-guessed-gardens`)
- [x] a house with no height in the map or any dataset gets one or two storeys, as is usual in its country (from the storeys mapped in a sample of suburbs), not the three of the default for all buildings; houses in a row keep one height, and a small loose building of no type in a suburb counts as a house (a guess, counted apart; `--no-guessed-styles`)
- [x] where three or more buildings within 100 m have storeys in the map, heights measured by the grid and the default height are fitted to them (checked on 14 old quarters, each building left out in turn: off by 1.08 storeys instead of 1.73 with the grid, 0.92 instead of 1.53 without; with half of the mapped storeys hidden from the builder, 1.44 instead of 1.88; `--no-nearby-storeys`)
- [x] where three or more buildings within 100 m have a roof shape in the map, a guessed roof is taken from them, not from the country or the draw of the style (with half of the mapped roofs hidden from the builder in 10 towns, pitched or flat is right for 88 of 100 instead of 58; `--no-nearby-roofs`)
- [x] the gabled roof of a house joined to its neighbours has its ridge along the street, and the roof of a corner house or one with wings runs up to the neighbours at their ends, unless the map gives its direction (of the 100 roofs with both sides joined and a direction in the map, 84 are so, 23 run along the longer side; `--no-row-roofs`)
- [x] dormers on the pitched roofs of town buildings of three storeys and more, guessed, as common as in the country (none where the map says `roof:levels=0`; `--no-guessed-dormers`)
- [x] shops, cafes and banks mapped as points get a front of their own in the street wall nearest to them, with a door, a sign as long as their name and, for some trades, an awning (place, trade and name from the map, looks guessed; not those on other floors or empty; `--no-guessed-shop-fronts`)
- [x] rows of tables with umbrellas before cafes and restaurants that have `outdoor_seating=*`, and on `leisure=outdoor_seating` areas, off the carriageway and clear of what the map has there (how many is a guess unless the map counts the seats; `--no-guessed-tables`)
- [x] stalls on open-air markets (`amenity=marketplace` that is no building), guessed: rows facing each other over an aisle, off the roads and paths through the market, at most 160 on one (`--no-guessed-stalls`)
- [x] bus stops as the map describes them (shelter, bench, bin, the name along the roof), facing the road beside them, once where the map has the stop and its platform or shelter apart; taxi stands face the road, and subway entrances lead down the way their stairs do
- [x] flower beds (`landuse=flowerbed`) in bloom, three colours to a bed, shrubberies and scrub (`natural=shrubbery`, `scrub`, `heath`) with bushes, off the paths and houses (they were plain grass, or not drawn at all)
- [x] trees in parks the map has few or none of (144 of the 182 parks over 2,000 m² looked at), guessed: about one on 160 m² of lawn, in groves with open grass between, off paths, water and beds; parks with enough mapped trees are left alone, and none with `--canopy` (`--no-guessed-park-trees`)
- [x] wild grass on the open ground of levels with water too (the bed under lowered water was taken for something that covers all of it)
- [x] Dolmabahçe and Çırağan palaces in their own shape: storeys, parapets, pediments, stairs and the high Ceremonial Hall on the outlines of the map (`--no-known-landmarks`)
- [x] Beylerbeyi palace and its sea kiosks, the clock tower of Dolmabahçe and its two great gates, which one can walk through (`--no-known-landmarks`)
- [x] the Ortaköy mosque, the brick shell of the Esma Sultan mansion with its glass hall, the Küçüksu pavilion and the Mihrişah Sultan fountain in their own shape (`--no-known-landmarks`); a `building=pavilion` with storeys, or a museum, is a house and no open shelter
- [x] fortresses and towers of defence are bare stone, flat, with battlements (`castle_type=fortress`, `tower:type=defensive`...; a `roof:shape` on the map stands); a yard mapped the wrong way round its building is turned; Rumeli Hisarı with its three great towers and the small ones read off the outline, going with the ground (`--no-known-landmarks`)
- [x] arches of triumph with their ways through (`building=triumphal_arch`, one or three); a fountain house in a yard is one low storey under lead; beams, ribs and bridge legs in the air have no windows, thin gilt crosses keep their poles and get no wall under them; a river whose shores leave the map is found again with bridge piers in it (the Thames at Westminster)
- [x] the Statue of Liberty, Christ the Redeemer, the hall of honour of Anıtkabir and Hadrian's gate in Antalya in their own shape, Japanese keeps (`castle_type=shiro`) with a stone foot, white walls and one roof over the other, towers and storehouses round them white under tiles; town gates (`historic=city_gate`) with their way through and battlements (`--no-known-landmarks`)
- [x] the green dome of Mevlâna in Konya, the library of Celsus at Ephesus, Atakule, the Hall of Prayer in Beijing and Wat Arun in their own shape, the Red Tower of Alanya; the prangs and stupas of south-east Asia, and balls (`building:shape=sphere`, the Berlin television tower)
- [x] domes mapped with their height alone stand on the body of their mosque (Sheikh Zayed); wide rivers whose shores are only in part in the file are told from the land by their middle line (the Thames under Tower Bridge); open ground in the deserts of Egypt and Arabia is sand; flat roofs in the south-east of Turkey
- [x] low houses under corrugated iron in Africa south of the Sahara, terraces in India and on the south coast of China; a dam mapped as an area is dry ground above its water; shops and rooms mapped on a floor of a station are one storey high
- [x] a church of which the map has only an outline and a height gets a body as high as its size allows, and a tower or five domes that reach the height (`--no-guessed-styles`); the white houses of the Cyclades; in a town of canals each water is told by its own line
- [x] numbers that cannot be true (`layer=99999`, `width=1e9`, `direction=nan`) are left out when the map is read: they made the build run out of memory or stop
- [x] ruins (`building=ruins`) as low walls without a roof; standing stones and boulders with an outline (`natural=stone`) stand up; monuments have no windows; the pyramids are the colour of their stone; a tower of which the map has only the top as parts gets its body
- [x] every kind of street object keeps its own colour (stop signs, hydrants, post boxes and posters took that of whatever was drawn first, often the black of traffic lights)
- [x] houses get a chimney, as often as is usual in their country, and in the lands of front lawns a garage door where the driveway meets the wall; buildings mapped as garages get their doors on the side of the road (guesses, counted apart; `--no-guessed-house-details`)
- [x] on a coast the level, and its sea, reach the edge of the area asked for, not only the last thing drawn
- [x] outlines that satellite footprint data (Microsoft) gives for bridges over water are left out
- [x] `--canopy` reads the canopy height map in bands and finds its trees in windows: up to about 35 x 35 km
- [x] `--low-bridges` lays bridge decks at street level, for games that walk on one level
- [x] PIAP export: the walking grid is open on roads and decks over water; castles, town walls, towers, silos and tanks are no building records; roof and prop sections of one colour are one section
- [x] which houses are pitched, and under what (tile, slate, zinc, shingle), goes by where they stand (roofland.rs; part of the roof guess): Tuscany, California, London, Paris; terraces from the Sahara to the Gulf
- [x] every road surface and the paint on it has a height of its own (unpaved, gravel, footway, wood, concrete, metal, paving, sett, asphalt, gutters, lane markings, crossings; `surface_height` in build.rs), so nothing flickers where they meet at a junction

![Rooms of a shop and flats, preview cut at 2.6 m](interiors_cutaway.png)

![Shops fitted by trade: bakery, café, barber, butcher, phone shop, clothes](shops.png)

![A furnished first floor: living room and bedroom, cut at 5.6 m](interiors_furnished.png)

![L-shaped blocks in Ankara: hall and stairs in the corner, day rooms and bedrooms in the wings](interiors_l_shaped.png)

![A ministry annex in Ankara (TBMM Genel Sekreterlik): lobby with security desk and benches, offices with desks off the corridor, stairs; top floor with the minister's office](interiors_ministry.png)

Planned next: a short pipe language
for agents (`fl0wers-lang`), facade rules that place modular kit pieces, damage states,
`.osm.pbf` input and an Unreal level manifest.

## Style language (Turkish or English)

Building looks live in style files (`crates/fl0wers-core/styles/*.json`; add your own with
`--style-pack`, agents with `define_style`), no code needed. Besides bay rhythm, window shape,
ground floor, balconies, jetty (cumba), roof and colours, a style can lay out storeys bay by
bay (`"katlar": [{"katlar": "0", "cephe": "on", "dizilim": "pencere kapı pencere"}]`), give the
street front, the back and the sides their own rules (`"cepheler": {"arka": {...}}`), draw
values per building by weight (`"kirma:3 | besik:1"`, `"#e8dcc4:3"`) and read them from the
map (`"etiket(roof:shape) | duz"`). Keys and words can be Turkish or English. The street front
is found by looking out from each wall across open ground for a street within 30 m. The
apartment, Ottoman house and mosque styles are written this way as examples
(`fl0wers build --list-styles`; the full format: `define_style` help / `style::FORMAT_HELP`).

## Trees

Trees come in species: broadleaf (plane, linden, oak, maple...), pine and other conifers in
tiers, stone pine (fıstık çamı) with its umbrella crown, poplar, cypress, birch, olive and
fruit trees, weeping willow, palm. The map's species, genus, taxon or leaf_type tags decide
when they are there (Latin, English or Turkish names); otherwise a mix fitting the climate is
chosen per tree, the same every build (no palms in Ankara; olives, cypresses and palms on the
southern coasts). Heights and crowns vary tree by tree. `--season autumn` colours the leaves,
`--season winter` leaves broadleaf trees bare; abandoned and post-apocalyptic places have
dead trees. Each species is its own node (`trees_<species>`, `tree_trunks...`). See
docs/trees_species_summer.png, docs/trees_autumn.png, docs/trees_winter.png.

With real terrain, the climate cools 0.65 °C per 100 m: low coasts keep olives, cypresses and
palms; mountain slopes turn to conifer forest, and near the tree line to spruce, fir and birch.

`--canopy` (MCP `canopy`) adds the trees OpenStreetMap lacks, from Meta and WRI's 1 m
canopy height map (CC BY 4.0): crowns are found from the distance to the canopy's edge (no AI
model), off buildings, never on top of a map tree, and every tree gets its measured height.
Only the rows needed are read from the 78 km source tiles (cached). Kızılay, 400 m radius:
782 trees added to the 226 on the map, 36 map trees got their real height; about 10 s.

## Aged, abandoned, post-apocalyptic

`--ruin aged|abandoned|apocalyptic` (agents: `"ruin"`; the Unreal menu: "Şehrin hâli") turns
the real place into an older or ruined one, from the map and a seed (`--ruin-seed`), scaled by
`--ruin-level 0..1`: dirt and faded colours, broken windows, ivy climbing walls, collapsed
upper storeys with rubble heaps, cracked roads with potholes and weeds, abandoned and rusting
cars and dolmuş minibuses (some across the lanes, some on flat tyres), burnt wrecks, litter,
barricades across streets, bushes over parks. Wrecks, rubble and barricades become cover
points in the gameplay layer. See docs/ruin_apocalyptic_kizilay.png and
docs/ruin_ivy_broken_windows.png.

## Big and odd-shaped buildings inside

Buildings too big (over 3000 m²) or too odd in shape for the room-and-hall plans get a ring
plan, the way malls, ministries and office blocks are laid out: rooms in a band round the
outside walls, a corridor ring inside them with a door into every room, and a core in the
middle with the stairs (in a mall: an atrium). Curved or notched outlines are straightened for
the plan while the partitions still run out to the real walls. Rooms follow the building's
program: shops of mixed trades in a mall (shop=mall, or a retail building named AVM, çarşı,
pasaj), offices with a director's office, ministries with a minister's office, classrooms,
wards, guest rooms; toilets and a meeting room on every floor. See docs/interiors_mall_ring.png
(Kızılay AVM, cut open at head height).

## Everything else on the map

Besides buildings, roads and trees, Fl0wers draws what the map shows around them: bridges and
viaducts (deck, railings, pillars; roads ramp up to them), footbridges with stairs, tunnels left
out, railways and tram lines, walls, fences and hedges, kiosks (büfe), bus shelters and stops,
benches, street lamps, traffic lights and signs, fountains, monuments, bins, post boxes, booths,
advertising columns and billboards, hydrants, bollards, flagpoles, masts, poles, street cabinets,
playgrounds, and ground covers: parks and grass, woods (with trees), water and rivers, squares
and pavements, parking areas, pitches, sand; tree rows. Each kind is its own node in the GLB
(`bridges`, `stairs`, `kiosks`, `street_furniture`, `ground_green`...), so a game can swap in
its own models. Underground buildings (metro halls) are not drawn on the surface; buildings standing
on a bridge deck (a metrobus station on a viaduct) are put up on the deck.

Where the map is silent, Fl0wers adds street objects it can be sure of: lamps, benches, bins,
hydrants, traffic lights, signs, poles, cabinets, post boxes and bollards that Mapillary has
located from many street photos (set `FL0WERS_MAPILLARY_TOKEN` or `FL0WERS_MAPILLARY_TOKEN_FILE`
to a free Mapillary token, or put it in `%APPDATA%\Fl0wers\mapillary_token.txt` / `~/.config/fl0wers/mapillary_token.txt`, outside any game project), skipping any already mapped close by; and lamps along streets the
map marks as lit (`lit=yes`). The report counts them separately ("seen in street photos",
"along lit streets").

## Prop'lar: Sculta-TR ile özel nesneler / Props: special objects made with Sculta-TR

![Konak Meydanı, İzmir: saat kulesi, çeşmeler, anıt ve büfe Sculta-TR modelleriyle (© OpenStreetMap katkıcıları)](props-konak.png)

![Yerleşik prop kütüphanesi / built-in props](props-kutuphane.png)

![Kent eşyası prop'ları / street-thing props](props-kent-esyasi.png)

**TR.** Fl0wers'ın kendi kurallarıyla iyi çizemediği özel nesneler — çeşme, heykel, büst, yontu,
anıt, saat kulesi, sebil, büfe; ATM, direkte güvenlik kamerası, metro girişi, taksi durağı, dış
asansör, umumi tuvalet, bisiklet parkı, şarj istasyonu, otopark makinesi ve dış masası olan
kafe/lokantaların şemsiyeli masaları — [Sculta-TR](https://github.com/cykaan/sculta-tr) betikleriyle modellenir ve
haritada durdukları yere konur (`--props on`, varsayılan). Her nesne `props/` klasöründe bir
`.sculta` betiği ve yanında hazır bir `.glb` modelidir; `props/props.toml` hangi OSM etiketinin
hangi betiğe gittiğini söyler.

- Sculta-TR kuruluysa (`--sculta-tr <yol>`, `FL0WERS_SCULTA_TR` ya da PATH'te `sculta`) model
  haritadaki ölçülerle üretilir: `diameter=4` betiğin başına `cap = 4.0` olarak eklenir. Aynı
  betik ve aynı ölçü bir kez üretilir, sonra önbellekten okunur. Her çalıştırmanın 10 sn sınırı
  vardır; hata olursa hazır model kullanılır, bina üretimi durmaz.
- Sculta-TR yoksa hazır modeller varsayılan ölçüleriyle kullanılır. Hazır modeli de olmayan bir
  prop atlanır ve özet satırında "prop atlandı: sculta-tr bulunamadı" yazar; o nesne eskisi gibi
  basit şekliyle çizilir.
- Bina çizgisinin içinde işaretlenmiş nesneler (bankanın ATM'si, kafenin masaları, taksi durağı)
  binanın en yakın yola bakan duvarının 1,2 m önüne alınır ve yola döner; `indoor`, `level`
  (0 dışı) ya da `location=indoor` etiketliler yerinde kalır.
- Nesneler üst üste gelmez: bir prop başka bir prop'a ya da bina duvarına değiyorsa en yakın boş
  yere biraz kaydırılır, yer yoksa konmaz; basit şekiller (bank, lamba) prop'ların altına
  çizilmez. Haritada parçalarıyla 3B çizilmiş bir anıt ya da saat kulesine ikinci bir model
  konmaz.
- Model tabanı araziye (ayak izinin en alçak noktasına) oturur; yönü OSM `direction`
  etiketinden, yoksa yol kenarındaki nesnelerde yola bakacak şekilde. Malzemeler ve renkler
  modelden olduğu gibi gelir; ışık ve kamera düğümleri yok sayılır.
- `.glb`'de her model tek mesh, her yerleşim o mesh'i kullanan bir düğümdür. Unreal paketi her
  model için bir HierarchicalInstancedStaticMesh kurar (Fl0wers/Props); Godot ve Unity aynı
  mesh'i paylaşan düğümler olarak alır. Manifestteki `props` listesi konum ve dönüşleri motor
  birimleriyle verir.

**Heykeller aslına benzer.** Fl0wers her heykelin pozunu (ayakta, kolu kalkık, oturan, atlı,
grup, büst, hayvan, figür olmayan yontu), boyunu, kaidesini, figür sayısını ve malzemesini
(bronz, patinalı bronz, taş, mermer, beton, altın, çelik) haritadaki etiketlerden ve addan
bulur ("Atlı Atatürk Heykeli" atlı, "Atatürk ve İnönü Heykeli" ikili grup, "Boğa Heykeli" hayvan).
`--heykel-wikidata` Wikidata'dan (CC0) heykelin türünü, boyunu ve malzemesini de okur.
`--heykel-ayari <dosya.json>` her heykel için düzeltme verir (OSM kimliği, Wikidata kimliği ya da
ada göre; örnek: `props/heykeller.ornek.json`), haritadan önce gelir; `"poz": "yok"` o nesneye
heykel koymaz. `--heykel-listesi <dosya.json>` bulunan heykelleri ve her birinin neden öyle
çizildiğini aynı biçimde yazar: düzeltip `--heykel-ayari` ile geri vermek yeter. Modeller
heykelin genel biçimini verir (poz, oran, kaide, malzeme); yüz ve kıyafet gibi ayrıntılar,
heykeltıraşın eserini kopyalamamak için çizilmez.

**Statues look like the real ones** in pose, size, pedestal, number of figures and material, from
the map's tags and name, Wikidata (`--heykel-wikidata` / `--statues-wikidata`) and a settings file
(`--heykel-ayari` / `--statues`, see `props/heykeller.ornek.json`); `--heykel-listesi` /
`--statues-list` writes what was found, ready to correct. Faces and clothing are not modelled.

**Kendi prop'unu eklemek:** bir klasöre betiğini (`bank.sculta`, değişkenleri `uzunluk` gibi
skaler isimlerle kullanır, değer atamaz) ve bir `props.toml` koy:

```toml
[[prop]]
match = { amenity = "bench" }        # "*" her değer, "~metin" metni içeren değer
script = "bank.sculta"
params = { uzunluk = "length" }      # betik değişkeni = OSM etiketi
default = { uzunluk = 1.8 }
range = { uzunluk = [1.0, 6.0] }
```

`fl0wers build ... --props-dir <klasör>` bu kuralları yerleşik kütüphaneden önce dener;
`fl0wers props --props-dir <klasör> --sculta-tr <yol> --rebuild` hazır `.glb`'leri üretir,
`fl0wers props` kütüphaneyi listeler.

**EN.** Special objects that Fl0wers' own rules draw poorly — fountains, statues, busts,
sculptures, monuments, clock towers, sebils, kiosks; ATMs, CCTV poles, metro entrances, taxi
stands, outdoor lifts, public toilets, bike racks, EV chargers, parking ticket machines and the
outdoor tables of cafés and restaurants with outdoor seating — are modelled with Sculta-TR scripts and placed where the map has them
(`--props on`, the default). Each is a `.sculta` script in `props/` with a ready-made `.glb`
beside it; `props/props.toml` maps OSM tags to scripts. With Sculta-TR installed
(`--sculta-tr`, `FL0WERS_SCULTA_TR` or `sculta` on PATH) a model is made in the sizes the map
gives (cached; 10 s limit per run). Without it the ready-made models are used; a prop with none
is skipped ("prop skipped: sculta-tr not found") and the object keeps its simple shape. Things mapped
inside a building outline (a bank's ATM, a café's tables) are moved 1.2 m out in front of the
wall facing the nearest road (not when tagged indoor, a non-zero level or location=indoor).
Nothing is drawn on top of anything else: a prop that would touch another
prop or a wall moves to the nearest free spot (or is left out), simple shapes keep clear of
props, and a landmark the map already models in building parts gets no second model.
Models sit on the lowest ground under them, turn by OSM `direction` (or face the road), keep their own
materials, and are written as one mesh with many instances (an HISM per model in Unreal). Add
your own with `--props-dir` (a `props.toml` and scripts, as above).

**Lisans / Licence.** Sculta-TR is GPL-3.0-or-later, Fl0wers MIT OR Apache-2.0. Fl0wers does not
contain or link Sculta-TR: it runs the separate `sculta` program and reads the `.glb` files it
writes, which is not combining the two programs' code. The scripts and ready-made models in
`props/` are part of Fl0wers and under Fl0wers' licence. Sculta-TR is optional.

## Same recipe, same level

Every random choice (style draws, tree shapes, which buildings fall in a ruin) takes its seed
from the object's OSM id or real position plus the name of the stage, never from the scene
centre or from a shared stream. The same building gets the same draw in any area or tile,
and changing one stage (say `--ruin-seed`) leaves the rest of the city as it was.

Each `.glb` carries its recipe and location in the glTF `extras`: the options it was built
with, the centre (WGS84), the sea-level height of z = 0, the axes and the data credits.
`fl0wers build --recipe old.glb -o new.glb` builds it again (byte-identical with the same
version and map data; options given on the command line win, e.g. `--ruin-seed 8`). The MCP
`build_level` tool takes `recipe` the same way.

## When a district was built (style hint)

`--settled auto` (MCP `settled`) reads DLR's World Settlement Footprint Evolution (30 m,
1985-2015, CC BY 4.0): the year each spot was first built up. Where the map gives a building
neither type nor height, a new district tells what it probably is: blocks among blocks in
districts built up after 2003 become TOKİ-style blocks, mid-size buildings in districts from
1995 on become apartment blocks. Old towns get no hint. In the hold-out test with storey
counts erased, Kayaşehir went from 12% to 83% right styles, with nothing made worse
(tools/style-eval).

## Ground under buildings and woods

Satellite height grids (Copernicus GLO-30, SRTM) measure roofs and tree crowns, so towns and
woods sit on a swollen ground. Fl0wers masks buildings (with a 12 m margin, since a 30 m pixel
smears a roof) and woods, and rebuilds the ground there from the terrain around them (an
opening filter, then a smooth fill); the ground only ever goes down. The report says how much
was lowered. `--keep-surface` keeps the raw grid.

## Game engines (Unreal first)

`--unreal <dir>` (agents: `"engine": "unreal"`) writes a folder you can hand to Unreal Engine 5:

* `level.glb`: the level (Unreal's glTF importer reads it as is);
* `fl0wers_unreal.json`: spawns, cover, loot, rooms, building interiors and a navigation box,
  already in Unreal's units and axes (centimetres; X east, Y south, Z up; yaw 0 = east);
* `fl0wers_unreal_import.py`: run it in the editor (Tools > Execute Python Script). It imports
  the level with walkable collision, places PlayerStarts, TargetPoints tagged `fl0wers_cover`,
  `fl0wers_loot`, `fl0wers_room` (plus `loot_shop`, `room_kitchen`, `way_<osm id>`...), a
  NavMeshBoundsVolume, and a sun and sky if the level has none. Running it again replaces the
  previous import, and it is one undo step. After import it checks that the ground landed where
  the markers expect it and says so in the Output Log.

**Inside the editor:** copy `editor_panel/init_unreal.py`, `editor_panel/fl0wers_panel.py` and
`fl0wers.exe` into `<Project>/Content/Python/` and restart Unreal. A **Fl0wers** menu appears;
"Fetch a real place" asks for a place name (or latitude/longitude), radius, interiors and real
terrain, then downloads, builds and imports it into the open level (about a minute; tested in
UE 5.7 with Kızılay, Ankara: docs/unreal_kizilay_panel.png). The command line does the same:
`fl0wers build --place "Kızılay, Ankara" --radius 250 --terrain auto --unreal out/`.

**Big maps, square by square:** the menu's "add to map" lays every fetch out on a 500 m grid
from the map's first point (kept in `Saved/Fl0wers/origin.json`), so places fetched one after
another line up and never overlap; a request bigger than one square fetches all the squares it
touches, and fetching a square again replaces only that square. The command line does the
same with `--origin lat,lon[,height] --tile i,j --tile-size 500`: neighbouring squares share
their ground edge vertex for vertex. `fl0wers locate "<place>"` prints a place's lat,lon.
For open worlds the menu's "New open-world map" makes a World Partition level; the squares
it gets are split into 250 m cells (`--chunk`), each its own actor, so Unreal only loads the
cells near the player. Tested in UE 5.7: nine squares of central Ankara (1.5 x 1.5 km) in one
World Partition map, see docs/unreal_open_world_ankara.png. Kinds of marker with more than 600
points in a square (often cover and rooms) stay in the square's fl0wers_unreal.json for game
code to read, instead of thousands of editor actors.

`--godot <dir>` and `--unity <dir>` write the same package for Godot 4 (an EditorScript: collision,
a baked NavigationRegion3D, Marker3D nodes in groups) and Unity (Tools > Fl0wers > Import Level;
needs glTFast or UnityGLTF; markers carry a `Fl0wersMarker` component).
The Unreal script is tested in Unreal Engine 5.7 (import, markers on the ground, collision,
re-run, lights; see docs/unreal_57.png); `tools/engine-test/check_unreal.py` dry-runs it outside
Unreal on every CI run. The Godot script is tried in Godot 4.3 on every CI run too
(`tools/godot-check/`); the Unity script still wants a first try in its editor.

### Level as data for Unreal PCG

`--pcg <file.json>` (MCP `pcg`; always in engine packages as `fl0wers_pcg.json`) describes the
level for procedural tools: every building's footprint, ground and top height, storeys, style
(and why), settlement year and the edges that face a street; every road's centre line with
class (arterial, collector, local, path), width and bridge flag; every tree with species and
height. The Unreal importer turns it into two actors under Fl0wers/PCG full of tagged spline
components (`fl0wers_building`, `style_apartment`, `top_1500`, `levels_5`, `front_2`...;
`fl0wers_road`, `class_collector`, `width_700`...) that a PCG graph reads with Get Spline
Data, so a game can rebuild or dress the city with its own assets, LODs and World Partition.
Tested in Unreal 5.7: Kızılay, 150 m radius, gives 66 building and 52 road splines with their tags.

## Numbers (release build, one laptop-class CPU core)

| Measure | Result |
| --- | --- |
| Binary size | ~10 MB |
| 1 km2 synthetic grid, 2,304 buildings, no facades: build / with `.glb` | ~20 ms / ~30 ms |
| Same with full facades (1.38 M triangles, 79 MB `.glb`) | ~170 ms / ~0.7 s |
| Same with `--facade-detail low` (456 k triangles, 26 MB `.glb`) | ~67 ms / ~0.23 s |

### The README demo GIF (docs/fl0wers_demo.gif)

Rendered on 23 Dec 2026 with v0.12.0 from live OpenStreetMap data, one preview per place (the
Sultanahmet orbit is 60 previews, `iso:0` to `iso:354` in 6-degree steps). Each map is the square
of the given half width round the point, saved from the OpenStreetMap API. Times are the best of
five runs of `build <map>.osm --height-grid auto -o level.glb`, heights cached, on 2 cores:

| Place | Map round | `--focus` and `--view` (plus `--size 1080 -p frame.png`) | Buildings | Time |
| --- | --- | --- | --- | --- |
| Sultanahmet | 41.0054,28.9768, 160 m | `41.0054,28.9768,85`, orbit | 81 | 0.10 s |
| Dolmabahçe | 41.0392,29.0005, 209 m | `41.0394,29.0004,80`, `iso:160` | 26 | 0.20 s |
| Rumeli Hisarı | 41.0850,29.0563, 260 m | `41.0848,29.0563,95`, `iso:100` | 17 | 0.20 s |
| Mevlâna, Konya | 37.8707,32.5049, 150 m | `37.8707,32.5049,42`, `iso:200` | 44 | 0.08 s |
| Anıtkabir, Ankara | 39.9251,32.8369, 330 m | `39.92563,32.8380,42`, `iso:200` | 84 | 0.22 s |
| Kadıköy | 40.9880,29.0270, 610 m | `40.9905,29.0245,130`, `iso:30` | 3,491 | 1.7 s |
| Porto | 41.1430,-8.6140, 610 m | `41.1405,-8.6110,150`, `iso:200` | 3,376 | 2.0 s |
| Tower Bridge | 51.5055,-0.0754, 160 m | `51.5058,-0.0754,80`, `iso:60` | 18 | 0.23 s |
| Statue of Liberty | 40.6892,-74.0445, 180 m | `40.68925,-74.04454,30`, `iso:330` | 21 | 0.22 s |
| Himeji Castle | 34.8394,134.6939, 230 m | `34.8394,134.6939,50`, `iso:210` | 135 | 0.27 s |
| Forbidden City | 39.9163,116.3907, 220 m | `39.9160,116.3907,130`, `iso:200` | 231 | 0.23 s |

### The other pictures in the README

Rendered on 23 and 24 Dec 2026 with v0.12.0 and the defaults, `--size 1080`, then put side by side.
The places not in the table above:

| Picture | `--focus` | `--view` | More |
| --- | --- | --- | --- |
| Hagia Sophia | `41.0085,28.9800,62` | `iso:200` | |
| Galata Tower | `41.0256,28.9741,42` | `iso:200` | |
| Maiden's Tower | `41.0211,29.0041,35` | `iso:60` | |
| Selimiye, Edirne | `41.6781,26.5594,62` | `iso:200` | |
| Library of Celsus | `37.9391,27.3408,26` | `iso:110` | cropped |
| Eiffel Tower | `48.8584,2.2945,75` | `iso:40` | |
| Colosseum | `41.8902,12.4922,95` | `iso:30` | |
| Sydney Opera House | `-33.8568,151.2153,85` | `iso:30` | |
| Taj Mahal | `27.1751,78.0421,75` | `iso:200` | |
| Sheikh Zayed Mosque | `24.4128,54.4750,95` | `iso:30` | |
| Venice | `45.4342,12.3390,85` | `iso:200` | |
| Lisbon | `38.7135,-9.1265,100` | `iso:200` | |
| Brooklyn | `40.6780,-73.9680,90` | `iso:200` | |
| Oia, Santorini | `36.4618,25.3753,60` | `iso:30` | |
| İstanbul Airport | `41.2608,28.7430,260` | `iso:200` | |
| San Siro, Milan | the stadium, 105 m | `iso:30` | |
| Los Angeles | `34.0610,-118.2510,120` | `iso:200` | |
| Himeji, seasons | `34.8394,134.6939,60` | `iso:210` | `--season autumn`, `winter` |
| Galata, ruined | `41.0255,28.9741,38` | `iso:200` | `--ruin apocalyptic` |
| Galata, inside | `41.02532,28.97425,13` | `iso:200` | `--interiors --cutaway 2.7` |
| Kadıköy, inside | `40.9905,29.0243,20` | `iso:30` | `--interiors-near 40.9905,29.0245,60 --cutaway 2.7` |

## Usage

```sh
cargo build --release
./target/release/fl0wers build examples/ornek_mahalle.osm --height-grid off -o mahalle.glb -p mahalle.png
```

(`--height-grid off` because the sample is made up: there are no real buildings under it to
measure. Leave it out for a real place.)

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
`--facade-detail <full|low>`, `--no-facades`, `--facade-evidence <file.json>`, `--terrain <file.asc>`, `--style-pack <file.json>`, `--styles-report <file.json>`, `--style <id>`, `--style-for <way>=<id>`, `--list-styles`, `--heights <file.json>`, `--view iso:<bearing>`, `--json`. Run `fl0wers --help` for the full list.

## Layout

- `crates/fl0wers-core`: OSM reader, projection, building shapes and roofs (`roof.rs`), facades (`facade.rs`), GLB writer, preview renderer
- `crates/fl0wers-cli`: the `fl0wers` command
- `crates/fl0wers-mcp`: the MCP server (`fl0wers-mcp`)
- `props/`: the built-in prop library (Sculta-TR scripts, ready-made `.glb`, `props.toml`)
- `tools/`: elevation grid cutter (`dem/`) and the street-photo facade pipeline (`mapillary-pilot/`)

See [ROADMAP.md](../ROADMAP.md) for how Fl0wers will draw every kind of building in its own style.

## Data licence note

OpenStreetMap data is © OpenStreetMap contributors and licensed under the ODbL.
Levels you build from OSM data carry that attribution requirement. Copernicus DEM GLO-30 is
free to use with its credit line (written next to the grid by `make_asc.py` and into the `.glb`).
Mapillary photos are CC BY-SA 4.0 (credit the photographers; the evidence file lists them).
Credits for the pictures and map extracts in this repository: [docs/CREDITS.md](CREDITS.md).

## Kredi / Credit

**TR.** Fl0wers ile yaptığınız seviyeler, modeller ve görseller sizindir. Fl0wers'a kredi vermek
zorunlu değil ama rica ediyoruz: oyununuzun jeneriğinde, videonuzun açıklamasında ya da
sayfanızda "Made with Fl0wers" yazarsanız çok seviniriz. **Harita verisinin kredisi ise
zorunludur:** OpenStreetMap verisi kullanan her seviyede "© OpenStreetMap contributors"
yazmalıdır (ve kullandıysanız Copernicus, Mapillary gibi diğer kaynakların kredileri; Fl0wers
bunları her dosyaya ve rapora yazar).

**EN.** The levels, models and pictures you make with Fl0wers are yours. A credit to Fl0wers is
not required but is kindly asked for: "Made with Fl0wers" in your game's credits, your video's
description or your page makes us very happy. **The map data credit is required:** any level
built from OpenStreetMap data must say "© OpenStreetMap contributors" (plus the other sources
you used, such as Copernicus or Mapillary; Fl0wers writes them into every file and report).

Example credit line / Örnek kredi satırı:

```
Level built with Fl0wers — github.com/cykaan/fl0wers · Map data © OpenStreetMap contributors
```

Badge / Rozet ([light](../assets/made-with-fl0wers.svg), [dark](../assets/made-with-fl0wers-dark.svg),
PNG: [light](../assets/made-with-fl0wers.png), [dark](../assets/made-with-fl0wers-dark.png)):

[![Made with Fl0wers](../assets/made-with-fl0wers.svg)](https://github.com/cykaan/fl0wers)

Markdown:

```markdown
[![Made with Fl0wers](https://raw.githubusercontent.com/cykaan/fl0wers/main/assets/made-with-fl0wers.svg)](https://github.com/cykaan/fl0wers)
```

HTML (light and dark page):

```html
<a href="https://github.com/cykaan/fl0wers">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/cykaan/fl0wers/main/assets/made-with-fl0wers-dark.svg">
    <img alt="Made with Fl0wers" src="https://raw.githubusercontent.com/cykaan/fl0wers/main/assets/made-with-fl0wers.svg" height="28">
  </picture>
</a>
```

Fl0wers also signs its own files, without changing what you see: `.glb` files carry
`asset.generator = "fl0wers <version>"` and the data credits; preview `.png` files carry
"Software: Fl0wers <version>" and the data credits in their text fields; levels imported into
Unreal, Godot or Unity carry "Made with Fl0wers <version>" as an actor tag, metadata on the
"Fl0wers" node, or a `Fl0wersMarker` (category `credit`) on the "Fl0wers" object — visible in
the editor, never in the game. After a build the command line shows a one-line credit request;
`--quiet` or `FL0WERS_NO_CREDIT=1` turns it off (it never appears in `--json` output or MCP
answers).

## License / Lisans

Copyright (c) 2026 Kaan (github.com/cykaan) and the Fl0wers contributors.

Fl0wers is dual-licensed under either of

- MIT licence ([LICENSE-MIT](../LICENSE-MIT))
- Apache License, Version 2.0 ([LICENSE-APACHE](../LICENSE-APACHE))

at your option. You can use it in any project, open or closed, commercial or not. The levels,
models and data files Fl0wers builds for you are yours (they carry their own data credits, see
above). Unless you say otherwise, any contribution you send is licensed the same way, with no
extra terms (sign off your commits, see [CONTRIBUTING.md](../CONTRIBUTING.md)). The Fl0wers name and
logo are not licensed with the code ([TRADEMARKS.md](../TRADEMARKS.md)).

**TR.** Fl0wers, MIT veya Apache-2.0 lisansıyla (hangisini seçerseniz) herkese ücretsizdir; açık ya
da kapalı, ticari ya da değil, her projede kullanılabilir. Fl0wers ile yaptığınız seviyeler
sizindir (yalnız harita veri kredileri, ör. OpenStreetMap, zorunludur). "Fl0wers" adı ve logosu
kodla birlikte lisanslanmaz.

The small engine scripts Fl0wers writes into game projects (`crates/fl0wers-core/engines/`) stay
under the MIT licence ([engines/LICENSE-MIT](../crates/fl0wers-core/engines/LICENSE-MIT)).
