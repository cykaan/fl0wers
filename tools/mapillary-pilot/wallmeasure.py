# SPDX-License-Identifier: MIT OR Apache-2.0
"""Measure every OSM wall against the photo point cloud:
  depth   - how far the real facade plane is from the OSM line (along the outward normal)
  turn    - the real wall's angle vs the map (depth changing steadily along the wall)
  relief  - parts of the facade that stand out from (or sit back in) the main plane:
            bay windows (cumba), projecting entrance blocks, set-back top floors
Only walls with enough, tightly clustered points get a measurement."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import paths
import sys, json, math
sys.path.insert(0, paths.SCRIPTS)
import numpy as np
from align import B
from geo import facades
import os
P = np.load(os.environ.get('FL0WERS_POINTS', paths.p('points.npy'))); P = P[(P[:, 2] > 0.4) & (P[:, 2] < 35)]
BIN = 1.5; STEP = 0.45; MIN_PTS = 6
out = {}
for b in B:
    for f in facades(b, 5.0):
        u = (f['b'] - f['a']) / f['len']; n = f['n']
        rel = P[:, :2] - f['a']; s = rel @ u; d = rel @ n; z = P[:, 2]
        m = (s > -1) & (s < f['len'] + 1) & (np.abs(d) < 5) & (z > 2.5)
        if m.sum() < 40:
            continue
        h, e = np.histogram(d[m], bins=np.arange(-5, 5.01, 0.5))
        k = h.argmax(); c = (e[k] + e[k + 1]) / 2
        mm = m & (np.abs(d - c) < 1.0)
        if mm.sum() < 30 or mm.sum() < 0.35 * m.sum():
            continue
        # robust line d = d0 + t*s (the map may draw the wall slightly turned)
        t, d0 = 0.0, float(np.median(d[mm]))
        for _ in range(5):
            r = d - (d0 + t * s); w = mm & (np.abs(r) < 0.6)
            if w.sum() < 20: break
            A = np.stack([np.ones(w.sum()), s[w]], 1); d0, t = np.linalg.lstsq(A, d[w], rcond=None)[0]
        if abs(t) > 0.12:   # > ~7 degrees: not the same wall
            continue
        r = d - (d0 + t * s); core = mm & (np.abs(r) < 0.35)
        depth_mid = float(d0 + t * f['len'] / 2)
        mad = float(np.median(np.abs(r[core]))) if core.any() else 9
        # relief: residual depth per 1.5 m bin and height band, steps >= 0.45 m over >= 3 m
        relief = []
        near = (s > -0.2) & (s < f['len'] + 0.2) & (r > -2.5) & (r < 2.8)
        for z0, z1 in ((0.4, 4.0), (4.0, 40.0)):
            bins = []
            for s0 in np.arange(0, f['len'] - 0.3, BIN):
                q = near & (s >= s0) & (s < s0 + BIN) & (z >= z0) & (z < z1)
                bins.append((s0, float(np.median(r[q])) if q.sum() >= MIN_PTS else None, q))
            i = 0
            while i < len(bins):
                if bins[i][1] is None or abs(bins[i][1]) < STEP:
                    i += 1; continue
                sign = np.sign(bins[i][1]); j = i
                while j + 1 < len(bins) and bins[j + 1][1] is not None and np.sign(bins[j + 1][1]) == sign and abs(bins[j + 1][1]) >= STEP:
                    j += 1
                pts_seg = int(np.any([bb[2] for bb in bins[i:j + 1]], axis=0).sum())
                if j > i and pts_seg >= 30:  # at least two bins (3 m) and enough points to trust it
                    q = np.any([bb[2] for bb in bins[i:j + 1]], axis=0)
                    zz = z[q]
                    relief.append(dict(s0=round(bins[i][0], 2), s1=round(min(f['len'], bins[j][0] + BIN), 2),
                                       z0=round(float(z0 if z0 < 1 else np.percentile(zz, 5)), 2), z1=round(float(np.percentile(zz, 95)), 2),
                                       depth=round(float(np.median(r[q])), 2), points=int(q.sum())))
                i = j + 1
        out[f"{b['id']}:{f['i']}"] = dict(depth=round(depth_mid, 2), turn_deg=round(math.degrees(math.atan(t)), 1), mad=round(mad, 2),
                                         n=int(core.sum()), len=round(f['len'], 2), relief=relief)
json.dump(out, open(os.environ.get('FL0WERS_WALLS_OUT', paths.p('wallmeasure.json')), 'w'), indent=1)
ds = np.array([v['depth'] for v in out.values()])
print(len(out), 'walls measured; |depth| median %.2f m' % np.median(np.abs(ds)))
for k, v in out.items():
    print(k, 'depth %+.2f turn %+.1f° mad %.2f' % (v['depth'], v['turn_deg'], v['mad']), [(x['s0'], x['s1'], x['z0'], x['z1'], x['depth']) for x in v['relief']])
