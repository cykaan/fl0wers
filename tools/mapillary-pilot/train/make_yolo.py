# SPDX-License-Identifier: AGPL-3.0-or-later
"""CMP facade database (CC BY-SA, Tylecek & Sara 2013) -> YOLO boxes for 4 classes.
Boxes come from the pixel label maps (connected regions per class): the XML boxes in the
mirror we can reach do not line up with the images."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import paths
import glob, re, os, random, shutil
from PIL import Image
SRC = '/tmp/cmpdl/t/base'; DST = os.path.join(paths.TRAIN, 'cmp')
KEEP = {'window': 0, 'door': 1, 'balcony': 2, 'shop': 3}
files = sorted(glob.glob(SRC + '/*.xml')); random.Random(7).shuffle(files)
split = {f: ('val' if i < 58 else 'train') for i, f in enumerate(files)}
for s in ('train', 'val'):
    os.makedirs(f'{DST}/images/{s}', exist_ok=True); os.makedirs(f'{DST}/labels/{s}', exist_ok=True)
nb = 0
import numpy as np
from scipy import ndimage
PIX = {3: 0, 4: 1, 7: 2, 12: 3}   # label ids in label_names.txt: window, door, balcony, shop
for f in files:
    name = os.path.basename(f)[:-4]; s = split[f]
    lab = np.array(Image.open(f'{SRC}/{name}.png')); H, W = lab.shape
    lines = []
    for lid, cls in PIX.items():
        comp, n = ndimage.label(lab == lid)
        for sl in ndimage.find_objects(comp):
            if sl is None: continue
            y0, y1, x0, x1 = sl[0].start, sl[0].stop, sl[1].start, sl[1].stop
            if (x1 - x0) < 4 or (y1 - y0) < 4: continue
            lines.append(f"{cls} {(x0 + x1) / 2 / W:.6f} {(y0 + y1) / 2 / H:.6f} {(x1 - x0) / W:.6f} {(y1 - y0) / H:.6f}")
            nb += cls == 2
    im = Image.open(f'{SRC}/{name}.jpg').convert('RGB'); im.thumbnail((768, 768)); im.save(f'{DST}/images/{s}/{name}.jpg', quality=92)
    open(f'{DST}/labels/{s}/{name}.txt', 'w').write('\n'.join(lines) + '\n')
open(f'{DST}/data.yaml', 'w').write(f"path: {DST}\ntrain: images/train\nval: images/val\nnames:\n  0: window\n  1: door\n  2: balcony\n  3: shop\n")
print('done, balcony boxes', nb)
