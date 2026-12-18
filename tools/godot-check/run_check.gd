# SPDX-License-Identifier: MIT
extends SceneTree
## Runs a Fl0wers Godot package's build() as the editor would, then reports what it made.
## See README.md next to this file.

func _initialize() -> void:
	var dir := "res://level"
	var src := FileAccess.get_file_as_string(dir + "/fl0wers_import.gd")
	# the package script is an EditorScript (run from the editor's script menu); its build()
	# needs nothing from the editor, so run the same code as a plain script here
	src = src.replace("@tool\n", "").replace("extends EditorScript", "extends RefCounted")
	# (_run() is the editor's entry point; build() below is what it calls)
	src = src.replace("build(get_scene(), get_script().resource_path.get_base_dir())", "pass")
	var gd := GDScript.new()
	gd.source_code = src
	var err := gd.reload()
	print("compile: ", err)
	if err != OK:
		quit(1)
		return
	var runner = gd.new()
	# wait until the tree is running, as it is in the editor
	await process_frame
	var root := Node3D.new()
	root.name = "Main"
	get_root().add_child(root)
	await process_frame
	var t0 := Time.get_ticks_msec()
	runner.build(root, dir)
	print("build took ms: ", Time.get_ticks_msec() - t0)

	var top := root.get_node_or_null("Fl0wers")
	print("Fl0wers node: ", top != null)
	if top == null:
		quit(1)
		return
	print("made_with: ", top.get_meta("made_with", ""))
	var level := top.find_child("Level", true, false)
	print("level: ", level != null)
	print("mesh instances: ", level.find_children("*", "MeshInstance3D", true, false).size())
	var empty := 0
	for mi in level.find_children("*", "MeshInstance3D", true, false):
		var m := (mi as MeshInstance3D).mesh
		if m == null or m.get_surface_count() == 0:
			empty += 1
			print("  empty mesh: ", mi.name)
	print("empty meshes: ", empty)
	print("collision shapes: ", top.find_children("*", "CollisionShape3D", true, false).size())
	var nav := top.get_node_or_null("Navigation") as NavigationRegion3D
	if nav:
		var nm := nav.navigation_mesh
		print("nav polygons: ", nm.get_polygon_count(), " vertices: ", nm.get_vertices().size())
	for g in ["fl0wers_spawn", "fl0wers_cover", "fl0wers_loot", "fl0wers_room"]:
		print(g, ": ", get_nodes_in_group(g).size())
	# markers should stand on something: cast down from each spawn onto the collision
	await physics_frame
	await physics_frame
	var space := root.get_world_3d().direct_space_state
	var hit := 0
	var spawns := get_nodes_in_group("fl0wers_spawn")
	for s in spawns:
		var p: Vector3 = (s as Node3D).global_position
		var q := PhysicsRayQueryParameters3D.create(p + Vector3(0, 2, 0), p + Vector3(0, -5, 0))
		var r := space.intersect_ray(q)
		if not r.is_empty():
			hit += 1
	print("spawns over ground: ", hit, " of ", spawns.size())
	# save what was built, as the editor would
	var packed := PackedScene.new()
	print("pack: ", packed.pack(root))
	print("save: ", ResourceSaver.save(packed, "res://test_level.tscn"))
	# what must hold, for CI: fail with a message for each that does not
	var bad := []
	var meshes := level.find_children("*", "MeshInstance3D", true, false).size()
	if meshes == 0:
		bad.append("no meshes in the level")
	if empty > 0:
		bad.append("%d empty meshes" % empty)
	# every mesh has collision but the parts the manifest lists as having none, which have none
	var man = JSON.parse_string(FileAccess.get_file_as_string(dir + "/fl0wers_godot.json"))
	var quiet := {}
	for n in man.get("no_collision", []):
		quiet[str(n)] = true
	var want := 0
	for mi in level.find_children("*", "MeshInstance3D", true, false):
		var b := String(mi.name).get_slice("__", 0)
		var pb := String(mi.get_parent().name).get_slice("__", 0)
		if not (quiet.has(b) or quiet.has(pb)):
			want += 1
	var got := top.find_children("*", "CollisionShape3D", true, false).size()
	print("collision expected: ", want, " (", meshes - want, " without)")
	if got != want:
		bad.append("%d collision shapes, %d expected" % [got, want])
	if nav == null or nav.navigation_mesh.get_polygon_count() == 0:
		bad.append("no navigation mesh")
	elif _bad_edges(nav) > 0:
		bad.append("%d navigation edges the map cannot merge" % _bad_edges(nav))
	if spawns.is_empty():
		bad.append("no spawns")
	if hit != spawns.size():
		bad.append("%d of %d spawns over ground" % [hit, spawns.size()])
	for b in bad:
		printerr("[check] FAILED: ", b)
	print("[check] ", "ok" if bad.is_empty() else "failed")
	quit(0 if bad.is_empty() else 1)


# Edges the navigation map would fail to merge: on the map's merge grid (its cell size), an edge
# whose two ends fall in one cell, or one edge shared by more than two polygons.
# (the grid of the navigation map the region is on, as the map itself merges)
func _bad_edges(region: NavigationRegion3D) -> int:
	var nm := region.navigation_mesh
	var map := region.get_navigation_map()
	var scale: float = ProjectSettings.get_setting("navigation/3d/merge_rasterizer_cell_scale", 1.0)
	var cs: float = NavigationServer3D.map_get_cell_size(map) * scale
	var ch: float = NavigationServer3D.map_get_cell_height(map) * scale
	var v := nm.get_vertices()
	var uses := {}
	var bad := 0
	for i in nm.get_polygon_count():
		var poly := nm.get_polygon(i)
		for j in poly.size():
			var a := v[poly[j]]
			var b := v[poly[(j + 1) % poly.size()]]
			var ka := Vector3i(floori(a.x / cs), floori(a.y / ch), floori(a.z / cs))
			var kb := Vector3i(floori(b.x / cs), floori(b.y / ch), floori(b.z / cs))
			if ka == kb:
				bad += 1
				continue
			var k := str([ka, kb]) if str(ka) < str(kb) else str([kb, ka])
			uses[k] = uses.get(k, 0) + 1
	for k in uses:
		if uses[k] > 2:
			bad += 1
	return bad
