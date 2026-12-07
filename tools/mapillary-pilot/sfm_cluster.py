# SPDX-License-Identifier: AGPL-3.0-or-later
"""Mapillary's own OpenSfM reconstruction instead of triangulating our own points.

Every image's Graph API record has `sfm_cluster` (id + url of a zlib-compressed JSON). The
cluster is topocentric around its `reference_lla` on the WGS84 ellipsoid: convert points
ENU -> ECEF -> lat/lon/h exactly (a sphere is 0.25-0.8 m off), then into the pilot's local
metres. Cluster z is only meaningful inside one cluster (and drifts), so every camera gets
its own ground height from the cluster points under it, and heights are kept relative.

Output (pilot paths): mly_points.npz (xyz local metres, rgb, cluster index, z above the
ground of the nearest camera) and mly_cams.json (camera centre, measured height above
ground, rotation) for every pilot panorama found in a cluster.
Usage: python3 sfm_cluster.py <pano_meta.json> <cache dir> <out dir>   (token: secrets file)
"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import paths
import json, math, os, sys, zlib, ssl, urllib.request
import numpy as np

sys.path.insert(0, os.path.dirname(__file__))
from geo import xy  # pilot local metres (same frame as the OSM buildings)

A, F = 6378137.0, 1 / 298.257223563
E2 = F * (2 - F)


def lla_to_ecef(lat, lon, h):
    la, lo = np.radians(lat), np.radians(lon)
    n = A / np.sqrt(1 - E2 * np.sin(la) ** 2)
    return np.stack([(n + h) * np.cos(la) * np.cos(lo), (n + h) * np.cos(la) * np.sin(lo),
                     (n * (1 - E2) + h) * np.sin(la)], -1)


def enu_to_lla(enu, ref):
    lat0, lon0, h0 = ref['latitude'], ref['longitude'], ref.get('altitude', 0.0)
    la, lo = math.radians(lat0), math.radians(lon0)
    R = np.array([[-math.sin(lo), -math.sin(la) * math.cos(lo), math.cos(la) * math.cos(lo)],
                  [math.cos(lo), -math.sin(la) * math.sin(lo), math.cos(la) * math.sin(lo)],
                  [0, math.cos(la), math.sin(la)]])
    ecef = lla_to_ecef(lat0, lon0, h0) + enu @ R.T
    x, y, z = ecef[:, 0], ecef[:, 1], ecef[:, 2]
    lon = np.arctan2(y, x)
    p = np.hypot(x, y)
    lat = np.arctan2(z, p * (1 - E2))
    for _ in range(5):  # Bowring-style iteration, converges to sub-mm
        n = A / np.sqrt(1 - E2 * np.sin(lat) ** 2)
        h = p / np.cos(lat) - n
        lat = np.arctan2(z, p * (1 - E2 * n / (n + h)))
    n = A / np.sqrt(1 - E2 * np.sin(lat) ** 2)
    return np.degrees(lat), np.degrees(lon), p / np.cos(lat) - n


def rodrigues(r):
    r = np.asarray(r, float); th = np.linalg.norm(r)
    if th < 1e-12:
        return np.eye(3)
    k = r / th; K = np.array([[0, -k[2], k[1]], [k[2], 0, -k[0]], [-k[1], k[0], 0]])
    return np.eye(3) + math.sin(th) * K + (1 - math.cos(th)) * K @ K


def fetch(url, ctx):
    return urllib.request.urlopen(url, context=ctx, timeout=60).read()


def main(meta_path, cache, out):
    os.makedirs(cache, exist_ok=True); os.makedirs(out, exist_ok=True)
    token = open(os.environ.get('MAPILLARY_TOKEN_FILE', paths.TOKEN_FILE)).read().strip()
    ctx = ssl.create_default_context(cafile=os.path.expanduser('~/.ccr/ca-bundle.crt'))
    meta = json.load(open(meta_path, encoding='utf-8-sig'))
    want = {m['id'] for m in meta}
    # cluster shots carry their own keys, not image ids: match by position (same solve)
    meta_xy = {m['id']: np.array(xy(m['computed_geometry']['coordinates'][1],
                                    m['computed_geometry']['coordinates'][0])) for m in meta}
    clusters = {}
    for m in meta:  # which cluster each image belongs to (cached by image id)
        f = os.path.join(cache, f"img_{m['id']}.json")
        if not os.path.exists(f):
            d = json.loads(fetch(f"https://graph.mapillary.com/{m['id']}?access_token={token}&fields=sfm_cluster", ctx))
            json.dump(d, open(f, 'w'))
        sc = json.load(open(f)).get('sfm_cluster') or {}
        if sc.get('id'):
            clusters[sc['id']] = sc['url']
    P, C, K, Zg = [], [], [], []
    cams = {}
    for ci, (cid, url) in enumerate(sorted(clusters.items())):
        f = os.path.join(cache, f'{cid}.zz')  # kept compressed (about a third of the size)
        if not os.path.exists(f):
            open(f, 'wb').write(fetch(url, ctx))
        rec = json.loads(zlib.decompress(open(f, 'rb').read()))[0]
        ref = rec['reference_lla']
        pts = np.array([p['coordinates'] for p in rec['points'].values()], float)
        rgb = np.array([p['color'] for p in rec['points'].values()], float)
        lat, lon, h = enu_to_lla(pts, ref)
        loc = np.stack([xy(a, b) for a, b in zip(lat, lon)])
        # cameras: OpenSfM centre = -R^T t
        shots = {}
        for sid, s in rec['shots'].items():
            R = rodrigues(s['rotation']); c = -R.T @ np.array(s['translation'])
            cl, co, chh = enu_to_lla(c[None], ref)
            shots[sid] = (xy(cl[0], co[0]), chh[0], R)
        # ground under each camera: low points 1.5-8 m around it (the road it stands on)
        for sid, (cxy, cz, R) in shots.items():
            d = np.hypot(loc[:, 0] - cxy[0], loc[:, 1] - cxy[1])
            near = (d > 1.5) & (d < 8.0) & (h < cz)
            if near.sum() < 15:
                continue
            g = float(np.percentile(h[near], 10))
            best = min(meta_xy, key=lambda i: np.linalg.norm(meta_xy[i] - cxy))
            if np.linalg.norm(meta_xy[best] - cxy) < 0.3 and best not in cams:
                cams[best] = {'shot': sid, 'xy': [float(cxy[0]), float(cxy[1])], 'z_cluster': float(cz), 'ground_z_cluster': g,
                             'cam_height_m': float(cz - g), 'cluster': cid, 'R': R.tolist()}
        # every point's height above the ground of its nearest camera in this cluster
        good = [(np.array(v[0]), v[1]) for v in shots.values()]
        gz_of = {sid: c['ground_z_cluster'] for sid, c in cams.items() if c['cluster'] == cid}
        if not gz_of:
            continue
        ids = list(gz_of)
        cxy = np.array([cams[i]['xy'] for i in ids]); gzz = np.array([gz_of[i] for i in ids])
        nearest = np.argmin(((loc[:, None, :] - cxy[None]) ** 2).sum(-1), 1)
        P.append(loc); C.append(rgb); K.append(np.full(len(loc), ci)); Zg.append(h - gzz[nearest])
    # a ground estimate under a camera can miss (no road points seen): keep heights a car or
    # backpack rig can have, else use the median of the good ones in the same cluster
    for cid in {c['cluster'] for c in cams.values()}:
        group = [c for c in cams.values() if c['cluster'] == cid]
        ok = [c['cam_height_m'] for c in group if 1.2 <= c['cam_height_m'] <= 3.5]
        fallback = float(np.median(ok)) if ok else 2.3
        for c in group:
            c['measured'] = 1.2 <= c['cam_height_m'] <= 3.5
            if not c['measured']:
                c['cam_height_m'] = fallback
                c['ground_z_cluster'] = c['z_cluster'] - fallback
    P = np.concatenate(P); Zg = np.concatenate(Zg)
    np.savez_compressed(os.path.join(out, 'mly_points.npz'), xy=P, z=Zg, rgb=np.concatenate(C),
                        cluster=np.concatenate(K))
    json.dump(cams, open(os.path.join(out, 'mly_cams.json'), 'w'), indent=1)
    np.save(os.path.join(out, 'mly_points_xyz.npy'), np.column_stack([P, Zg]))
    hs = [c['cam_height_m'] for c in cams.values() if c['measured']]
    print(f'{len(clusters)} clusters, {len(P)} points, {len(cams)}/{len(want)} pilot cameras placed ({len(hs)} heights measured); '
          f'camera height above ground: median {np.median(hs):.2f} m, range {min(hs):.2f}-{max(hs):.2f} m')


if __name__ == '__main__':
    main(*sys.argv[1:4])
