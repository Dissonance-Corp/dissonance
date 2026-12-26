"""The Pergaminho (parchment) theme's art, drawn from code: parchment, leather and gold, after
an old map and quest log (aged paper in dark frames with gold trim, red buttons with a gold rim,
round gold medallions).

  python3 design/themes/parchment/make_art.py   (needs Pillow and NumPy)

Everything is drawn at twice the size it is shown (sharp on 2x screens) and written next to
this file; the web copies them to frontend/public/themes/parchment/ and the native app bakes
them in (parchment.rs).

  parchment.webp     the chat's background: a sheet of aged paper, creased like a folded map,
                     its edges darkened and burnt (shown `cover`)
  vellum.webp        tileable parchment, a little darker (columns, headers, member list)
  leather.webp       tileable dark leather (the server rail)
  frame.png          gold 9-slice: a dark outer line, a gold bevel, a dark groove, a fine gold
                     line inside, a gold knot at each corner (fields, the message box, the
                     user card); 24 px edges at 2x, its middle clear
  trim.png           a gold-and-iron strip, repeats across (under the headers)
  button.png         9-slice over a button's own color: a gold rim and the gloss of the game's
                     red buttons (light above, dark below); 16 px edges at 2x, the middle
                     translucent so the accent shows through
  medallion.png      a round gold medallion with a dark well, behind each server on the rail
  medallion-on.png   the same with its well lit red and gold (the selected server)
  ring.png           a gold ring around avatars
"""

from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

HERE = Path(__file__).resolve().parent
RNG = np.random.default_rng(7)


# --------------------------------------------------------------------------- noise


def noise(h, w, scale, rng=RNG):
    """Smooth periodic noise (tiles seamlessly) in 0..1: white noise low-passed in Fourier
    space, `scale` being roughly the size of its blobs in pixels."""
    white = rng.standard_normal((h, w))
    fy = np.fft.fftfreq(h)[:, None]
    fx = np.fft.fftfreq(w)[None, :]
    f = np.sqrt(fx * fx + fy * fy)
    filt = np.exp(-((f * scale) ** 2))
    n = np.real(np.fft.ifft2(np.fft.fft2(white) * filt))
    n -= n.min()
    return n / max(n.max(), 1e-9)


def znoise(h, w, sx, sy=None, rng=RNG):
    """Periodic noise, standardised (mean 0, deviation 1); `sx`/`sy` its grain across/down."""
    sy = sx if sy is None else sy
    white = rng.standard_normal((h, w))
    fy = np.fft.fftfreq(h)[:, None]
    fx = np.fft.fftfreq(w)[None, :]
    filt = np.exp(-((fx * sx) ** 2 + (fy * sy) ** 2))
    n = np.real(np.fft.ifft2(np.fft.fft2(white) * filt))
    return (n - n.mean()) / max(n.std(), 1e-9)


def fbm(h, w, base, octaves=5, rng=RNG):
    total = np.zeros((h, w))
    amp, s, norm = 1.0, base, 0.0
    for _ in range(octaves):
        total += amp * noise(h, w, s, rng)
        norm += amp
        amp *= 0.5
        s = max(1.0, s / 2)
    return total / norm


def lerp(a, b, t):
    a = np.asarray(a, dtype=np.float64)
    b = np.asarray(b, dtype=np.float64)
    return a + (b - a) * t[..., None]


def rgb(hexs):
    hexs = hexs.lstrip("#")
    return np.array([int(hexs[i : i + 2], 16) for i in (0, 2, 4)], dtype=np.float64)


def save(arr, name, **kw):
    img = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8))
    img.save(HERE / name, **kw)
    print("wrote", name, img.size)


# --------------------------------------------------------------------------- paper


def paper(h, w, light, dark, rng=RNG):
    """Aged paper: a mottled base, fibres, a few stains."""
    t = fbm(h, w, 220, 6, rng)
    t = (t - t.mean()) * 1.6 + 0.5
    col = lerp(rgb(light), rgb(dark), np.clip(t, 0, 1) * 0.55)
    # Fibres (fine streaks, stretched sideways) and grain.
    col *= (1 + 0.025 * znoise(h, w, 9, 1.5, rng) + 0.03 * znoise(h, w, 1.2, rng=rng))[..., None]
    # Stains: soft darker blotches with a darker rim.
    s = noise(h, w, 90, rng)
    stain = np.clip((s - 0.72) * 6, 0, 1)
    rim = np.clip(1 - np.abs(s - 0.72) * 40, 0, 1) * 0.5
    col *= (1 - 0.10 * stain - 0.06 * rim)[..., None]
    return col


def parchment_sheet():
    w, h = 1600, 1000
    col = paper(h, w, "#EBD6A8", "#B98F55")
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float64)
    # Creases of a map folded in four by three: a light ridge beside a dark valley.
    for x0 in (w / 4, w / 2, 3 * w / 4):
        d = xx - x0
        col *= (1 - 0.07 * np.exp(-((d - 1.5) ** 2) / 3.0) + 0.04 * np.exp(-((d + 2.5) ** 2) / 6.0))[..., None]
    for y0 in (h / 3, 2 * h / 3):
        d = yy - y0
        col *= (1 - 0.07 * np.exp(-((d - 1.5) ** 2) / 3.0) + 0.04 * np.exp(-((d + 2.5) ** 2) / 6.0))[..., None]
    # Edges: darker and browner, then a burnt rim, a little ragged.
    nx = np.minimum(xx, w - 1 - xx) / w
    ny = np.minimum(yy, h - 1 - yy) / h
    edge = np.minimum(nx * 1.6, ny)  # 0 at the edge
    rag = noise(h, w, 18) * 0.03
    vign = np.clip((edge + rag) / 0.22, 0, 1) ** 0.8
    col = lerp(rgb("#6E4520"), col, vign)
    burnt = np.clip((edge + rag) / 0.025, 0, 1)
    col = lerp(rgb("#2A170A"), col, burnt)
    save(col, "parchment.webp", quality=88)


def vellum():
    n = 512
    rng = np.random.default_rng(11)
    col = paper(n, n, "#DCBF88", "#A98350", rng)
    save(col, "vellum.webp", quality=88)


def leather():
    n = 512
    rng = np.random.default_rng(23)
    base = fbm(n, n, 120, 5, rng)
    t = np.clip((base - base.mean()) * 1.4 + 0.5, 0, 1)
    col = lerp(rgb("#33210F"), rgb("#140C06"), t)
    # Wrinkles: dark creases where a smooth field crosses zero, a lit edge beside them.
    wr = znoise(n, n, 22, rng=rng)
    crease = np.exp(-(wr / 0.18) ** 2)
    lit = np.exp(-((wr - 0.3) / 0.2) ** 2)
    col *= (1 - 0.35 * crease + 0.12 * lit)[..., None]
    # Pebbled grain.
    col *= (1 + 0.09 * znoise(n, n, 1.6, rng=rng))[..., None]
    save(col, "leather.webp", quality=88)


# --------------------------------------------------------------------------- metal

GOLD_HI = "#F6E2A6"
GOLD = "#C9A24A"
GOLD_LO = "#6E5122"
IRON = "#231A12"
OUTLINE = "#0B0705"


def gold_ramp(t):
    """Gold from light (t=0) through the body to dark (t=1)."""
    t = np.clip(t, 0, 1)
    a = lerp(rgb(GOLD_HI), rgb(GOLD), np.clip(t / 0.45, 0, 1))
    b = lerp(rgb(GOLD), rgb(GOLD_LO), np.clip((t - 0.45) / 0.55, 0, 1))
    return np.where((t < 0.45)[..., None], a, b)


def rgba(col, alpha):
    return np.dstack([np.clip(col, 0, 255), np.clip(alpha, 0, 1) * 255])


def supersample(draw_fn, w, h, ss=4):
    """`draw_fn(ss)` returns an RGBA float array of (h*ss, w*ss); shrunk smoothly."""
    big = draw_fn(ss)
    img = Image.fromarray(np.clip(big, 0, 255).astype(np.uint8), "RGBA")
    return np.array(img.resize((w, h), Image.LANCZOS)).astype(np.float64)


def frame():
    """96x96, slice 24 (shown 12): rings from the outside in."""
    S = 96

    def draw(ss):
        n = S * ss
        yy, xx = (np.mgrid[0:n, 0:n].astype(np.float64) + 0.5) / ss
        # Distance to the nearest edge, in px of the 96 image.
        d = np.minimum.reduce([xx, yy, S - xx, S - yy])
        col = np.zeros((n, n, 3))
        a = np.zeros((n, n))
        # Outer dark line 0..1.5
        m = d < 1.5
        col[m] = rgb(OUTLINE)
        a[m] = 1
        # Gold bevel 1.5..7: lit on the top/left, dark on the bottom/right.
        m = (d >= 1.5) & (d < 7)
        lit = (yy < xx) & (yy < S - xx)  # top side
        lit |= (xx < yy) & (xx < S - yy)  # left side
        t = (d - 1.5) / 5.5
        tt = np.where(lit, t * 0.6, 0.45 + t * 0.55)
        col[m] = gold_ramp(tt)[m]
        a[m] = 1
        # Iron groove 7..15 with a soft inner shadow.
        m = (d >= 7) & (d < 15)
        g = 0.7 + 0.3 * np.abs((d - 11) / 4)
        col[m] = (rgb(IRON) * g[..., None])[m]
        a[m] = 1
        # Fine gold line 15..17.5
        m = (d >= 15) & (d < 17.5)
        col[m] = gold_ramp(np.where(lit, 0.2, 0.6))[m]
        a[m] = 1
        # Shadow cast inward 17.5..23, fading.
        m = (d >= 17.5) & (d < 23)
        col[m] = 0
        a[m] = (0.35 * (1 - (d[m] - 17.5) / 5.5))
        # Corner knots: a gold boss on each corner, over the bands.
        for cx, cy in ((11, 11), (S - 11, 11), (11, S - 11), (S - 11, S - 11)):
            r = np.hypot(xx - cx, yy - cy)
            m = r < 9.5
            col[m] = rgb(OUTLINE)
            a[m] = 1
            m = r < 8.2
            # Lit from the top left.
            sh = np.clip(((xx - cx) + (yy - cy)) / 16 + 0.5, 0, 1)
            col[m] = gold_ramp(sh * 0.9)[m]
            m = r < 4.2
            col[m] = lerp(rgb("#4A0A06"), rgb("#D23A22"), np.clip(1 - np.hypot(xx - cx + 1.3, yy - cy + 1.3) / 4.5, 0, 1))[m]
            m = np.hypot(xx - cx + 1.4, yy - cy + 1.4) < 1.1
            col[m] = rgb("#FFE2D6")
        return rgba(col, a)

    save(supersample(draw, S, S), "frame.png")


def trim():
    """256x24 strip (shown 128x12): iron, a gold bar, a dark line, repeated studs."""
    W, H = 256, 24

    def draw(ss):
        h, w = H * ss, W * ss
        yy, xx = (np.mgrid[0:h, 0:w].astype(np.float64) + 0.5) / ss
        col = np.zeros((h, w, 3))
        a = np.ones((h, w))
        col[:] = rgb(OUTLINE)
        m = (yy >= 1.5) & (yy < 9)
        col[m] = gold_ramp((yy - 1.5) / 7.5)[m]
        m = (yy >= 9) & (yy < 18)
        col[m] = (rgb(IRON) * (0.8 + 0.2 * (1 - (yy - 9) / 9))[..., None])[m]
        m = yy >= 22
        col[m] = 0
        a[m] = 0.55 * (1 - (yy[m] - 22) / 2)
        m = (yy >= 18) & (yy < 22)
        col[m] = 0
        a[m] = 0.8
        # Studs every 32 px on the iron.
        for cx in range(16, W, 32):
            r = np.hypot(xx - cx, yy - 13.5)
            m = r < 3.6
            col[m] = rgb(OUTLINE)
            m = r < 2.8
            col[m] = gold_ramp(np.clip(((xx - cx) + (yy - 13.5)) / 6 + 0.5, 0, 1))[m]
        return rgba(col, a)

    save(supersample(draw, W, H), "trim.png")


def button():
    """64x64, slice 16 (shown 8): a gold rim around a translucent gloss; the button's own
    color (the accent) shows through the middle."""
    S = 64

    def draw(ss):
        n = S * ss
        yy, xx = (np.mgrid[0:n, 0:n].astype(np.float64) + 0.5) / ss
        # Rounded box distance (radius 6).
        R = 6.0
        qx = np.maximum(np.abs(xx - S / 2) - (S / 2 - R), 0)
        qy = np.maximum(np.abs(yy - S / 2) - (S / 2 - R), 0)
        outside = np.hypot(qx, qy) - R  # <0 inside
        d = -outside  # depth inside
        col = np.zeros((n, n, 3))
        a = np.zeros((n, n))
        inside = d > 0
        # Gloss over the middle: white above, black below (the accent under it).
        v = yy / S
        gl = np.where(v < 0.5, 0.28 * (1 - v / 0.5) + 0.05, 0)
        dk = np.where(v >= 0.5, 0.42 * (np.clip(v - 0.5, 0, None) / 0.5) ** 1.2 + 0.08, 0)
        col[inside] = np.where((v < 0.5)[..., None], 255.0, 0.0)[inside]
        a[inside] = np.where(v < 0.5, gl, dk)[inside]
        # Inner dark line 4.5..6, gold rim 1.2..4.5, outer dark line 0..1.2.
        m = inside & (d < 6)
        col[m] = 0
        a[m] = 0.55
        m = inside & (d < 4.5)
        lit = v < 0.5
        col[m] = gold_ramp(np.where(lit, (d - 1.2) / 3.3 * 0.4, 0.45 + (d - 1.2) / 3.3 * 0.4))[m]
        a[m] = 1
        m = inside & (d < 1.2)
        col[m] = rgb(OUTLINE)
        a[m] = 1
        # Anti-alias the outside edge.
        edge = np.clip(d + 0.5, 0, 1)
        a = a * edge
        return rgba(col, a)

    save(supersample(draw, S, S), "button.png")


def medallion(lit):
    """112x112 (shown 56 behind a 48 px key): a dark rim, a gold ring, a dark well."""
    S = 112

    def draw(ss):
        n = S * ss
        yy, xx = (np.mgrid[0:n, 0:n].astype(np.float64) + 0.5) / ss
        c = S / 2
        r = np.hypot(xx - c, yy - c)
        ang_lit = np.clip(((xx - c) + (yy - c)) / (S * 0.9) + 0.5, 0, 1)  # 0 top left
        col = np.zeros((n, n, 3))
        a = np.zeros((n, n))
        # Soft shadow.
        m = r < 55
        a[m] = 0.5 * np.clip((55 - r[m]) / 4, 0, 1)
        m = r < 52
        col[m] = rgb(OUTLINE)
        a[m] = 1
        # Gold ring 41..50.5, bevelled: rounded across its width, lit from the top left.
        m = r < 50.5
        across = np.abs((r - 45.75) / 4.75)
        col[m] = gold_ramp(np.clip(ang_lit * 0.75 + across * 0.35, 0, 1))[m]
        # Engraved line in the middle of the ring.
        m = (np.abs(r - 45.75) < 0.6)
        col[m] = rgb(GOLD_LO)
        # Dark inner rim 39..41.
        m = r < 41
        col[m] = rgb(OUTLINE)
        # The well.
        m = r < 39.5
        t = np.clip(r / 39.5, 0, 1)
        if lit:
            well = lerp(rgb("#E04A24"), rgb("#5A0C06"), t ** 1.3)
            # A hot gold glow on the inner edge.
            glow = np.clip(1 - np.abs(r - 38) / 4, 0, 1) * 0.6
            well = lerp(well, rgb("#FFD36A"), glow)
        else:
            well = lerp(rgb("#3B2A1A"), rgb("#120B06"), t ** 0.9)
        col[m] = well[m]
        # A glint on the top left of the ring.
        g = np.hypot(xx - (c - 30), yy - (c - 30))
        m = (r < 50.5) & (r > 41)
        col[m] = lerp(col, rgb("#FFF6D8"), np.clip(1 - g / 9, 0, 1) * 0.8)[m]
        return rgba(col, a)

    save(supersample(draw, S, S), "medallion-on.png" if lit else "medallion.png")


def ring():
    """128x128 (an avatar of 100 in the middle, shown at -14%): a gold ring with dark lines."""
    S = 128

    def draw(ss):
        n = S * ss
        yy, xx = (np.mgrid[0:n, 0:n].astype(np.float64) + 0.5) / ss
        c = S / 2
        r = np.hypot(xx - c, yy - c)
        ang_lit = np.clip(((xx - c) + (yy - c)) / (S * 0.9) + 0.5, 0, 1)
        col = np.zeros((n, n, 3))
        a = np.zeros((n, n))
        m = (r >= 48.5) & (r < 62)
        a[m] = 0.45 * np.clip((62 - r[m]) / 3, 0, 1)
        m = (r >= 48.5) & (r < 59)
        col[m] = rgb(OUTLINE)
        a[m] = 1
        m = (r >= 50) & (r < 57.5)
        across = np.abs((r - 53.75) / 3.75)
        col[m] = gold_ramp(np.clip(ang_lit * 0.75 + across * 0.35, 0, 1))[m]
        g = np.hypot(xx - (c - 38), yy - (c - 38))
        col[m] = lerp(col, rgb("#FFF6D8"), np.clip(1 - g / 10, 0, 1) * 0.8)[m]
        return rgba(col, a)

    save(supersample(draw, S, S), "ring.png")


if __name__ == "__main__":
    parchment_sheet()
    vellum()
    leather()
    frame()
    trim()
    button()
    medallion(False)
    medallion(True)
    ring()
