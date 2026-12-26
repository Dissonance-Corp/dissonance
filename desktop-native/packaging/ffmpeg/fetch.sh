#!/usr/bin/env bash
# Downloads the published video helper for one system into a folder, checked
# against the SHA-256 pinned in release.env. The desktop release runs it; so
# can you, to play videos in a build from source.
#
#   fetch.sh <linux|windows|macos-aarch64|macos-x86_64> <folder>
#
# Writes <folder>/dissonance-ffmpeg[.exe] and <folder>/dissonance-ffmpeg.txt
# (what the helper was built from). A private repository also needs a token
# that can read it: GITHUB_TOKEN or GH_TOKEN (`gh auth token` gives one).
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
# shellcheck source=release.env
. "$here/release.env"

os="${1:?linux|windows|macos-aarch64|macos-x86_64}"
dest="${2:?folder to put the helper in}"
info=BUILD-INFO.txt
# The sha256sum of macOS, where it has one, has no --status.
[[ "$(uname)" != Darwin ]] || sha256sum() { shasum -a 256 "$@"; }
case "$os" in
  macos-aarch64) asset=dissonance-ffmpeg-$os sha="$HELPER_SHA256_MACOS_AARCH64" out=dissonance-ffmpeg info=BUILD-INFO-macos.txt ;;
  macos-x86_64) asset=dissonance-ffmpeg-$os sha="$HELPER_SHA256_MACOS_X86_64" out=dissonance-ffmpeg info=BUILD-INFO-macos.txt ;;
  linux) asset=dissonance-ffmpeg-linux-x86_64 sha="$HELPER_SHA256_LINUX" out=dissonance-ffmpeg ;;
  windows) asset=dissonance-ffmpeg-windows-x86_64.exe sha="$HELPER_SHA256_WINDOWS" out=dissonance-ffmpeg.exe ;;
  *)
    echo "no video helper is published for '$os'" >&2
    exit 2
    ;;
esac
mkdir -p "$dest"

ok() { echo "$sha  $dest/$out" | sha256sum -c --status 2>/dev/null; }
if ok && [[ -f "$dest/dissonance-ffmpeg.txt" ]]; then
  echo "video helper $HELPER_TAG already in $dest"
  exit 0
fi

token="${GITHUB_TOKEN:-${GH_TOKEN:-}}"
auth=()
[[ -z "$token" ]] || auth=(-H "Authorization: Bearer $token")
api="https://api.github.com/repos/${GITHUB_REPOSITORY:-Dissonance-Corp/dissonance}"
# (${auth[@]+…}: the bash of macOS calls an empty list an unset variable.)
get() { curl -fsSL --retry 3 ${auth[@]+"${auth[@]}"} -H "X-GitHub-Api-Version: 2022-11-28" "$@"; }

# A private release's files are downloaded by id, found in the release's listing.
if ! release="$(get -H "Accept: application/vnd.github+json" "$api/releases/tags/$HELPER_TAG")"; then
  echo "can't read release $HELPER_TAG (a private repository needs GITHUB_TOKEN or GH_TOKEN)" >&2
  exit 1
fi
download() { # asset name, file
  local id
  id="$(printf '%s\n' "$release" | grep -B 4 "\"name\": \"$1\"" | grep -o 'releases/assets/[0-9]*' | head -n 1 | cut -d/ -f3)"
  if [[ -z "$id" ]]; then
    echo "release $HELPER_TAG has no file named $1" >&2
    exit 1
  fi
  get -H "Accept: application/octet-stream" -o "$2" "$api/releases/assets/$id"
}

download "$asset" "$dest/$out"
if ! ok; then
  echo "checksum mismatch for $asset of $HELPER_TAG" >&2
  rm -f "$dest/$out"
  exit 1
fi
chmod +x "$dest/$out"
download "$info" "$dest/dissonance-ffmpeg.txt"
echo "video helper $HELPER_TAG → $dest/$out"
