# The app's sound library

Every built-in sound of the web and desktop apps: the five packs (one sound per event) and
the larger library a person can pick from for any event. The files are in
`frontend/src/assets/sounds/library/<id>.mp3` and the packs in
`frontend/src/lib/sounds/catalog.json`. Both are made from this folder by
`make_library.py`; don't edit them by hand.

- `packs.json`: the packs (`event -> [sound, gain in dB]`) and the `library` list.
  `dissonance` (the default) is the owner's pick of 2026-11-19, from a listening test of
  every candidate at the same loudness.
- `make_library.py`: trims each sound, brings it to the same loudness (loudest 50 ms at
  −16 dBFS, peaks ≤ −1 dBFS), cuts ringtones to 6 s and writes 48 kHz stereo MP3s.
- `LICENSES/`: the license texts.

## Sources

| Prefix | Source | License | Author |
| --- | --- | --- | --- |
| `oc-` | [Ocean sound theme](https://invent.kde.org/plasma/ocean-sound-theme) (KDE Plasma) | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) | Guilherme Marçal Silva |
| `an-` | [Android Open Source Project](https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/data/sounds), `data/sounds` | [Apache 2.0](https://www.apache.org/licenses/LICENSE-2.0) | The Android Open Source Project |
| `ak-` | [akx/Notifications](https://github.com/akx/Notifications) | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) (dual-licensed CC0 / CC BY 3.0; we use CC0) | Aarni Koskela |
| `ke-`, `ku-` | [Kenney](https://kenney.nl/assets/interface-sounds): Interface Sounds and UI Audio | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Kenney |
| `el-` | [elementary OS sound theme](https://github.com/elementary/sound-theme): `bell.wav`, `audio-volume-change.wav` (from Freesound) | [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) | Adam_N, ianslattery |
| `cel-` | `design/sounds/celesta` (`make_sounds.py`) | this repository's | Dissonance |
| `syn-` | the app's first synthesized cues, drawn by `make_library.py` | this repository's | Dissonance |

All of them were trimmed, brought to the same loudness and re-encoded as MP3. The CC BY-SA
sounds stay under CC BY-SA 4.0 in that form. The apps credit Ocean and Android in
Settings › Sounds.

## Rebuilding

```sh
mkdir sources && cd sources
git clone --depth 1 https://invent.kde.org/plasma/ocean-sound-theme.git ocean
git clone --depth 1 https://github.com/akx/Notifications.git akx
git clone --depth 1 https://github.com/elementary/sound-theme.git elementary
# Android: each file named in packs.json (an:<Name>) from data/sounds, e.g.
#   https://android.googlesource.com/platform/frameworks/base/+/refs/heads/main/data/sounds/notifications/material/ogg/Ceres_48k.ogg?format=TEXT
#   (base64), saved as aosp/<Name>_48k.ogg (or aosp/<Name>.ogg for the files without a 48k copy).
# Kenney: download "Interface Sounds" and "UI Audio" from kenney.nl and unpack them into
#   kenney/interface-sounds and kenney/ui-audio.
cd ..
python design/sounds/library/make_library.py sources .
```

Needs numpy and soundfile (libsndfile 1.1 or newer, for MP3). After a change, check that
`frontend/src/lib/sounds/catalog.test.ts` still passes.
