# SPDX-License-Identifier: MIT
@tool
extends EditorScript
## Fl0wers -> Godot 4 level import.
##
## 1. Copy this whole folder (level.glb, fl0wers_godot.json, this script) into your project,
##    e.g. res://levels/malatya/, and let Godot import level.glb.
## 2. Open the scene you want the level in, open this script in the Script editor and use
##    File > Run (Ctrl+Shift+X).
##
## It adds a "Fl0wers" node holding: the level, trimesh collision for walking, a
## NavigationRegion3D baked over it, and Marker3D nodes for spawns, cover, loot and rooms.
## Markers are in groups (fl0wers_spawn, fl0wers_cover, fl0wers_loot, fl0wers_room) and carry
## metadata "kind" and "way", so game code can call get_tree().get_nodes_in_group(...).
## Running it again replaces the previous "Fl0wers" node.

const ADD_COLLISION := true
const ADD_NAVIGATION := true
const PLACE_ROOMS := true


func _run() -> void:
	build(get_scene(), get_script().resource_path.get_base_dir())


## Does the work; `root` is the scene to add to, `dir` the folder holding the package.
func build(root: Node, dir: String) -> void:
	var text := FileAccess.get_file_as_string(dir + "/fl0wers_godot.json")
	var man = JSON.parse_string(text)
	if typeof(man) != TYPE_DICTIONARY:
		push_error("[Fl0wers] cannot read fl0wers_godot.json in " + dir)
		return
	if root == null:
		push_error("[Fl0wers] open a scene first")
		return
	var old := root.get_node_or_null("Fl0wers")
	if old:
		old.free()

	var top := Node3D.new()
	top.name = "Fl0wers"
	# credit, kept as metadata (seen in the editor's inspector, never drawn in the game)
	top.set_meta("made_with", "Made with Fl0wers " + str(man.get("fl0wers", "")))
	root.add_child(top)
	top.owner = root

	var packed: PackedScene = load(dir + "/" + str(man.get("glb", "level.glb")))
	var holder: Node3D = top
	if ADD_NAVIGATION and man.has("nav_bounds"):
		var region := NavigationRegion3D.new()
		region.name = "Navigation"
		var nm := NavigationMesh.new()
		nm.geometry_parsed_geometry_type = NavigationMesh.PARSED_GEOMETRY_STATIC_COLLIDERS
		# a step or kerb a walker climbs: a whole number of the navigation mesh's cells (0.25 m
		# high by default), else Godot rounds it down and warns
		nm.agent_max_climb = nm.cell_height
		nm.agent_max_slope = 40.0
		region.navigation_mesh = nm
		top.add_child(region)
		region.owner = root
		holder = region
	var level := packed.instantiate()
	level.name = "Level"
	holder.add_child(level)
	level.owner = root

	if ADD_COLLISION:
		var body := StaticBody3D.new()
		body.name = "Collision"
		holder.add_child(body)
		body.owner = root
		# paint, patches, wires and tree crowns get none (the manifest's no_collision): they
		# would only add walkable faces overlapping the road or ground under them
		var skip := {}
		for n in man.get("no_collision", []):
			skip[str(n)] = true
		for mi in level.find_children("*", "MeshInstance3D", true, false):
			var m := mi as MeshInstance3D
			# (a part split into cells is named <part>__<cell>)
			var base := String(m.name).get_slice("__", 0)
			var pbase := String(m.get_parent().name).get_slice("__", 0)
			if m.mesh == null or skip.has(base) or skip.has(pbase):
				continue
			var cs := CollisionShape3D.new()
			cs.name = m.name
			cs.shape = m.mesh.create_trimesh_shape()
			cs.transform = level.global_transform.affine_inverse() * m.global_transform
			body.add_child(cs)
			cs.owner = root

	_check_landing(level, man)

	_markers(top, root, "Spawns", man.get("spawns", []), "fl0wers_spawn", 1.0)
	_markers(top, root, "Cover", man.get("cover", []), "fl0wers_cover", 0.0)
	_markers(top, root, "Loot", man.get("loot", []), "fl0wers_loot", 0.0)
	if PLACE_ROOMS:
		var rooms := []
		for r in man.get("rooms", []):
			rooms.append({"pos": r["centre"], "yaw": 0, "kind": r["kind"], "way": r["way"]})
		_markers(top, root, "Rooms", rooms, "fl0wers_room", 0.0)

	if ADD_NAVIGATION and holder is NavigationRegion3D:
		var region := holder as NavigationRegion3D
		region.bake_navigation_mesh(false)
		_weld(region.navigation_mesh, region)
		# hand the welded mesh to the navigation server too (the scene saves the resource; the
		# server should not keep the mesh as baked)
		NavigationServer3D.region_set_navigation_mesh(region.get_region_rid(), region.navigation_mesh)
	print("[Fl0wers] done. Map data: ", man.get("attribution", ""))


# The baker can leave two corners a few centimetres apart; the navigation map joins polygons by
# corners on a grid of its cell size, sees those two as one point and reports an edge merge
# error. Weld corners on that same grid and drop the polygons that fold to nothing.
# (the map's grid, not the mesh's: the map merges every region on its own cell size)
func _weld(nm: NavigationMesh, region: NavigationRegion3D) -> void:
	var scale: float = ProjectSettings.get_setting("navigation/3d/merge_rasterizer_cell_scale", 1.0)
	var cs: float = ProjectSettings.get_setting("navigation/3d/default_cell_size", 0.25)
	var ch: float = ProjectSettings.get_setting("navigation/3d/default_cell_height", 0.25)
	var map := region.get_navigation_map() if region.is_inside_tree() else RID()
	if map.is_valid():
		cs = NavigationServer3D.map_get_cell_size(map)
		ch = NavigationServer3D.map_get_cell_height(map)
	cs *= scale
	ch *= scale
	var verts := nm.get_vertices()
	var keep := PackedVector3Array()
	var at := {}
	var remap := PackedInt32Array()
	for p in verts:
		var k := Vector3i(floori(p.x / cs), floori(p.y / ch), floori(p.z / cs))
		if not at.has(k):
			at[k] = keep.size()
			keep.append(p)
		remap.append(at[k])
	var polys := []
	var dropped := 0
	for i in nm.get_polygon_count():
		var out := PackedInt32Array()
		for idx in nm.get_polygon(i):
			var w := remap[idx]
			if out.is_empty() or out[out.size() - 1] != w:
				out.append(w)
		if out.size() > 1 and out[0] == out[out.size() - 1]:
			out.remove_at(out.size() - 1)
		if out.size() >= 3:
			polys.append(out)
		else:
			dropped += 1
	if dropped == 0 and keep.size() == verts.size():
		return
	nm.clear_polygons()
	nm.vertices = keep
	for poly in polys:
		nm.add_polygon(poly)
	print("[Fl0wers] navigation: welded ", verts.size() - keep.size(), " corners, dropped ", dropped, " folded polygons")


func _markers(top: Node3D, root: Node, folder: String, items: Array, group: String, lift: float) -> void:
	var parent := Node3D.new()
	parent.name = folder
	top.add_child(parent)
	parent.owner = root
	var i := 0
	for it in items:
		var m := Marker3D.new()
		m.name = "%s_%s_%d" % [folder, str(it.get("kind", "")), i]
		var p: Array = it["pos"]
		m.position = Vector3(p[0], p[1] + lift, p[2])
		m.rotation_degrees = Vector3(0, float(it.get("yaw", 0)), 0)
		m.set_meta("kind", it.get("kind", ""))
		m.set_meta("way", it.get("way", 0))
		parent.add_child(m)
		m.owner = root
		m.add_to_group(group, true)
		i += 1


func _check_landing(level: Node, man: Dictionary) -> void:
	if not man.has("ground_bounds"):
		return
	var g := level.find_child("ground", true, false) as MeshInstance3D
	if g == null:
		return
	var aabb := g.global_transform * g.get_aabb()
	var b: Dictionary = man["ground_bounds"]
	var want := Vector3((b["min"][0] + b["max"][0]) / 2.0, (b["min"][1] + b["max"][1]) / 2.0, (b["min"][2] + b["max"][2]) / 2.0)
	var got := aabb.get_center()
	if Vector2(got.x - want.x, got.z - want.z).length() < max(2.0, 0.02 * aabb.size.x):
		print("[Fl0wers] ground landed where expected; markers line up")
	else:
		push_warning("[Fl0wers] ground centre %s, expected %s: markers may be offset" % [got, want])
