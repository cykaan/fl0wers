# SPDX-License-Identifier: AGPL-3.0-or-later
"""Rectify frontal walls from the western-district panoramas (evaluation set for balconies)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import paths
import sys, json
sys.path.insert(0, paths.SCRIPTS)
import numpy as np
from PIL import Image
from geo import load_buildings, load_cams, rectify, facades
B = load_buildings(sys.argv[1])
cams = load_cams(sys.argv[2])
def seg_hit(p, q, a, b):
    d1, d2 = q - p, b - a; den = d1[0] * d2[1] - d1[1] * d2[0]
    if abs(den) < 1e-9: return False
    t = ((a[0] - p[0]) * d2[1] - (a[1] - p[1]) * d2[0]) / den; u = ((a[0] - p[0]) * d1[1] - (a[1] - p[1]) * d1[0]) / den
    return 0.02 < t < 0.98 and 0 <= u <= 1
out = []
for c in cams:
    img = None; got = 0
    cands = []
    near = [o for o in B if min(np.linalg.norm(p - c['C'][:2]) for p in o['ring']) < 40]
    for b in near:
        if b['tags'].get('building') in ('construction', 'roof'): continue
        for f in facades(b, 8.0):
            v = c['C'][:2] - f['mid']; d = np.linalg.norm(v)
            if not (7 < d < 24): continue
            cs = np.dot(v / d, f['n'])
            if cs < 0.8: continue
            tgt = f['mid'] + f['n'] * 0.3
            if any(seg_hit(c['C'][:2], tgt, o['ring'][i], o['ring'][(i + 1) % len(o['ring'])]) for o in near if o['id'] != b['id'] for i in range(len(o['ring']))): continue
            cands.append((cs - d / 50, b, f, d))
    for _, b, f, d in sorted(cands, key=lambda x: -x[0])[:2]:
        if img is None: img = Image.open(f"{sys.argv[3]}/{c['id']}.jpg").convert('RGB')
        r = rectify(c, img, f['a'], f['b'], 0.0, 20.0, px_per_m=40)
        arr = np.asarray(r).astype(int); band = arr[int(8 * 40):int(17 * 40)]
        sky = ((band[..., 2] > band[..., 0] + 25) & (band[..., 2] > 140)).mean()
        if sky > 0.35: continue
        key = f"{b['id']}_{f['i']}_{c['id']}"
        r.save(f"{sys.argv[4]}/{key}.jpg", quality=90); out.append(dict(key=key, way=b['id'], edge=f['i'], pano=c['id'], dist=round(float(d), 1), len=round(f['len'], 1)))
json.dump(out, open(sys.argv[4] + '/walls.json', 'w'), indent=1)
print(len(out), 'walls')
