"""Fl0wers panel for the Unreal Editor: type a place, get the level in the open map.

Install: copy init_unreal.py, fl0wers_panel.py and fl0wers.exe into <Project>/Content/Python/
and restart the editor. Then: top menu Fl0wers > Fetch a real place.
Optional: a mapillary_token.txt next to them (a Mapillary access token) adds street objects
seen in street photos (lamps, benches, signs...). Keep that file out of version control.
"""
import os
import re
import runpy
import subprocess

import unreal

HERE = os.path.dirname(os.path.abspath(__file__))


@unreal.uclass()
class Fl0wersRequest(unreal.Object):
    place = unreal.uproperty(str, meta={"DisplayName": "Yer adı (örn. Kızılay, Ankara)", "Category": "Fl0wers"})
    latitude = unreal.uproperty(float, meta={"DisplayName": "Enlem (yer adı boşsa)", "Category": "Fl0wers"})
    longitude = unreal.uproperty(float, meta={"DisplayName": "Boylam (yer adı boşsa)", "Category": "Fl0wers"})
    radius_m = unreal.uproperty(float, meta={"DisplayName": "Yarıçap (metre, 30-1000)", "Category": "Fl0wers", "ClampMin": "30", "ClampMax": "1000"})
    interiors = unreal.uproperty(bool, meta={"DisplayName": "İç mekânlar (merdiven, odalar, dükkânlar)", "Category": "Fl0wers"})
    interiors_radius_m = unreal.uproperty(float, meta={"DisplayName": "İç mekân yarıçapı (metre, ortadan)", "Category": "Fl0wers"})
    real_terrain = unreal.uproperty(bool, meta={"DisplayName": "Gerçek arazi yükseklikleri", "Category": "Fl0wers"})


_last = {"place": "", "latitude": 0.0, "longitude": 0.0, "radius_m": 250.0, "interiors": True,
         "interiors_radius_m": 150.0, "real_terrain": False}


def _exe():
    for name in ("fl0wers.exe", "fl0wers"):
        p = os.path.join(HERE, name)
        if os.path.exists(p):
            return p
    raise RuntimeError("fl0wers.exe bulunamadı: %s klasörüne koyun" % HERE)


def _slug(text):
    s = text.lower()
    for a, b in (("ı", "i"), ("ğ", "g"), ("ü", "u"), ("ş", "s"), ("ö", "o"), ("ç", "c"), ("İ", "i")):
        s = s.replace(a, b)
    s = re.sub(r"[^a-z0-9]+", "_", s).strip("_")
    return (s or "yer")[:40]


def build_args(values, out_dir):
    """Command line for fl0wers.exe from the panel values."""
    args = [_exe(), "build"]
    if values["place"].strip():
        args += ["--place", values["place"].strip()]
    else:
        args += ["--at", "%.6f,%.6f" % (values["latitude"], values["longitude"])]
    args += ["--radius", "%.0f" % min(1000.0, max(30.0, values["radius_m"]))]
    if values["interiors"]:
        args += ["--interiors-around", "%.0f" % max(10.0, values["interiors_radius_m"])]
    if values["real_terrain"]:
        args += ["--terrain", "auto"]
    args += ["--unreal", out_dir]
    return args


def fetch_and_place(values):
    """Build the place with fl0wers.exe and import it into the open level. Returns the folder."""
    name = _slug(values["place"]) if values["place"].strip() else "yer_%.4f_%.4f" % (values["latitude"], values["longitude"])
    name = name.replace(".", "_").replace("-", "m")
    out_dir = os.path.join(unreal.Paths.convert_relative_path_to_full(unreal.Paths.project_saved_dir()), "Fl0wers", name)
    args = build_args(values, out_dir)
    unreal.log("[Fl0wers] " + " ".join(args))
    with unreal.ScopedSlowTask(3, "Fl0wers: harita indiriliyor ve bölüm kuruluyor...") as task:
        task.make_dialog(True)
        task.enter_progress_frame(1)
        flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
        env = dict(os.environ)
        tok = os.path.join(HERE, "mapillary_token.txt")  # optional: street objects from photos
        if os.path.exists(tok):
            env["FL0WERS_MAPILLARY_TOKEN_FILE"] = tok
        r = subprocess.run(args, capture_output=True, text=True, encoding="utf-8", errors="replace", creationflags=flags, env=env)
        for line in (r.stdout or "").splitlines():
            unreal.log("[Fl0wers] " + line)
        if r.returncode != 0:
            raise RuntimeError((r.stderr or r.stdout or "fl0wers.exe failed").strip())
        task.enter_progress_frame(1, "Fl0wers: Unreal'a aktarılıyor...")
        runpy.run_path(os.path.join(out_dir, "fl0wers_unreal_import.py"), init_globals={"FL0WERS_PACKAGE_DIR": out_dir}, run_name="__fl0wers__")
        task.enter_progress_frame(1)
    return out_dir


def open_panel():
    req = Fl0wersRequest()
    for k, v in _last.items():
        req.set_editor_property(k, v)
    try:
        ok = unreal.EditorDialog.show_object_details_view("Fl0wers: gerçek bir yeri getir", req, None)
    except TypeError:
        ok = unreal.EditorDialog.show_object_details_view("Fl0wers: gerçek bir yeri getir", req)
    if not ok:
        return
    values = {k: req.get_editor_property(k) for k in _last}
    _last.update(values)
    if not values["place"].strip() and values["latitude"] == 0.0 and values["longitude"] == 0.0:
        unreal.EditorDialog.show_message("Fl0wers", "Bir yer adı ya da enlem/boylam yazın.", unreal.AppMsgType.OK)
        return
    try:
        out = fetch_and_place(values)
        unreal.EditorDialog.show_message("Fl0wers", "Hazır. Bölüm 'Fl0wers' klasöründe.\nDosyalar: " + out, unreal.AppMsgType.OK)
    except Exception as e:
        unreal.log_error("[Fl0wers] %s" % e)
        unreal.EditorDialog.show_message("Fl0wers", "Olmadı:\n%s" % e, unreal.AppMsgType.OK)
