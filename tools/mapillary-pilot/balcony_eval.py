# SPDX-License-Identifier: MIT OR Apache-2.0
"""Run a balcony detector on the evaluation walls and draw its boxes for checking.
usage: balcony_eval.py yoloe|<weights.pt> <out_dir> idx,idx,..."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import paths
import sys, json, os
import numpy as np
from PIL import Image, ImageDraw
PPM = 40
mode, out_dir, idxs = sys.argv[1], sys.argv[2], [int(i) for i in sys.argv[3].split(',')]
os.makedirs(out_dir, exist_ok=True)
walls = json.load(open(os.path.join(paths.EVAL, 'walls.json')))
if mode == 'yoloe':
    from ultralytics import YOLOE
    model = YOLOE(os.path.join(paths.MODELS, 'yoloe-11l-seg.pt'))
    CL = ['balcony railing', 'glass enclosed balcony', 'building window']
    model.set_classes(CL, model.get_text_pe(CL)); BAL = {0: 'open', 1: 'glazed'}; CONF = 0.05; IMGSZ = 1024
else:
    from ultralytics import YOLO
    model = YOLO(mode); CL = model.names; BAL = {k: 'balcony' for k, v in CL.items() if v == 'balcony'}; CONF = float(os.environ.get('CONF', 0.25)); IMGSZ = 640
def tiles(W, H):
    t = [(0, 0, W, H)]; tw = int(min(W, max(480, H * 0.9)))
    if W > tw * 1.2:
        x = 0; step = int(tw * 0.7)
        while True:
            t.append((x, 0, min(W, x + tw), H))
            if x + tw >= W: break
            x = min(x + step, W - tw)
    return t
res = {}
for i in idxs:
    w = walls[i]; im = Image.open(os.path.join(paths.EVAL, f"{w['key']}.jpg")).convert('RGB'); arr = np.asarray(im)[:, :, ::-1]
    H, W = arr.shape[:2]; boxes = []
    for tx0, ty0, tx1, ty1 in tiles(W, H):
        r = model.predict(np.ascontiguousarray(arr[ty0:ty1, tx0:tx1]), conf=CONF, imgsz=IMGSZ, verbose=False)[0]
        for (x0, y0, x1, y1), c, s in zip(r.boxes.xyxy.tolist(), r.boxes.cls.tolist(), r.boxes.conf.tolist()):
            if int(c) not in BAL: continue
            if (tx0 > 0 and x0 < 3) or (tx1 < W and x1 > (tx1 - tx0) - 3): continue
            bw, bh = (x1 - x0) / PPM, (y1 - y0) / PPM
            if not (0.8 < bw < 7 and 0.4 < bh < 3.5 and (H - (y1 + ty0)) / PPM > 2.0): continue
            boxes.append([x0 + tx0, y0 + ty0, x1 + tx0, y1 + ty0, s, BAL[int(c)]])
    boxes.sort(key=lambda b: -b[4]); keep = []
    for b in boxes:
        ok = True
        for k in keep:
            ix = max(0, min(b[2], k[2]) - max(b[0], k[0])); iy = max(0, min(b[3], k[3]) - max(b[1], k[1]))
            if ix * iy > 0.4 * min((b[2] - b[0]) * (b[3] - b[1]), (k[2] - k[0]) * (k[3] - k[1])): ok = False; break
        if ok: keep.append(b)
    d = ImageDraw.Draw(im)
    for j, b in enumerate(keep):
        col = (255, 0, 255) if b[5] != 'glazed' else (0, 200, 255)
        d.rectangle(b[:4], outline=col, width=5); d.text((b[0] + 5, b[1] + 5), f"{j}", fill=col)
    im.thumbnail((700, 700)); im.save(f'{out_dir}/{i:02d}.jpg', quality=85)
    res[i] = [[round(v, 1) if isinstance(v, float) else v for v in b] for b in keep]
    print(i, len(keep), flush=True)
json.dump(res, open(f'{out_dir}/boxes.json', 'w'))
