# SPDX-License-Identifier: MIT
r"""Fl0wers panel for the Unreal Editor: type a place, get the level in the open map.

Install: copy init_unreal.py, fl0wers_panel.py and fl0wers.exe into <Project>/Content/Python/
and restart the editor. Then: top menu Fl0wers > Fetch a real place.
Optional: a Mapillary access token in %APPDATA%\Fl0wers\mapillary_token.txt adds street
objects seen in street photos (lamps, benches, signs...). It lives outside the project on
purpose, so it is never packaged with the game or committed. These editor files and
fl0wers.exe are editor-only too: Unreal does not package Content/Python into game builds.
"""
import json
import math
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
    season = unreal.uproperty(str, meta={"DisplayName": "Mevsim: yaz / sonbahar / kış", "Category": "Fl0wers"})
    condition = unreal.uproperty(str, meta={"DisplayName": "Şehrin hâli: normal / eskimiş / terk edilmiş / kıyamet", "Category": "Fl0wers"})
    condition_level = unreal.uproperty(float, meta={"DisplayName": "Ne kadar (0-1)", "Category": "Fl0wers", "ClampMin": "0", "ClampMax": "1"})
    add_to_map = unreal.uproperty(bool, meta={"DisplayName": "Haritaya ekle (önceki yerler kalsın, yan yana hizalı)", "Category": "Fl0wers"})
    new_origin = unreal.uproperty(bool, meta={"DisplayName": "Yeni harita: başlangıç noktasını buraya taşı", "Category": "Fl0wers"})


_last = {"place": "", "latitude": 0.0, "longitude": 0.0, "radius_m": 250.0, "interiors": True,
         "interiors_radius_m": 150.0, "real_terrain": False, "add_to_map": True, "new_origin": False,
         "condition": "normal", "condition_level": 1.0, "season": "yaz"}


def ruin_args(values, seed=1):
    """--ruin options for the chosen condition (Turkish or English words both work)."""
    c = (values.get("condition") or "normal").strip().lower()
    kind = None
    if c.startswith(("eski", "aged", "old")):
        kind = "aged"
    elif c.startswith(("terk", "aband")):
        kind = "abandoned"
    elif c.startswith(("kıyam", "kiyam", "apoc", "post")):
        kind = "apocalyptic"
    out = []
    se = (values.get("season") or "").strip().lower()
    if se.startswith(("sonb", "güz", "guz", "autu", "fall")):
        out = ["--season", "autumn"]
    elif se.startswith(("kış", "kis", "wint")):
        out = ["--season", "winter"]
    if kind is None:
        return out
    lvl = max(0.0, min(1.0, float(values.get("condition_level", 1.0))))
    return out + ["--ruin", kind, "--ruin-level", "%.2f" % lvl, "--ruin-seed", str(seed)]

TILE = 500.0  # metres; every fetch is laid out on this grid from the map's origin
CHUNK = 250.0  # metres; each square is split into cells so World Partition streams them
R_EARTH = 6371008.8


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
    args += ruin_args(values)
    args += ["--unreal", out_dir]
    return args


def _saved_dir():
    return os.path.join(unreal.Paths.convert_relative_path_to_full(unreal.Paths.project_saved_dir()), "Fl0wers")


def _origin_file():
    return os.path.join(_saved_dir(), "origin.json")


def load_origin():
    try:
        with open(_origin_file(), encoding="utf-8") as f:
            return json.load(f)
    except Exception:
        return None


def save_origin(o):
    os.makedirs(_saved_dir(), exist_ok=True)
    with open(_origin_file(), "w", encoding="utf-8") as f:
        json.dump(o, f, indent=1)


def _user_dir():
    """Fl0wers' folder for this user, outside every project (same as the Mapillary token)."""
    base = os.environ.get("APPDATA") or os.path.join(os.path.expanduser("~"), ".config")
    return os.path.join(base, "Fl0wers" if os.environ.get("APPDATA") else "fl0wers")


def _credit_once():
    """A small 'Made with Fl0wers' request, added to the first 'ready' message only. Once it
    has been shown (and the dialog closed) it never comes back."""
    flag = os.path.join(_user_dir(), "credit_note_seen")
    if os.path.exists(flag):
        return ""
    try:
        os.makedirs(_user_dir(), exist_ok=True)
        open(flag, "w").close()
    except OSError:
        pass
    return ("\n\nMade with Fl0wers — oyununda ya da videonda kredi verirsen seviniriz 🙂"
            "\n(A 'Made with Fl0wers' credit is appreciated. Bu not bir daha gösterilmez.)")


def _env():
    """fl0wers.exe without its command-line credit note (the panel has its own, once)."""
    e = dict(os.environ)
    e["FL0WERS_NO_CREDIT"] = "1"
    return e


def _run(args):
    unreal.log("[Fl0wers] " + " ".join(args))
    flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    r = subprocess.run(args, capture_output=True, text=True, encoding="utf-8", errors="replace", creationflags=flags, env=_env())
    for line in (r.stdout or "").splitlines():
        unreal.log("[Fl0wers] " + line)
    if r.returncode != 0:
        raise RuntimeError((r.stderr or r.stdout or "fl0wers.exe failed").strip())
    return r.stdout


def locate(values):
    """The point asked for, as (lat, lon)."""
    if values["place"].strip():
        out = _run([_exe(), "locate", values["place"].strip()]).strip().splitlines()[0]
        la, lo = out.split(",")
        return float(la), float(lo)
    return values["latitude"], values["longitude"]


def tiles_for(origin, lat, lon, radius):
    """Grid squares (i, j) of TILE metres from the origin that the circle touches."""
    ky = R_EARTH * math.pi / 180.0
    kx = ky * math.cos(math.radians(origin["lat"]))
    x, y = (lon - origin["lon"]) * kx, (lat - origin["lat"]) * ky
    lo_i, hi_i = math.floor((x - radius) / TILE + 0.5), math.floor((x + radius) / TILE + 0.5)
    lo_j, hi_j = math.floor((y - radius) / TILE + 0.5), math.floor((y + radius) / TILE + 0.5)
    return [(i, j) for j in range(lo_j, hi_j + 1) for i in range(lo_i, hi_i + 1)]


def fetch_tiles(values):
    """Add the place to the map as grid squares that line up with earlier ones."""
    lat, lon = locate(values)
    origin = None if values.get("new_origin") else load_origin()
    tiles = tiles_for(origin or {"lat": lat, "lon": lon}, lat, lon, min(1500.0, max(30.0, values["radius_m"])))
    done = []
    with unreal.ScopedSlowTask(len(tiles) * 2 + 1, "Fl0wers: harita parçaları kuruluyor...") as task:
        task.make_dialog(True)
        for n, (i, j) in enumerate(tiles):
            if task.should_cancel():
                break
            task.enter_progress_frame(1, "Fl0wers: parça %d/%d (%d,%d) indiriliyor ve kuruluyor..." % (n + 1, len(tiles), i, j))
            o = origin or {"lat": lat, "lon": lon}
            org = "%.7f,%.7f" % (o["lat"], o["lon"]) + (",%.2f" % o["height"] if o.get("height") is not None else "")
            out_dir = os.path.join(_saved_dir(), ("tile_%d_%d" % (i, j)).replace("-", "m"))
            args = [_exe(), "build", "--origin", org, "--tile", "%d,%d" % (i, j), "--tile-size", "%.0f" % TILE,
                    "--chunk", "%.0f" % CHUNK]
            if values["interiors"]:
                args += ["--interiors-near", "%.7f,%.7f,%.0f" % (lat, lon, max(10.0, values["interiors_radius_m"]))]
            # the whole map is either on real ground or flat, as its first square was
            terrain = (origin.get("height") is not None) if origin else values["real_terrain"]
            if terrain:
                args += ["--terrain", "auto"]
            args += ruin_args(values, (i * 73856093 ^ j * 19349663) & 0x7FFFFFFF)
            args += ["--unreal", out_dir]
            _run(args)
            if origin is None:
                # the first square fixes the map's origin (and its ground height) for good
                man = json.load(open(os.path.join(out_dir, "fl0wers_unreal.json"), encoding="utf-8"))
                origin = {"lat": lat, "lon": lon, "height": man.get("origin_height_m"), "tile_m": TILE}
                save_origin(origin)
            task.enter_progress_frame(1, "Fl0wers: parça %d/%d Unreal'a aktarılıyor..." % (n + 1, len(tiles)))
            runpy.run_path(os.path.join(out_dir, "fl0wers_unreal_import.py"), init_globals={"FL0WERS_PACKAGE_DIR": out_dir}, run_name="__fl0wers__")
            done.append(out_dir)
    return done


def new_world(path=None):
    """A new World Partition (open world) level, with the map origin reset, so a big map
    built square by square only loads the cells near the player."""
    les = unreal.get_editor_subsystem(unreal.LevelEditorSubsystem)
    if path is None:
        n = 1
        while unreal.EditorAssetLibrary.does_asset_exist("/Game/Fl0wers/Maps/World_%d" % n):
            n += 1
        path = "/Game/Fl0wers/Maps/World_%d" % n
    ok = False
    try:
        ok = bool(les.new_level(path, True))  # UE 5.1+: is_partitioned_world
    except TypeError:
        ok = False
    if not ok:
        ok = bool(les.new_level_from_template(path, "/Engine/Maps/Templates/OpenWorld"))
        if ok:  # the template brings a landscape; Fl0wers brings its own ground
            actors = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
            for a in actors.get_all_level_actors():
                if "Landscape" in a.get_class().get_name():
                    actors.destroy_actor(a)
    try:
        os.remove(_origin_file())
    except OSError:
        pass
    unreal.log("[Fl0wers] new map %s (world partition: %s)" % (path, "yes" if ok else "no"))
    return path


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
        r = subprocess.run(args, capture_output=True, text=True, encoding="utf-8", errors="replace", creationflags=flags, env=_env())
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
        if values.get("add_to_map"):
            done = fetch_tiles(values)
            msg = "Hazır: %d parça eklendi (Outliner > Fl0wers).\nBaşlangıç noktası: %s" % (len(done), _origin_file())
        else:
            out = fetch_and_place(values)
            msg = "Hazır. Bölüm 'Fl0wers' klasöründe.\nDosyalar: " + out
        unreal.EditorDialog.show_message("Fl0wers", msg + _credit_once(), unreal.AppMsgType.OK)
    except Exception as e:
        unreal.log_error("[Fl0wers] %s" % e)
        unreal.EditorDialog.show_message("Fl0wers", "Olmadı:\n%s" % e, unreal.AppMsgType.OK)
