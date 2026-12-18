# SPDX-License-Identifier: MIT OR Apache-2.0
"""Stand-in for Unreal's Python module: enough to run the Fl0wers import script outside UE.
Its glTF 'importer' reads the real GLB and moves positions as UE does: (x, z, y) * 100."""
import json, os, struct
MIRROR = os.environ.get("STUB_MIRROR") == "1"
LOG = []
def log(m): LOG.append(("log", m)); print("LOG", m)
def log_warning(m): LOG.append(("warn", m)); print("WARN", m)
class Name(str): pass
class Vector:
    def __init__(self, x=0.0, y=0.0, z=0.0): self.x, self.y, self.z = float(x), float(y), float(z)
    def __repr__(self): return "V(%.0f,%.0f,%.0f)" % (self.x, self.y, self.z)
class Rotator:
    def __init__(self, roll=0.0, pitch=0.0, yaw=0.0): self.roll, self.pitch, self.yaw = roll, pitch, yaw
class _Props:
    def set_editor_property(self, k, v): self.__dict__["_p_" + k] = v
    def get_editor_property(self, k): return self.__dict__.get("_p_" + k)
class CollisionTraceFlag: CTF_USE_COMPLEX_AS_SIMPLE = "complex_as_simple"
class CollisionEnabled: NO_COLLISION = "no_collision"; QUERY_AND_PHYSICS = "query_and_physics"
class StaticMeshComponent(_Props):
    def __init__(self): self.collision = CollisionEnabled.QUERY_AND_PHYSICS
    def set_collision_enabled(self, c): self.collision = c
class BodySetup(_Props): pass
class NaniteSettings(_Props):
    def __init__(self):
        self.set_editor_property("enabled", True)
class StaticMesh(_Props):
    def __init__(self, name, pts):
        self.name, self.pts = name, pts
        self.set_editor_property("body_setup", BodySetup())
        self.set_editor_property("nanite_settings", NaniteSettings())
    def get_name(self): return self.name
class AssetImportTask(_Props): pass
ASSETS = {}
def _read_glb(path):
    b = open(path, "rb").read()
    jl = struct.unpack_from("<I", b, 12)[0]
    j = json.loads(b[20:20 + jl]); off = 20 + jl
    bl = struct.unpack_from("<I", b, off)[0]; binc = b[off + 8: off + 8 + bl]
    # like UE 5.7's glTF import into assets (checked in the editor): one static mesh per node
    # that has a mesh, named after the node ("." -> "_"), with the node's transform baked in
    out = []
    for node in j["nodes"]:
        if "mesh" not in node:
            continue
        t = node.get("translation", [0, 0, 0]); q = node.get("rotation", [0, 0, 0, 1])
        x, y, z, w = q
        r = [[1 - 2 * (y * y + z * z), 2 * (x * y - z * w), 2 * (x * z + y * w)],
             [2 * (x * y + z * w), 1 - 2 * (x * x + z * z), 2 * (y * z - x * w)],
             [2 * (x * z - y * w), 2 * (y * z + x * w), 1 - 2 * (x * x + y * y)]]
        pts = []
        for prim in j["meshes"][node["mesh"]]["primitives"]:
            acc = j["accessors"][prim["attributes"]["POSITION"]]; bv = j["bufferViews"][acc["bufferView"]]
            o = bv.get("byteOffset", 0) + acc.get("byteOffset", 0)
            for i in range(acc["count"]):
                v = struct.unpack_from("<3f", binc, o + 12 * i)
                pts.append(tuple(sum(r[a][b] * v[b] for b in range(3)) + t[a] for a in range(3)))
        out.append((node["name"].replace(".", "_"), pts))
    return out
class _Tools:
    def import_asset_tasks(self, tasks):
        for t in tasks:
            paths = []
            for name, pts in _read_glb(t.get_editor_property("filename")):
                ue = [(x * 100, (-1 if MIRROR else 1) * z * 100, y * 100) for x, y, z in pts]
                p = t.get_editor_property("destination_path") + "/SM_" + name
                ASSETS[p] = StaticMesh("SM_" + name, ue); paths.append(p)
            t.set_editor_property("imported_object_paths", paths)
class AssetToolsHelpers:
    @staticmethod
    def get_asset_tools(): return _Tools()
class EditorAssetLibrary:
    saved = 0
    @staticmethod
    def load_asset(p): return ASSETS[p]
    @staticmethod
    def list_assets(d, recursive=True): return [p for p in ASSETS if p.startswith(d)]
    @staticmethod
    def save_loaded_asset(a): EditorAssetLibrary.saved += 1; return True
class Actor(_Props):
    def __init__(self, cls, loc, rot, mesh=None):
        self.cls, self.loc, self.rot, self.mesh = cls, loc, rot, mesh
        self.static_mesh_component = StaticMeshComponent()
        self.set_editor_property("tags", [])
    def set_actor_label(self, l): self.label = l
    def set_folder_path(self, f): self.folder = f
    def set_actor_scale3d(self, s): self.scale = s
    def get_actor_bounds(self, only_colliding):
        xs = [p[0] for p in self.mesh.pts]; ys = [p[1] for p in self.mesh.pts]; zs = [p[2] for p in self.mesh.pts]
        c = Vector((min(xs)+max(xs))/2, (min(ys)+max(ys))/2, (min(zs)+max(zs))/2)
        return c, Vector((max(xs)-min(xs))/2, (max(ys)-min(ys))/2, (max(zs)-min(zs))/2)
class _Comp(_Props): pass
class DirectionalLightComponent(_Comp): pass
class SkyLightComponent(_Comp): pass
def _get_comp(self, cls):
    c = self.__dict__.setdefault("_comps", {})
    return c.setdefault(cls, cls())
Actor.get_component_by_class = _get_comp
class ExponentialHeightFog(Actor): pass
class PlayerStart(Actor): pass
class TargetPoint(Actor): pass
class NavMeshBoundsVolume(Actor): pass
class DirectionalLight(Actor): pass
class SkyLight(Actor): pass
class SkyAtmosphere(Actor): pass
class EditorActorSubsystem:
    level = []
    def spawn_actor_from_object(self, obj, loc, rot):
        a = Actor(type(obj), loc, rot, obj); self.level.append(a); return a
    def spawn_actor_from_class(self, cls, loc, rot):
        a = cls(cls, loc, rot); self.level.append(a); return a
    def get_all_level_actors(self): return list(self.level)
    def destroy_actor(self, a): self.level.remove(a); return True
_SUB = EditorActorSubsystem()
def get_editor_subsystem(cls): return _SUB
class ScopedEditorTransaction:
    def __init__(self, name): pass
    def __enter__(self): return self
    def __exit__(self, *a): return False

# --- subobjects (spline components for the PCG data) ---
class SceneComponent(_Comp): pass
class SplineComponent(_Comp):
    def set_spline_points(self, pts, space, update=True):
        assert pts and all(isinstance(p, Vector) for p in pts)
        self.points = pts
    def set_closed_loop(self, closed, update=True): self.closed = closed
    def set_spline_point_type(self, i, t, update=True): assert 0 <= i < len(self.points)
    def update_spline(self): pass
class SplineCoordinateSpace: WORLD = "world"
class Transform:
    def __init__(self, location=None, rotation=None, scale=None):
        self.location, self.rotation, self.scale = location, rotation, scale
INSTANCED = []
class HierarchicalInstancedStaticMeshComponent(_Comp):
    def __init__(self): self.mesh, self.instances = None, []; INSTANCED.append(self)
    def set_static_mesh(self, m): assert isinstance(m, StaticMesh); self.mesh = m; return True
    def add_instance(self, t, world_space=False):
        assert isinstance(t, Transform) and isinstance(t.location, Vector) and isinstance(t.rotation, Rotator)
        self.instances.append(t); return len(self.instances) - 1
class SplinePointType: LINEAR = "linear"
class AddNewSubobjectParams(_Props):
    def __init__(self, parent_handle=None, new_class=None, blueprint_context=None):
        self.parent_handle, self.new_class = parent_handle, new_class
class _Handle:
    def __init__(self, obj): self.obj = obj
SPLINES = []
class SubobjectDataSubsystem:
    def k2_gather_subobject_data_for_instance(self, actor): return [_Handle(actor)]
    def add_new_subobject(self, params):
        c = params.new_class()
        if params.new_class is SplineComponent:
            SPLINES.append(c)
        return _Handle(c), ""
class SubobjectDataBlueprintFunctionLibrary:
    @staticmethod
    def get_data(h): return h
    @staticmethod
    def get_object(d): return d.obj
_ENG = SubobjectDataSubsystem()
def get_engine_subsystem(cls): return _ENG
