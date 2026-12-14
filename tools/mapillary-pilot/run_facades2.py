# SPDX-License-Identifier: MIT OR Apache-2.0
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
# real wall planes measured from the photo point cloud (wallmeasure.py); offset along the outward normal
WM = json.load(open(OUT + 'wallmeasure.json')) if len(sys.argv) < 3 else {}
BALCONY_WEIGHTS = sys.argv[1] if len(sys.argv) > 1 else os.path.join(paths.TRAIN, 'runs/cmp30/weights/best.pt')

def grad_x(img):
    a = np.asarray(img.convert('L'), np.float32)
    g = np.zeros_like(a); g[:, 1:-1] = a[:, 2:] - a[:, :-2]
    return np.abs(g)

def view_shift(c1, c2, a, b, z0, z1, ppm=20, maxs=4.0):
    """How far apart (metres along the wall) two photos put the same wall texture."""
    g1 = grad_x(rectify(c1, pano(c1['id']), a, b, z0, z1, px_per_m=ppm)); g2 = grad_x(rectify(c2, pano(c2['id']), a, b, z0, z1, px_per_m=ppm))
    best = (-1.0, 0)
    for s_ in range(-int(maxs * ppm), int(maxs * ppm) + 1):
        x = g1[:, max(0, s_):g1.shape[1] + min(0, s_)]; y = g2[:, max(0, -s_):g2.shape[1] + min(0, -s_)]
        x = x - x.mean(); y = y - y.mean()
        r = float((x * y).sum() / (np.sqrt((x * x).sum() * (y * y).sum()) + 1e-6))
        if r > best[0]: best = (r, s_)
    return best[0], best[1] / ppm

_pano = {}
def pano(cid):
    if cid not in _pano:
        if len(_pano) > 6: _pano.clear()
        _pano[cid] = Image.open(PANO_DIR + cid + '.jpg').convert('RGB')
    return _pano[cid]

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

# ---------------- detector ----------------
from ultralytics import YOLOE
model = YOLOE(os.path.join(paths.MODELS, 'yoloe-11l-seg.pt'))
CLASSES = ['building window', 'balcony railing', 'entrance door', 'storefront', 'glass enclosed balcony']
model.set_classes(CLASSES, model.get_text_pe(CLASSES))

from ultralytics import YOLO
balc_model = YOLO(BALCONY_WEIGHTS)
GLAZE = YOLOE(os.path.join(paths.MODELS, 'yoloe-11l-seg.pt'))
GL_CL = ['glass enclosed balcony', 'open balcony with railing']
GLAZE.set_classes(GL_CL, GLAZE.get_text_pe(GL_CL))

def balconies(img, top_z, zero_shot=()):
    """Balconies = union of the facade detector trained on CMP and the zero-shot detector
    (measured on 17 Malatya walls: precision 0.68, recall 0.70; boxes both agree on: 0.89 precision).
    Glazed or open: the zero-shot class when it saw the balcony, else a zero-shot check on the crop."""
    arr = np.asarray(img)[:, :, ::-1]; H, W = arr.shape[:2]; out = []
    for tx0, ty0, tx1, ty1 in tile_boxes(W, H):
        r = balc_model.predict(np.ascontiguousarray(arr[ty0:ty1, tx0:tx1]), conf=0.25, imgsz=640, verbose=False)[0]
        for (x0, y0, x1, y1), c, cf in zip(r.boxes.xyxy.tolist(), r.boxes.cls.tolist(), r.boxes.conf.tolist()):
            if balc_model.names[int(c)] != 'balcony': continue
            if (tx0 > 0 and x0 < 3) or (tx1 < W and x1 > (tx1 - tx0) - 3): continue
            x0, x1, y0, y1 = x0 + tx0, x1 + tx0, y0 + ty0, y1 + ty0
            w, zb = (x1 - x0) / PPM, top_z - y1 / PPM
            if not (0.8 < w < 9 and zb > 1.8): continue
            out.append([x0, y0, x1, y1, cf])
    out.sort(key=lambda b: -b[4]); keep = []
    for b in out:
        if all(iou(b[:4], k[:4]) < 0.3 for k in keep): keep.append(b + ['cmp', None])
    def cover(p, q):
        ix = max(0, min(p[2], q[2]) - max(p[0], q[0])); iy = max(0, min(p[3], q[3]) - max(p[1], q[1]))
        return ix * iy / max(1e-6, min((p[2] - p[0]) * (p[3] - p[1]), (q[2] - q[0]) * (q[3] - q[1])))
    for z in zero_shot:
        zb = list(z['px']); gl = z['cls'] == 'glass enclosed balcony'
        hit = [k for k in keep if cover(zb, k) > 0.3]
        for k in hit: k[5] = 'both'; k[6] = gl
        if not hit and (zb[2] - zb[0]) / PPM >= 0.8: keep.append(zb + [z['conf'], 'zero', gl])
    res = []
    for x0, y0, x1, y1, cf, src, zgl in keep:
        if zgl is not None:
            res.append({'x0': x0 / PPM, 'x1': x1 / PPM, 'z': round(top_z - y1 / PPM, 2), 'conf': round(cf, 3), 'glazed': bool(zgl), 'source': src, 'px': (x0, y0, x1, y1)})
            continue
        cy0 = max(0, int(y0 - 1.8 * PPM)); crop = np.ascontiguousarray(arr[cy0:int(y1) + 4, max(0, int(x0) - 8):int(x1) + 8])
        g = GLAZE.predict(crop, conf=0.01, imgsz=320, verbose=False)[0]
        sc = {k: 0.0 for k in GL_CL}
        for c, v in zip(g.boxes.cls.tolist(), g.boxes.conf.tolist()): sc[GL_CL[int(c)]] = max(sc[GL_CL[int(c)]], v)
        glazed = sc['glass enclosed balcony'] > 1.5 * sc['open balcony with railing'] and sc['glass enclosed balcony'] > 0.05
        res.append({'x0': x0 / PPM, 'x1': x1 / PPM, 'z': round(top_z - y1 / PPM, 2), 'conf': round(cf, 3), 'glazed': bool(glazed), 'source': src, 'px': (x0, y0, x1, y1)})
    return res

def tile_boxes(W, H):
    tiles = [(0, 0, W, H)]; tw = int(min(W, max(480, H * 0.9)))
    if W > tw * 1.2:
        step = int(tw * 0.7); x = 0
        while True:
            tiles.append((x, 0, min(W, x + tw), H))
            if x + tw >= W: break
            x = min(x + step, W - tw)
    return tiles

def iou(a, b):
    x0, y0, x1, y1 = max(a[0], b[0]), max(a[1], b[1]), min(a[2], b[2]), min(a[3], b[3])
    inter = max(0, x1 - x0) * max(0, y1 - y0)
    ua = (a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1]) - inter
    return inter / ua if ua > 0 else 0

def raw_detections(img):
    """Full image plus overlapping tiles (small windows on wide facades are found more reliably)."""
    arr = np.asarray(img)[:, :, ::-1]
    H, W = arr.shape[:2]
    dets = []
    tiles = [(0, 0, W, H)]
    tw = int(min(W, max(480, H * 0.9)))
    if W > tw * 1.2:
        step = int(tw * 0.7)
        x = 0
        while True:
            tiles.append((x, 0, min(W, x + tw), H))
            if x + tw >= W:
                break
            x = min(x + step, W - tw)
    for (tx0, ty0, tx1, ty1) in tiles:
        r = model.predict(np.ascontiguousarray(arr[ty0:ty1, tx0:tx1]), conf=0.02, imgsz=1024, verbose=False)[0]
        for (x0, y0, x1, y1), c, s in zip(r.boxes.xyxy.tolist(), r.boxes.cls.tolist(), r.boxes.conf.tolist()):
            # drop boxes cut by a tile edge (the neighbouring tile sees them whole)
            if (tx0 > 0 and x0 < 3) or (tx1 < W and x1 > (tx1 - tx0) - 3):
                continue
            dets.append(((x0 + tx0, y0 + ty0, x1 + tx0, y1 + ty0), c, s))
    return dets

def detect(img, top_z, wall_len):
    boxes = []
    for (x0, y0, x1, y1), c, s in raw_detections(img):
        cls = CLASSES[int(c)]
        w, h = (x1 - x0) / PPM, (y1 - y0) / PPM
        zc = top_z - ((y0 + y1) / 2) / PPM  # metres above ground
        zb = top_z - y1 / PPM
        if w > 0.85 * wall_len or w * h > 12:
            continue  # whole-building boxes
        if cls == 'storefront':
            if not (zb < 1.6 and 1.0 < w < 9 and 1.2 < h < 5):
                continue
        elif cls == 'entrance door':
            if not (zb < 1.2 and 0.7 < w < 3 and 1.6 < h < 3.6):
                continue
        elif cls in ('balcony railing', 'glass enclosed balcony'):
            if not (0.8 < w < 6 and 0.5 < h < 3.2 and zb > 2.0):
                continue
        else:  # window
            if not (0.45 < w < 3.2 and 0.6 < h < 3.0 and zc > 1.0):
                continue
        boxes.append({'cls': cls, 'conf': s, 'x0': x0 / PPM, 'x1': x1 / PPM, 'z0': zb, 'z1': top_z - y0 / PPM, 'px': (x0, y0, x1, y1)})
    # class-agnostic NMS, keep best
    boxes.sort(key=lambda b: -b['conf'])
    keep = []
    for b in boxes:
        if all(iou(b['px'], k['px']) < 0.4 for k in keep):
            keep.append(b)
    return keep

def summarise(boxes, wall_len, top_z):
    wins = [b for b in boxes if b['cls'] == 'building window' and b['conf'] >= 0.025]
    # storeys: cluster window centres by height
    rows = []
    for b in sorted(wins, key=lambda b: (b['z0'] + b['z1']) / 2):
        zc = (b['z0'] + b['z1']) / 2
        if rows and abs(zc - rows[-1]['zc']) < 1.0:
            rows[-1]['items'].append(b)
            rows[-1]['zc'] = np.mean([(x['z0'] + x['z1']) / 2 for x in rows[-1]['items']])
        else:
            rows.append({'zc': zc, 'items': [b]})
    rows = [r for r in rows if len(r['items']) >= 2 or wall_len < 8]
    shop = [b for b in boxes if b['cls'] == 'storefront' and b['conf'] >= 0.05]
    doors = [b for b in boxes if b['cls'] == 'entrance door' and b['conf'] >= 0.05]
    balc = [b for b in boxes if b['cls'] in ('balcony railing', 'glass enclosed balcony') and b['conf'] >= 0.05]
    storeys = []
    for r in rows:
        xs = sorted(((b['x0'] + b['x1']) / 2 / wall_len, (b['x1'] - b['x0']), (b['z1'] - b['z0']), (b['z0'] + b['z1']) / 2) for b in r['items'])
        storeys.append({'z': round(float(r['zc']), 2), 'windows': len(xs),
                        'u': [round(x[0], 3) for x in xs], 'zc': [round(x[3], 2) for x in xs],
                        'win_w': round(float(np.median([x[1] for x in xs])), 2),
                        'win_h': round(float(np.median([x[2] for x in xs])), 2)})
    return {
        'storeys_with_windows': len(storeys),
        'storeys': storeys,
        'shopfront': len(shop) >= 1,
        'shop_units': len(shop),
        'doors': [round(((b['x0'] + b['x1']) / 2) / wall_len, 3) for b in doors],
        'balconies': [{'u': round(((b['x0'] + b['x1']) / 2) / wall_len, 3), 'z': round(b['z0'], 2),
                       'glazed': b['cls'] == 'glass enclosed balcony'} for b in balc],
    }

evidence = {}
sheet = []
stats = collections.Counter()
for bld in B:
    for f in facades(bld, min_len=5.0):
        stats['facades'] += 1
        views = best_views(bld, f)
        if not views:
            stats['no_view'] += 1
            continue
        score, cam, dist, cosang = views[0]
        wh = wall_height(bld['tags'])
        top_z = (wh or 24.0) + 6.0
        key = f"{bld['id']}:{f['i']}"
        dep = WM.get(key, {}).get('depth', 0.0); off = f['n'] * dep
        img = pano(cam['id'])
        rect = rectify(cam, img, f['a'] + off, f['b'] + off, 0.0, top_z, px_per_m=PPM)
        # anchoring: measured plane and a second photo that puts the texture at the same place
        anchored, agree = False, None
        if key in WM and len(views) > 1:
            ncc, sh = view_shift(cam, views[1][1], f['a'] + off, f['b'] + off, 3.0, min(top_z - 6.0, 15.0))
            agree = {'ncc': round(ncc, 2), 'shift_m': round(sh, 2), 'second_pano': views[1][1]['id']}
            anchored = ncc >= 0.12 and abs(sh) <= 0.5
        # quality gate: the wall band (3 m .. 12 m) must not be mostly sky
        arr = np.asarray(rect).astype(int)
        r0 = max(0, int((top_z - min(12.0, (wh or 12.0))) * PPM)); r1 = int((top_z - 3.0) * PPM)
        band = arr[r0:r1]
        sky = ((band[..., 2] > band[..., 0] + 25) & (band[..., 2] > 140)).mean() if band.size else 1.0
        if sky > 0.25:
            stats['rejected_sky'] += 1
            continue
        boxes = detect(rect, top_z, f['len'])
        summ = summarise(boxes, f['len'], top_z)
        bal = balconies(rect, top_z, [b for b in boxes if b['cls'] in ('balcony railing', 'glass enclosed balcony') and b['conf'] >= 0.05])
        summ['balconies'] = [{'u': round((b['x0'] + b['x1']) / 2 / f['len'], 3), 'z': b['z'], 'w': round(b['x1'] - b['x0'], 2),
                              'glazed': b['glazed'], 'conf': b['conf'], 'source': b['source']} for b in bal]
        rect.save(OUT + f"rect2_{key.replace(':','_')}.jpg", quality=88)
        evidence[key] = {'sky_fraction': round(float(sky), 3), 'way': bld['id'], 'edge': f['i'], 'len_m': round(f['len'], 2), 'osm_levels': bld['tags'].get('building:levels'),
                         'pano': cam['id'], 'photographer': cam['creator'], 'captured_at': cam['t'],
                         'dist_m': round(dist, 1), 'frontal': round(cosang, 2),
                         'plane': 'measured' if key in WM else 'osm', 'plane_offset_m': dep, 'anchored': anchored, 'view_agreement': agree, **summ}
        stats['with_view'] += 1
        # annotated crop for checking
        im = rect.copy(); d = ImageDraw.Draw(im)
        col = {'building window': (40, 120, 255), 'balcony railing': (255, 160, 0), 'entrance door': (200, 0, 200),
               'storefront': (0, 200, 120), 'glass enclosed balcony': (255, 60, 60)}
        for b in boxes:
            if b['cls'] in ('balcony railing', 'glass enclosed balcony'): continue
            d.rectangle(b['px'], outline=col[b['cls']], width=3)
        for b in bal:
            d.rectangle(b['px'], outline=(255, 60, 60) if b['glazed'] else (255, 160, 0), width=5)
        im.thumbnail((640, 420))
        sheet.append((key, im, summ, bld['tags'].get('building:levels')))

json.dump(evidence, open(OUT + 'facade_evidence_v2.json', 'w'), indent=1)
print(dict(stats))
# contact sheets, 6 per page
for p in range(0, len(sheet), 6):
    page = Image.new('RGB', (1300, 3 * 470), (245, 245, 245)); d = ImageDraw.Draw(page)
    for j, (key, im, s, lv) in enumerate(sheet[p:p + 6]):
        x, y = (j % 2) * 650 + 5, (j // 2) * 470 + 5
        page.paste(im, (x, y + 40))
        wins = [st['windows'] for st in s['storeys']]
        d.text((x, y + 4), f"{key}  osm_levels={lv}  rows={len(wins)} win/row={wins}", fill=(0, 0, 0))
        d.text((x, y + 20), f"shop={s['shop_units']} doors={len(s['doors'])} balconies={len(s['balconies'])}", fill=(0, 0, 0))
    page.save(OUT + f'sheet2_{p // 6:02d}.jpg', quality=85)
print('sheets', (len(sheet) + 5) // 6)
