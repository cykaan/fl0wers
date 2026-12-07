# SPDX-License-Identifier: AGPL-3.0-or-later
"""Pick the photos worth downloading for each wall, before downloading any (after Arnis).

From camera positions alone (use the registered/measured camera centres, not the raw GPS:
the shift can reach ~12 m, so this runs after register.py):
  - the camera is in front of the wall, 4-35 m away (35-45 m: a 'far' spare),
  - the view hits the wall less than 60 degrees off square,
  - the wall spans more than 12 degrees of the view,
  - line of sight: 9 points 0.1 m in front of the wall are visible from the camera past
    every other outline (a point counts as seen when no outline edge crosses the ray).
Then, on a small preview only (512 px wide thumbnails), pixel gates: blur, night, over- or
under-exposure.
Usage: python3 visibility.py <pilot.osm> <pano_meta.json> [preview dir]  -> visibility.json
"""
import json, math, os, sys
import numpy as np
from geo import load_buildings, load_cams, facades


def crosses(p, q, a, b):
    def orient(u, v, w):
        return (v[0] - u[0]) * (w[1] - u[1]) - (v[1] - u[1]) * (w[0] - u[0])
    return (orient(p, q, a) * orient(p, q, b) < 0) and (orient(a, b, p) * orient(a, b, q) < 0)


def candidates(B, cams):
    edges = [(b['ring'][i], b['ring'][(i + 1) % len(b['ring'])]) for b in B for i in range(len(b['ring']))]
    E = np.array([[*a, *c] for a, c in edges])
    out = {}
    for b in B:
        for f in facades(b, 4.0):
            key = f"{b['id']}:{f['i']}"
            near, far = [], []
            for c in cams:
                v = c['C'][:2] - f['mid']
                d = float(np.linalg.norm(v))
                if d < 4 or d > 45 or np.dot(v, f['n']) <= 0:
                    continue
                incidence = math.degrees(math.acos(min(1.0, np.dot(v / d, f['n']))))
                if incidence >= 60:
                    continue
                va, vb = f['a'] - c['C'][:2], f['b'] - c['C'][:2]
                span = math.degrees(math.acos(np.clip(np.dot(va, vb) / (np.linalg.norm(va) * np.linalg.norm(vb)), -1, 1)))
                if span <= 12:
                    continue
                # line of sight to 9 points just in front of the wall
                seen = 0
                for t in np.linspace(0.05, 0.95, 9):
                    p = f['a'] + (f['b'] - f['a']) * t + f['n'] * 0.1
                    q = c['C'][:2]
                    lo = np.minimum(p, q) - 0.01; hi = np.maximum(p, q) + 0.01
                    m = ((np.minimum(E[:, 0], E[:, 2]) <= hi[0]) & (np.maximum(E[:, 0], E[:, 2]) >= lo[0]) &
                         (np.minimum(E[:, 1], E[:, 3]) <= hi[1]) & (np.maximum(E[:, 1], E[:, 3]) >= lo[1]))
                    if not any(crosses(p, q, e[:2], e[2:]) for e in E[m]):
                        seen += 1
                if seen < 5:
                    continue
                entry = {'id': c['id'], 'dist_m': round(d, 1), 'incidence_deg': round(incidence), 'span_deg': round(span), 'seen': seen}
                (near if d <= 35 else far).append(entry)
            near.sort(key=lambda e: (e['incidence_deg'] + abs(e['dist_m'] - 15)))
            if near or far:
                out[key] = {'near': near[:4], 'far': far[:2]}
    return out


def pixel_gate(path):
    """True when a preview looks usable: sharp enough, daylight, not burnt out or black."""
    from PIL import Image
    im = np.asarray(Image.open(path).convert('L').resize((512, 256)), np.float32)
    lap = np.abs(im[1:-1, 1:-1] * 4 - im[:-2, 1:-1] - im[2:, 1:-1] - im[1:-1, :-2] - im[1:-1, 2:]).var()
    mean = im.mean()
    clipped = ((im > 250) | (im < 5)).mean()
    return bool(lap > 60 and 45 < mean < 215 and clipped < 0.25), {'sharp': round(float(lap)), 'mean': round(float(mean)), 'clipped': round(float(clipped), 2)}


if __name__ == '__main__':
    B = load_buildings(sys.argv[1])
    cams = load_cams(sys.argv[2])
    res = candidates(B, cams)
    if len(sys.argv) > 3:
        for k, v in res.items():
            for e in v['near'] + v['far']:
                p = os.path.join(sys.argv[3], e['id'] + '.jpg')
                if os.path.exists(p):
                    e['usable'], e['pixels'] = pixel_gate(p)
    json.dump(res, open('visibility.json', 'w'), indent=1)
    need = {e['id'] for v in res.values() for e in v['near']}
    print(f"{len(res)} walls have a photo in reach; {len(need)} of {len(cams)} panoramas are needed")
