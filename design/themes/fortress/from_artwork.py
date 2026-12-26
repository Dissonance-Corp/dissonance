#!/usr/bin/env python3
"""The Fortress theme's backgrounds from an artwork (the theme's author made it; at any size,
from 1672×941 up to 4K), cut into the chat's background and the sidebar's.

  python3 design/themes/fortress/from_artwork.py <artwork.png>   (needs Pillow, NumPy and OpenCV)

The artwork's banners carry a game's faction emblems, which are its trademarks: they are painted
out (inpainted from the cloth around them) and the theme's own drawn in their place, following
the cloth's light: crossed swords on the red banners, a sun with a flame on the blue.
"""
import math
import os
import sys

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = os.path.dirname(os.path.abspath(__file__))
BASE_W = 1672  # the coordinates below are on this width; they scale with the artwork

# Red banners: (x0, y0, x1, y1) around each emblem.
RED = [
    (1452, 288, 1535, 414),
    (1338, 590, 1430, 740, "whole"),
    (1024, 498, 1060, 540),
    (1020, 656, 1052, 706),
    (1053, 656, 1085, 706),
    (1598, 538, 1640, 596),
    (473, 822, 498, 866),
]
# The blue banner's emblem (inside its gold trim).
BLUE = (106, 540, 222, 718)


def scaled(box, k):
    return tuple(int(round(v * k)) for v in box)


def paint_out(img, box, mask_fn, pad):
    x0, y0, x1, y1 = box
    x0, y0, x1, y1 = max(0, x0 - pad), max(0, y0 - pad), min(img.shape[1], x1 + pad), min(img.shape[0], y1 + pad)
    region = img[y0:y1, x0:x1]
    mask = mask_fn(region).astype(np.uint8) * 255
    # Only inside the emblem's box (not the cloth's edges around it).
    keep = np.zeros_like(mask)
    keep[pad : mask.shape[0] - pad, pad : mask.shape[1] - pad] = 255
    mask = cv2.bitwise_and(mask, keep)
    mask = cv2.dilate(mask, np.ones((3, 3), np.uint8), iterations=max(1, pad // 3))
    img[y0:y1, x0:x1] = cv2.inpaint(region, mask, max(3, pad), cv2.INPAINT_TELEA)


def whole(region):
    # The emblem's whole oval: where it is lit like the cloth itself, only rebuilding it all works.
    h, w = region.shape[:2]
    yy, xx = np.mgrid[0:h, 0:w]
    return ((xx - w / 2) / (w * 0.36)) ** 2 + ((yy - h / 2) / (h * 0.4)) ** 2 <= 1


def dark_on_red(region):
    r = region[..., 2].astype(np.float32)  # BGR
    ring = np.concatenate([r[:3].ravel(), r[-3:].ravel(), r[:, :3].ravel(), r[:, -3:].ravel()])
    # Darker than the cloth around it: the emblem (lit by torches it is lighter, so a soft limit).
    return r < np.median(ring) * 0.78


def gold_on_blue(region):
    b, g, r = [region[..., i].astype(np.int32) for i in range(3)]
    return (r > 110) & (r > b + 45) & (g > b + 15)


def emblem_layer(size, draw_fn, ss=4):
    w, h = size
    layer = Image.new("L", (w * ss, h * ss), 0)
    draw_fn(ImageDraw.Draw(layer), w * ss, h * ss)
    return layer.resize((w, h), Image.LANCZOS)


def crossed_swords(d, w, h):
    cx, cy, s = w / 2, h * 0.44, min(w, h) * 0.34
    lw = max(2, int(min(w, h) * 0.09))
    for sgn in (1, -1):
        d.line([(cx - s * sgn, cy - s), (cx + s * sgn * 0.75, cy + s * 0.75)], fill=255, width=lw)
        # Guards and pommels.
        gx, gy = cx + s * sgn * 0.45, cy + s * 0.45
        d.line([(gx - s * 0.25, gy + s * 0.25 * sgn * sgn), (gx + s * 0.25 * sgn, gy - s * 0.25)], fill=255, width=lw)
        d.ellipse([cx + s * sgn * 0.85 - lw, cy + s * 0.85 - lw, cx + s * sgn * 0.85 + lw, cy + s * 0.85 + lw], fill=255)


def sun_flame(d, w, h):
    cx, cy, r = w / 2, h * 0.47, min(w, h) * 0.3
    lw = max(2, int(r * 0.16))
    for k in range(16):
        a = k * math.pi / 8
        r0, r1, t = r * 1.05, r * (1.5 if k % 2 == 0 else 1.28), 0.12
        d.polygon([(cx + math.cos(a - t) * r0, cy + math.sin(a - t) * r0), (cx + math.cos(a) * r1, cy + math.sin(a) * r1), (cx + math.cos(a + t) * r0, cy + math.sin(a + t) * r0)], fill=255)
    d.ellipse([cx - r, cy - r, cx + r, cy + r], outline=255, width=lw)
    pts = []
    for k in range(41):
        tt = k / 40 * 2 * math.pi
        rr = r * 0.72 * (0.55 + 0.45 * math.sin(tt / 2) ** 1.6)
        pts.append((cx + math.sin(tt) * rr * 0.62 * (1 + 0.08 * math.sin(3 * tt)), cy + r * 0.3 - (1 - math.cos(tt)) * rr * 0.62 + rr * 0.15))
    d.polygon(pts, fill=255)


def stamp(img, box, draw_fn, color, mode):
    """Draws an emblem into `box`, shaded by the cloth under it (its folds stay visible)."""
    x0, y0, x1, y1 = box
    region = img[y0:y1, x0:x1].astype(np.float32)
    alpha = np.asarray(emblem_layer((x1 - x0, y1 - y0), draw_fn), np.float32)[..., None] / 255.0
    alpha = alpha * 0.92
    shade = region.mean(axis=2, keepdims=True)
    shade = shade / max(shade.mean(), 1.0)
    col = np.array(color[::-1], np.float32)  # RGB → BGR
    if mode == "dark":
        ink = region * 0.25 + col * 0.15
    else:
        ink = np.clip(col * (0.55 + 0.45 * shade), 0, 255)
    img[y0:y1, x0:x1] = np.clip(region * (1 - alpha) + ink * alpha, 0, 255).astype(np.uint8)


def main(path):
    img = cv2.imread(path, cv2.IMREAD_COLOR)
    h, w = img.shape[:2]
    k = w / BASE_W
    pad = max(3, int(4 * k))
    for box in RED:
        mask = whole if box[-1] == "whole" else dark_on_red
        b = scaled(box[:4], k)
        # Twice: the second pass takes what the first left at the emblem's lighter edges.
        paint_out(img, b, mask, pad)
        paint_out(img, b, dark_on_red, pad)
        stamp(img, b, crossed_swords, (28, 10, 8), "dark")
    b = scaled(BLUE, k)
    paint_out(img, b, gold_on_blue, pad)
    stamp(img, b, sun_flame, (226, 170, 64), "gold")
    rgb = Image.fromarray(cv2.cvtColor(img, cv2.COLOR_BGR2RGB))
    cut(rgb, w, h)


def cut(rgb, w, h):
    # The chat: the fortress side, no wider than 2560.
    chat = rgb.crop((int(w * 0.2), 0, w, h))
    if chat.width > 2560:
        chat = chat.resize((2560, round(chat.height * 2560 / chat.width)), Image.LANCZOS)
    chat.save(os.path.join(HERE, "chat.webp"), quality=84, method=6)
    # The sidebar: the blue banner and its mountains, fading in from the top.
    side = rgb.crop((0, int(h * 0.3), int(w * 0.25), h)).convert("RGBA")
    if side.width > 600:
        side = side.resize((600, round(side.height * 600 / side.width)), Image.LANCZOS)
    a = np.asarray(side, np.float32)
    ys = np.arange(a.shape[0]) / a.shape[0]
    # A little darker, so the channel names over it read; fading in over its top third.
    a[..., :3] *= 0.82
    a[..., 3] = np.clip((ys - 0.02) / 0.34, 0, 1)[:, None] * 255
    Image.fromarray(a.astype(np.uint8), "RGBA").save(os.path.join(HERE, "sidebar.webp"), quality=84, method=6)
    rgb.save(os.path.join(HERE, "artwork-preview.jpg"), quality=80)
    print("chat.webp, sidebar.webp")


if __name__ == "__main__":
    main(sys.argv[1])
