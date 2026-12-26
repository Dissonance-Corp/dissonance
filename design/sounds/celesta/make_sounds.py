"""The app's call chimes (the "celesta" style here): stereo, layered notes with a soft low body
and a stereo hall. Also draws the other styles tried (harp, crystal, toast).

The WAVs next to this file are `<cue>_celesta.wav` from this script, renamed. The desktop app
bakes them in (`desktop-native/crates/dissonance-core/src/cues.rs`); the web plays MP3s of them
(`frontend/src/assets/sounds`). Needs numpy, scipy and soundfile.

Usage: python make_sounds.py <out_dir>
"""
import json
import sys
from pathlib import Path

import numpy as np
import soundfile as sf
from scipy.signal import lfilter, butter, sosfilt

SR = 48000
RNG = np.random.default_rng(42)


def st(f, n):
    return f * 2 ** (n / 12)


def tt(dur):
    return np.arange(int(dur * SR)) / SR


# ---- voices (mono, one note) -------------------------------------------------------------

def harp(f, dur, bright=0.5):
    """Karplus-Strong pluck: a real plucked string, warm and round."""
    n = int(dur * SR)
    p = max(2, int(SR / f))
    burst = RNG.uniform(-1, 1, p)
    burst = lfilter([1 - bright], [1, -bright], burst)  # softer pluck
    out = np.zeros(n)
    buf = burst.copy()
    decay = 0.996 if f < 600 else 0.994
    i = 0
    for k in range(n):
        out[k] = buf[i]
        j = (i + 1) % p
        buf[i] = decay * 0.5 * (buf[i] + buf[j])
        i = j
    t = tt(dur)
    return out * np.minimum(1, t / 0.002)


def fm_bell(f, dur, index=2.2):
    """DX-style bell: carrier with a 3.5x modulator whose depth falls away."""
    t = tt(dur)
    mod_env = np.exp(-t / (dur * 0.18))
    amp = np.minimum(1, t / 0.004) * np.exp(-t / (dur * 0.33))
    return np.sin(2 * np.pi * f * t + index * mod_env * np.sin(2 * np.pi * f * 3.5 * t)) * amp


def celesta(f, dur):
    """Celesta: a pure tone and a strong octave, hammered softly."""
    t = tt(dur)
    amp = np.minimum(1, t / 0.003) * np.exp(-t / (dur * 0.3))
    x = np.sin(2 * np.pi * f * t) + 0.5 * np.sin(2 * np.pi * 2 * f * t) * np.exp(-t / (dur * 0.12)) + 0.15 * np.sin(2 * np.pi * 4.01 * f * t) * np.exp(-t / (dur * 0.06))
    return x * amp


def low_body(f, dur):
    """A soft, warm low note under the chime (a felt mallet on a low bar)."""
    t = tt(dur)
    amp = (1 - np.exp(-t / 0.02)) * np.exp(-t / (dur * 0.35))
    return (np.sin(2 * np.pi * f * t) + 0.2 * np.sin(2 * np.pi * 2 * f * t)) * amp


def air(dur, up=True):
    """Breathy swell of filtered noise: the whoosh before the toast appears."""
    n = int(dur * SR)
    x = RNG.normal(0, 1, n)
    sos = butter(2, [1800, 7000], btype="band", fs=SR, output="sos")
    x = sosfilt(sos, x)
    t = np.linspace(0, 1, n)
    shape = np.sin(np.pi * t) ** 2 if up else np.sin(np.pi * t) ** 2 * (1 - t)
    return x * shape / (np.abs(x).max() + 1e-9)


def sparkle(dur, lo, hi, count=40):
    x = np.zeros(int(dur * SR))
    for _ in range(count):
        at = RNG.uniform(0, dur * 0.85)
        f = lo * (hi / lo) ** (at / dur) * RNG.uniform(0.97, 1.03)
        g = int(RNG.uniform(0.02, 0.05) * SR)
        s = int(at * SR)
        seg = np.sin(2 * np.pi * f * np.arange(g) / SR) * np.hanning(g) * RNG.uniform(0.3, 1)
        x[s:s + g] += seg[: len(x) - s]
    return x


# ---- mixing ------------------------------------------------------------------------------

def place(buf, at, x, g=1.0, pan=0.0):
    """Stereo place, `pan` -1..1 (equal power)."""
    s = max(0, int(at * SR))
    n = min(len(x), buf.shape[1] - s)
    a = (pan + 1) * np.pi / 4
    buf[0, s:s + n] += x[:n] * g * np.cos(a)
    buf[1, s:s + n] += x[:n] * g * np.sin(a)


def comb(x, d, g, damp=0.35):
    # y[n] = x[n] + g * lp(y[n-d]); approximate damping with a lowpass on the input
    xl = lfilter([1 - damp], [1, -damp], x)
    a = np.zeros(d + 1)
    a[0] = 1
    a[d] = -g
    return lfilter([1], a, xl)


def allpass(x, d, g):
    b = np.zeros(d + 1)
    a = np.zeros(d + 1)
    b[0], b[d] = -g, 1
    a[0], a[d] = 1, -g
    return lfilter(b, a, x)


def hall(stereo, mix=0.3, size=1.0, predelay=0.018):
    out = stereo.copy()
    pd = int(predelay * SR)
    sets = [(29.7, 37.1, 41.1, 43.7), (30.9, 35.9, 40.3, 44.9)]
    for ch in range(2):
        x = np.concatenate([np.zeros(pd), stereo[ch]])[: stereo.shape[1]]
        wet = sum(comb(x, int(ms * size * SR / 1000), 0.84) for ms in sets[ch]) / 4
        wet = allpass(allpass(wet, int(0.0050 * SR), 0.7), int(0.0017 * SR), 0.7)
        sos = butter(1, 6500, fs=SR, output="sos")
        out[ch] = stereo[ch] * (1 - mix) + sosfilt(sos, wet) * mix
    return out


def master(x, cap):
    sos = butter(2, 120, btype="high", fs=SR, output="sos")
    x = sosfilt(sos, x, axis=1)
    x = x[:, :cap]
    mono = np.abs(x).max(axis=0)
    nz = np.where(mono > mono.max() * 0.003)[0]
    x = x[:, : nz[-1] + 1]
    fo = min(x.shape[1] // 3, int(0.3 * SR))
    x[:, -fo:] *= np.linspace(1, 0, fo) ** 2
    x = np.tanh(x / np.abs(x).max() * 1.2) / np.tanh(1.2)  # gentle glue
    return (x * 0.6).astype(np.float32)


# ---- the cues ----------------------------------------------------------------------------

C5 = 523.25
PLANS = {
    # cue: (root, intervals, gap, up)
    "entrada": (st(C5, 2), [0, 7, 12], 0.075, True),
    "saida": (st(C5, 2), [12, 7, 0], 0.085, False),
    "live_inicio": (st(C5, -3), [0, 4, 7, 11, 14], 0.06, True),
    "live_fim": (st(C5, -3), [14, 11, 7, 4, 0], 0.065, False),
    "video_liga": (st(C5, 7), [0, 5], 0.06, True),
    "video_desliga": (st(C5, 7), [5, 0], 0.07, False),
}

STYLES = {
    "harpa": ("Harpa mágica: harpa dedilhada em arpejo, faíscas e um grave macio por baixo, eco estéreo", harp),
    "cristal": ("Cristal arcano: sino FM brilhante, com sopro de ar entrando antes e nota grave de corpo", fm_bell),
    "celesta": ("Celesta: notas de celesta limpas e doces, dobradas na oitava, com eco largo", celesta),
    "toast": ("Toast: sopro de ar, harpa e sino juntos, o mais \"cheio\" e próximo de um aviso de launcher", None),
}


def build(cue, style):
    root, ivs, gap, up = PLANS[cue]
    voice = STYLES[style][1]
    lead = 0.06 if style in ("cristal", "toast") else 0.0  # room for the air swell
    tail = 0.85 if cue.startswith("live") else 0.7
    length = lead + gap * (len(ivs) - 1) + tail
    buf = np.zeros((2, int((length + 0.8) * SR)))
    if style in ("cristal", "toast"):
        place(buf, 0, air(0.22 if up else 0.28, up), 0.18, -0.2)
        place(buf, 0.01, air(0.22 if up else 0.28, up), 0.18, 0.2)
    pans = np.linspace(-0.45, 0.45, len(ivs)) if up else np.linspace(0.45, -0.45, len(ivs))
    for i, n in enumerate(ivs):
        last = i == len(ivs) - 1
        f = st(root, n)
        at = lead + i * gap + RNG.uniform(-0.004, 0.004)
        d = tail if last else 0.6
        g = 0.85 if last else 0.6
        if style == "toast":
            place(buf, at, harp(f, d, 0.45), g * 0.8, pans[i])
            place(buf, at + 0.004, fm_bell(f * 2, d * 0.8, 1.4), g * 0.3, -pans[i])
        elif style == "harpa":
            place(buf, at, harp(f, d, 0.5), g, pans[i])
            place(buf, at + 0.006, harp(f * 1.003, d, 0.5), g * 0.35, -pans[i])  # a second string, chorus
        else:
            place(buf, at, voice(f, d), g, pans[i])
            place(buf, at + 0.003, voice(f * 1.004, d), g * 0.3, -pans[i])
    # low body on the landing note (or the first, going out)
    body_at = lead + (gap * (len(ivs) - 1) if up else 0)
    place(buf, body_at, low_body(st(root, -12), 0.7), 0.35, 0)
    if style in ("harpa", "toast"):
        lo, hi = (st(root, 24), st(root, 36)) if up else (st(root, 36), st(root, 24))
        place(buf, lead + 0.02, sparkle(0.5, lo, hi), 0.07, -0.5)
        place(buf, lead + 0.03, sparkle(0.5, lo, hi), 0.07, 0.5)
    buf = hall(buf, 0.32 if style != "celesta" else 0.38, 1.1)
    return master(buf, int((length + 0.12) * SR))


def main():
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    meta = []
    for cue in PLANS:
        for key, (desc, _) in STYLES.items():
            x = build(cue, key)
            name = f"{cue}_{key}.wav"
            sf.write(out / name, x.T, SR, subtype="PCM_16")
            meta.append({"cue": cue, "file": name, "model": "synth", "prompt": desc, "seconds": round(x.shape[1] / SR, 2)})
        print(cue, flush=True)
    (out / "meta.json").write_text(json.dumps(meta, indent=1, ensure_ascii=False), encoding="utf-8")
    print("ok", len(meta), sorted({m["seconds"] for m in meta}))


if __name__ == "__main__":
    main()
