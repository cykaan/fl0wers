# SPDX-License-Identifier: MIT OR Apache-2.0
"""Cross-view agreement on walls with a photo-measured plane vs the OSM plane (raw poses)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import paths
import sys, json, itertools
sys.path.insert(0, paths.SCRIPTS)
import numpy as np
from geo import facades, rectify
from align import B
import run_facades_lite as rf
from consistency import img, grad, shift
PPM = 20
wm = json.load(open(__import__('os').environ.get('FL0WERS_WALLS', paths.p('wallmeasure.json'))))
res = {'osm': [], 'measured': []}
for b in B:
    for f in facades(b, 5.0):
        key = f"{b['id']}:{f['i']}"
        if key not in wm: continue
        views = [v for _, v, _, _ in rf.best_views(b, f, k=4)]
        if len(views) < 2:
            # relax: any camera 5-35 m in front
            views = [c for c in rf.cams if 5 < np.linalg.norm(c['C'][:2] - f['mid']) < 35 and np.dot((c['C'][:2] - f['mid']) / np.linalg.norm(c['C'][:2] - f['mid']), f['n']) > 0.5][:3]
        if len(views) < 2: continue
        u = (f['b'] - f['a']) / f['len']
        for mode, dep in (('osm', 0.0), ('measured', wm[key]['depth'])):
            off = f['n'] * dep
            gs = [grad(rectify(v, img(v['id']), f['a'] - u * 2 + off, f['b'] + u * 2 + off, 3.0, 15.0, PPM)) for v in views[:3]]
            for g1, g2 in itertools.combinations(gs, 2):
                r, s = shift(g1, g2, 4 * PPM)
                res[mode].append((key, float(r), s / PPM))
for mode, v in res.items():
    a = np.array([(x[1], abs(x[2])) for x in v])
    print(mode, 'pairs %d  mean NCC %.2f  median |shift| %.2f m  within 0.5 m %d/%d' % (len(a), a[:, 0].mean(), np.median(a[:, 1]), (a[:, 1] <= 0.5).sum(), len(a)))
    for x in v: print('   ', x[0], 'ncc %.2f shift %+.2f' % (x[1], x[2]))
