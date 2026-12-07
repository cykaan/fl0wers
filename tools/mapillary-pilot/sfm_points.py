# SPDX-License-Identifier: AGPL-3.0-or-later
"""Triangulate facade points from neighbouring panoramas (SIFT matches + Mapillary poses).
Output: points.npz with world xyz, the image pair, and per-pair epipolar residuals."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import paths
import sys, json, math
sys.path.insert(0, paths.SCRIPTS)
import numpy as np, cv2
from align import cams, meta, PANO_DIR
W, H = 3072, 1536
order = sorted(cams, key=lambda c: meta[c['id']]['captured_at'])
sift = cv2.SIFT_create(nfeatures=12000, contrastThreshold=0.02)
feat = {}
def features(c):
    if c['id'] not in feat:
        g = cv2.imread(PANO_DIR + c['id'] + '.jpg', cv2.IMREAD_GRAYSCALE)
        g = cv2.resize(g, (W, H), interpolation=cv2.INTER_AREA)
        mask = np.zeros_like(g); mask[int(H * 0.12):int(H * 0.56)] = 255   # sky top & car roof out
        kp, des = sift.detectAndCompute(g, mask)
        feat[c['id']] = (np.array([k.pt for k in kp], np.float32), des)
    return feat[c['id']]
def bearings_world(c, uv):
    lon = (uv[:, 0] / W - 0.5) * 2 * math.pi; lat = (0.5 - uv[:, 1] / H) * math.pi
    b = np.stack([np.cos(lat) * np.sin(lon), -np.sin(lat), np.cos(lat) * np.cos(lon)], 1)  # camera frame
    return b @ c['R']   # R is world->cam, so world dir = R^T b  (row form: b @ R)
def triangulate(C1, d1, C2, d2):
    # midpoint of closest approach
    w0 = C1 - C2; a = (d1 * d1).sum(1); b = (d1 * d2).sum(1); c = (d2 * d2).sum(1)
    d = (d1 * w0).sum(1); e = (d2 * w0).sum(1); den = a * c - b * b
    s = (b * e - c * d) / den; t = (a * e - b * d) / den
    P1 = C1 + d1 * s[:, None]; P2 = C2 + d2 * t[:, None]
    return (P1 + P2) / 2, s, t, np.linalg.norm(P1 - P2, axis=1)
bf = cv2.BFMatcher(cv2.NORM_L2)
allP, pairs_info = [], []
for i in range(len(order)):
    for j in (i + 1, i + 2):
        if j >= len(order): continue
        c1, c2 = order[i], order[j]
        base = np.linalg.norm(c1['C'] - c2['C'])
        if not (1.5 < base < 25): continue
        k1, d1 = features(c1); k2, d2 = features(c2)
        m = bf.knnMatch(d1, d2, k=2)
        good = [a for a, b in m if a.distance < 0.75 * b.distance]
        if len(good) < 30: continue
        u1 = k1[[g.queryIdx for g in good]]; u2 = k2[[g.trainIdx for g in good]]
        b1 = bearings_world(c1, u1); b2 = bearings_world(c2, u2)
        P, s, t, gap = triangulate(c1['C'], b1, c2['C'], b2)
        ang = np.degrees(np.arccos(np.clip((b1 * b2).sum(1), -1, 1)))
        ok = (s > 3) & (t > 3) & (s < 60) & (t < 60) & (ang > 3) & (gap < 0.03 * s + 0.15)
        pairs_info.append(dict(a=c1['id'], b=c2['id'], base=float(base), matches=len(good), kept=int(ok.sum()),
                               gap_med=float(np.median(gap[(s > 3) & (ang > 3)])) if ((s > 3) & (ang > 3)).any() else None))
        for p in P[ok]:
            allP.append((p[0], p[1], p[2], i, j))
        print(c1['id'], c2['id'], 'base %.1f m, matches %d, kept %d' % (base, len(good), ok.sum()), flush=True)
np.save(paths.p('points.npy'), np.array(allP))
json.dump(pairs_info, open(paths.p('pairs.json'), 'w'), indent=1)
