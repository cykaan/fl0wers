# SPDX-License-Identifier: AGPL-3.0-or-later
"""Train a small facade detector (window, door, balcony, shop) on the CMP facade database.
usage: python train.py <epochs> <run-name> [imgsz]"""
import sys
from ultralytics import YOLO

m = YOLO('/home/claude/models/yolo11n.pt')
m.train(data='/home/claude/train/cmp/data.yaml', imgsz=int(sys.argv[3]) if len(sys.argv) > 3 else 512,
        epochs=int(sys.argv[1]), batch=16, workers=2, device='cpu',
        project='/home/claude/train/runs', name=sys.argv[2], exist_ok=True, patience=100, plots=False,
        fliplr=0.5, degrees=0, mosaic=0.5, scale=0.3, translate=0.05, hsv_v=0.3, verbose=False)
