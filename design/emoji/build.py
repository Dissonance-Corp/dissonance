"""Builds the emoji data shared by the web and native clients, and the native
app's Twemoji image pack.

Inputs (downloaded by hand, never executed):
  - emojibase-data (npm, MIT): its `en/compact.json`, `pt/compact.json`
    and `en/shortcodes/emojibase.json`;
  - Twemoji (github.com/jdecked/twemoji, graphics CC-BY 4.0): `assets/72x72`.

Outputs:
  - design/emoji/emoji.json: categories in Discord's order, each emoji with
    its text (`u`), English name (`n`), Portuguese name (`p`), shortcodes
    (`s`), keywords in both languages (`t`) and skin-tone variants (`k`).
    Only emoji Twemoji has an image for.
  - frontend/src/lib/emoji-data.json: the same, for the web (its Docker
    build only sees `frontend/`).
  - frontend/public/emoji/twemoji/<key>.png: the images, served by the web.
  - desktop-native/crates/dissonance/assets/emoji/twemoji-72.bin: the PNGs
    packed with an index (see `pack()`), embedded in the native app.

Usage (from the repo root):
  python -I design/emoji/build.py <emojibase package dir> <twemoji 72x72 dir>
"""

import json
import os
import struct
import sys

# emojibase groups → Discord's categories (smileys and people are one tab).
CATEGORIES = [
    ("people", "People", [0, 1]),
    ("nature", "Nature", [3]),
    ("food", "Food", [4]),
    ("activities", "Activities", [6]),
    ("travel", "Travel", [5]),
    ("objects", "Objects", [7]),
    ("symbols", "Symbols", [8]),
    ("flags", "Flags", [9]),
]


def twemoji_key(text):
    """Twemoji's file name for an emoji: hex codepoints joined by '-', with
    U+FE0F dropped unless the sequence has a ZWJ (twemoji's own rule)."""
    if "‍" not in text:
        text = text.replace("️", "")
    return "-".join(f"{ord(c):x}" for c in text)


def main(emojibase_dir, twemoji_dir, repo_root):
    data = json.load(open(os.path.join(emojibase_dir, "en", "compact.json"), encoding="utf-8"))
    shortcodes = json.load(open(os.path.join(emojibase_dir, "en", "shortcodes", "emojibase.json"), encoding="utf-8"))
    portuguese = {e["hexcode"]: e for e in json.load(open(os.path.join(emojibase_dir, "pt", "compact.json"), encoding="utf-8"))}
    images = {name[:-4] for name in os.listdir(twemoji_dir) if name.endswith(".png")}

    def has_image(text):
        return twemoji_key(text) in images

    def codes(entry):
        sc = shortcodes.get(entry["hexcode"], [])
        return [sc] if isinstance(sc, str) else list(sc)

    by_group = {}
    for e in data:
        if "group" not in e or not has_image(e["unicode"]):
            continue
        by_group.setdefault(e["group"], []).append(e)

    out = {"version": 1, "source": "emojibase-data 18 + Twemoji 17", "categories": []}
    count = 0
    for cid, name, groups in CATEGORIES:
        emojis = []
        for g in groups:
            for e in sorted(by_group.get(g, []), key=lambda x: x.get("order", 0)):
                item = {"u": e["unicode"], "n": e["label"], "s": codes(e)}
                pt = portuguese.get(e["hexcode"], {})
                if pt.get("label"):
                    item["p"] = pt["label"]
                # Search words in both languages, minus the names' own words.
                words = set(e["label"].split()) | set(pt.get("label", "").split())
                tags = []
                for t in e.get("tags", []) + pt.get("tags", []):
                    if t not in words and t not in tags:
                        tags.append(t)
                if tags:
                    item["t"] = tags
                skins = [s["unicode"] for s in e.get("skins", []) if has_image(s["unicode"])]
                # Only the five single-tone variants, in order (light → dark).
                if len(skins) >= 5:
                    item["k"] = skins[:5]
                emojis.append(item)
                count += 1
        out["categories"].append({"id": cid, "name": name, "emojis": emojis})

    for dest in (
        os.path.join(repo_root, "design", "emoji", "emoji.json"),
        os.path.join(repo_root, "frontend", "src", "lib", "emoji-data.json"),
    ):
        with open(dest, "w", encoding="utf-8", newline="\n") as f:
            json.dump(out, f, ensure_ascii=False, separators=(",", ":"))
            f.write("\n")
        print(f"{dest}: {count} emoji")

    web = os.path.join(repo_root, "frontend", "public", "emoji", "twemoji")
    os.makedirs(web, exist_ok=True)
    for k in sorted(images):
        with open(os.path.join(twemoji_dir, k + ".png"), "rb") as src, open(os.path.join(web, k + ".png"), "wb") as dst:
            dst.write(src.read())
    print(f"{web}: {len(images)} images")

    pack_path = os.path.join(repo_root, "desktop-native", "crates", "dissonance", "assets", "emoji", "twemoji-72.bin")
    os.makedirs(os.path.dirname(pack_path), exist_ok=True)
    n = pack(twemoji_dir, sorted(images), pack_path)
    print(f"{pack_path}: {n} images, {os.path.getsize(pack_path)} bytes")


def pack(src_dir, keys, dest):
    """`TWE1`, u32 count, then per image: u8 key length, key (ASCII hex),
    u32 offset, u32 length (offsets from the start of the data block); then
    the PNGs back to back. Little-endian."""
    blobs = [open(os.path.join(src_dir, k + ".png"), "rb").read() for k in keys]
    index = bytearray()
    offset = 0
    for k, b in zip(keys, blobs):
        kb = k.encode("ascii")
        index += struct.pack("<B", len(kb)) + kb + struct.pack("<II", offset, len(b))
        offset += len(b)
    with open(dest, "wb") as f:
        f.write(b"TWE1" + struct.pack("<I", len(keys)) + index)
        for b in blobs:
            f.write(b)
    return len(keys)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    root = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
    main(sys.argv[1], sys.argv[2], root)
