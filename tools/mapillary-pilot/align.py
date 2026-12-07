# SPDX-License-Identifier: AGPL-3.0-or-later
"""Register each Mapillary panorama to the OSM map.

GPS and computed poses are off by a few metres / degrees. Building corners are vertical
lines whose image column does not depend on the (unknown) building height, so we search
for the camera offset (dx, dy) and heading correction (dyaw) that puts every visible OSM
corner onto a strong vertical edge in the photo. Then sequence neighbours are smoothed
(GPS bias changes slowly along a drive).

Writes aligned.json: {pano_id: {dx, dy, dyaw_deg, score0, score1, n_corners}}"""
import sys, json, math, collections
sys.path.insert(0, '/home/claude/scripts/pilot')
import numpy as np
from PIL import Image, ImageFilter
from geo import load_buildings, load_cams, rodrigues

PANO_DIR = '/mnt/user-data/uploads/fl0wers-foto/pano/'
OUT = '/home/claude/pilot/'
W, H = 2048, 1024

B = load_buildings(OUT + 'pilot.osm')
meta = {m['id']: m for m in json.load(open('/mnt/user-data/uploads/fl0wers-foto/pano_meta.json', encoding='utf-8-sig'))}
cams = load_cams('/mnt/user-data/uploads/fl0wers-foto/pano_meta.json')

EDGES = []  # all building edges for occlusion tests
for bi, b in enumerate(B):
    r = b['ring']
    for i in range(len(r)):
        EDGES.append((bi, i, r[i], r[(i + 1) % len(r)]))
EA = np.array([e[2] for e in EDGES]); EB = np.array([e[3] for e in EDGES])
EBI = np.array([e[0] for e in EDGES]); EI = np.array([e[1] for e in EDGES])


def levels_height(tags):
    try:
        return float(tags.get('building:levels')) * 3.0
    except (TypeError, ValueError):
        return 6.0


def visible_corners(C):
    """Silhouette-ish corners: vertex where exactly one adjacent wall faces the camera, or
    both do but the angle is sharp. Not hidden by other buildings."""
    out = []
    for bi, b in enumerate(B):
        r = b['ring']; n = len(r)
        for i in range(n):
            p = r[i]; prv = r[i - 1]; nxt = r[(i + 1) % n]
            d = np.linalg.norm(p - C)
            if not (5 < d < 45):
                continue
            # CCW ring: outward normal of edge a->b is (dy,-dx)
            def faces(a, bb):
                e = bb - a; nn = np.array([e[1], -e[0]])
                return np.dot(nn, C - (a + bb) / 2) > 0
            f1, f2 = faces(prv, p), faces(p, nxt)
            if not (f1 or f2):
                continue
            # corner angle: skip nearly straight vertices (no visible edge)
            u1 = (p - prv) / (np.linalg.norm(p - prv) + 1e-9); u2 = (nxt - p) / (np.linalg.norm(nxt - p) + 1e-9)
            if abs(u1[0] * u2[1] - u1[1] * u2[0]) < 0.35:
                continue
            # occlusion: segment C->p (stopping 0.4 m short) against all edges except the two at p
            q = p + (C - p) / d * 0.4
            d1 = q - C; d2 = EB - EA
            den = d1[0] * d2[:, 1] - d1[1] * d2[:, 0]
            ok = np.abs(den) > 1e-9
            t = np.where(ok, ((EA[:, 0] - C[0]) * d2[:, 1] - (EA[:, 1] - C[1]) * d2[:, 0]) / np.where(ok, den, 1), -1)
            u = np.where(ok, ((EA[:, 0] - C[0]) * d1[1] - (EA[:, 1] - C[1]) * d1[0]) / np.where(ok, den, 1), -1)
            hit = ok & (t > 0) & (t < 1) & (u >= 0) & (u <= 1)
            own = (EBI == bi) & ((EI == i) | (EI == (i - 1) % n))
            if np.any(hit & ~own):
                continue
            out.append((p, min(levels_height(b['tags']), 9.0), f1 and f2))
    return out


def edge_map(path):
    g = Image.open(path).convert('L').resize((W, H), Image.BILINEAR).filter(ImageFilter.GaussianBlur(1.2))
    a = np.asarray(g, np.float32)
    gx = np.zeros_like(a); gx[:, 1:-1] = a[:, 2:] - a[:, :-2]
    gy = np.zeros_like(a); gy[1:-1] = a[2:] - a[:-2]
    # vertical edges: strong horizontal gradient, weak vertical gradient
    e = np.clip(np.abs(gx) - 0.5 * np.abs(gy), 0, None)
    e = e / (np.percentile(e, 99) + 1e-6)
    return np.clip(e, 0, 1.5)


def yaw_matrix(deg):
    t = math.radians(deg)
    # rotation about world z (up). World->camera R is applied after, so camera heading
    # changes by rotating world points the other way.
    c, s = math.cos(t), math.sin(t)
    return np.array([[c, -s, 0], [s, c, 0], [0, 0, 1]])


def score_grid(E, cam, corners, dxs, dys, dyaws):
    """Mean vertical-edge strength along every projected corner line, for every pose."""
    if not corners:
        return None
    zs = np.linspace(0.6, 1.0, 12)
    P = []; wts = []
    for p, h, _ in corners:
        for z in zs * h:
            P.append((p[0], p[1], z))
        wts.append(1.0)
    P = np.array(P)  # (K*12, 3)
    K = len(corners)
    best = np.zeros((len(dxs), len(dys), len(dyaws)))
    for k, dyaw in enumerate(dyaws):
        R = cam['R'] @ yaw_matrix(dyaw)
        for i, dx in enumerate(dxs):
            for j, dy in enumerate(dys):
                Cc = cam['C'] + np.array([dx, dy, 0])
                b = (R @ (P - Cc).T).T
                lon = np.arctan2(b[:, 0], b[:, 2]); lat = -np.arctan2(b[:, 1], np.hypot(b[:, 0], b[:, 2]))
                u = ((lon / (2 * math.pi) + 0.5) * W) % W
                v = np.clip((0.5 - lat / math.pi) * H, 0, H - 1)
                ui = u.astype(int); vi = v.astype(int)
                # tolerate ±1 px: take the max over a 3-px window
                s = np.maximum(np.maximum(E[vi, ui], E[vi, (ui + 1) % W]), E[vi, (ui - 1) % W])
                best[i, j, k] = s.reshape(K, -1).mean(1).clip(0, 1).mean()
    return best


def register(cam, E, corners):
    # coarse
    dxs = np.arange(-5, 5.01, 0.5); dys = dxs.copy(); dyaws = np.arange(-5, 5.01, 0.5)
    S = score_grid(E, cam, corners, dxs, dys, dyaws)
    s0 = float(S[len(dxs) // 2, len(dys) // 2, len(dyaws) // 2])
    i, j, k = np.unravel_index(np.argmax(S), S.shape)
    # fine
    fx = dxs[i] + np.arange(-0.5, 0.51, 0.125); fy = dys[j] + np.arange(-0.5, 0.51, 0.125); fa = dyaws[k] + np.arange(-0.5, 0.51, 0.125)
    S2 = score_grid(E, cam, corners, fx, fy, fa)
    i2, j2, k2 = np.unravel_index(np.argmax(S2), S2.shape)
    # sharpness: how much better than the 90th percentile of the coarse grid
    return dict(dx=float(fx[i2]), dy=float(fy[j2]), dyaw=float(fa[k2]), score0=s0, score1=float(S2[i2, j2, k2]),
                contrast=float(S2[i2, j2, k2] - np.percentile(S, 90)), n=len(corners))


if __name__ == '__main__':
    res = {}
    for c in cams:
        corners = visible_corners(c['C'][:2])
        if len(corners) < 3:
            res[c['id']] = dict(n=len(corners), ok=False)
            print(c['id'], 'too few corners', len(corners)); continue
        E = edge_map(PANO_DIR + c['id'] + '.jpg')
        r = register(c, E, corners)
        r['seq'] = meta[c['id']]['sequence']; r['t'] = int(meta[c['id']]['captured_at'])
        res[c['id']] = r
        print(c['id'], 'n=%d  %.3f -> %.3f  dx=%.2f dy=%.2f yaw=%.2f  contrast=%.3f' % (
            r['n'], r['score0'], r['score1'], r['dx'], r['dy'], r['dyaw'], r['contrast']), flush=True)
    json.dump(res, open(OUT + 'aligned_raw.json', 'w'), indent=1)
