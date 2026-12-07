# SPDX-License-Identifier: AGPL-3.0-or-later
"""Line each panorama up with the map by moving its point cloud, never the map (after Arnis).

For every camera: its cluster points in the facade band (3-22 m above its ground, within R m)
are slid over a distance map of the OSM outlines - coarse (+-6 m, 1 m steps), then fine
(+-0.75 m, 0.25 m steps); cost mean(min(d, 3 m)^2). If a shift alone fits badly, turns of
+-3 degrees about the camera are tried too. A solution is accepted only when
  - at least half the points end within 1 m of a wall (inliers),
  - the 25 m and 40 m solutions agree within 1.5 m,
  - it beats the best rival more than 4 m away by 20 %,
  - the shift is under 12 m.
Otherwise one shift for the whole cluster is tried with the same rules, else the raw pose.
Output: register.json {camera id: {dx, dy, rot_deg, how}}; geo.load_cams applies it when
FL0WERS_REGISTER points at it.
Usage: python3 register.py <pilot.osm> <mly_points.npz> <mly_cams.json> <out.json>
"""
import sys, json, math
import numpy as np
from scipy import ndimage
from geo import load_buildings

CELL = 0.25
CAP = 3.0


def distance_map(buildings, lo, hi):
    w = int((hi[0] - lo[0]) / CELL) + 1
    h = int((hi[1] - lo[1]) / CELL) + 1
    edge = np.ones((h, w), bool)  # True = not an edge
    for b in buildings:
        r = b['ring']
        for i in range(len(r)):
            a, c = r[i], r[(i + 1) % len(r)]
            n = int(np.linalg.norm(c - a) / (CELL / 2)) + 2
            for t in np.linspace(0, 1, n):
                p = a + (c - a) * t
                ix, iy = int((p[0] - lo[0]) / CELL), int((p[1] - lo[1]) / CELL)
                if 0 <= ix < w and 0 <= iy < h:
                    edge[iy, ix] = False
    return ndimage.distance_transform_edt(edge) * CELL


class Field:
    def __init__(self, buildings, pts):
        self.lo = pts.min(0) - 20
        self.hi = pts.max(0) + 20
        self.d = distance_map(buildings, self.lo, self.hi)

    def at(self, p):
        ix = np.clip(((p[:, 0] - self.lo[0]) / CELL).astype(int), 0, self.d.shape[1] - 1)
        iy = np.clip(((p[:, 1] - self.lo[1]) / CELL).astype(int), 0, self.d.shape[0] - 1)
        return self.d[iy, ix]


def cost(field, p, dx, dy, rot=0.0, about=None):
    q = p
    if rot:
        c, s = math.cos(math.radians(rot)), math.sin(math.radians(rot))
        q = (p - about) @ np.array([[c, s], [-s, c]]) + about
    d = field.at(q + [dx, dy])
    return float(np.mean(np.minimum(d, CAP) ** 2)), float(np.mean(d < 1.0))


def search(field, p, about, rots=(0.0,)):
    """Best (cost, inliers, dx, dy, rot) and the whole coarse table for the rival test."""
    table = []
    for rot in rots:
        for dx in np.arange(-6, 6.01, 1.0):
            for dy in np.arange(-6, 6.01, 1.0):
                table.append((cost(field, p, dx, dy, rot, about)[0], dx, dy, rot))
    table.sort()
    _, bx, by, br = table[0]
    best = None
    for dx in np.arange(bx - 0.75, bx + 0.76, 0.25):
        for dy in np.arange(by - 0.75, by + 0.76, 0.25):
            c, inl = cost(field, p, dx, dy, br, about)
            if best is None or c < best[0]:
                best = (c, inl, float(dx), float(dy), br)
    return best, table


def accept(best, table, other):
    c, inl, dx, dy, _ = best
    rivals = [t[0] for t in table if math.hypot(t[1] - dx, t[2] - dy) > 4.0]
    rival = min(rivals) if rivals else float('inf')
    return (inl >= 0.5 and math.hypot(dx, dy) < 12.0 and c < 0.8 * rival
            and other is not None and math.hypot(other[2] - dx, other[3] - dy) <= 1.5)


def solve(field, pts, z, cam_xy, rots_needed=True):
    out = {}
    for r in (25.0, 40.0):
        m = (np.hypot(pts[:, 0] - cam_xy[0], pts[:, 1] - cam_xy[1]) < r) & (z > 3) & (z < 22)
        if m.sum() < 200:
            return None
        p = pts[m]
        if len(p) > 6000:
            p = p[np.random.default_rng(0).choice(len(p), 6000, replace=False)]
        best, table = search(field, p, cam_xy)
        if best[1] < 0.5 and rots_needed:
            best, table = search(field, p, cam_xy, rots=(-3, -2, -1, 0, 1, 2, 3))
        out[r] = (best, table)
    b40, t40 = out[40.0]
    return b40 if accept(b40, t40, out[25.0][0]) else None


def main(osm, npz, cams_path, out_path):
    B = load_buildings(osm)
    d = np.load(npz)
    pts, z, cl = d['xy'], d['z'], d['cluster']
    cams = json.load(open(cams_path))
    field = Field(B, np.array([c['xy'] for c in cams.values()]))
    res, per_cluster = {}, {}
    for cid, c in cams.items():
        sol = solve(field, pts, z, np.array(c['xy']))
        if sol:
            res[cid] = {'dx': sol[2], 'dy': sol[3], 'rot_deg': sol[4], 'how': 'camera',
                        'inliers': round(sol[1], 2)}
    # cluster-wide shift for the rest
    clusters = sorted({c['cluster'] for c in cams.values()})
    for cid, c in cams.items():
        if cid in res:
            continue
        k = c['cluster']
        if k not in per_cluster:
            ids = [i for i, v in cams.items() if v['cluster'] == k]
            centre = np.mean([cams[i]['xy'] for i in ids], 0)
            ci = clusters.index(k)
            # the npz's cluster index follows sorted cluster ids in sfm_cluster.py
            m = cl == ci
            per_cluster[k] = solve(field, pts[m], z[m], centre) if m.sum() else None
        sol = per_cluster[k]
        res[cid] = ({'dx': sol[2], 'dy': sol[3], 'rot_deg': sol[4], 'how': 'cluster',
                     'inliers': round(sol[1], 2)} if sol else
                    {'dx': 0.0, 'dy': 0.0, 'rot_deg': 0.0, 'how': 'raw'})
    json.dump(res, open(out_path, 'w'), indent=1)
    hows = [v['how'] for v in res.values()]
    shifts = [math.hypot(v['dx'], v['dy']) for v in res.values() if v['how'] != 'raw']
    print(f"{hows.count('camera')} cameras registered alone, {hows.count('cluster')} by their cluster, "
          f"{hows.count('raw')} left raw; shift median {np.median(shifts) if shifts else 0:.2f} m, "
          f"max {max(shifts) if shifts else 0:.2f} m")


if __name__ == '__main__':
    main(*sys.argv[1:5])


def apply_to_points(npz, cams_path, reg_path, out_npy):
    """Move every cloud point with the nearest camera of its cluster (x, y, z-above-ground)."""
    d = np.load(npz)
    pts, z, cl = d['xy'].copy(), d['z'], d['cluster']
    cams, reg = json.load(open(cams_path)), json.load(open(reg_path))
    clusters = sorted({c['cluster'] for c in cams.values()})
    for ci, k in enumerate(clusters):
        ids = [i for i, v in cams.items() if v['cluster'] == k]
        m = np.where(cl == ci)[0]
        if not len(m) or not ids:
            continue
        cxy = np.array([cams[i]['xy'] for i in ids])
        near = np.argmin(((pts[m, None, :] - cxy[None]) ** 2).sum(-1), 1)
        for j, i in enumerate(ids):
            g = reg.get(i)
            if not g or g['how'] == 'raw':
                continue
            sel = m[near == j]
            a = math.radians(g['rot_deg'])
            c, s = math.cos(a), math.sin(a)
            q = pts[sel] - cxy[j]
            pts[sel] = np.stack([c * q[:, 0] - s * q[:, 1], s * q[:, 0] + c * q[:, 1]], 1) + cxy[j] + [g['dx'], g['dy']]
    np.save(out_npy, np.column_stack([pts, z]))
