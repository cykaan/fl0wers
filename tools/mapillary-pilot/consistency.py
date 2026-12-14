# SPDX-License-Identifier: MIT OR Apache-2.0
"""How well do two different panoramas agree on where a wall's texture is?
Rectify the same OSM wall from two cameras; if poses are right, the two front-on images
line up (cross-correlation peak at 0 m shift). Measured for raw poses and aligned poses."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import paths
import sys, json, math, itertools
sys.path.insert(0, paths.SCRIPTS)
import numpy as np
from PIL import Image
from geo import facades
from align import cams, B, PANO_DIR, yaw_matrix
import run_facades_lite as rf

PPM = 20
al = json.load(open(paths.p('aligned.json')))
imgs = {}
def img(cid):
    if cid not in imgs: imgs[cid] = Image.open(PANO_DIR + cid + '.jpg').convert('RGB').resize((4096, 2048))
    return imgs[cid]
def posed(c, mode):
    if mode == 'raw': return c
    r = al[c['id']]; c2 = dict(c); c2['C'] = c['C'] + np.array([r['dx'], r['dy'], 0]); c2['R'] = c['R'] @ yaw_matrix(r['dyaw']); return c2
def grad(rect):
    a = np.asarray(rect.convert('L'), np.float32)
    gx = np.zeros_like(a); gx[:, 1:-1] = a[:, 2:] - a[:, :-2]
    return np.abs(gx)
def shift(g1, g2, maxs):
    best = (-1, 0)
    for s in range(-maxs, maxs + 1):
        a = g1[:, max(0, s):g1.shape[1] + min(0, s)]; b = g2[:, max(0, -s):g2.shape[1] + min(0, -s)]
        a = a - a.mean(); b = b - b.mean()
        r = (a * b).sum() / (np.sqrt((a * a).sum() * (b * b).sum()) + 1e-6)
        if r > best[0]: best = (r, s)
    return best
from geo import rectify
def main():
    out = {'raw': [], 'aligned': []}
    for bld in B:
        try: h = float(bld['tags'].get('building:levels')) * 3
        except: h = 9.0
        for f in facades(bld, 6.0):
            views = [v for _, v, _, _ in rf.best_views(bld, f, k=4)]
            if len(views) < 2: continue
            for mode in ('raw', 'aligned'):
                # wall band 3 m .. min(h,15) m (above shops / parked cars)
                gs = [grad(rectify(posed(v, mode), img(v['id']), f['a'] - (f['b']-f['a'])/f['len']*2, f['b'] + (f['b']-f['a'])/f['len']*2, 3.0, min(h, 15.0), PPM)) for v in views[:3]]
                for g1, g2 in itertools.combinations(gs, 2):
                    r, s = shift(g1, g2, 4 * PPM)
                    out[mode].append((bld["id"], f["i"], float(r), s / PPM))
    if __name__ == "__main__":
      for mode in out:
        a = np.array([(x[2], abs(x[3])) for x in out[mode]])
        good = a[a[:, 0] > 0.15]
        print(mode, 'pairs', len(a), 'confident', len(good), 'median |shift| %.2f m' % np.median(good[:, 1]), 'within 0.5 m: %d/%d' % ((good[:, 1] <= 0.5).sum(), len(good)))
    json.dump(out, open(paths.p('consistency.json'), 'w'))
if __name__ == "__main__":
    main()
