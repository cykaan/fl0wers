# SPDX-License-Identifier: AGPL-3.0-or-later
"""Make contact sheets for hand-labelling building types from street panoramas.

usage: label_sheets.py <area.osm> <meta.json> <img_dir> <out_dir>
For every building, the panorama that sees it best (near, frontal, not hidden behind
another building) is cropped around the building, with its map outline drawn on it.
Writes sheet_XX.jpg (numbered crops) and index.json (number -> way id, pano)."""
import sys, json, math, os, subprocess
import xml.etree.ElementTree as ET
import numpy as np
from PIL import Image, ImageDraw

osm, meta_p, img_dir, out = sys.argv[1:5]
os.makedirs(out, exist_ok=True)
root = ET.parse(osm).getroot()
nodes = {n.get('id'): (float(n.get('lat')), float(n.get('lon'))) for n in root.iter('node')}
lat0 = np.mean([v[0] for v in nodes.values()]); lon0 = np.mean([v[1] for v in nodes.values()])
KY = 6371008.8 * math.pi / 180; KX = KY * math.cos(math.radians(lat0))
xy = lambda la, lo: np.array([(lo - lon0) * KX, (la - lat0) * KY])

B = []
for w in root.iter('way'):
    t = {x.get('k'): x.get('v') for x in w.iter('tag')}
    if 'building' not in t:
        continue
    refs = [nd.get('ref') for nd in w.iter('nd')]
    if len(refs) < 4 or refs[0] != refs[-1] or any(r not in nodes for r in refs):
        continue
    ring = [xy(*nodes[r]) for r in refs[:-1]]
    try:
        h = float((t.get('height', '') + ' x').split()[0])
    except ValueError:
        try:
            h = float(t.get('building:levels')) * 3.0
        except (TypeError, ValueError):
            h = 10.0
    B.append({'id': w.get('id'), 'tags': t, 'ring': ring, 'h': h})

def rod(r):
    r = np.asarray(r, float); th = np.linalg.norm(r)
    if th < 1e-12: return np.eye(3)
    k = r / th; K = np.array([[0, -k[2], k[1]], [k[2], 0, -k[0]], [-k[1], k[0], 0]])
    return np.eye(3) + math.sin(th) * K + (1 - math.cos(th)) * K @ K

cams = []
for m in json.load(open(meta_p)):
    lo, la = m['computed_geometry']['coordinates']
    p = xy(la, lo)
    cams.append({'id': m['id'], 'C': np.array([p[0], p[1], 2.3]), 'R': rod(m['computed_rotation']), 'who': m.get('creator', {}).get('username', ''), 'url': m.get('thumb_2048_url')})

EDGES = [(b['id'], b['ring'][i], b['ring'][(i + 1) % len(b['ring'])]) for b in B for i in range(len(b['ring']))]
def hidden(c, p, own):
    for bid, a, b in EDGES:
        if bid == own: continue
        d1 = p - c; d2 = b - a; den = d1[0] * d2[1] - d1[1] * d2[0]
        if abs(den) < 1e-9: continue
        t = ((a[0] - c[0]) * d2[1] - (a[1] - c[1]) * d2[0]) / den; u = ((a[0] - c[0]) * d1[1] - (a[1] - c[1]) * d1[0]) / den
        if 0.02 < t < 0.98 and 0 <= u <= 1: return True
    return False

def proj(cam, P, W, H):
    b = (cam['R'] @ (np.asarray(P) - cam['C']).T).T
    lon = np.arctan2(b[:, 0], b[:, 2]); lat = -np.arctan2(b[:, 1], np.hypot(b[:, 0], b[:, 2]))
    return np.stack([(lon / (2 * math.pi) + 0.5) * W, (0.5 - lat / math.pi) * H], 1)

crops = []
for b in B:
    r = b['ring']; ctr = np.mean(r, 0)
    best = None
    for c in cams:
        d = np.linalg.norm(c['C'][:2] - ctr)
        if not (6 < d < 45): continue
        # a visible wall: midpoint not hidden, faces the camera
        vis = 0
        for i in range(len(r)):
            a, bb = r[i], r[(i + 1) % len(r)]
            if np.linalg.norm(bb - a) < 3: continue
            m = (a + bb) / 2
            if not hidden(c['C'][:2], m + (c['C'][:2] - m) / (np.linalg.norm(c['C'][:2] - m) + 1e-9) * 0.4, b['id']):
                vis += np.linalg.norm(bb - a)
        if vis < 5: continue
        score = vis - d * 0.5
        if best is None or score > best[0]: best = (score, c, d)
    if best is None: continue
    c = best[1]
    f = f"{img_dir}/{c['id']}.jpg"
    if not os.path.exists(f) and c.get('url'):  # fetch on demand
        os.makedirs(img_dir, exist_ok=True)
        subprocess.run(['curl', '-s', '-m', '60', '-o', f, c['url']])
    if not os.path.exists(f): continue
    img = Image.open(f).convert('RGB'); W, H = img.size
    P = [(p[0], p[1], z) for p in r for z in (0.0, b['h'])]
    uv = proj(c, P, W, H)
    u = uv[:, 0]
    # handle the seam: shift points to the side of the median
    med = np.median(u); u = np.where(u - med > W / 2, u - W, np.where(med - u > W / 2, u + W, u))
    x0, x1 = u.min(), u.max(); y0, y1 = uv[:, 1].min(), uv[:, 1].max()
    if x1 - x0 < 60 or x1 - x0 > W * 0.45: continue
    pad = 0.25 * max(x1 - x0, y1 - y0)
    big = Image.new('RGB', (W * 2, H)); big.paste(img, (0, 0)); big.paste(img, (W, 0))
    off = W if x0 < 0 else 0
    box = (int(x0 - pad + off), int(max(0, y0 - pad)), int(x1 + pad + off), int(min(H, y1 + pad)))
    crop = big.crop(box)
    os.makedirs(f'{out}/crops', exist_ok=True)
    clean = crop.copy(); clean.thumbnail((640, 640)); clean.save(f"{out}/crops/{b['id']}.jpg", quality=90)
    dr = ImageDraw.Draw(crop)
    n = len(r)
    for i in range(n):
        for z in (0.0, b['h']):
            seg = proj(c, [(r[i][0], r[i][1], z), (r[(i + 1) % n][0], r[(i + 1) % n][1], z)], W, H)
            su = np.where(seg[:, 0] - med > W / 2, seg[:, 0] - W, np.where(med - seg[:, 0] > W / 2, seg[:, 0] + W, seg[:, 0]))
            dr.line([(su[0] + off - box[0], seg[0, 1] - box[1]), (su[1] + off - box[0], seg[1, 1] - box[1])], fill=(255, 40, 40) if z == 0 else (255, 230, 0), width=2)
    crop.thumbnail((420, 420))
    crops.append((b, c, crop, best[2]))

idx = {}
for p in range(0, len(crops), 12):
    page = Image.new('RGB', (4 * 430, 3 * 450), 'white'); d = ImageDraw.Draw(page)
    for j, (b, c, im, dist) in enumerate(crops[p:p + 12]):
        k = p + j
        X, Y = (j % 4) * 430, (j // 4) * 450
        page.paste(im, (X + 5, Y + 22))
        t = b['tags']
        d.text((X + 5, Y + 4), f"#{k} b={t.get('building')} lv={t.get('building:levels', '-')} mat={t.get('building:material', '-')} {t.get('name', '')[:18]}", fill=(0, 0, 0))
        idx[k] = {'way': b['id'], 'pano': c['id'], 'dist': round(dist, 1)}
    page.save(f'{out}/sheet_{p // 12:02d}.jpg', quality=85)
json.dump(idx, open(f'{out}/index.json', 'w'), indent=1)
print(len(B), 'buildings,', len(crops), 'with a view,', (len(crops) + 11) // 12, 'sheets')
