"""The Geleira (frost) theme's art, drawn from code: stone, ice, iron and snow.

  python3 design/themes/frost/make_art.py <Cinzel Black .ttf>   (needs Pillow and NumPy)

Everything is drawn at twice the size it is shown (sharp on 2x screens) and written next to
this file; the web copies them to frontend/public/themes/frost/ and the native app bakes them
in (pixel_art.rs). The logo's letters are Cinzel (SIL OFL), made Black with
`fonttools varLib.instancer Cinzel[wght].ttf wght=900`.

  stone.webp     tileable dark slate (columns, panels)
  slab.webp      the chat's background: a pale stone slab, its edges frosted
  icicles.png    a strip of snow with icicles under it, repeats across (panel tops)
  frame.png      steel 9-slice, bevelled (fields, the message box), 24 px edges at 2x
  band.png       the studded iron band under the message box, repeats across
  ring.png       the spiked iron ring around avatars
  gem.png        a blue gem in an iron mount (where the columns meet)
  shield.png     a steel shield with a brass line and blue enamel behind the rail's servers
  shield-on.png  the same, lit (the selected server)
  icebox.png     a square plaque of the same make behind the rail's actions (+, explore)
  logo.png       DISSONANCE in gold on a frozen plate, a crest on top (the chat header)
  ivy.png        snowy ivy hanging from the member list's corner
"""

import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

OUT = Path(__file__).resolve().parent
RNG = np.random.default_rng(7)


# ---------------------------------------------------------------------------
# Noise
# ---------------------------------------------------------------------------

def fbm(h, w, beta=2.0, seed=0, low=1.5):
    """Fractal noise in 0..1 that tiles (made in the frequency domain)."""
    rng = np.random.default_rng(seed)
    white = rng.normal(size=(h, w))
    fy = np.fft.fftfreq(h)[:, None] * h
    fx = np.fft.fftfreq(w)[None, :] * w
    f = np.sqrt(fx * fx + fy * fy)
    f[0, 0] = 1.0
    amp = 1.0 / np.maximum(f, low) ** (beta / 2)
    n = np.real(np.fft.ifft2(np.fft.fft2(white) * amp))
    n -= n.min()
    return n / n.max()


def ridges(h, w, seed=0, sharp=18.0):
    """Thin dark lines (cracks), tiling."""
    n = fbm(h, w, beta=2.6, seed=seed)
    return np.exp(-((n - 0.5) * sharp) ** 2)


def lerp(a, b, t):
    a = np.asarray(a, dtype=np.float32)
    b = np.asarray(b, dtype=np.float32)
    return a + (b - a) * t[..., None]


def to_img(rgb, alpha=None):
    rgb = np.clip(rgb, 0, 255).astype(np.uint8)
    if alpha is None:
        return Image.fromarray(rgb, "RGB")
    a = np.clip(alpha * 255, 0, 255).astype(np.uint8)
    return Image.fromarray(np.dstack([rgb, a]), "RGBA")


def smooth(x, a, b):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


# ---------------------------------------------------------------------------
# Textures
# ---------------------------------------------------------------------------

def slate(h, w, seed, dark=(18, 28, 38), light=(52, 70, 86)):
    """Blue-grey slate: broad mottling, fine grain, a few cracks and frost specks."""
    big = fbm(h, w, 2.2, seed)
    fine = fbm(h, w, 1.1, seed + 1)
    t = 0.65 * big + 0.35 * fine
    t = smooth(t, 0.2, 0.85)
    rgb = lerp(dark, light, t)
    crack = ridges(h, w, seed + 2) * smooth(fbm(h, w, 2.0, seed + 3), 0.45, 0.7)
    rgb *= (1 - 0.45 * crack)[..., None]
    # Light catching the far edge of each crack.
    rgb += (np.roll(crack, 2, axis=0) * 18)[..., None]
    frost = smooth(fbm(h, w, 0.6, seed + 4), 0.82, 0.95) * smooth(big, 0.5, 0.9)
    rgb = rgb * (1 - frost[..., None] * 0.35) + np.array([170, 200, 220]) * frost[..., None] * 0.35
    return rgb


def stone():
    rgb = slate(1024, 1024, 11)
    to_img(rgb).save(OUT / "stone.webp", quality=86)


def slab():
    """The chat's slab: paler stone with torn edges over the dark slate, frost at the rims."""
    h, w = 1200, 1920
    base = slate(h, w, 21, dark=(14, 22, 30), light=(36, 50, 62))
    pale = slate(h, w, 31, dark=(40, 54, 66), light=(80, 98, 114))
    yy, xx = np.mgrid[0:h, 0:w].astype(np.float32)
    # Distance inside an inset rectangle, its edge broken by noise.
    m = 28.0
    d = np.minimum.reduce([xx - m, (w - m) - xx, yy - m, (h - m) - yy])
    edge = d + (fbm(h, w, 2.4, 41) - 0.5) * 70 + (fbm(h, w, 1.2, 42) - 0.5) * 16
    inside = smooth(edge, 0, 3)
    rgb = base * (1 - inside[..., None]) + pale * inside[..., None]
    # A dark lip outside the slab (its shadow) and a lit rim inside.
    shadow = smooth(edge, -26, 0) * (1 - inside)
    rgb *= (1 - 0.55 * shadow)[..., None]
    rim = np.exp(-((edge - 6) / 5) ** 2) * inside
    rgb += (rim * 30)[..., None]
    # Frost creeping in from the rims.
    frost = smooth(-edge + 60 + fbm(h, w, 1.6, 43) * 80, 30, 120) * inside
    rgb = rgb * (1 - frost[..., None] * 0.4) + np.array([190, 215, 232]) * frost[..., None] * 0.4
    # Darker towards the middle so messages read.
    cx, cy = (xx - w / 2) / (w / 2), (yy - h / 2) / (h / 2)
    vign = 1 - 0.1 * np.exp(-(cx * cx * 0.8 + cy * cy * 1.2))
    rgb *= vign[..., None]
    to_img(rgb).save(OUT / "slab.webp", quality=84)


# ---------------------------------------------------------------------------
# Ice and iron
# ---------------------------------------------------------------------------

def ss(size, scale=4):
    """A transparent canvas `scale` times larger, to draw on and shrink (antialiasing)."""
    return Image.new("RGBA", (size[0] * scale, size[1] * scale), (0, 0, 0, 0))


def shrink(img, size):
    return img.resize(size, Image.LANCZOS)


def icicle_poly(x, top, width, length, bend):
    pts = [(x - width / 2, top)]
    steps = 8
    for i in range(1, steps + 1):
        t = i / steps
        half = width / 2 * (1 - t) ** 1.3
        pts.append((x - half + bend * t * t, top + length * t))
    for i in range(steps, -1, -1):
        t = i / steps
        half = width / 2 * (1 - t) ** 1.3
        pts.append((x + half + bend * t * t, top + length * t))
    return pts


def icicles(w=512, h=72, seed=3, scale=4, snow=14):
    """Snow along the top with icicles under it; the ends match so it repeats across."""
    rng = np.random.default_rng(seed)
    img = ss((w, h), scale)
    W, H = w * scale, h * scale
    body = Image.new("L", (W, H), 0)
    hi = Image.new("L", (W, H), 0)
    d = ImageDraw.Draw(body)
    dh = ImageDraw.Draw(hi)
    # Clusters (two per tile) with bare stretches between, like ice gathering at drips.
    centers = [W * 0.22, W * 0.7]
    x = 0.0
    while x < W + 40 * scale:
        near = min(min(abs(x - c), abs(x - c - W), abs(x - c + W)) for c in centers) / W
        if near > 0.14:
            x += 6 * scale
            continue
        width = rng.uniform(5, 13) * scale
        length = (rng.uniform(0.2, 1.0) ** 1.6 * (1 - near / 0.14)) * (H - snow * scale) + 5 * scale
        bend = rng.uniform(-3, 3) * scale
        for off in (0, -W):  # wrap
            poly = icicle_poly(x + off, snow * scale * 0.7, width, length, bend)
            d.polygon(poly, fill=255)
            line = [(x + off - width * 0.18 + bend * t * t, snow * scale * 0.7 + length * t * 0.85) for t in np.linspace(0, 1, 8)]
            dh.line(line, fill=255, width=max(1, int(width * 0.18)))
        x += rng.uniform(5, 14) * scale
    # Snow cap: a lumpy band.
    cap = Image.new("L", (W, H), 0)
    dc = ImageDraw.Draw(cap)
    dc.rectangle((0, 0, W, int(snow * 0.55 * scale)), fill=255)
    bx = 0.0
    while bx < W + 30 * scale:
        r = rng.uniform(5, 12) * scale
        cy = snow * scale * rng.uniform(0.35, 0.75)
        for off in (0, -W):
            dc.ellipse((bx + off - r * 1.6, cy - r, bx + off + r * 1.6, cy + r), fill=255)
        bx += rng.uniform(10, 24) * scale
    body_a = np.array(body, dtype=np.float32) / 255
    hi_a = np.array(hi.filter(ImageFilter.GaussianBlur(scale * 0.8)), dtype=np.float32) / 255
    cap_a = np.array(cap.filter(ImageFilter.GaussianBlur(scale * 0.6)), dtype=np.float32) / 255
    yy = np.mgrid[0:H, 0:W][0].astype(np.float32) / H
    # Ice: pale cyan, clearer at the tips.
    ice_rgb = lerp((215, 242, 255), (70, 160, 225), yy)
    ice_rgb = ice_rgb * (1 - hi_a[..., None]) + np.array([245, 252, 255]) * hi_a[..., None]
    ice_a = body_a * (0.88 - 0.45 * yy)
    # Snow: white on top, a cool blue in its shade underneath.
    shade = smooth(yy * H / scale, snow * 0.3, snow * 1.1)
    snow_rgb = lerp((246, 250, 253), (150, 190, 220), shade) * (0.9 + 0.1 * fbm(H, W, 1.0, seed + 10))[..., None]
    rgb = ice_rgb * (1 - cap_a[..., None]) + snow_rgb * cap_a[..., None]
    a = np.maximum(ice_a, cap_a)
    img = to_img(rgb, a)
    img = img.resize((w, h), Image.LANCZOS)
    img.save(OUT / "icicles.png", optimize=True)


def iron(h, w, seed, base=(46, 56, 66)):
    n = fbm(h, w, 1.8, seed)
    return lerp(np.array(base) * 0.6, np.array(base) * 1.25, n)


def bevel(mask, radius):
    """Light on a raised shape's edges: + where its edge faces the top-left light, - away."""
    m = mask.filter(ImageFilter.GaussianBlur(radius))
    a = np.array(m, dtype=np.float32) / 255
    gy, gx = np.gradient(a)
    lx, ly = -0.55, -0.83
    return np.clip(-(gx * lx + gy * ly) * radius * 2.2, -1, 1)


def steel(h, w, seed, top=(150, 162, 174), bottom=(34, 40, 48)):
    """Brushed steel: light at the top, dark below, fine horizontal grain."""
    yy = np.mgrid[0:h, 0:w][0].astype(np.float32) / max(1, h - 1)
    rgb = lerp(top, bottom, smooth(yy, 0.0, 1.0))
    grain = fbm(h, w, 1.0, seed)
    grain = np.array(Image.fromarray((grain * 255).astype(np.uint8)).resize((w, h)).filter(ImageFilter.BoxBlur(0)), dtype=np.float32) / 255
    return rgb * (0.9 + 0.2 * grain)[..., None]


def frame():
    """The fields' frame (Warcraft III's chat box): a black hairline, a bevelled steel band lit
    from the top left, another hairline, then the field shows through. 9-slice, 96 px with 24
    px edges at 2x (12 shown)."""
    S, E, sc = 96, 24, 4
    B = S * sc
    outer = Image.new("L", (B, B), 0)
    ImageDraw.Draw(outer).rounded_rectangle((0, 0, B - 1, B - 1), radius=4 * sc, fill=255)
    hole = Image.new("L", (B, B), 0)
    ImageDraw.Draw(hole).rounded_rectangle((11 * sc, 11 * sc, B - 1 - 11 * sc, B - 1 - 11 * sc), radius=2 * sc, fill=255)
    band = np.clip(np.array(outer, np.float32) / 255 - np.array(hole, np.float32) / 255, 0, 1)
    band_img = Image.fromarray((band * 255).astype(np.uint8))
    lit = bevel(band_img, 3 * sc)
    rgb = steel(B, B, 61, top=(122, 136, 150), bottom=(52, 60, 70))
    rgb = rgb * (1 + 0.55 * lit)[..., None]
    # Hairlines: black at the outside and around the hole.
    o = np.array(outer.filter(ImageFilter.MinFilter(4 * sc + 1)), np.float32) / 255
    h2 = np.array(hole.filter(ImageFilter.MaxFilter(4 * sc + 1)), np.float32) / 255
    edge = np.clip((1 - o) + (h2 - np.array(hole, np.float32) / 255), 0, 1) * band
    rgb = rgb * (1 - 0.85 * edge)[..., None]
    # A dark groove in the middle of the band.
    mid = np.array(outer.filter(ImageFilter.MinFilter(11 * sc + 1)), np.float32) / 255
    groove = np.clip(np.array(Image.fromarray((mid * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(sc)), np.float32) / 255, 0, 1)
    groove = np.exp(-((groove - 0.5) / 0.18) ** 2) * band
    rgb = rgb * (1 - 0.35 * groove)[..., None]
    img = to_img(rgb, band).resize((S, S), Image.LANCZOS)
    # Inner shadow falling on the field from the top edge (the field is sunk).
    sh = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    ImageDraw.Draw(sh).rectangle((E - 2, E - 2, S - E + 1, E + 3), fill=(0, 0, 0, 120))
    sh = sh.filter(ImageFilter.GaussianBlur(2))
    img = Image.alpha_composite(sh, img)
    img.save(OUT / "frame.png", optimize=True)


def rivet(d, cx, cy, r):
    """A domed silver rivet in a dark socket."""
    d.ellipse((cx - r * 1.35, cy - r * 1.35, cx + r * 1.35, cy + r * 1.35), fill=(10, 12, 15, 255))
    for i in range(12, 0, -1):
        t = i / 12
        c = int(70 + 170 * (1 - t) ** 1.4)
        rr = r * t
        ox, oy = -r * 0.25 * (1 - t), -r * 0.3 * (1 - t)
        d.ellipse((cx + ox - rr, cy + oy - rr, cx + ox + rr, cy + oy + rr), fill=(c, min(255, c + 8), min(255, c + 16), 255))
    d.ellipse((cx - r * 0.45, cy - r * 0.6, cx - r * 0.05, cy - r * 0.2), fill=(245, 250, 255, 220))


def band():
    """The studded iron band under the message box (Warcraft III): repeats across, one rivet
    per 64 px tile, 22 px tall shown."""
    w, h, sc = 128, 44, 4
    W, H = w * sc, h * sc
    m = Image.new("L", (W, H), 0)
    ImageDraw.Draw(m).rectangle((0, 6 * sc, W, H - 8 * sc), fill=255)
    lit = bevel(m, 2 * sc)
    rgb = steel(H, W, 64, top=(92, 104, 116), bottom=(26, 31, 38))
    rgb = rgb * (1 + 0.5 * lit)[..., None]
    a = np.array(m, np.float32) / 255
    img = to_img(rgb, a)
    # Shadow under the band.
    sh = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    ImageDraw.Draw(sh).rectangle((0, H - 9 * sc, W, H - 4 * sc), fill=(0, 0, 0, 150))
    img = Image.alpha_composite(sh.filter(ImageFilter.GaussianBlur(2 * sc)), img)
    d = ImageDraw.Draw(img)
    for cx in (W * 0.25, W * 0.75):
        rivet(d, cx, H * 0.42, 7 * sc)
    img.resize((w, h), Image.LANCZOS).save(OUT / "band.png", optimize=True)


def ring():
    """A steel ring with eight spikes; its hole fits a 40 px avatar in a 52 px box."""
    S = 120  # 60 shown: a 40 px avatar, the band, the spikes
    sc = 4
    big = S * sc
    c = big / 2
    r_in = 41 * sc  # hole: 40 px avatar + a hair
    r_out = 49 * sc
    shape = Image.new("L", (big, big), 0)
    d = ImageDraw.Draw(shape)
    d.ellipse((c - r_out, c - r_out, c + r_out, c + r_out), fill=255)
    for k in range(8):
        ang = k * math.pi / 4 - math.pi / 2
        tip = (c + math.cos(ang) * 59 * sc, c + math.sin(ang) * 59 * sc)
        l = (c + math.cos(ang - 0.2) * (r_out - 2 * sc), c + math.sin(ang - 0.2) * (r_out - 2 * sc))
        r = (c + math.cos(ang + 0.2) * (r_out - 2 * sc), c + math.sin(ang + 0.2) * (r_out - 2 * sc))
        d.polygon([l, tip, r], fill=255)
    d.ellipse((c - r_in, c - r_in, c + r_in, c + r_in), fill=0)
    a = np.array(shape.resize((S, S), Image.LANCZOS), dtype=np.float32) / 255
    yy, xx = np.mgrid[0:S, 0:S].astype(np.float32)
    dx, dy = xx - S / 2 + 0.5, yy - S / 2 + 0.5
    rr = np.sqrt(dx * dx + dy * dy)
    ang = np.arctan2(dy, dx)
    # Steel lit from the top left; the band's middle ridge catches light.
    lit = 0.5 + 0.5 * np.cos(ang + 2.36)
    band = np.exp(-((rr - 45.5) / 2.2) ** 2)
    base = lerp((34, 38, 44), (150, 160, 172), lit * 0.8)
    rgb = base * (0.7 + 0.5 * band)[..., None]
    inner = np.exp(-((rr - 41.5) / 1.0) ** 2)
    rgb *= (1 - 0.6 * inner)[..., None]
    spikes = (rr > 49.5)
    # Each spike: one face lit, the other in shade.
    face = np.sin((ang + math.pi / 2) * 4) > 0
    sp = np.where(face[..., None], lerp((70, 76, 86), (215, 224, 232), lit), lerp((26, 30, 36), (90, 98, 108), lit))
    rgb[spikes] = sp[spikes]
    img = to_img(rgb, a)
    img.save(OUT / "ring.png", optimize=True)


def gem():
    """A blue diamond in a dark iron mount, glowing."""
    S = 56
    sc = 4
    big = Image.new("RGBA", (S * sc, S * sc), (0, 0, 0, 0))
    d = ImageDraw.Draw(big)
    c = S * sc / 2
    mount = 22 * sc
    d.polygon([(c, c - mount), (c + mount * 0.8, c), (c, c + mount), (c - mount * 0.8, c)], fill=(38, 46, 56, 255))
    g = 15 * sc
    top, right, bot, left = (c, c - g), (c + g * 0.75, c), (c, c + g), (c - g * 0.75, c)
    mid = (c, c)
    d.polygon([top, right, mid], fill=(150, 225, 255, 255))
    d.polygon([right, bot, mid], fill=(30, 110, 200, 255))
    d.polygon([bot, left, mid], fill=(18, 70, 150, 255))
    d.polygon([left, top, mid], fill=(80, 170, 240, 255))
    d.polygon([(c - 3 * sc, c - g + 5 * sc), (c + 2 * sc, c - g + 8 * sc), (c - 2 * sc, c - 2 * sc)], fill=(235, 250, 255, 230))
    img = big.resize((S, S), Image.LANCZOS)
    glow = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse((10, 10, S - 10, S - 10), fill=(70, 170, 255, 150))
    glow = glow.filter(ImageFilter.GaussianBlur(7))
    out = Image.alpha_composite(glow, img)
    out.save(OUT / "gem.png", optimize=True)


# ---------------------------------------------------------------------------
# Rail, logo and ivy
# ---------------------------------------------------------------------------

def shield_path(cx, top, w, h, steps=24):
    """A heater shield: flat top with sharp corners, sides curving to a point."""
    pts = [(cx - w / 2, top), (cx + w / 2, top)]
    for i in range(1, steps + 1):
        t = i / steps
        x = cx + w / 2 * (1 - t ** 2.2)
        pts.append((x, top + h * 0.38 + (h * 0.62) * t))
    for i in range(steps - 1, 0, -1):
        t = i / steps
        x = cx - w / 2 * (1 - t ** 2.2)
        pts.append((x, top + h * 0.38 + (h * 0.62) * t))
    return pts


def shade_shape(mask, light=(150, 165, 180), dark=(28, 32, 38), seed=0):
    """Metal over a shape: lit top-left, a bevel inside the edge."""
    a = np.array(mask, dtype=np.float32) / 255
    H, W = a.shape
    yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
    t = np.clip(1 - (xx / W * 0.5 + yy / H * 0.8), 0, 1)
    n = fbm(H, W, 1.6, seed)
    rgb = lerp(dark, light, np.clip(t * 0.8 + n * 0.3, 0, 1))
    return rgb, a


def compose(*layers):
    out = layers[0]
    for l in layers[1:]:
        out = Image.alpha_composite(out, l)
    return out


def layer(size, rgb, a):
    return to_img(rgb, a) if rgb.shape[:2] == (size[1], size[0]) else None


def snow_on(mask_img, amount=0.22, seed=0):
    """Snow resting on the upper edges of a shape (a band under its top outline)."""
    a = np.array(mask_img, dtype=np.float32) / 255
    H = a.shape[0]
    shift = max(2, int(H * 0.035))
    below = np.roll(a, shift, axis=0)
    rim = np.clip(a - np.roll(a, -shift * 0, axis=0) * 0 - (1 - np.roll(a, shift, axis=0)) * -1, 0, 1)
    top_edge = np.clip(a - below * 0 - np.roll(a, shift, axis=0), 0, 1)
    top_edge = np.clip(a * (1 - np.roll(a, shift, axis=0)), 0, 1)
    band = np.array(Image.fromarray((top_edge * 255).astype(np.uint8)).filter(ImageFilter.MaxFilter(5)).filter(ImageFilter.GaussianBlur(H * 0.01 + 1)), dtype=np.float32) / 255
    lumps = smooth(fbm(H, a.shape[1], 1.4, seed), 0.35, 0.65)
    s = np.clip(band * 1.6 * lumps, 0, 1) * a
    rgb = lerp((150, 190, 222), (248, 251, 254), smooth(s, 0.1, 0.9))
    _ = rim, amount
    return to_img(rgb, s)


def hanging(width, scale, seed, top, xs_range, max_len, density=1.0):
    """Icicles hanging from y=top between x in xs_range, as an L mask and highlight."""
    rng = np.random.default_rng(seed)
    body = Image.new("L", (width[0], width[1]), 0)
    hi = Image.new("L", (width[0], width[1]), 0)
    d, dh = ImageDraw.Draw(body), ImageDraw.Draw(hi)
    x = xs_range[0]
    while x < xs_range[1]:
        w = rng.uniform(4, 11) * scale
        ln = rng.uniform(0.15, 1.0) ** 1.5 * max_len + 4 * scale
        b = rng.uniform(-2, 2) * scale
        y0 = top(x) if callable(top) else top
        d.polygon(icicle_poly(x, y0, w, ln, b), fill=255)
        dh.line([(x - w * 0.2 + b * t * t, y0 + ln * t * 0.8) for t in np.linspace(0, 1, 6)], fill=255, width=max(1, int(w * 0.2)))
        x += rng.uniform(7, 20) * scale / density
    return body, hi


def ice_layer(body, hi, scale):
    a = np.array(body, dtype=np.float32) / 255
    h = np.array(hi.filter(ImageFilter.GaussianBlur(scale * 0.8)), dtype=np.float32) / 255
    H = a.shape[0]
    yy = np.mgrid[0:H, 0:a.shape[1]][0].astype(np.float32) / H
    rgb = lerp((215, 242, 255), (70, 160, 225), yy)
    rgb = rgb * (1 - h[..., None]) + np.array([245, 252, 255]) * h[..., None]
    return to_img(rgb, a * 0.85)


def heater(cx, top, w, h, steps=40):
    """A heater shield: the top bowed up a little, straight sides, curving to a point."""
    pts = []
    for i in range(steps + 1):  # the top, left to right, bowed
        t = i / steps
        x = cx - w / 2 + w * t
        pts.append((x, top + h * 0.05 * (1 - (2 * t - 1) ** 2) * -1 + h * 0.05))
    for i in range(1, steps + 1):  # right side down to the point
        t = i / steps
        y = top + h * 0.05 + (h * 0.95) * t
        k = max(0.0, (t - 0.3) / 0.7)
        x = cx + w / 2 * (1 - k ** 2) ** 0.62
        pts.append((x, y))
    for i in range(steps - 1, 0, -1):  # and back up the left
        t = i / steps
        y = top + h * 0.05 + (h * 0.95) * t
        k = max(0.0, (t - 0.3) / 0.7)
        x = cx - w / 2 * (1 - k ** 2) ** 0.62
        pts.append((x, y))
    return pts


def plate(shape_at, size, lit=False, square=False, seed=0):
    """A shield (or a square plaque) in steel with a brass line and an enamel field.

    shape_at(inset) -> polygon or box of the shape shrunk by `inset` px (at the drawing size).
    """
    W, H = size
    sc = W / 112
    def mask(inset):
        m = Image.new("L", (W, H), 0)
        sh = shape_at(inset)
        if square:
            ImageDraw.Draw(m).rounded_rectangle(sh, radius=max(1, int((10 - inset * 0.6) * sc)), fill=255)
        else:
            ImageDraw.Draw(m).polygon(sh, fill=255)
        return m
    outer, brass_o, brass_i, field = mask(0), mask(7 * sc), mask(9.5 * sc), mask(11 * sc)
    A = lambda m: np.array(m, np.float32) / 255
    a_out, a_bo, a_bi, a_f = A(outer), A(brass_o), A(brass_i), A(field)

    # Rim: steel, lit on the top-left edges.
    rim = steel(H, W, seed, top=(176, 188, 200), bottom=(40, 47, 56))
    rim = rim * (1 + 0.6 * bevel(outer, 3 * sc))[..., None]
    rim = rim * (1 - 0.5 * np.clip(-bevel(brass_o, 2 * sc), 0, 1))[..., None]
    # Brass: warm, the complement of the cold steel and blue.
    yy = np.mgrid[0:H, 0:W][0].astype(np.float32) / H
    brass = lerp((248, 220, 140), (150, 102, 34), smooth(yy, 0.05, 0.95))
    brass = brass * (1 + 0.5 * bevel(brass_o, 1.2 * sc))[..., None]
    # Field: enamel, a lit spot high on it, darker at its edges.
    xx = np.mgrid[0:H, 0:W][1].astype(np.float32) / W
    d = np.sqrt((xx - 0.42) ** 2 + ((yy - 0.3) * 0.9) ** 2)
    if lit:
        field_rgb = lerp((120, 205, 255), (18, 70, 140), smooth(d, 0.0, 0.62))
    else:
        field_rgb = lerp((52, 86, 124), (10, 20, 34), smooth(d, 0.0, 0.6))
    field_rgb = field_rgb * (0.94 + 0.12 * fbm(H, W, 1.2, seed + 1))[..., None]
    inner_sh = np.clip(-bevel(field, 3 * sc), 0, 1) + np.clip(1 - A(field.filter(ImageFilter.GaussianBlur(4 * sc))) * 1.6, 0, 1) * a_f
    field_rgb = field_rgb * (1 - 0.55 * np.clip(inner_sh, 0, 1))[..., None]
    # Gloss: a soft band across the field's upper left.
    gloss = np.exp(-(((xx - 0.3) * 1.2 + (yy - 0.18) * 1.6) / 0.09) ** 2) * a_f * 0.18
    field_rgb = field_rgb + (gloss * 255)[..., None]

    rgb = rim * (1 - a_bo[..., None]) + brass * (a_bo - a_bi)[..., None] + field_rgb * a_bi[..., None]
    # The brass line has a thin dark gap before the field.
    gap = np.clip(a_bi - a_f, 0, 1)
    rgb = rgb * (1 - 0.7 * gap)[..., None]
    body = to_img(rgb, a_out)

    # Shadow under it.
    shadow = to_img(np.zeros((H, W, 3)), A(outer.filter(ImageFilter.GaussianBlur(4 * sc))) * 0.7)
    shadow = ImageChops.offset(shadow, 0, int(3 * sc))
    layers = [shadow]
    if lit:
        glow = to_img(np.zeros((H, W, 3)) + np.array([90, 190, 255]), A(outer.filter(ImageFilter.GaussianBlur(7 * sc))) * 0.9)
        layers.append(glow)
    layers.append(body)
    # Snow resting on the top edge only: a thin lumpy cap, its shade blue.
    cap = Image.new("L", (W, H), 0)
    dc = ImageDraw.Draw(cap)
    rng = np.random.default_rng(seed + 7)
    top_pts = shape_at(0)
    if square:
        x0, y0, x1, _ = top_pts
        xs = np.linspace(x0 + 4 * sc, x1 - 4 * sc, 9)
        ys = [y0] * len(xs)
    else:
        n = 41
        xs = [p[0] for p in top_pts[:n]][3:-3:4]
        ys = [p[1] for p in top_pts[:n]][3:-3:4]
    for x, y in zip(xs, ys):
        r = rng.uniform(1.8, 3.2) * sc
        dc.ellipse((x - r * 1.6, y - r * 0.8, x + r * 1.6, y + r * 0.55), fill=255)
    ca = A(cap.filter(ImageFilter.GaussianBlur(0.7 * sc)))
    cy = np.mgrid[0:H, 0:W][0].astype(np.float32)
    snow = lerp((250, 252, 255), (150, 190, 226), smooth(cy - (np.array(ys).min() if len(ys) else 0), -2 * sc, 5 * sc))
    layers.append(to_img(snow, ca))
    return compose(Image.new("RGBA", (W, H), (0, 0, 0, 0)), *layers)


def shield():
    """Behind the rail's servers: a heater shield, 56x64 shown; `shield-on` is the selected one."""
    w, h, sc = 112, 128, 4
    W, H = w * sc, h * sc
    shape = lambda inset: heater(W / 2, 8 * sc + inset, (92 * sc) - inset * 2, (108 * sc) - inset * 1.9)
    for name, lit in (("shield", False), ("shield-on", True)):
        img = plate(shape, (W, H), lit=lit, seed=71)
        img.resize((w, h), Image.LANCZOS).save(OUT / f"{name}.png", optimize=True)


def icebox():
    """Behind the rail's actions (+, explore): a square plaque of the same make, 56 shown."""
    w, sc = 112, 4
    W = w * sc
    shape = lambda inset: (10 * sc + inset, 12 * sc + inset, W - 10 * sc - inset, W - 12 * sc - inset)
    img = plate(shape, (W, W), lit=False, square=True, seed=81)
    img.resize((w, w), Image.LANCZOS).save(OUT / "icebox.png", optimize=True)


def gold_text(text, font, size, pad):
    """Gold letters: a dark outline, a warm gradient top to bottom, a lit top bevel."""
    f = ImageFont.truetype(font, size)
    box = f.getbbox(text)
    tw, th = box[2] - box[0], box[3] - box[1]
    W, H = tw + pad * 2, th + pad * 2
    m = Image.new("L", (W, H), 0)
    ImageDraw.Draw(m).text((pad - box[0], pad - box[1]), text, font=f, fill=255)
    a = np.array(m, dtype=np.float32) / 255
    yy = np.mgrid[0:H, 0:W][0].astype(np.float32)
    t = np.clip((yy - pad) / th, 0, 1)
    stops = [(0.0, (255, 246, 190)), (0.35, (255, 205, 70)), (0.62, (226, 132, 20)), (1.0, (130, 60, 10))]
    rgb = np.zeros((H, W, 3), np.float32)
    for (t0, c0), (t1, c1) in zip(stops, stops[1:]):
        k = np.clip((t - t0) / (t1 - t0), 0, 1)
        sel = (t >= t0) & (t <= t1)
        rgb[sel] = lerp(c0, c1, k)[sel]
    # Bevel: lighter where the shape continues below-right (a top-left light).
    blur = np.array(m.filter(ImageFilter.GaussianBlur(size * 0.03)), dtype=np.float32) / 255
    gy, gx = np.gradient(blur)
    bevel = np.clip(-(gx + gy) * size * 0.12, -1, 1)
    rgb = rgb * (1 + 0.35 * bevel[..., None])
    letters = to_img(rgb, a)
    outline = m.filter(ImageFilter.MaxFilter(int(size * 0.07) | 1))
    out_rgb = np.zeros((H, W, 3), np.float32) + np.array([48, 24, 6])
    out_l = to_img(out_rgb, np.array(outline, dtype=np.float32) / 255)
    shadow = outline.filter(ImageFilter.GaussianBlur(size * 0.06))
    sh = to_img(np.zeros((H, W, 3)), np.array(shadow, dtype=np.float32) / 255 * 0.9)
    sh = ImageChops.offset(sh, 0, int(size * 0.05))
    return compose(sh, out_l, letters)


def logo(font):
    """The chat header's logo: a frozen plate with DISSONANCE in gold, a crest above."""
    w, h, sc = 480, 220, 2
    W, H = w * sc, h * sc
    img = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    # Crest: a steel shield above the plate, an ice crystal on it.
    def roof(cx, top, half, base_y):
        return [(cx, top), (cx + half, top + half * 0.5), (cx + half, base_y), (cx - half, base_y), (cx - half, top + half * 0.5)]
    crest = Image.new("L", (W, H), 0)
    ImageDraw.Draw(crest).polygon(roof(W / 2, 4 * sc, 46 * sc, 120 * sc), fill=255)
    c_rgb, c_a = shade_shape(crest, (190, 200, 212), (36, 42, 50), 91)
    crest_in = Image.new("L", (W, H), 0)
    ImageDraw.Draw(crest_in).polygon(roof(W / 2, 13 * sc, 37 * sc, 120 * sc), fill=255)
    ci = np.array(crest_in, dtype=np.float32) / 255
    face = slate(H, W, 92, dark=(20, 44, 70), light=(60, 100, 140))
    c_rgb = c_rgb * (1 - ci[..., None]) + face * ci[..., None]
    img = Image.alpha_composite(img, to_img(c_rgb, c_a))
    # An ice crown on the crest: three points.
    em = Image.new("L", (W, H), 0)
    de = ImageDraw.Draw(em)
    cx, by = W / 2, 54 * sc
    for dx, top in [(-16, 30), (0, 20), (16, 30)]:
        de.polygon([(cx + (dx - 5) * sc, by), (cx + dx * sc, top * sc), (cx + (dx + 5) * sc, by)], fill=255)
    de.rectangle((cx - 22 * sc, by, cx + 22 * sc, by + 5 * sc), fill=255)
    ea = np.array(em.filter(ImageFilter.GaussianBlur(0.6 * sc)), dtype=np.float32) / 255
    eg = to_img(np.zeros((H, W, 3)) + np.array([110, 200, 255]), np.array(em.filter(ImageFilter.GaussianBlur(5 * sc)), dtype=np.float32) / 255 * 0.8)
    img = compose(img, eg, to_img(np.zeros((H, W, 3)) + np.array([215, 242, 255]), ea))
    # Plate: a long hexagon, its edges broken.
    plate = Image.new("L", (W, H), 0)
    y0, y1 = 58 * sc, 150 * sc
    ImageDraw.Draw(plate).polygon([(10 * sc, (y0 + y1) / 2), (34 * sc, y0), (W - 34 * sc, y0), (W - 10 * sc, (y0 + y1) / 2), (W - 34 * sc, y1), (W / 2 + 40 * sc, y1), (W / 2, 200 * sc), (W / 2 - 40 * sc, y1), (34 * sc, y1)], fill=255)
    pa = np.array(plate, dtype=np.float32) / 255
    rough = (fbm(H, W, 2.2, 93) - 0.5)
    pa_blur = np.array(plate.filter(ImageFilter.GaussianBlur(5 * sc)), dtype=np.float32) / 255
    pa = smooth(pa_blur + rough * 0.35, 0.45, 0.55)
    p_rgb = slate(H, W, 94, dark=(16, 34, 56), light=(58, 96, 132))
    edge = np.clip(1 - np.abs(pa_blur - 0.5) * 3.2, 0, 1) * pa
    p_rgb = p_rgb * (1 - edge[..., None] * 0.7) + np.array([200, 228, 248]) * edge[..., None] * 0.7
    glow_m = Image.fromarray((pa * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(10 * sc))
    glow = to_img(np.zeros((H, W, 3)) + np.array([70, 170, 255]), np.array(glow_m, dtype=np.float32) / 255 * 0.55)
    img = compose(glow, img, to_img(p_rgb, pa))
    # Icicles under the plate.
    body, hi = hanging((W, H), sc, 95, y1 - 4 * sc, (40 * sc, W - 40 * sc), 26 * sc, density=0.7)
    img = Image.alpha_composite(img, ice_layer(body, hi, sc))
    img = Image.alpha_composite(img, snow_on(plate, seed=96))
    # The word.
    text = gold_text("DISSONANCE", font, 74 * sc, 12 * sc)
    tw, th = text.size
    if tw > W - 60 * sc:
        k = (W - 60 * sc) / tw
        text = text.resize((int(tw * k), int(th * k)), Image.LANCZOS)
        tw, th = text.size
    img.alpha_composite(text, (int((W - tw) / 2), int((y0 + y1) / 2 - th / 2)))
    img.resize((w, h), Image.LANCZOS).save(OUT / "logo.png", optimize=True)


def ivy_leaf(d, cx, cy, size, ang, fill, vein):
    """An ivy leaf: three lobes and a heart base, pointing along `ang`."""
    pts_local = [(0, 0), (-0.42, -0.18), (-0.62, -0.55), (-0.3, -0.5), (-0.22, -0.85), (0, -1.0), (0.22, -0.85), (0.3, -0.5), (0.62, -0.55), (0.42, -0.18)]
    ca, sa = math.cos(ang), math.sin(ang)
    pts = [(cx + (x * ca - y * sa) * size, cy + (x * sa + y * ca) * size) for x, y in pts_local]
    d.polygon(pts, fill=fill)
    for tx, ty in [(0, -0.95), (-0.55, -0.5), (0.55, -0.5)]:
        d.line([(cx, cy), (cx + (tx * ca - ty * sa) * size * 0.85, cy + (tx * sa + ty * ca) * size * 0.85)], fill=vein, width=max(1, int(size * 0.05)))


def ivy():
    """Snowy ivy hanging from the member list's top-right corner (260x200 shown)."""
    w, h, sc = 520, 400, 2
    W, H = w * sc, h * sc
    rng = np.random.default_rng(101)
    img = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    vines = []
    # Along the top, from the right edge leftwards, and down the right edge.
    for k in range(3):
        pts = []
        x, y = W - rng.uniform(0, 40) * sc, rng.uniform(0, 30) * sc
        for i in range(40):
            pts.append((x, y))
            x -= rng.uniform(8, 16) * sc
            y += rng.uniform(-2, 6) * sc * (0.5 + k * 0.3)
            if x < W * (0.25 + 0.15 * k):
                break
        vines.append(pts)
    for k in range(2):
        pts = []
        x, y = W - rng.uniform(4, 30) * sc, rng.uniform(0, 20) * sc
        for i in range(40):
            pts.append((x, y))
            y += rng.uniform(8, 16) * sc
            x += rng.uniform(-5, 3) * sc
            if y > H * (0.75 + 0.2 * k):
                break
        vines.append(pts)
    leaves = []
    for pts in vines:
        d.line(pts, fill=(52, 40, 28, 255), width=int(3 * sc), joint="curve")
        for i, (x, y) in enumerate(pts[1:], 1):
            if rng.random() < 0.7:
                size = rng.uniform(20, 34) * sc
                ang = rng.uniform(0, 2 * math.pi)
                leaves.append((x, y, size, ang))
    leaves.sort(key=lambda l: l[1])
    shade = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    ds = ImageDraw.Draw(shade)
    for x, y, size, ang in leaves:
        ivy_leaf(ds, x + 3 * sc, y + 4 * sc, size, ang, (0, 0, 0, 120), (0, 0, 0, 120))
    shade = shade.filter(ImageFilter.GaussianBlur(3 * sc))
    img = Image.alpha_composite(shade, img)
    d = ImageDraw.Draw(img)
    for x, y, size, ang in leaves:
        g = rng.uniform(0.75, 1.15)
        fill = (int(30 * g), int(70 * g), int(40 * g), 255)
        vein = (int(72 * g), int(118 * g), int(70 * g), 255)
        ivy_leaf(d, x, y, size, ang, fill, vein)
    # Snow only on some leaves' upper edges, faint.
    mask = img.split()[3]
    snow = snow_on(mask, seed=102)
    sa = np.array(snow.split()[3], dtype=np.float32) / 255 * smooth(fbm(H, W, 2.0, 103), 0.55, 0.75) * 0.85
    snow.putalpha(Image.fromarray((sa * 255).astype(np.uint8)))
    img = Image.alpha_composite(img, snow)
    img.resize((w, h), Image.LANCZOS).save(OUT / "ivy.png", optimize=True)


if __name__ == "__main__":
    stone()
    slab()
    icicles()
    frame()
    band()
    ring()
    gem()
    shield()
    icebox()
    logo(sys.argv[1])
    ivy()
    print("ok")
