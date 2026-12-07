# SPDX-License-Identifier: AGPL-3.0-or-later
"""Shared helpers: OSM buildings in local metres, Mapillary pano cameras, facade rectification."""
import json, math, xml.etree.ElementTree as ET
import numpy as np
from PIL import Image

LAT0, LON0 = 38.34915, 38.32105
KY = 6371008.8 * math.pi / 180
KX = KY * math.cos(math.radians(LAT0))

def xy(lat, lon):
    return np.array([(lon - LON0) * KX, (lat - LAT0) * KY])

def load_buildings(path):
    root = ET.parse(path).getroot()
    nodes = {n.get('id'): (float(n.get('lat')), float(n.get('lon'))) for n in root.iter('node')}
    out = []
    for w in root.iter('way'):
        tags = {t.get('k'): t.get('v') for t in w.iter('tag')}
        if 'building' not in tags:
            continue
        refs = [nd.get('ref') for nd in w.iter('nd')]
        if len(refs) < 4 or refs[0] != refs[-1]:
            continue
        ring = [xy(*nodes[r]) for r in refs[:-1] if r in nodes]
        a = 0.5 * sum(ring[i][0] * ring[(i + 1) % len(ring)][1] - ring[(i + 1) % len(ring)][0] * ring[i][1] for i in range(len(ring)))
        if a < 0:
            ring = ring[::-1]
        out.append({'id': w.get('id'), 'tags': tags, 'ring': ring, 'area': abs(a)})
    return out

def rodrigues(r):
    r = np.asarray(r, float)
    th = np.linalg.norm(r)
    if th < 1e-12:
        return np.eye(3)
    k = r / th
    K = np.array([[0, -k[2], k[1]], [k[2], 0, -k[0]], [-k[1], k[0], 0]])
    return np.eye(3) + math.sin(th) * K + (1 - math.cos(th)) * K @ K

def load_cams(path, cam_height=2.3, heights=None):
    """Pano cameras. Camera height above the ground: measured per camera from Mapillary's own
    point cloud when `heights` (mly_cams.json from sfm_cluster.py, or env FL0WERS_CAMS) is
    given - a fixed 2.3 m is wrong on sloping streets - else `cam_height`."""
    import os
    meta = json.load(open(path, encoding='utf-8-sig'))
    heights = heights or os.environ.get('FL0WERS_CAMS')
    hm = json.load(open(heights)) if heights else {}
    reg_path = os.environ.get('FL0WERS_REGISTER')
    reg = json.load(open(reg_path)) if reg_path else {}
    cams = []
    for m in meta:
        lon, lat = m['computed_geometry']['coordinates']
        p = xy(lat, lon)
        h = hm.get(m['id'], {}).get('cam_height_m', cam_height)
        R = rodrigues(m['computed_rotation'])
        g = reg.get(m['id'])
        if g and g.get('how') != 'raw':
            # register.py moved this camera's cloud onto the map: move the camera with it
            p = p + np.array([g['dx'], g['dy']])
            a = math.radians(g.get('rot_deg', 0.0))
            Rz = np.array([[math.cos(a), -math.sin(a), 0], [math.sin(a), math.cos(a), 0], [0, 0, 1]])
            R = R @ Rz.T
        cams.append({'id': m['id'], 'C': np.array([p[0], p[1], h]), 'R': R,
                     'compass': m.get('computed_compass_angle'), 't': m['captured_at'], 'creator': m['creator']['username']})
    return cams

def project(cam, P, W, H):
    """World points (N,3) -> equirectangular pixel coords (N,2) and forward-visibility mask."""
    b = (cam['R'] @ (P - cam['C']).T).T  # camera frame: x right, y down, z forward
    lon = np.arctan2(b[:, 0], b[:, 2])
    lat = -np.arctan2(b[:, 1], np.hypot(b[:, 0], b[:, 2]))
    u = (lon / (2 * math.pi) + 0.5) * W
    v = (0.5 - lat / math.pi) * H
    return np.stack([u, v], 1)

def rectify(cam, img, a, b, z0, z1, px_per_m=40):
    """Sample a wall rectangle (a->b along the ground, z0..z1 metres) into a front-on image."""
    L = float(np.linalg.norm(b - a))
    w = max(8, int(L * px_per_m)); h = max(8, int((z1 - z0) * px_per_m))
    s = (np.arange(w) + 0.5) / w
    z = z1 - (np.arange(h) + 0.5) / h * (z1 - z0)
    S, Z = np.meshgrid(s, z)
    P = np.stack([a[0] + (b[0] - a[0]) * S, a[1] + (b[1] - a[1]) * S, Z], -1).reshape(-1, 3)
    arr = np.asarray(img)
    H_, W_ = arr.shape[:2]
    uv = project(cam, P, W_, H_)
    u = np.clip(uv[:, 0], 0, W_ - 1.001) ; v = np.clip(uv[:, 1], 0, H_ - 1.001)
    # bilinear
    u0 = np.floor(u).astype(int); v0 = np.floor(v).astype(int); du = (u - u0)[:, None]; dv = (v - v0)[:, None]
    u1 = (u0 + 1) % W_; v1 = np.minimum(v0 + 1, H_ - 1)
    px = (arr[v0, u0] * (1 - du) * (1 - dv) + arr[v0, u1] * du * (1 - dv) + arr[v1, u0] * (1 - du) * dv + arr[v1, u1] * du * dv)
    return Image.fromarray(px.reshape(h, w, 3).astype(np.uint8))

def facades(bld, min_len=4.0):
    """Outer wall segments with outward normals (ring is CCW, outside is to the right)."""
    r = bld['ring']; out = []
    for i in range(len(r)):
        a, b = r[i], r[(i + 1) % len(r)]
        d = b - a; L = float(np.linalg.norm(d))
        if L < min_len:
            continue
        u = d / L
        out.append({'i': i, 'a': a, 'b': b, 'len': L, 'n': np.array([u[1], -u[0]]), 'mid': (a + b) / 2})
    return out
