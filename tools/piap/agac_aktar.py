# SPDX-License-Identifier: MIT OR Apache-2.0
"""Carry the trees of an existing PIAP city scene over to a scene Fl0wers rebuilt.

PIAP's city tool placed its trees from canopy data; Fl0wers' scene has its buildings in other
places (and slightly another map projection), so each tree is moved into Fl0wers' frame and
dropped where it would now stand in a building or outside the walkable area.

    python agac_aktar.py <eski_sahne.json> <yeni_sahne.json> <kutu s,w,n,e>

Reads <eski>_agac.bin and the new scene's walking grid; writes <yeni>_agac.bin (the old file
is kept as <yeni>_agac.bin.fl0wers). Both scenes must be cut from the same box.
"""
import base64
import json
import math
import struct
import sys
import zlib


def unpack(path):
    raw = open(path, "rb").read()
    return zlib.decompress(raw[4:])


def pack(raw):
    return struct.pack("<I", len(raw)) + zlib.compress(raw, 6)


def grid_of(j):
    """The walking grid: base64(zlib(one bit per 1 m cell, first bit high)), rows from the south."""
    g = j["Izgara"]
    bits = zlib.decompress(base64.b64decode(g["Veri"]))
    return g["G"], g["Y"], bits


def blocked(bits, k):
    return (bits[k >> 3] >> (7 - (k & 7))) & 1


def main():
    old_json, new_json, box = sys.argv[1], sys.argv[2], sys.argv[3]
    s, w, n, e = (float(v) for v in box.split(","))
    lat0, lon0 = (s + n) / 2, (w + e) / 2
    # PIAP's city tool: x = dlon * 111320 cos(lat0), y = dlat * 110540
    kx_p, ky_p = 111320 * math.cos(math.radians(lat0)), 110540.0
    # Fl0wers: a sphere of 6371008.8 m
    ky_f = 6371008.8 * math.pi / 180
    kx_f = ky_f * math.cos(math.radians(lat0))
    old = unpack(old_json[:-5] + "_agac.bin")
    assert old[:8] == b"PIAPAGC1", "not a PIAP tree file"
    count = struct.unpack_from("<I", old, 8)[0]
    G, Y, cells = grid_of(json.load(open(new_json, encoding="utf-8")))
    body = bytearray()
    kept = 0
    for k in range(count):
        x, y, kind, r10 = struct.unpack_from("<ffBB", old, 12 + 10 * k)
        # cm, y south -> metres north, PIAP frame -> lon/lat -> Fl0wers frame
        lon = lon0 + (x / 100) / kx_p
        lat = lat0 + (-y / 100) / ky_p
        nx, ny = (lon - lon0) * kx_f, (lat - lat0) * ky_f
        X, Yc = nx * 100, -ny * 100
        i = math.floor(nx + G / 2)
        j = math.floor(ny + Y / 2)
        if not (0 <= i < G and 0 <= j < Y) or blocked(cells, j * G + i):
            continue  # in a building, in water or outside the walkable area
        body += struct.pack("<ffBB", X, Yc, kind, r10)
        kept += 1
    out = new_json[:-5] + "_agac.bin"
    try:
        open(out + ".fl0wers", "wb").write(open(out, "rb").read())
    except OSError:
        pass
    open(out, "wb").write(pack(b"PIAPAGC1" + struct.pack("<I", kept) + bytes(body)))
    print(f"agac: {kept} of {count} trees carried over ({count - kept} would stand in a building or off the walkable area)")


if __name__ == "__main__":
    main()
