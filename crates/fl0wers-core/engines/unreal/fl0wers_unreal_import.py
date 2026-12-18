# SPDX-License-Identifier: MIT
"""Fl0wers -> Unreal Engine 5 level import.

Run inside the Unreal Editor (Python Editor Script Plugin on, the default in UE5):
    Tools > Execute Python Script...  and pick this file,
or in the Output Log's "Python" box:
    py "C:/path/to/this/folder/fl0wers_unreal_import.py"

It reads fl0wers_unreal.json and level.glb from the same folder and, in the open level:
  * imports level.glb into /Game/Fl0wers/<folder name>/ and places every part at the origin,
    with per-polygon collision so players can walk on the ground, stairs and floors;
  * adds PlayerStart actors at the spawn points;
  * adds TargetPoint actors for cover, loot and rooms, tagged so Blueprints can find them
    (Get All Actors With Tag: fl0wers_cover, fl0wers_loot, fl0wers_room, plus the kind,
    e.g. loot_shop, room_kitchen, and way_<osm id> for the building);
  * places props (fountains, statues, kiosks... modelled with Sculta-TR) as one mesh each with
    many instances (a HierarchicalInstancedStaticMesh per model, folder Fl0wers/Props);
  * adds a NavMeshBoundsVolume over the walkable area (AI can path straight away);
  * adds a sun, sky light and sky atmosphere if the level has no directional light.
Everything goes under the "Fl0wers" folder of the Outliner and is one undo step.
Running it again replaces what the previous run placed.
"""

import json
import os
import re

import unreal

# ---- settings -------------------------------------------------------------------------
PLACE_SPAWNS = True
PLACE_COVER = True
PLACE_LOOT = True
PLACE_ROOMS = True
ADD_NAVMESH = True
ADD_LIGHTS_IF_MISSING = True
WALKABLE_COLLISION = True  # per-polygon collision on imported meshes
PLAYER_START_LIFT_CM = 100.0  # PlayerStart capsule centre above the ground
TAG = "fl0wers"
# Credit carried by every imported actor as an actor tag (seen in the editor, never in the game).
_MADE_WITH = {"tag": "Made with Fl0wers"}
# Above this many points of one kind, they stay in fl0wers_unreal.json only (thousands of
# actors added at once can stall the editor and the GPU); game code can read them from there.
MAX_MARKERS_PER_KIND = 600
# Footprints and road lines from fl0wers_pcg.json as tagged splines for Unreal PCG graphs.
IMPORT_PCG_SPLINES = True
PLACE_PROPS = True
MAX_PCG_SPLINES = 4000
# ---------------------------------------------------------------------------------------


def _here():
    given = globals().get("FL0WERS_PACKAGE_DIR")  # set by the Fl0wers editor panel
    if given:
        return given
    try:
        return os.path.dirname(os.path.abspath(__file__))
    except NameError:
        return os.environ.get("FL0WERS_DIR", os.getcwd())


def _vec(p):
    return unreal.Vector(float(p[0]), float(p[1]), float(p[2]))


def _rot(yaw):
    return unreal.Rotator(roll=0.0, pitch=0.0, yaw=float(yaw))


def _say(msg):
    unreal.log("[Fl0wers] " + msg)


def _warn(msg):
    unreal.log_warning("[Fl0wers] " + msg)


def _clear_previous(actors, tile_tag):
    """Remove what an earlier import of the same place (tile) put in this level; other
    places stay, so neighbouring tiles can be added one by one."""
    gone = 0
    for a in actors.get_all_level_actors():
        tags = [str(t) for t in a.get_editor_property("tags")]
        if tile_tag in tags:
            actors.destroy_actor(a)
            gone += 1
    if gone:
        _say("removed %d actors from an earlier import" % gone)


def _import_glb(glb, dest):
    task = unreal.AssetImportTask()
    task.set_editor_property("filename", glb)
    task.set_editor_property("destination_path", dest)
    task.set_editor_property("automated", True)
    task.set_editor_property("replace_existing", True)
    task.set_editor_property("save", True)
    unreal.AssetToolsHelpers.get_asset_tools().import_asset_tasks([task])
    paths = list(task.get_editor_property("imported_object_paths") or [])
    if not paths:  # some importers report nothing: look in the folder instead
        paths = list(unreal.EditorAssetLibrary.list_assets(dest, recursive=True))
    meshes = []
    for p in paths:
        obj = unreal.EditorAssetLibrary.load_asset(p)
        if isinstance(obj, unreal.StaticMesh):
            meshes.append(obj)
    return meshes


def _no_nanite(mesh):
    """Fl0wers meshes are many small flat pieces (window panes, ivy, kerbs); Nanite's
    simplification turns them into stray triangles at a distance, so it is switched off."""
    try:
        ns = mesh.get_editor_property("nanite_settings")
        if ns is not None and ns.get_editor_property("enabled"):
            ns.set_editor_property("enabled", False)
            mesh.set_editor_property("nanite_settings", ns)
            return True
    except Exception as e:
        _warn("could not change Nanite on %s: %s" % (mesh.get_name(), e))
    return False


def _walkable(mesh):
    body = mesh.get_editor_property("body_setup")
    if body is None:
        return
    body.set_editor_property(
        "collision_trace_flag", unreal.CollisionTraceFlag.CTF_USE_COMPLEX_AS_SIMPLE
    )
    unreal.EditorAssetLibrary.save_loaded_asset(mesh)


def _no_collision(actor, part):
    try:
        actor.static_mesh_component.set_collision_enabled(unreal.CollisionEnabled.NO_COLLISION)
    except Exception as e:  # an older editor or a stand-in without the call: keep its default
        _warn("could not switch collision off on %s: %s" % (part, e))


def _try_set(obj, prop, value):
    try:
        if obj is not None:
            obj.set_editor_property(prop, value)
    except Exception as e:  # older engine versions may lack a property
        _warn("could not set %s: %s" % (prop, e))


_TILE = {"tag": TAG, "folder": ""}


def _tag(actor, folder, label, tags, tile=True):
    actor.set_actor_label(label)
    actor.set_folder_path("Fl0wers/" + (_TILE["folder"] + "/" if tile and _TILE["folder"] else "") + folder)
    extra = [_TILE["tag"]] if tile else []
    actor.set_editor_property("tags", [unreal.Name(t) for t in [TAG, _MADE_WITH["tag"]] + extra + tags])


def _centre(b):
    return [(b["min"][i] + b["max"][i]) / 2.0 for i in range(3)]


def _check_landing(actors_by_name, man):
    """Compare the imported ground with where the manifest expects it."""
    want = man.get("ground_bounds")
    lo, hi = None, None
    for k, a in actors_by_name.items():
        base = re.sub(r"^(SM_)+", "", k)
        if base == "ground" or base.startswith("ground__"):  # whole, or split into cells
            o, e = a.get_actor_bounds(False)
            l, h = [o.x - e.x, o.y - e.y, o.z - e.z], [o.x + e.x, o.y + e.y, o.z + e.z]
            lo = l if lo is None else [min(lo[i], l[i]) for i in range(3)]
            hi = h if hi is None else [max(hi[i], h[i]) for i in range(3)]
    if not want or lo is None:
        return 1.0
    got = [(lo[i] + hi[i]) / 2.0 for i in range(3)]
    exp = _centre(want)
    size = max(want["max"][0] - want["min"][0], want["max"][1] - want["min"][1], 1.0)
    tol = max(0.02 * size, 200.0)
    if abs(got[0] - exp[0]) < tol and abs(got[1] - exp[1]) < tol:
        _say("ground landed where expected; markers line up")
        return 1.0
    if abs(got[0] - exp[0]) < tol and abs(got[1] + exp[1]) < tol:
        _warn("this importer mirrored north/south; flipping marker Y to match the model")
        return -1.0
    _warn(
        "ground centre is %s but the manifest expects %s; markers may be offset. "
        "Check the glTF import options (scale 1, no axis change)." % (got, exp)
    )
    return 1.0


def _spline_holder(actors, label):
    """An empty actor to hold spline components (one per building or road)."""
    a = actors.spawn_actor_from_class(unreal.Actor, unreal.Vector(0, 0, 0), _rot(0))
    _tag(a, "PCG", label, ["fl0wers_" + label.lower()])  # tagged first: a re-import removes it
    sds = unreal.get_engine_subsystem(unreal.SubobjectDataSubsystem)
    root = sds.k2_gather_subobject_data_for_instance(a)
    if not root:
        return a, sds, None
    p = unreal.AddNewSubobjectParams(parent_handle=root[0], new_class=unreal.SceneComponent, blueprint_context=None)
    h, _ = sds.add_new_subobject(p)
    return a, sds, h


def _add_spline(sds, parent, pts, closed, tags):
    p = unreal.AddNewSubobjectParams(parent_handle=parent, new_class=unreal.SplineComponent, blueprint_context=None)
    h, fail = sds.add_new_subobject(p)
    comp = unreal.SubobjectDataBlueprintFunctionLibrary.get_object(unreal.SubobjectDataBlueprintFunctionLibrary.get_data(h))
    comp.set_spline_points(pts, unreal.SplineCoordinateSpace.WORLD, True)
    comp.set_closed_loop(closed, True)
    for i in range(len(pts)):
        comp.set_spline_point_type(i, unreal.SplinePointType.LINEAR, False)
    comp.update_spline()
    comp.set_editor_property("component_tags", [unreal.Name(t) for t in tags])
    return comp


def _prop_of(asset_name, props):
    """(model name, instance number or None) if this imported mesh is a prop model."""
    base = re.sub(r"^(SM_)+", "", asset_name)
    for p in props:
        want = re.sub(r"[^A-Za-z0-9_]", "_", p["mesh"])  # as Unreal names assets
        if base == want:
            return p["mesh"], None
        m = re.match(re.escape(want) + r"_(\d+)$", base)
        if m:
            return p["mesh"], int(m.group(1))
    return None, None


def _place_props(actors, props, models, baked, at, yaw):
    """One actor per prop model holding a HierarchicalInstancedStaticMeshComponent with an
    instance at every place the model stands. If the importer baked each placed copy into
    its own mesh instead, those meshes are placed as they are (right place, no instancing)."""
    sds = unreal.get_engine_subsystem(unreal.SubobjectDataSubsystem)
    lib = unreal.SubobjectDataBlueprintFunctionLibrary
    n_inst = n_baked = 0
    for p in props:
        mesh = models.get(p["mesh"])
        if mesh is None:
            for _, m in sorted(baked.get(p["mesh"], [])):
                a = actors.spawn_actor_from_object(m, unreal.Vector(0, 0, 0), _rot(0))
                _tag(a, "Props", m.get_name(), ["fl0wers_prop", "prop_" + p["prop"]])
                n_baked += 1
            continue
        a = actors.spawn_actor_from_class(unreal.Actor, unreal.Vector(0, 0, 0), _rot(0))
        _tag(a, "Props", p["mesh"], ["fl0wers_prop", "prop_" + p["prop"]])
        root = sds.k2_gather_subobject_data_for_instance(a)
        if not root:
            continue
        prm = unreal.AddNewSubobjectParams(
            parent_handle=root[0],
            new_class=unreal.HierarchicalInstancedStaticMeshComponent,
            blueprint_context=None,
        )
        h, _ = sds.add_new_subobject(prm)
        comp = lib.get_object(lib.get_data(h))
        comp.set_static_mesh(mesh)
        for i in p["instances"]:
            t = unreal.Transform(at(i["position"]), _rot(yaw(i["turn"])), unreal.Vector(1, 1, 1))
            comp.add_instance(t, True)
            n_inst += 1
        comp.set_editor_property("component_tags", [unreal.Name("prop_" + p["prop"])])
    return n_inst, n_baked


def _pcg_data(actors, here, at):
    """fl0wers_pcg.json -> two actors full of tagged splines that Unreal PCG graphs can read
    ("Get Spline Data" on the actor, filtered by component tag): building footprints
    (closed, at ground height; tags fl0wers_building, style_<name>, top_<cm>, levels_<n>,
    front_<edge>...) and road centre lines (fl0wers_road, class_<arterial|collector|local|path>,
    width_<cm>, bridge)."""
    path = os.path.join(here, "fl0wers_pcg.json")
    if not os.path.exists(path):
        return 0, 0
    with open(path, "r", encoding="utf-8") as f:
        pcg = json.load(f)

    def v(x, y, z):
        return at([100.0 * x, -100.0 * y, 100.0 * z])

    nb = nr = 0
    a, sds, parent = _spline_holder(actors, "PCG_Buildings")
    if parent is not None:
        for b in pcg.get("buildings", [])[:MAX_PCG_SPLINES]:
            if b.get("part"):
                continue
            z = b.get("ground_z", 0.0)
            pts = [v(p[0], p[1], z) for p in b["footprint"]]
            tags = ["fl0wers_building", "way_%s" % b["way"], "top_%d" % round(100 * (b["top_z"] - z))]
            if b.get("style"):
                tags.append("style_" + b["style"])
            if b.get("levels"):
                tags.append("levels_%d" % round(b["levels"]))
            if b.get("settled_year"):
                tags.append("settled_%d" % b["settled_year"])
            tags += ["front_%d" % e for e in b.get("front_edges", [])]
            _add_spline(sds, parent, pts, True, tags)
            nb += 1
    a, sds, parent = _spline_holder(actors, "PCG_Roads")
    if parent is not None:
        for r in pcg.get("roads", [])[:MAX_PCG_SPLINES]:
            pts = [v(p[0], p[1], p[2]) for p in r["line"]]
            if len(pts) < 2:
                continue
            tags = ["fl0wers_road", "class_" + r["class"], "width_%d" % round(100 * r["width_m"])]
            if r.get("bridge"):
                tags.append("bridge")
            if r.get("highway"):
                tags.append("highway_" + r["highway"])
            _add_spline(sds, parent, pts, False, tags)
            nr += 1
    return nb, nr


def main():
    here = _here()
    man_path = os.path.join(here, "fl0wers_unreal.json")
    with open(man_path, "r", encoding="utf-8") as f:
        man = json.load(f)
    _MADE_WITH["tag"] = "Made with Fl0wers %s" % man.get("fl0wers", "")
    glb = os.path.join(here, man.get("glb", "level.glb"))
    name = re.sub(r"[^A-Za-z0-9_]", "_", os.path.basename(here.rstrip("/\\"))) or "Level"
    dest = "/Game/Fl0wers/" + name

    _TILE["tag"] = "fl0wers_tile_" + name
    _TILE["folder"] = name
    actors = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
    with unreal.ScopedEditorTransaction("Fl0wers import"):
        _clear_previous(actors, _TILE["tag"])

        meshes = _import_glb(glb, dest)
        if not meshes:
            _warn("no static meshes came out of %s; is the glTF importer enabled?" % glb)
            return
        by_name = {}
        nanite_off = 0
        props = man.get("props", []) if PLACE_PROPS else []
        models, baked = {}, {}
        level_meshes = []
        for m in meshes:
            name, k = _prop_of(m.get_name(), props)
            if name is None:
                level_meshes.append(m)
            elif k is None:
                models[name] = m
            else:
                baked.setdefault(name, []).append((k, m))
        # paint, patches, wires and tree crowns get no collision (the manifest's no_collision):
        # as walkable faces they would only overlap the road or ground under them
        no_col = set(man.get("no_collision", []))
        for m in level_meshes:
            if _no_nanite(m):
                nanite_off += 1
            part = m.get_name()
            # (the asset is SM_<part>, and <part>__<cell> when the level is split into cells)
            quiet = re.sub(r"^(SM_)+", "", part).split("__")[0] in no_col
            if WALKABLE_COLLISION and not quiet:
                _walkable(m)
            elif nanite_off:
                unreal.EditorAssetLibrary.save_loaded_asset(m)
            a = actors.spawn_actor_from_object(m, unreal.Vector(0, 0, 0), _rot(0))
            if quiet:
                _no_collision(a, part)
            folder = "Interiors" if "interior_" in part else "Level"
            _tag(a, folder, part, ["part_" + part])
            by_name[part] = a
        _say("placed %d level parts from %s (Nanite switched off on %d)" % (len(level_meshes), dest, nanite_off))

        flip = _check_landing(by_name, man)

        def at(p, lift=0.0):
            return unreal.Vector(float(p[0]), float(p[1]) * flip, float(p[2]) + lift)

        def yaw(y):
            return y if flip > 0 else -y

        if props:
            try:
                ni, nb = _place_props(actors, props, models, baked, at, yaw)
                if ni:
                    _say("props: %d instances of %d models (Fl0wers/Props)" % (ni, len(models)))
                if nb:
                    _say("props: %d placed copies imported as separate meshes" % nb)
            except Exception as e:  # props are an extra; never fail the import over them
                _warn("props skipped: %s" % e)

        n = {"spawns": 0, "cover": 0, "loot": 0, "rooms": 0}
        if PLACE_SPAWNS:
            for i, s in enumerate(man.get("spawns", [])):
                a = actors.spawn_actor_from_class(
                    unreal.PlayerStart, at(s["pos"], PLAYER_START_LIFT_CM), _rot(yaw(s["yaw"]))
                )
                _tag(a, "Spawns", "Spawn_%02d" % i, ["fl0wers_spawn"])
                n["spawns"] += 1
        for key, on, folder in (("cover", PLACE_COVER, "Cover"), ("loot", PLACE_LOOT, "Loot")):
            if not on:
                continue
            if len(man.get(key, [])) > MAX_MARKERS_PER_KIND:
                _say("%d %s points kept in the manifest only (more than %d)" % (len(man[key]), key, MAX_MARKERS_PER_KIND))
                continue
            for i, c in enumerate(man.get(key, [])):
                a = actors.spawn_actor_from_class(
                    unreal.TargetPoint, at(c["pos"]), _rot(yaw(c["yaw"]))
                )
                kind = str(c.get("kind") or key)
                _tag(
                    a,
                    folder + "/" + kind,
                    "%s_%s_%d" % (folder, kind, i),
                    ["fl0wers_" + key, key + "_" + kind, "way_%s" % c.get("way")],
                )
                n[key] += 1
        if PLACE_ROOMS and len(man.get("rooms", [])) > MAX_MARKERS_PER_KIND:
            _say("%d rooms kept in the manifest only (more than %d)" % (len(man["rooms"]), MAX_MARKERS_PER_KIND))
        elif PLACE_ROOMS:
            for i, r in enumerate(man.get("rooms", [])):
                a = actors.spawn_actor_from_class(unreal.TargetPoint, at(r["centre"]), _rot(0))
                kind = re.sub(r"[^A-Za-z0-9_]", "_", str(r.get("kind", "room")))
                _tag(
                    a,
                    "Rooms/way_%s" % r.get("way"),
                    "Room_%s_%d" % (kind, i),
                    ["fl0wers_room", "room_" + kind, "way_%s" % r.get("way")],
                )
                n["rooms"] += 1

        nav = man.get("nav_bounds")
        if ADD_NAVMESH and nav:
            c = _centre(nav)
            size = [nav["max"][i] - nav["min"][i] for i in range(3)]
            a = actors.spawn_actor_from_class(unreal.NavMeshBoundsVolume, at(c), _rot(0))
            # The volume's default brush is a 200 cm cube.
            a.set_actor_scale3d(unreal.Vector(size[0] / 200.0, size[1] / 200.0, size[2] / 200.0))
            _tag(a, "Navigation", "NavMeshBounds", ["fl0wers_nav"])

        if IMPORT_PCG_SPLINES:
            try:
                nb, nr = _pcg_data(actors, here, at)
                if nb or nr:
                    _say("PCG data: %d building footprints and %d road lines as tagged splines (Fl0wers/PCG)" % (nb, nr))
            except Exception as e:  # PCG data is an extra; never fail the import over it
                _warn("PCG splines skipped: %s" % e)

        if ADD_LIGHTS_IF_MISSING:
            has_sun = any(
                isinstance(a, unreal.DirectionalLight) for a in actors.get_all_level_actors()
            )
            if not has_sun:
                sun = actors.spawn_actor_from_class(
                    unreal.DirectionalLight,
                    unreal.Vector(0, 0, 5000),
                    unreal.Rotator(roll=0.0, pitch=-45.0, yaw=-30.0),
                )
                _tag(sun, "Lighting", "Sun", [], tile=False)
                # The sun drives the sky colour; the sky light keeps re-capturing the sky.
                _try_set(sun.get_component_by_class(unreal.DirectionalLightComponent), "atmosphere_sun_light", True)
                sky_light = actors.spawn_actor_from_class(unreal.SkyLight, unreal.Vector(0, 0, 0), _rot(0))
                _try_set(sky_light.get_component_by_class(unreal.SkyLightComponent), "real_time_capture", True)
                _tag(sky_light, "Lighting", "SkyLight", [], tile=False)
                _tag(actors.spawn_actor_from_class(unreal.SkyAtmosphere, unreal.Vector(0, 0, 0), _rot(0)), "Lighting", "Sky", [], tile=False)
                fog = actors.spawn_actor_from_class(unreal.ExponentialHeightFog, unreal.Vector(0, 0, 0), _rot(0))
                _tag(fog, "Lighting", "Fog", [], tile=False)

    _say(
        "done: %d spawns, %d cover, %d loot, %d rooms. Map data: %s"
        % (n["spawns"], n["cover"], n["loot"], n["rooms"], man.get("attribution", ""))
    )


main()
