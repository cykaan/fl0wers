# SPDX-License-Identifier: MIT OR Apache-2.0
"""Fuse up to three photos of one wall into one clean texture (after Arnis' fuse step).

All views are already rectified onto the same wall rectangle (same size, same pixels per
metre). Then:
1. each view is lined up with the best one by phase correlation; shifts over 1.5 m mean the
   photos are not of the same wall and the view is dropped;
2. after the shift, a residual over 0.75 m again means it is not the same wall: the best
   view is used alone;
3. exposure is matched to the best view in OkLab, over the pixels both see;
4. every pixel takes the weighted median of the views (parked cars and passers-by, seen
   by only one photo, drop out); weights are relative to the best view, floored at 0.25 of
   it (an absolute floor emptied every wall);
5. holes narrower than 1.5 m are filled from around them, wider ones stay empty (nothing
   is made up).
"""
import numpy as np
import cv2

MAX_SHIFT_M = 1.5
MAX_RESIDUAL_M = 0.75
HOLE_M = 1.5


def srgb_to_oklab(rgb):
    c = rgb / 255.0
    c = np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)
    M1 = np.array([[0.4122214708, 0.5363325363, 0.0514459929],
                   [0.2119034982, 0.6806995451, 0.1073969566],
                   [0.0883024619, 0.2817188376, 0.6299787005]])
    M2 = np.array([[0.2104542553, 0.7936177850, -0.0040720468],
                   [1.9779984951, -2.4285922050, 0.4505937099],
                   [0.0259040371, 0.7827717662, -0.8086757660]])
    return np.cbrt(c @ M1.T) @ M2.T


def oklab_to_srgb(lab):
    M2i = np.array([[1.0, 0.3963377774, 0.2158037573],
                    [1.0, -0.1055613458, -0.0638541728],
                    [1.0, -0.0894841775, -1.2914855480]])
    M1i = np.array([[4.0767416621, -3.3077115913, 0.2309699292],
                    [-1.2684380046, 2.6097574011, -0.3413193965],
                    [-0.0041960863, -0.7034186147, 1.7076147010]])
    c = ((lab @ M2i.T) ** 3) @ M1i.T
    c = np.clip(c, 0, 1)
    c = np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)
    return (c * 255).round().astype(np.uint8)


def valid_of(img):
    """Pixels a rectified view really saw (rectify leaves black outside the photo)."""
    return img.reshape(img.shape[0], img.shape[1], -1).max(-1) > 3


def edges(img):
    g = cv2.cvtColor(img.astype(np.uint8), cv2.COLOR_RGB2GRAY).astype(np.float32)
    return np.abs(cv2.Sobel(g, cv2.CV_32F, 1, 0)) + np.abs(cv2.Sobel(g, cv2.CV_32F, 0, 1))


def shift_between(ref, img):
    """(dx, dy) pixels that move `img` onto `ref`."""
    win = cv2.createHanningWindow(ref.shape[1::-1], cv2.CV_32F)
    (dx, dy), _ = cv2.phaseCorrelate(edges(ref), edges(img), win)
    return -dx, -dy


def move(img, dx, dy):
    M = np.float32([[1, 0, dx], [0, 1, dy]])
    return cv2.warpAffine(img, M, img.shape[1::-1], flags=cv2.INTER_LINEAR, borderValue=0)


def fuse(views, ppm):
    """views: [(rgb uint8 HxWx3, weight)], best first. Returns (rgb, info dict)."""
    views = sorted(views, key=lambda v: -v[1])
    best, wbest = views[0]
    info = {'views': len(views), 'used': 1, 'dropped': [], 'shifts_m': []}
    if len(views) == 1:
        return best, info
    kept = [(best.astype(np.float32), 1.0)]
    for img, w in views[1:]:
        dx, dy = shift_between(best, img)
        if np.hypot(dx, dy) / ppm > MAX_SHIFT_M:
            info['dropped'].append('shift %.2f m' % (np.hypot(dx, dy) / ppm))
            continue
        moved = move(img.astype(np.float32), dx, dy)
        rx, ry = shift_between(best, moved)
        if np.hypot(rx, ry) / ppm > MAX_RESIDUAL_M:
            info['dropped'].append('residual %.2f m' % (np.hypot(rx, ry) / ppm))
            continue
        info['shifts_m'].append(round(float(np.hypot(dx, dy) / ppm), 2))
        kept.append((moved, max(w / wbest, 0.25)))
    if len(kept) == 1:
        return best, info
    labs, masks, ws = [], [], []
    ref_lab = srgb_to_oklab(kept[0][0])
    ref_ok = valid_of(kept[0][0])
    for img, w in kept:
        lab = srgb_to_oklab(img)
        ok = valid_of(img)
        both = ok & ref_ok
        if both.sum() > 500 and len(labs):
            for k in range(3):  # match mean and spread of each channel to the best view
                a, b = lab[..., k][both], ref_lab[..., k][both]
                lab[..., k] = (lab[..., k] - a.mean()) * (b.std() / (a.std() + 1e-6)) + b.mean()
        labs.append(lab); masks.append(ok); ws.append(w)
    L = np.stack(labs)                  # V x H x W x 3
    W = np.stack([m * w for m, w in zip(masks, ws)]).astype(np.float32)  # V x H x W
    # weighted median per pixel, on lightness order (keeps a, b with their L)
    order = np.argsort(L[..., 0], axis=0)
    Ls = np.take_along_axis(L, order[..., None], 0)
    Ws = np.take_along_axis(W, order, 0)
    cum = np.cumsum(Ws, 0)
    tot = cum[-1]
    pick = (cum >= tot[None] / 2).argmax(0)
    out = np.take_along_axis(Ls, pick[None, ..., None], 0)[0]
    rgb = oklab_to_srgb(out)
    hole = tot <= 0
    rgb[hole] = 0
    info['used'] = len(kept)
    # fill only narrow holes
    if hole.any():
        n, lab_img, stats, _ = cv2.connectedComponentsWithStats(hole.astype(np.uint8))
        small = np.zeros_like(hole)
        for i in range(1, n):
            if min(stats[i, cv2.CC_STAT_WIDTH], stats[i, cv2.CC_STAT_HEIGHT]) < HOLE_M * ppm:
                small |= lab_img == i
        if small.any():
            rgb = cv2.inpaint(rgb, small.astype(np.uint8), 3, cv2.INPAINT_TELEA)
        info['holes_left_m2'] = round(float((hole & ~small).sum()) / ppm ** 2, 1)
    return rgb, info
