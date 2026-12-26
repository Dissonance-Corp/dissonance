# The video helper (`dissonance-ffmpeg`)

The native app plays video attachments through a small ffmpeg that ships
next to it as a separate program. This folder builds it.

- `versions.env`: the ffmpeg, dav1d, libvpx and libopus versions, with the
  SHA-256 of each source archive.
- `build.sh`: builds the Linux helper and cross-compiles the Windows one,
  on Ubuntu 22.04; `build.sh macos`, on an Apple Silicon Mac, builds the
  two macOS ones (Apple Silicon and, cross-compiled, Intel).
- `release.env`: the published helper that desktop releases ship, by tag
  and SHA-256.
- `fetch.sh`: downloads that helper for one system into a folder.
- `licenses/`: the license texts shipped with it (FFmpeg's LGPL 2.1, and
  the BSD licenses of dav1d, libvpx and libopus), taken from the source
  archives.
- `.github/workflows/ffmpeg-helper.yml`: runs the script and publishes the
  result as the GitHub release `ffmpeg-helper-<ffmpeg version>-<build>`.
  Started by hand; desktop releases download the helper from there. The
  macOS helpers are built on one of GitHub's Macs and added to the same
  release; started with **what** set to `macos`, it builds only those,
  for the release `versions.env` names.

## What is in it

Only what the server accepts as a video attachment, the clips of a live
("Clipar", `crates/dissonance-core/src/replay.rs`), and nothing that touches
the network:

| | |
| --- | --- |
| Containers | mp4/mov, webm/matroska |
| Video | H.264, HEVC, VP8, VP9, AV1 (dav1d) |
| Sound | AAC, MP3, Opus, Vorbis |
| Output | raw frames (plain or y4m), PCM sound; WebM (VP9 + Opus, libvpx and libopus) for clips, cut in pieces (segment) and joined again (concat) |
| Reads from | local files and pipes |

It is an LGPL build of ffmpeg (no `--enable-gpl`, no `--enable-nonfree`),
linked statically (on macOS all but the system's own library), 12–13 MB
per system (about 4 MB inside the installer and the packages). `BUILD-INFO.txt`, published with it, lists the sources
and the exact options.

## Updating ffmpeg

1. In `versions.env`, change the version, the URL and the SHA-256 of the
   new archive, and set `HELPER_BUILD=1`. For a change of build options
   only, raise `HELPER_BUILD` instead.
2. Merge, then run the **ffmpeg helper** workflow on `main` (Actions → "Run
   workflow"). It takes a few minutes.
3. Put the new tag and the four checksums (the release's `SHA256SUMS` and
   `SHA256SUMS-macos`) in `release.env`. Desktop releases download the helper named there
   (`fetch.sh`) and refuse one whose checksum differs.

## Building and checking it by hand

In an Ubuntu 22.04 container, with `build-essential nasm pkg-config meson
ninja-build mingw-w64 curl xz-utils ca-certificates` installed:

```sh
FFMPEG_WORK=/work FFMPEG_OUT=/out desktop-native/packaging/ffmpeg/build.sh all
```

`FFMPEG_WORK` should be a folder inside the container (not a Windows
folder mounted into it). A quick check of a helper, on its own system:

```sh
dissonance-ffmpeg -v error -i clip.mp4 -an -f yuv4mpegpipe - | head -c 80
dissonance-ffmpeg -v error -i clip.mp4 -vn -ar 48000 -ac 2 -f f32le - | wc -c
```

The first prints a `YUV4MPEG2 W… H… F…` header; the second prints the size
of the decoded sound (384,000 bytes per second).

## Where it ends up

| Package | Helper | Licenses |
| --- | --- | --- |
| Windows installer and `.zip` | next to `Dissonance.exe` | `licenses\` beside it |
| Linux `.tar.gz` (`install.sh`) | `~/.local/bin/dissonance-ffmpeg` | `~/.local/share/doc/dissonance/` |
| Linux `.deb` | `/usr/lib/dissonance/dissonance-ffmpeg` | `/usr/share/doc/dissonance/` |
| macOS `.dmg` | inside the app, `Contents/MacOS/dissonance-ffmpeg` | `Contents/Resources/licenses/` |

The Arch package uses the system's `ffmpeg` when it is installed; without
it, a video opens in the system's player.

To play videos in a build from source, put the helper next to the binary:

```sh
packaging/ffmpeg/fetch.sh windows target/debug
```

From a private repository, put `GITHUB_TOKEN="$(gh auth token)"` in front.
