# SPDX-License-Identifier: MIT OR Apache-2.0
"""How well do heights measured from Copernicus GLO-30 itself (surface minus the ground
under the building, cleaned as fl0wers does) match the heights the map already has?
Commercial use of GLO-30 is allowed. Usage: ndsm_eval.py <map.osm> <GLO-30 tile.tif> [gba heights.json]"""
import sys, json, math, re, xml.etree.ElementTree as ET
import numpy as np, tifffile
from scipy import ndimage

osm, tif = sys.argv[1], sys.argv[2]
t = tifffile.TiffFile(tif); p = t.pages[0]
raw = p.asarray().astype(np.float64)
sc = p.tags['ModelPixelScaleTag'].value; tp = p.tags['ModelTiepointTag'].value
lon0, lat0, px, py = tp[3], tp[4], sc[0], sc[1]
root = ET.parse(osm).getroot()
nodes = {n.get('id'): (float(n.get('lat')), float(n.get('lon'))) for n in root.iter('node')}
B = []
for w in root.iter('way'):
    tg = {x.get('k'): x.get('v') for x in w.iter('tag')}
    if 'building' not in tg: continue
    refs = [nd.get('ref') for nd in w.iter('nd')]
    if len(refs) < 4 or refs[0] != refs[-1] or not all(r in nodes for r in refs): continue
    B.append((w.get('id'), [nodes[r] for r in refs[:-1]], tg))
lats = [q[0] for _, r, _ in B for q in r]; lons = [q[1] for _, r, _ in B for q in r]
r0 = int((lat0 - max(lats)) / py) - 10; r1 = int((lat0 - min(lats)) / py) + 10
c0 = int((min(lons) - lon0) / px) - 10; c1 = int((max(lons) - lon0) / px) + 10
D = raw[r0:r1, c0:c1]
H, W = D.shape
my = 111320 * py; mx = my * math.cos(math.radians(lats[0]))
def cell_centre(r, c): return lat0 - (r0 + r + 0.5) * py, lon0 + (c0 + c + 0.5) * px
def inside(poly, q):
    cc = False
    for i in range(len(poly)):
        a, b = poly[i], poly[i - 1]
        if (a[0] > q[0]) != (b[0] > q[0]) and q[1] < (b[1] - a[1]) * (q[0] - a[0]) / (b[0] - a[0]) + a[1]: cc = not cc
    return cc
def dist(poly, q):
    best = 1e9
    for i in range(len(poly)):
        a, b = poly[i - 1], poly[i]
        ax, ay = (a[1] - q[1]) * 111320 * math.cos(math.radians(q[0])), (a[0] - q[0]) * 111320
        bx, by = (b[1] - q[1]) * 111320 * math.cos(math.radians(q[0])), (b[0] - q[0]) * 111320
        dx, dy = bx - ax, by - ay; l2 = dx * dx + dy * dy
        tt = 0 if l2 == 0 else max(0, min(1, -(ax * dx + ay * dy) / l2))
        best = min(best, math.hypot(ax + tt * dx, ay + tt * dy))
    return best
mask = np.zeros_like(D, bool)
cells_of = {}
for wid, ring, tg in B:
    la = [q[0] for q in ring]; lo = [q[1] for q in ring]
    ra = int((lat0 - max(la)) / py) - r0 - 2; rb = int((lat0 - min(la)) / py) - r0 + 2
    ca = int((min(lo) - lon0) / px) - c0 - 2; cb = int((max(lo) - lon0) / px) - c0 + 2
    mine = []
    for r in range(max(0, ra), min(H, rb + 1)):
        for c in range(max(0, ca), min(W, cb + 1)):
            q = cell_centre(r, c)
            if inside(ring, q) or dist(ring, q) < 12: mask[r, c] = True
            if inside(ring, q) or dist(ring, q) < 8: mine.append((r, c))
    cells_of[wid] = mine
k = max(1, round(40 / min(mx, my)))
opened = ndimage.grey_dilation(ndimage.grey_erosion(D, size=(2 * k + 1, 2 * k + 1)), size=(2 * k + 1, 2 * k + 1))
G = np.where(mask, np.minimum(D, opened), D)
for _ in range(400):
    P = np.pad(G, 1, mode='edge')
    avg = (P[:-2, 1:-1] + P[2:, 1:-1] + P[1:-1, :-2] + P[1:-1, 2:]) / 4
    G = np.where(mask, np.minimum(avg, D), D)
nd = D - G
est = {}
for wid, cells in cells_of.items():
    if cells:
        v = [nd[r, c] for r, c in cells]
        est[wid] = float(np.max(v))
truth = {}
for wid, ring, tg in B:
    h = None
    if 'height' in tg:
        try: h = float(re.sub('[^0-9.]', '', tg['height'].replace(',', '.')))
        except ValueError: pass
    elif 'building:levels' in tg:
        try: h = float(tg['building:levels']) * 3.0 + 1.0
        except ValueError: pass
    if h: truth[wid] = h
def report(name, e_of):
    pr = np.array([(truth[k], e_of[k]) for k in truth if k in e_of])
    e = pr[:, 1] - pr[:, 0]
    print(f'{name:28s} n={len(pr):3d} bias {e.mean():+.1f} m  MAE {np.abs(e).mean():.1f} m  RMSE {np.sqrt((e**2).mean()):.1f} m  corr {np.corrcoef(pr[:,0], pr[:,1])[0,1]:.2f}  within 3 m {int((np.abs(e)<=3).sum())}/{len(pr)}')
    return pr
pr = report('GLO-30 surface - ground (max)', est)
# a straight scale fix fitted on half, tested on the other half
idx = np.arange(len(pr)); tr, te = idx % 2 == 0, idx % 2 == 1
a, b = np.polyfit(pr[tr, 1], pr[tr, 0], 1)
e = a * pr[te, 1] + b - pr[te, 0]
print(f'{"  same, linear fix (held out)":28s} n={te.sum():3d} MAE {np.abs(e).mean():.1f} m  RMSE {np.sqrt((e**2).mean()):.1f} m  (h = {a:.2f} * est + {b:.1f})')
if len(sys.argv) > 3:
    report('GBA (CC BY-NC)', json.load(open(sys.argv[3]))['buildings'])
