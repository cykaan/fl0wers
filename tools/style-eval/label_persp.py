# SPDX-License-Identifier: AGPL-3.0-or-later
"""Labelling sheets from ordinary (perspective) street photos.

usage: label_persp.py <area.osm> <meta.json> <img_dir> <out_dir> [--loose]
For every building, picks the photo that shows it whole, near and unhidden, downloads it
if needed, crops it around the building with its map outline drawn (red = ground line,
yellow = assumed roof line), and writes numbered contact sheets + index.json."""
import sys, json, math, os, subprocess
import xml.etree.ElementTree as ET
import numpy as np
from PIL import Image, ImageDraw

LOOSE = '--loose' in sys.argv  # also tall buildings seen only in part, up to 60 m away
osm, meta_p, img_dir, out = [a for a in sys.argv[1:] if a != '--loose'][:4]
os.makedirs(out, exist_ok=True); os.makedirs(img_dir, exist_ok=True)
root = ET.parse(osm).getroot()
nodes = {n.get('id'): (float(n.get('lat')), float(n.get('lon'))) for n in root.iter('node')}
lat0 = np.mean([v[0] for v in nodes.values()]); lon0 = np.mean([v[1] for v in nodes.values()])
KY = 6371008.8 * math.pi / 180; KX = KY * math.cos(math.radians(lat0))
xy = lambda la, lo: np.array([(lo - lon0) * KX, (la - lat0) * KY])

B = []
for w in root.iter('way'):
    t = {x.get('k'): x.get('v') for x in w.iter('tag')}
    if 'building' not in t and 'building:part' not in t:
        continue
    refs = [nd.get('ref') for nd in w.iter('nd')]
    if len(refs) < 4 or refs[0] != refs[-1] or any(r not in nodes for r in refs):
        continue
    ring = np.array([xy(*nodes[r]) for r in refs[:-1]])
    try:
        h = float((t.get('height', '') + ' x').split()[0])
    except ValueError:
        try:
            h = float(t.get('building:levels')) * 3.0
        except (TypeError, ValueError):
            h = 10.0
    B.append({'id': w.get('id'), 'tags': t, 'ring': ring, 'h': h})
A = np.concatenate([b['ring'] for b in B]); Bb = np.concatenate([np.roll(b['ring'], -1, 0) for b in B])
OWN = np.concatenate([[k] * len(b['ring']) for k, b in enumerate(B)])

def rod(r):
    r = np.asarray(r, float); th = np.linalg.norm(r)
    if th < 1e-12: return np.eye(3)
    k = r / th; K = np.array([[0, -k[2], k[1]], [k[2], 0, -k[0]], [-k[1], k[0], 0]])
    return np.eye(3) + math.sin(th) * K + (1 - math.cos(th)) * K @ K

cams = []
for m in json.load(open(meta_p)):
    lo, la = m['computed_geometry']['coordinates']
    p = xy(la, lo)
    cams.append({'id': m['id'], 'C': np.array([p[0], p[1], 1.8]), 'R': rod(m['computed_rotation']), 'f': m['camera_parameters'][0],
                 'W': m['width'], 'H': m['height'], 'url': m.get('thumb_1024_url'), 't': m['captured_at']})
CP = np.array([c['C'][:2] for c in cams])

def proj(c, P, W, H):
    b = (c['R'] @ (np.asarray(P, float) - c['C']).T).T
    s = max(W, H)
    return np.stack([W / 2 + c['f'] * s * b[:, 0] / b[:, 2], H / 2 + c['f'] * s * b[:, 1] / b[:, 2]], 1), b[:, 2]

def blocked(c, p, own):
    d1 = p - c; d2 = Bb - A; den = d1[0] * d2[:, 1] - d1[1] * d2[:, 0]
    ok = (np.abs(den) > 1e-9) & (OWN != own)
    den = np.where(ok, den, 1)
    t = ((A[:, 0] - c[0]) * d2[:, 1] - (A[:, 1] - c[1]) * d2[:, 0]) / den
    u = ((A[:, 0] - c[0]) * d1[1] - (A[:, 1] - c[1]) * d1[0]) / den
    return bool(np.any(ok & (t > 0.02) & (t < 0.98) & (u >= 0) & (u <= 1)))

picked = []
for k, b in enumerate(B):
    r = b['ring']; ctr = r.mean(0)
    dist = np.linalg.norm(CP - ctr, axis=1)
    best = None
    for ci in np.argsort(dist):
        if dist[ci] > (60 if LOOSE else 40): break
        if dist[ci] < 6: continue
        c = cams[ci]
        P = [(p[0], p[1], z) for p in r for z in (0.3, b['h'])]
        uv, z = proj(c, P, 1024 * c['W'] / max(c['W'], c['H']), 1024 * c['H'] / max(c['W'], c['H']))
        if np.any(z < 1.0): continue
        W, H = 1024 * c['W'] / max(c['W'], c['H']), 1024 * c['H'] / max(c['W'], c['H'])
        inside = ((uv[:, 0] > -0.05 * W) & (uv[:, 0] < 1.05 * W) & (uv[:, 1] > -0.1 * H) & (uv[:, 1] < 1.1 * H)).mean()
        if LOOSE:
            g = uv[0::2]  # ground-level points
            inside = ((g[:, 0] > -0.05 * W) & (g[:, 0] < 1.05 * W) & (g[:, 1] > -0.1 * H) & (g[:, 1] < 1.1 * H)).mean()
            if inside < 0.6: continue
        elif inside < 0.85: continue
        wpx = uv[:, 0].max() - uv[:, 0].min()
        if wpx < 90: continue
        # sight lines to the centre of the nearest wall and to the footprint centre
        near = r[np.argmin(np.linalg.norm(r - c['C'][:2], axis=1))]
        aim = (ctr + near) / 2
        if blocked(c['C'][:2], aim, k): continue
        score = min(wpx, 600) / 600 + inside - abs(dist[ci] - 18) / 40 + (c['t'] - 1.5e12) / 3e11
        if best is None or score > best[0]: best = (score, ci, float(dist[ci]))
    if best: picked.append((k, best[1], best[2]))
print(len(B), 'buildings;', len(picked), 'have a usable photo')

need = sorted({ci for _, ci, _ in picked})
for ci in need:
    c = cams[ci]; f = f"{img_dir}/{c['id']}.jpg"
    if not os.path.exists(f) and c['url']:
        subprocess.run(['curl', '-s', '-m', '60', '-o', f, c['url']])

idx = {}; tiles = []
for k, ci, d in picked:
    b = B[k]; c = cams[ci]; f = f"{img_dir}/{c['id']}.jpg"
    if not os.path.exists(f) or os.path.getsize(f) < 1000: continue
    img = Image.open(f).convert('RGB'); W, H = img.size
    r = b['ring']; n = len(r)
    P = [(p[0], p[1], z) for p in r for z in (0.3, b['h'])]
    uv, _ = proj(c, P, W, H)
    x0, x1, y0, y1 = uv[:, 0].min(), uv[:, 0].max(), uv[:, 1].min(), uv[:, 1].max()
    pad = 0.2 * max(x1 - x0, y1 - y0)
    box = (int(max(0, x0 - pad)), int(max(0, y0 - pad)), int(min(W, x1 + pad)), int(min(H, y1 + pad)))
    crop = img.crop(box)
    os.makedirs(f'{out}/crops', exist_ok=True)
    clean = crop.copy(); clean.thumbnail((640, 640)); clean.save(f"{out}/crops/{b['id']}.jpg", quality=90)
    dr = ImageDraw.Draw(crop)
    for i in range(n):
        for z, col in ((0.3, (255, 40, 40)), (b['h'], (255, 230, 0))):
            s, _ = proj(c, [(r[i][0], r[i][1], z), (r[(i + 1) % n][0], r[(i + 1) % n][1], z)], W, H)
            dr.line([(s[0, 0] - box[0], s[0, 1] - box[1]), (s[1, 0] - box[0], s[1, 1] - box[1])], fill=col, width=2)
    crop.thumbnail((420, 420))
    tiles.append((len(tiles), b, c, crop, d))
for p in range(0, len(tiles), 12):
    page = Image.new('RGB', (4 * 430, 3 * 450), 'white'); dd = ImageDraw.Draw(page)
    for j, (num, b, c, im, d) in enumerate(tiles[p:p + 12]):
        X, Y = (j % 4) * 430, (j // 4) * 450
        page.paste(im, (X + 5, Y + 22))
        t = b['tags']
        dd.text((X + 5, Y + 4), f"#{num} b={t.get('building', 'part')} lv={t.get('building:levels', '-')} mat={t.get('building:material', '-')} {t.get('name', '')[:16]}", fill=(0, 0, 0))
        idx[num] = {'way': b['id'], 'image': c['id'], 'dist': round(d, 1), 'year': 1970 + int(c['t'] / 3.156e10)}
    page.save(f'{out}/sheet_{p // 12:02d}.jpg', quality=85)
json.dump(idx, open(f'{out}/index.json', 'w'), indent=1)
print(len(tiles), 'tiles,', (len(tiles) + 11) // 12, 'sheets')
