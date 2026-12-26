#!/usr/bin/env bash
# Builds the video helper the native app ships with: a small, static ffmpeg
# that only reads what the Dissonance server accepts as a video attachment
# (mp4 and webm) and writes raw frames and sound to a pipe.
#
#   build.sh [linux|windows|macos|all]      (default: all = linux and windows)
#
# Runs on Ubuntu 22.04 (the release container). The Windows helper is
# cross-compiled with mingw-w64. Needs:
#   build-essential nasm pkg-config meson ninja-build mingw-w64 curl xz-utils
# `macos` runs on an Apple Silicon Mac and builds the helper of each chip (the
# Intel one by cross-compiling: Homebrew has no packages for Intel Macs any
# more). Needs Rosetta, to check the Intel helper, and:
#   brew install bash meson ninja nasm pkgconf   (bash: macOS's own is too old)
#
# Output (FFMPEG_OUT, default desktop-native/dist/ffmpeg-helper):
#   dissonance-ffmpeg-linux-x86_64
#   dissonance-ffmpeg-windows-x86_64.exe
#   BUILD-INFO.txt   versions, sources and the configure options
#   SHA256SUMS
# and for macos:
#   dissonance-ffmpeg-macos-aarch64, dissonance-ffmpeg-macos-x86_64,
#   BUILD-INFO-macos.txt, SHA256SUMS-macos
#
# LGPL build: no --enable-gpl, no --enable-nonfree. dav1d is BSD-2-Clause,
# libvpx and libopus BSD-3-Clause.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=versions.env
. "$here/versions.env"

what="${1:-all}"
work="${FFMPEG_WORK:-$here/../../target/ffmpeg-helper}"
out="${FFMPEG_OUT:-$here/../../dist/ffmpeg-helper}"
jobs="$(getconf _NPROCESSORS_ONLN)"
# The sha256sum of macOS, where it has one, has no --status.
[[ "$(uname)" != Darwin ]] || sha256sum() { shasum -a 256 "$@"; }
mkdir -p "$work" "$out"
work="$(cd "$work" && pwd)"
out="$(cd "$out" && pwd)"

# What the helper can do. Everything else is left out (--disable-everything).
# concat, rawvideo and pcm_s16le (and their decoders): the clips of a live (crates/dissonance-core/src/replay.rs) are
# raw frames and sound in, 2 s WebM pieces out, joined without re-encoding.
demuxers=mov,matroska,concat,rawvideo,pcm_s16le
decoders=h264,hevc,vp8,vp9,libdav1d,aac,mp3,opus,vorbis,rawvideo,pcm_s16le
parsers=h264,hevc,vp8,vp9,av1,aac,mpegaudio,opus,vorbis
# Raw output (frames with or without a y4m header, PCM sound) for playing; WebM for clips.
muxers=rawvideo,yuv4mpegpipe,pcm_f32le,pcm_s16le,null,webm,segment
encoders=rawvideo,wrapped_avframe,pcm_f32le,pcm_s16le,libvpx_vp8,libvpx_vp9,libopus
# The WebM muxer needs it to write VP9 (the clips).
bsfs=vp9_superframe
# transpose, rotate, hflip and vflip: ffmpeg turns a video recorded sideways
# (a phone's rotation mark) with them.
filters=scale,format,fps,null,trim,setpts,transpose,rotate,hflip,vflip,aresample,aformat,anull,atrim,asetpts
# Local files and pipes; no network.
protocols=file,pipe

common=(
  --disable-everything --disable-autodetect --disable-network
  --disable-doc --disable-debug --disable-ffplay --disable-ffprobe
  --disable-shared --enable-static
  --enable-swscale --enable-swresample
  --enable-libdav1d --enable-libvpx --enable-libopus
  "--enable-protocol=$protocols"
  "--enable-demuxer=$demuxers"
  "--enable-decoder=$decoders"
  "--enable-parser=$parsers"
  "--enable-muxer=$muxers"
  "--enable-encoder=$encoders"
  "--enable-filter=$filters"
  "--enable-bsf=$bsfs"
  --pkg-config=pkg-config --pkg-config-flags=--static
)
# Not on macOS, which has no static system library: there only ours are static.
link=(--extra-ldflags=-static)

fetch() { # url sha256 -> path of the checked archive
  local url="$1" sha="$2" file="$work/${1##*/}"
  if [[ ! -f "$file" ]] || ! echo "$sha  $file" | sha256sum -c --status; then
    curl -fsSL --retry 3 -o "$file" "$url"
    echo "$sha  $file" | sha256sum -c --status || {
      echo "checksum mismatch: $url" >&2
      exit 1
    }
  fi
  echo "$file"
}

unpack() { # archive dir
  if [[ ! -d "$2" ]]; then
    mkdir -p "$2"
    tar -xf "$1" -C "$2" --strip-components=1
  fi
}

build() { # linux | windows | macos-aarch64 | macos-x86_64
  local os="$1" dir="$work/$1" cross=() meson_cross=() vpx_target=() name
  local prefix="$dir/prefix"
  rm -rf "$dir"
  mkdir -p "$dir/dav1d" "$dir/opus" "$dir/vpx" "$dir/ffmpeg" "$prefix"

  if [[ "$os" == windows ]]; then
    name=dissonance-ffmpeg-windows-x86_64.exe
    cat > "$dir/mingw.ini" <<'INI'
[binaries]
c = 'x86_64-w64-mingw32-gcc'
ar = 'x86_64-w64-mingw32-ar'
strip = 'x86_64-w64-mingw32-strip'
windres = 'x86_64-w64-mingw32-windres'

[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
INI
    meson_cross=(--cross-file "$dir/mingw.ini")
    cross=(--arch=x86_64 --target-os=mingw32 --cross-prefix=x86_64-w64-mingw32-)
    vpx_target=(--target=x86_64-win64-gcc)
  elif [[ "$os" == macos-* ]]; then
    local chip="${os#macos-}" arch
    arch="${chip/aarch64/arm64}" # as clang and uname name it
    name="dissonance-ffmpeg-$os"
    # The oldest macOS the app runs on (LSMinimumSystemVersion in packaging/macos/Info.plist).
    export MACOSX_DEPLOYMENT_TARGET=11.0
    vpx_target=(--target="$arch-darwin20-gcc")
    link=()
    if [[ "$arch" != "$(uname -m)" ]]; then
      cat > "$dir/cross.ini" <<INI
[binaries]
c = ['clang', '-arch', '$arch']
ar = 'ar'
strip = 'strip'

[host_machine]
system = 'darwin'
cpu_family = '$chip'
cpu = '$chip'
endian = 'little'
INI
      meson_cross=(--cross-file "$dir/cross.ini")
      cross=(--enable-cross-compile "--arch=$arch" --target-os=darwin "--cc=clang -arch $arch")
    fi
  else
    name=dissonance-ffmpeg-linux-x86_64
  fi

  meson setup "$dir/dav1d" "$work/dav1d-src" "${meson_cross[@]}" \
    --prefix="$prefix" --libdir=lib --buildtype=release \
    --default-library=static -Denable_tools=false -Denable_tests=false
  ninja -C "$dir/dav1d" install

  meson setup "$dir/opus" "$work/opus-src" "${meson_cross[@]}" \
    --prefix="$prefix" --libdir=lib --buildtype=release --default-library=static \
    -Dtests=disabled -Ddocs=disabled -Dextra-programs=disabled
  ninja -C "$dir/opus" install

  (
    cd "$dir/vpx"
    if [[ "$os" == windows ]]; then
      export CROSS=x86_64-w64-mingw32-
    fi
    # The VP9 encoder of the clips (VP8 for older clients' needs comes along).
    "$work/libvpx-src/configure" "${vpx_target[@]}" --prefix="$prefix" \
      --enable-static --disable-shared --enable-pic \
      --disable-examples --disable-tools --disable-docs --disable-unit-tests \
      --enable-realtime-only
    make -j"$jobs"
    make install
  )

  (
    cd "$dir/ffmpeg"
    # Only our libraries (dav1d, libvpx, libopus): never one of the build machine.
    PKG_CONFIG_LIBDIR="$prefix/lib/pkgconfig" \
      "$work/ffmpeg-src/configure" "${cross[@]}" "${common[@]}" "${link[@]}"
    make -j"$jobs"
  )

  local bin="$dir/ffmpeg/ffmpeg"
  [[ "$os" == windows ]] && bin="$bin.exe"
  cp "$bin" "$out/$name"
  if [[ "$os" != windows ]]; then
    # The Windows one is checked on Windows (see README.md); the Intel Mac one runs through Rosetta.
    "$out/$name" -hide_banner -version | head -n 1
  fi
  ls -l "$out/$name"
}

unpack "$(fetch "$FFMPEG_URL" "$FFMPEG_SHA256")" "$work/ffmpeg-src"
unpack "$(fetch "$DAV1D_URL" "$DAV1D_SHA256")" "$work/dav1d-src"
unpack "$(fetch "$LIBVPX_URL" "$LIBVPX_SHA256")" "$work/libvpx-src"
unpack "$(fetch "$OPUS_URL" "$OPUS_SHA256")" "$work/opus-src"

suffix=""
built="on Ubuntu 22.04 (the
Windows helper with mingw-w64), every library linked statically.

FFmpeg configure options (Windows adds: --arch=x86_64 --target-os=mingw32
--cross-prefix=x86_64-w64-mingw32-):"
case "$what" in
  linux | windows) build "$what" ;;
  macos)
    build macos-aarch64
    build macos-x86_64
    suffix=-macos
    built="on macOS $(sw_vers -productVersion)
($(uname -m)) for macOS 11 and later; dav1d, libvpx and libopus linked statically.

FFmpeg configure options (the Intel helper adds: --enable-cross-compile --arch=x86_64
--target-os=darwin --cc='clang -arch x86_64'):"
    ;;
  all)
    build linux
    build windows
    ;;
  *)
    echo "usage: build.sh [linux|windows|macos|all]" >&2
    exit 2
    ;;
esac

cat > "$out/BUILD-INFO$suffix.txt" <<INFO
dissonance-ffmpeg: the video helper of the Dissonance desktop app.

FFmpeg $FFMPEG_VERSION (LGPL-2.1-or-later), unmodified source:
  $FFMPEG_URL
  sha256 $FFMPEG_SHA256
dav1d $DAV1D_VERSION (BSD-2-Clause), unmodified source:
  $DAV1D_URL
  sha256 $DAV1D_SHA256
libvpx $LIBVPX_VERSION (BSD-3-Clause), unmodified source:
  $LIBVPX_URL
  sha256 $LIBVPX_SHA256
libopus $OPUS_VERSION (BSD-3-Clause), unmodified source:
  $OPUS_URL
  sha256 $OPUS_SHA256
Helper build: $HELPER_BUILD

Built by desktop-native/packaging/ffmpeg/build.sh $built
  ${common[*]} ${link[*]}
INFO

(cd "$out" && sha256sum dissonance-ffmpeg-* > "SHA256SUMS$suffix" && cat "SHA256SUMS$suffix")
