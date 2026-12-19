# SPDX-License-Identifier: MIT OR Apache-2.0
"""Dry-run the Unreal import script outside Unreal, against a stand-in `unreal` module
(unreal_stub/unreal.py) whose glTF importer reads the real GLB the way UE does.

    cargo run --release -p fl0wers-cli -- build examples/ornek_mahalle.osm --height-grid off --unreal /tmp/ue
    python3 tools/engine-test/check_unreal.py /tmp/ue

Checks: everything is placed, the ground lands where the markers expect it, a second run
replaces the first instead of doubling it, and a mirroring importer is caught.
"""
import collections
import os
import runpy
import subprocess
import sys

here = os.path.dirname(os.path.abspath(__file__))
pkg = os.path.abspath(sys.argv[1])
script = os.path.join(pkg, "fl0wers_unreal_import.py")

if os.environ.get("CHILD") != "1":
    for mirror in ("0", "1"):
        env = dict(os.environ, CHILD="1", STUB_MIRROR=mirror)
        subprocess.run([sys.executable, "-I", os.path.abspath(__file__), pkg], env=env, check=True)
    print("unreal script: OK")
    sys.exit(0)

sys.path.insert(0, os.path.join(here, "unreal_stub"))
import unreal  # noqa: E402

runpy.run_path(script, run_name="__main__")
first = len(unreal._SUB.level)
runpy.run_path(script, run_name="__main__")
level = unreal._SUB.level
kinds = collections.Counter(a.cls.__name__ for a in level)
assert len(level) == first, "second run doubled the actors"
assert kinds["PlayerStart"] > 0 and kinds["NavMeshBoundsVolume"] == 1, kinds
# every Fl0wers actor carries the credit tag (editor only)
def _tags(a):
    return [str(t) for t in (a.get_editor_property("tags") or [])]
fl = [a for a in level if "fl0wers" in _tags(a)]
assert fl and all(any(t.startswith("Made with Fl0wers ") for t in _tags(a)) for a in fl), "credit tag missing"
warns = [m for k, m in unreal.LOG if k == "warn"]
if os.environ.get("STUB_MIRROR") == "1":
    assert any("mirrored" in w for w in warns), warns
else:
    assert not warns, warns
# props: one instanced component per model, an instance per placed copy, none at the origin
import json  # noqa: E402
man = json.load(open(os.path.join(pkg, "fl0wers_unreal.json"), encoding="utf-8"))
models = man.get("props", [])
want = sum(len(p["instances"]) for p in models)
last_run = unreal.INSTANCED[len(unreal.INSTANCED) - len(models):] if models else []
assert sum(len(c.instances) for c in last_run) == want, ([len(c.instances) for c in last_run], want)
assert len([a for a in level if "fl0wers_prop" in _tags(a)]) == len(models)
assert not any(a.mesh is not None and a.mesh.get_name().startswith("SM_prop_") for a in level), "prop mesh spawned at the origin"
# paint, patches, wires and tree crowns have their collision off; nothing else does
import re  # noqa: E402
off = set(man.get("no_collision", []))
for a in level:
    if a.mesh is None:
        continue
    base = re.sub(r"^(SM_)+", "", a.mesh.get_name()).split("__")[0]
    quiet = a.static_mesh_component.collision == unreal.CollisionEnabled.NO_COLLISION
    assert quiet == (base in off), (base, quiet)
assert "ground" not in off, off
print(dict(kinds), "props", want)
