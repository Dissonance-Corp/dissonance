#!/usr/bin/env python3
"""The art of the Pixel art theme (design/themes/pixel.json), drawn from code at low resolution
and shown enlarged without smoothing (web `image-rendering: pixelated`, native NEAREST):

  landscape.png  the night under the channel list: dithered sky, moon, hills, pines, a castle
  stars.png      a tile of small stars for the backgrounds (repeats)

  python3 design/themes/pixel/make_art.py      (needs Pillow)

Deterministic (a fixed seed): running it again makes the same files.
"""
import math
import os
import random

from PIL import Image

HERE = os.path.dirname(os.path.abspath(__file__))
BG = (0x10, 0x0F, 0x27)

# 4x4 ordered dithering: the classic pixel-art way to blend two colors.
BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]


def hexc(h):
    return tuple(int(h[i : i + 2], 16) for i in (1, 3, 5))


def lerp(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3))


def landscape():
    w, h = 96, 112
    top = 20  # everything below moves up this much from the first drawing
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    px = img.load()
    rnd = random.Random(7)
    sky_top, sky_mid, sky_low = BG, hexc("#1B1544"), hexc("#2C2264")
    # Sky: fades in from transparent (the sidebar's own color above), then dithered bands.
    for y in range(h):
        t = y / (h - 1)
        if t < 0.5:
            c, k = sky_top, sky_mid
            f = t / 0.5
        else:
            c, k = sky_mid, sky_low
            f = (t - 0.5) / 0.5
        # Quantize to steps, dither between them.
        steps = 5
        level = f * steps
        base = math.floor(level)
        frac = level - base
        for x in range(w):
            q = (base + (1 if frac * 16 > BAYER[y % 4][x % 4] else 0)) / steps
            col = lerp(c, k, min(q, 1.0))
            alpha = 255 if y > 22 else round(255 * (y / 22))
            px[x, y] = (*col, alpha)
    # Stars in the sky.
    for _ in range(14):
        x, y = rnd.randrange(2, w - 2), rnd.randrange(14, 52)
        star = hexc("#8F84C8") if rnd.random() < 0.6 else hexc("#C9C0F0")
        px[x, y] = (*star, 255)
        if rnd.random() < 0.25:
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                px[x + dx, y + dy] = (*lerp(star, sky_mid, 0.5), 255)
    # Moon with a dithered halo.
    mx, my, r = 28, 46, 9
    for y in range(my - 17, my + 18):
        for x in range(mx - 17, mx + 18):
            if not (0 <= x < w and 0 <= y < h):
                continue
            d = math.hypot(x - mx, y - my)
            if d <= r:
                col = hexc("#A99CDC")
                # Lit from the upper left; a few craters.
                if (x - mx) + (y - my) > 6:
                    col = hexc("#9286C9")
                if (x - mx) + (y - my) < -9:
                    col = hexc("#C3B8EC")
                px[x, y] = (*col, 255)
            elif d <= r + 2:
                # A soft glow: a solid ring, then a dithered one fading out.
                px[x, y] = (*lerp(px[x, y][:3], hexc("#5A4AA6"), 0.55), 255)
            elif d <= r + 5 and (x + y) % 2 == 0:
                px[x, y] = (*lerp(px[x, y][:3], hexc("#4A3C8F"), 0.35), 255)
    for cx, cy, cr in ((25, 44, 1), (31, 49, 1), (26, 51, 1)):
        for y in range(cy - cr, cy + cr + 1):
            for x in range(cx - cr, cx + cr + 1):
                if math.hypot(x - cx, y - cy) <= cr:
                    px[x, y] = (*hexc("#8B7FC2"), 255)

    def ridge(base_y, amp, freq, phase, color, rough=0):
        for x in range(w):
            top = base_y - amp * math.sin(x * freq + phase) - (rnd.randint(0, rough) if rough else 0)
            for y in range(max(0, int(top)), h):
                px[x, y] = (*color, 255)

    def pine(cx, base, height, color):
        for i in range(height):
            y = base - i
            half = max(0, (height - i) // 2 - (1 if i % 4 == 3 else 0))
            for x in range(cx - half, cx + half + 1):
                if 0 <= x < w and 0 <= y < h:
                    px[x, y] = (*color, 255)
        for y in range(base, min(h, base + 3)):
            if 0 <= cx < w:
                px[cx, y] = (*color, 255)

    far, mid, near, ground = hexc("#3A2E7E"), hexc("#221A55"), hexc("#160F38"), hexc("#110C2A")
    ridge(90 - top, 5, 0.07, 1.0, far)
    # The castle on the hill, right: a keep with battlements, a tall tower, a lit window.
    castle = hexc("#120D30")
    def block(x0, x1, y0, y1):
        for x in range(x0, x1):
            for y in range(y0, y1):
                if 0 <= x < w and 0 <= y < h:
                    px[x, y] = (*castle, 255)
    block(66, 94, 74 - top, 100 - top)
    for x in range(66, 94, 3):
        block(x, x + 2, 71 - top, 74 - top)
    block(76, 86, 50 - top, 74 - top)
    for x in range(76, 86, 3):
        block(x, x + 2, 47 - top, 50 - top)
    block(88, 94, 62 - top, 74 - top)
    block(88, 90, 59 - top, 62 - top)
    block(92, 94, 59 - top, 62 - top)
    for x, y in ((80, 37), (81, 37), (80, 38), (81, 38), (71, 62), (71, 63)):
        px[x, y] = (*hexc("#7C6CC4"), 255)
    for i, cx in enumerate(range(4, w, 9)):
        pine(cx + rnd.randint(-2, 2), 78 + rnd.randint(-2, 2), 14 + rnd.randint(0, 6), mid)
    ridge(88, 3, 0.12, 2.5, mid)
    for cx in range(-2, w + 4, 7):
        pine(cx + rnd.randint(-2, 2), 98 + rnd.randint(-1, 2), 16 + rnd.randint(0, 8), near)
    ridge(104, 2, 0.2, 0.3, ground)
    return img


def stars():
    w = h = 128
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    px = img.load()
    rnd = random.Random(11)
    for _ in range(6):
        x, y = rnd.randrange(3, w - 3), rnd.randrange(3, h - 3)
        dim = hexc("#241C52") if rnd.random() < 0.7 else hexc("#33296E")
        px[x, y] = (*dim, 255)
        if rnd.random() < 0.3:
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                px[x + dx, y + dy] = (*hexc("#1C1645"), 255)
    return img


if __name__ == "__main__":
    landscape().save(os.path.join(HERE, "landscape.png"), optimize=True)
    stars().save(os.path.join(HERE, "stars.png"), optimize=True)
    print("landscape.png, stars.png")
