# SPDX-License-Identifier: AGPL-3.0-or-later
"""Pilot: for every OSM facade in the area, pick the best Mapillary panorama, rectify the
wall, detect windows / doors / storefronts / balconies, and summarise per storey.
Writes facade_evidence.json and contact sheets for checking."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import paths
import sys, json, math, collections
sys.path.insert(0, paths.SCRIPTS)
import numpy as np
from PIL import Image, ImageDraw
from geo import load_buildings, load_cams, rectify, facades, project

PPM = 40  # pixels per metre in rectified images
LEVEL_H = 3.0
PANO_DIR = paths.PANO + '/'
OUT = paths.PILOT + '/'

B = load_buildings(OUT + 'pilot.osm')
cams = load_cams(paths.META)

def seg_intersect(p, q, a, b):
    d1, d2 = q - p, b - a
    den = d1[0] * d2[1] - d1[1] * d2[0]
    if abs(den) < 1e-9:
        return False
    t = ((a[0] - p[0]) * d2[1] - (a[1] - p[1]) * d2[0]) / den
    u = ((a[0] - p[0]) * d1[1] - (a[1] - p[1]) * d1[0]) / den
    return 0.02 < t < 0.98 and 0 <= u <= 1

def occluded_fraction(cam_xy, f, own_id):
    hits = 0
    samples = [f['a'] + (f['b'] - f['a']) * s for s in (0.15, 0.5, 0.85)]
    for p in samples:
        tgt = p + f['n'] * 0.3
        for b in B:
            if b['id'] == own_id:
                continue
            r = b['ring']
            if any(seg_intersect(cam_xy, tgt, r[i], r[(i + 1) % len(r)]) for i in range(len(r))):
                hits += 1
                break
    return hits / len(samples)

def wall_height(tags):
    lv = tags.get('building:levels')
    try:
        return float(lv) * LEVEL_H + 1.0
    except (TypeError, ValueError):
        return None

def best_views(bld, f, k=2):
    out = []
    for c in cams:
        v = c['C'][:2] - f['mid']
        d = float(np.linalg.norm(v))
        if not (6 < d < 28):
            continue
        cosang = float(np.dot(v / d, f['n']))
        if cosang < 0.72:
            continue
        occ = occluded_fraction(c['C'][:2], f, bld['id'])
        if occ > 0.34:
            continue
        # prefer frontal, moderately close, recent
        score = cosang * 2 - abs(d - 15) / 25 - occ
        out.append((score, c, d, cosang))
    out.sort(key=lambda x: -x[0])
    return out[:k]

