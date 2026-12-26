"""Builds the app's sound library from the original packs.

Reads `packs.json` (next to this file): the packs (event -> [sound, gain in dB]) and the
`library`, every built-in sound a person can pick for any event. Each sound is trimmed,
brought to the same loudness (its loudest 50 ms at -16 dBFS, peaks never over -1 dBFS) and
written as a 48 kHz stereo MP3 to `frontend/src/assets/sounds/library/<id>.mp3`. The web
and the desktop app both play those files; `frontend/src/lib/sounds/catalog.json` lists
them with the packs.

Sources (see README.md for where each comes from and its license):
    <sources>/ocean        git clone https://invent.kde.org/plasma/ocean-sound-theme.git
    <sources>/aosp         the Android files named in README.md
    <sources>/akx          git clone https://github.com/akx/Notifications.git
    <sources>/kenney/interface-sounds, <sources>/kenney/ui-audio   Kenney's zips, unpacked
    <sources>/elementary   git clone https://github.com/elementary/sound-theme.git
The Celesta chimes come from `design/sounds/celesta`; the `syn:` sounds (the app's first,
synthesized cues) are drawn here.

Needs numpy and soundfile (libsndfile 1.1+, for MP3).
Usage: python make_library.py <sources> <repo>
"""
import json
import re
import sys
from pathlib import Path

import numpy as np
import soundfile as sf

SOURCES, REPO = Path(sys.argv[1]), Path(sys.argv[2])
HERE = Path(__file__).resolve().parent
OUT = REPO / "frontend/src/assets/sounds/library"
CATALOG = REPO / "frontend/src/lib/sounds/catalog.json"
SR = 48000
MAX_SECONDS = 6.0

# prefix -> (file pattern under <sources>, source id in the catalog)
PREFIX = {
    "oc": ("ocean/ocean/stereo/{}.oga", "ocean"),
    "an": ("aosp/{}.ogg", "android"),
    "ak": ("akx/OGG/{}.ogg", "akx"),
    "ke": ("kenney/interface-sounds/Audio/{}.ogg", "kenney"),
    "ku": ("kenney/ui-audio/Audio/{}.ogg", "kenney"),
    "el": ("elementary/elementary/stereo/{}.wav", "elementary"),
    "cel": ("", "celesta"),
    "syn": ("", "dissonance"),
}

# Ocean names that are links to another file in the theme.
OCEAN_LINKS = {
    "message-contact-in": "completion-success",
    "message-contact-out": "completion-fail",
    "message-highlight": "completion-partial",
}


# -- the app's first cues, drawn as `frontend/src/lib/soundEffects.ts` drew them ---------------
def osc(kind, f0, f1, dur, slide_dur=0.08):
    n = int(dur * SR)
    f = np.full(n, f0, float)
    if f1:
        b = min(n, int(slide_dur * SR))
        f[:b] = f0 * (f1 / f0) ** (np.arange(b) / max(b, 1))
        f[b:] = f1
    ph = 2 * np.pi * np.cumsum(f) / SR
    return np.sin(ph) if kind == "sine" else 2 / np.pi * np.arcsin(np.sin(ph))


def env(n, peak, att=0.012):
    t = np.arange(n) / SR
    dur = n / SR
    return np.where(t < att, 0.0001 + (peak - 0.0001) * t / att,
                    peak * (0.0001 / peak) ** ((t - att) / max(dur - att, 1e-3)))


def notes(lst, kind, peak, total=None):
    end = max(at + dur for _, at, dur, _ in lst)
    out = np.zeros(int((total or end + 0.05) * SR))
    for f, at, dur, g in lst:
        s = osc(kind, f, None, dur)
        s = s * env(len(s), peak * g)
        i = int(at * SR)
        out[i:i + len(s)] += s
    return out


def clicks(lst):
    end = max(a + d for a, d, _, _ in lst)
    out = np.zeros(int((end + 0.05) * SR))
    for at, dur, f0, f1 in lst:
        n = int(dur * SR)
        s = osc("tri", f0, f1, dur, dur)[:n] * (0.1 * (0.001 / 0.1) ** (np.arange(n) / n))
        i = int(at * SR)
        out[i:i + n] += s
    return out


def pop():
    n = int(0.25 * SR)
    t = np.arange(n) / SR
    e = np.where(t < 0.02, 0.001 + 0.179 * t / 0.02, 0.18 * (0.001 / 0.18) ** ((t - 0.02) / 0.23))
    return osc("sine", 587.33, 880, 0.25) * e


SYNTH = {
    "message": pop,
    "nudge": lambda: notes([(783.99, 0, .12, 1), (783.99, .15, .12, 1)], "tri", .22, .8)
    + notes([(1046.5, .3, .45, 1), (1318.51, .3, .45, .4)], "sine", .2, .8),
    "ring": lambda: notes([(659.25, 0, .18, 1), (783.99, .2, .18, 1), (659.25, .45, .18, 1), (783.99, .65, .3, 1)], "sine", .2),
    "calling": lambda: notes([(440, 0, .9, .7)], "sine", .08),
    "mute": lambda: clicks([[0, .12, 380, 260]]),
    "unmute": lambda: clicks([[0, .12, 260, 480]]),
    "deafen": lambda: clicks([[0, .11, 380, 260], [.1, .14, 300, 190]]),
    "undeafen": lambda: clicks([[0, .11, 190, 300], [.1, .14, 260, 480]]),
    "watch": lambda: notes([(783.99, 0, .1, 1), (1046.5, .07, .22, 1)], "tri", .075),
    "unwatch": lambda: notes([(1046.5, 0, .1, 1), (783.99, .08, .22, 1)], "tri", .063),
}


def display_name(key):
    """A readable name from the source's own file name: `an:WirelessChargingStarted` ->
    "Wireless charging started", `ke:maximize_009` -> "Maximize 9". Our own sounds (`cel:`,
    `syn:`) have none here: the apps name them in their translations."""
    pre, name = key.split(":", 1)
    if pre in ("cel", "syn"):
        return None
    if pre == "oc":
        name = OCEAN_LINKS.get(name, name)
    name = name.removesuffix("_48k")
    name = re.sub(r"(?<=[a-z])(?=[A-Z])|(?<=[A-Za-z])(?=[0-9])", " ", name)
    words = [w for w in re.split(r"[\s_-]+", name) if w]
    words = [str(int(w)) if w.isdigit() else (w if w.isupper() and len(w) > 1 else w.lower()) for w in words]
    text = " ".join(words)
    text = text[0].upper() + text[1:]
    return f"UI {text[0].lower() + text[1:]}" if pre == "ku" else text


def sound_id(key):
    """`oc:message-contact-in` -> `oc-completion-success` (links followed), lower case."""
    pre, name = key.split(":", 1)
    if pre == "oc":
        name = OCEAN_LINKS.get(name, name)
    name = name.removesuffix("_48k")
    return f"{pre}-{name}".lower()


def load(key):
    pre, name = key.split(":", 1)
    if pre == "syn":
        return SYNTH[name]()[:, None].repeat(2, 1), SR
    if pre == "cel":
        return sf.read(str(REPO / "design/sounds/celesta" / f"{name}.wav"), always_2d=True)
    if pre == "oc":
        name = OCEAN_LINKS.get(name, name)
    path = SOURCES / PREFIX[pre][0].format(name)
    if pre == "an" and not path.exists():
        path = SOURCES / PREFIX[pre][0].format(name + "_48k")
    if pre == "el" and not path.exists():
        path = path.with_suffix(".oga")
    return sf.read(str(path), always_2d=True)


def prepare(x, sr):
    x = x[:, :2] if x.shape[1] > 1 else x.repeat(2, 1)
    if sr != SR:
        n = int(len(x) * SR / sr)
        t = np.linspace(0, len(x) - 1, n)
        x = np.stack([np.interp(t, np.arange(len(x)), x[:, c]) for c in range(2)], 1)
    a = np.abs(x).max(1)
    idx = np.where(a > (a.max() or 1e-9) * 10 ** (-50 / 20))[0]
    x = x[max(0, idx[0] - int(.005 * SR)): min(len(x), idx[-1] + int(.05 * SR))].copy()
    if len(x) > MAX_SECONDS * SR:
        x = x[: int(MAX_SECONDS * SR)].copy()
        f = int(.6 * SR)
        x[-f:] *= np.linspace(1, 0, f)[:, None]
    fade = min(len(x), int(.004 * SR))
    x[-fade:] *= np.linspace(1, 0, fade)[:, None]
    m = x.mean(1)
    w = int(.05 * SR)
    rms = max(np.sqrt(np.mean(m[i:i + w] ** 2)) for i in range(0, len(m) - w, w // 2)) if len(m) > w else np.sqrt(np.mean(m ** 2))
    g = min(10 ** (-16 / 20) / max(rms, 1e-9), 10 ** (-1 / 20) / (np.abs(x).max() or 1e-9))
    return (x * g).astype(np.float32)


def main():
    spec = json.load(open(HERE / "packs.json"))
    library = spec["library"]
    used = {v[0] for pack in spec["packs"].values() for v in pack.values()}
    assert used <= set(library), f"packs use sounds missing from the library: {used - set(library)}"
    events = set(spec["packs"]["dissonance"])
    for name, pack in spec["packs"].items():
        assert set(pack) == events, f"pack {name} doesn't cover every event"

    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.glob("*.mp3"):
        old.unlink()
    sounds = {}
    for key in library:
        sid = sound_id(key)
        if sid in sounds:
            continue
        y = prepare(*load(key))
        sf.write(str(OUT / f"{sid}.mp3"), y, SR, format="MP3", subtype="MPEG_LAYER_III")
        sounds[sid] = {"source": PREFIX[key.split(":")[0]][1], "seconds": round(len(y) / SR, 2)}
        if display_name(key):
            sounds[sid]["name"] = display_name(key)

    packs = {name: {e: [sound_id(v[0]), v[1]] for e, v in sorted(pack.items())} for name, pack in spec["packs"].items()}
    CATALOG.parent.mkdir(parents=True, exist_ok=True)
    with open(CATALOG, "w", encoding="utf-8", newline="\n") as f:
        json.dump({"sounds": dict(sorted(sounds.items())), "packs": packs}, f, indent=1)
        f.write("\n")
    total = sum(p.stat().st_size for p in OUT.glob("*.mp3"))
    print(f"{len(sounds)} sounds, {total // 1024} KB")


if __name__ == "__main__":
    main()
