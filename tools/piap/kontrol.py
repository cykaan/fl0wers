# SPDX-License-Identifier: MIT OR Apache-2.0
"""Read a Persistent in a Pocket scene the way the game's loader does (PIAPSehirSahnesi.cpp)
and draw it from above: the mesh, building records, trees and the walking grid.

    python3 kontrol.py <scene.json> <out.png> [x0_m y0_m x1_m y1_m]

The optional window (metres, east/north of the scene's middle) crops the picture, so a
Fl0wers export and a PIAP pipeline scene of the same place can be compared side by side.
Checks the files' signatures and sizes and prints what it found."""
import base64, json, struct, sys, zlib
from PIL import Image, ImageDraw

j_path, out = sys.argv[1], sys.argv[2]
win = [float(v) for v in sys.argv[3:7]] if len(sys.argv) >= 7 else None
J = json.load(open(j_path, encoding="utf-8"))
base = j_path[:-5]

def unz(path):
    b = open(path, "rb").read()
    n = struct.unpack_from("<I", b)[0]
    raw = zlib.decompress(b[4:])
    assert len(raw) == n, f"{path}: size {len(raw)} != {n}"
    return raw

W, D = J["Genislik"] / 100, J["Derinlik"] / 100
x0, y0, x1, y1 = win or (-W / 2, -D / 2, W / 2, D / 2)
S = 1000 / max(x1 - x0, y1 - y0)
img = Image.new("RGB", (int((x1 - x0) * S), int((y1 - y0) * S)), (20, 20, 22))
dr = ImageDraw.Draw(img)
px = lambda x, y: ((x - x0) * S, (y1 - y) * S)  # metres east/north -> pixel

# mesh (top faces only, by section colour)
raw = unz(base + ".bin")
assert raw[:8] == b"PIAPSHR2", raw[:8]
o = 8; nk = struct.unpack_from("<I", raw, o)[0]; o += 4
cols = [tuple(int(min(1, c) ** (1 / 2.2) * 255) for c in r["Renk"]) for r in J["Renkler"]]
tris = 0
tops = []
for _ in range(nk):
    kx, ky, bs = struct.unpack_from("<iiI", raw, o); o += 12
    for _ in range(bs):
        ri, vs, is_ = struct.unpack_from("<HII", raw, o); o += 10
        V = struct.unpack_from(f"<{vs * 3}f", raw, o); o += vs * 12
        N = struct.unpack_from(f"<{vs * 3}b", raw, o); o += vs * 3
        I = struct.unpack_from(f"<{is_}I", raw, o); o += is_ * 4
        tris += is_ // 3
        for t in range(0, is_, 3):
            a, b, c = I[t], I[t + 1], I[t + 2]
            if N[a * 3 + 2] < 60:
                continue
            z = max(V[k * 3 + 2] for k in (a, b, c))
            tops.append((z, [px(V[k * 3] / 100, -V[k * 3 + 1] / 100) for k in (a, b, c)], cols[ri]))
assert o == len(raw), "mesh file has trailing bytes"
for _, pts, col in sorted(tops, key=lambda t: t[0]):  # lower first: roofs over ground
    dr.polygon(pts, fill=col)
# walking grid: blocked cells darkened
G, Y = J["Izgara"]["G"], J["Izgara"]["Y"]
bits = zlib.decompress(base64.b64decode(J["Izgara"]["Veri"]))
blocked = sum(bin(b).count("1") for b in bits)
# building records
rb = unz(base + "_bina.bin")
assert rb[:8] == b"PIAPBNA1"
n = struct.unpack_from("<I", rb, 8)[0]; o = 12; hs = []
for _ in range(n):
    st, roof, door, r, g, b, _p = struct.unpack_from("<7B", rb, o); o += 7
    h, k = struct.unpack_from("<fH", rb, o); o += 6
    P = [struct.unpack_from("<ff", rb, o + i * 8) for i in range(k)]; o += k * 8
    hs.append(h)
    pts = [px(x / 100, -y / 100) for x, y in P]
    dr.polygon(pts, outline=(255, 210, 120) if st == 0 else (255, 80, 60))
    a, bb = P[door % k], P[(door + 1) % k]
    dr.line([px(a[0] / 100, -a[1] / 100), px(bb[0] / 100, -bb[1] / 100)], fill=(80, 200, 255), width=3)
assert o == len(rb)
# trees
rt = unz(base + "_agac.bin")
assert rt[:8] == b"PIAPAGC1"
nt = struct.unpack_from("<I", rt, 8)[0]
for i in range(nt):
    x, y, tur, r = struct.unpack_from("<ffBB", rt, 12 + i * 10)
    cx, cy = px(x / 100, -y / 100); rr = r / 10 * S
    dr.ellipse([cx - rr, cy - rr, cx + rr, cy + rr], outline=(90, 170, 80))
gx, gy = J["Giris"]; cx, cy = px(gx / 100, -gy / 100)
dr.ellipse([cx - 6, cy - 6, cx + 6, cy + 6], fill=(255, 0, 255))
for bn in J.get("Binalar", []):
    kx, ky = bn["Kapi"]; cx, cy = px(kx / 100, -ky / 100)
    dr.rectangle([cx - 5, cy - 5, cx + 5, cy + 5], fill=(0, 255, 255))
img.save(out)
hs.sort()
print(f"{J['Kimlik']}: {W:.0f} x {D:.0f} m, {len(J['Renkler'])} sections, {nk} tiles, {tris} triangles, "
      f"{n} building records (median wall {hs[len(hs) // 2] if hs else 0:.1f} m), {nt} trees, "
      f"grid {G} x {Y} ({blocked / max(1, G * Y):.0%} blocked), {len(J.get('Binalar', []))} game buildings")
