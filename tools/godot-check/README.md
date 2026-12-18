# Godot package check

Builds a Fl0wers Godot package inside a real Godot 4, headless, and reports what the package
script made: the level, collision, the baked navigation mesh, the markers, and whether the
spawns stand on ground. The package script is an `EditorScript` (run from the editor's script
menu); `run_check.gd` runs its `build()` the same way without an editor window.

```sh
mkdir -p /tmp/gp && printf 'config_version=5\n' > /tmp/gp/project.godot
fl0wers build area.osm --godot /tmp/gp/level
cp tools/godot-check/run_check.gd /tmp/gp/
godot --headless --path /tmp/gp --import
godot --headless --path /tmp/gp -s res://run_check.gd
```

It ends with `[check] ok`, or with `[check] FAILED: ...` lines and exit code 1 when the level
has no or empty meshes, a mesh lacks collision (other than the manifest's `no_collision` parts: paint, patches, wires, tree crowns), no navigation mesh was baked, the navigation
mesh has edges the navigation map cannot merge, or a spawn is not over ground. CI runs it on
`examples/ornek_mahalle.osm` and on Odunpazarı (`tools/style-eval/data/odunpazari.osm.gz`) in
the official Godot 4.3 build, whose checksum it pins (the `godot` job in
`.github/workflows/ci.yml`).

Result in Godot 4.3 (official Linux build), Odunpazarı, Eskişehir, with `--interiors`, built on 18 December 2026 (the map draws more since the first try, so the counts differ from then): the
script compiles and runs; 239 meshes, 235 with trimesh collision (the 4 `no_collision` parts without); navigation mesh baked
(8 653 polygons); 8 spawns, 1 163 cover, 932 loot and 891 room markers in their groups; the
ground lands where the manifest says; all 8 spawns stand over ground; the scene packs and
saves. The baker can leave two corners a few centimetres apart, which the navigation map (it
joins polygons by corners on a grid of its cell size) reads as one point and reported as an edge
merge error; the package script now welds corners on that grid after baking and drops the
polygons that fold to nothing (Odunpazarı: 2 corners, 4 polygons), and the error is gone. One
message remains, not from the package: the headless dummy renderer reports a null mesh while
shutting down.
