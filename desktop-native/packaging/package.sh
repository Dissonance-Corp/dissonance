#!/usr/bin/env bash
# Packages an already-built release binary into dist/.
#
#   packaging/package.sh linux   [target]   → .tar.gz + .deb
#   packaging/package.sh macos   <target>   → .dmg (Dissonance.app inside)
#   packaging/package.sh windows [target]   → .zip + NSIS installer (-setup.exe)
#
# Run from desktop-native/ after `cargo build --release -p dissonance
# [--target <target>]`. Builds are unsigned (testing channel): see
# docs/testing.md for the one-time "open anyway" steps on macOS/Windows.
#
# Every package carries the video helper (dissonance-ffmpeg) when
# it sits next to the binary: `packaging/ffmpeg/fetch.sh <kind> <that folder>`
# puts it there. Without it the package is made without video in the app (the
# .deb is skipped); REQUIRE_HELPER=1 makes that an error instead.
set -euo pipefail

kind="${1:?linux|macos|windows}"
target="${2:-}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
bin_dir="${CARGO_TARGET_DIR:-target}/${target:+$target/}release"
dist="dist"
mkdir -p "$dist"

# No helper next to the binary: say so, or stop when one is required.
no_helper() {
  if [ -n "${REQUIRE_HELPER:-}" ]; then
    echo "no video helper in $bin_dir and REQUIRE_HELPER is set (packaging/ffmpeg/fetch.sh $kind $bin_dir)" >&2
    exit 1
  fi
  echo "no video helper in $bin_dir: $1"
}

# The helper's licenses and what it was built from, into a `licenses` folder.
helper_licenses() { # folder
  mkdir -p "$1"
  cp packaging/ffmpeg/licenses/*.txt "$bin_dir/dissonance-ffmpeg.txt" "$1/"
}

case "$kind" in
linux)
  name="dissonance-${version}-linux-x86_64"
  stage="$(mktemp -d)/$name"
  mkdir -p "$stage/icons"
  install -m755 "$bin_dir/dissonance" "$stage/dissonance"
  install -m644 packaging/linux/dissonance.desktop "$stage/"
  helper="$bin_dir/dissonance-ffmpeg"
  if [ -f "$helper" ]; then
    install -m755 "$helper" "$stage/dissonance-ffmpeg"
    helper_licenses "$stage/licenses"
  else
    no_helper "videos will open in the system's player"
  fi
  for sz in 16 24 32 48 64 128 256 512; do
    install -m644 "assets/icon-${sz}.png" "$stage/icons/icon-${sz}.png"
  done
  cat > "$stage/install.sh" <<'EOS'
#!/usr/bin/env bash
# Per-user install (no root): binary, launcher, icons.
set -euo pipefail
cd "$(dirname "$0")"
install -Dm755 dissonance "$HOME/.local/bin/dissonance"
# The video helper goes next to the app, which looks for it there.
if [ -f dissonance-ffmpeg ]; then
  install -Dm755 dissonance-ffmpeg "$HOME/.local/bin/dissonance-ffmpeg"
  for f in licenses/*.txt; do
    install -Dm644 "$f" "$HOME/.local/share/doc/dissonance/$(basename "$f")"
  done
fi
for sz in 16 24 32 48 64 128 256 512; do
  install -Dm644 "icons/icon-${sz}.png" "$HOME/.local/share/icons/hicolor/${sz}x${sz}/apps/dissonance.png"
done
sed "s|^Exec=dissonance|Exec=$HOME/.local/bin/dissonance|" dissonance.desktop \
  | install -Dm644 /dev/stdin "$HOME/.local/share/applications/dissonance.desktop"
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
echo "Installed. Launch Dissonance from your app menu (or ~/.local/bin/dissonance)."
EOS
  chmod +x "$stage/install.sh"
  tar -C "$(dirname "$stage")" -czf "$dist/$name.tar.gz" "$name"
  echo "→ $dist/$name.tar.gz"

  if [ ! -f "$helper" ]; then
    echo "skipping .deb (it lists the video helper among its files)"
  elif command -v cargo-deb >/dev/null 2>&1; then
    cargo deb -p dissonance --no-build ${target:+--target "$target"} -o "$dist/"
  else
    echo "cargo-deb not installed: skipping .deb (cargo install cargo-deb)"
  fi
  ;;

macos)
  arch="${target%%-*}" # aarch64 | x86_64
  stage="$(mktemp -d)"
  app="$stage/Dissonance.app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  install -m755 "$bin_dir/dissonance" "$app/Contents/MacOS/dissonance"
  sed "s/__VERSION__/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
  if [ -f "$bin_dir/dissonance-ffmpeg" ]; then
    install -m755 "$bin_dir/dissonance-ffmpeg" "$app/Contents/MacOS/dissonance-ffmpeg"
    helper_licenses "$app/Contents/Resources/licenses"
  else
    no_helper "videos will open in the system's player"
  fi
  iconset="$(mktemp -d)/dissonance.iconset"
  mkdir -p "$iconset"
  for sz in 16 32 128 256 512; do
    sips -z $sz $sz assets/icon.png --out "$iconset/icon_${sz}x${sz}.png" >/dev/null
    sips -z $((sz * 2)) $((sz * 2)) assets/icon.png --out "$iconset/icon_${sz}x${sz}@2x.png" >/dev/null
  done
  iconutil -c icns "$iconset" -o "$app/Contents/Resources/dissonance.icns"
  # Ad-hoc signature: lets the bundle keep its mic/camera permission grants.
  codesign --force --deep --sign - "$app"
  out="$dist/dissonance-${version}-macos-${arch}.dmg"
  # The window of the .dmg: the app next to the folder to drag it to.
  ln -s /Applications "$stage/Applications"
  # With room to spare: sized by hdiutil itself, the image at times comes out too small
  # ("No space left on device"). The .dmg is compressed, so the room costs nothing.
  size="$(($(du -sm "$stage" | cut -f1) + 64))m"
  hdiutil create -volname Dissonance -srcfolder "$stage" -size "$size" -ov -format UDZO "$out" >/dev/null || {
    df -h . "$stage"
    exit 1
  }
  echo "→ $out"
  ;;

windows)
  name="dissonance-${version}-windows-x86_64"
  stage="$(mktemp -d)/$name"
  mkdir -p "$stage"
  cp "$bin_dir/dissonance.exe" "$stage/Dissonance.exe"
  cp packaging/windows/register-scheme.reg.cmd "$stage/"
  helper="$bin_dir/dissonance-ffmpeg.exe"
  if [ -f "$helper" ]; then
    cp "$helper" "$stage/dissonance-ffmpeg.exe"
    helper_licenses "$stage/licenses"
  else
    no_helper "videos will open in the system's player"
  fi
  printf '%s\r\n' \
    "Dissonance $version (testing build)" "" \
    "1. Run Dissonance.exe. If SmartScreen warns about an unknown publisher," \
    "   click 'More info' then 'Run anyway' (builds are not signed yet)." \
    "2. Optional: run register-scheme.reg.cmd once for dissonance:// links." > "$stage/README.txt"
  # NSIS and PowerShell want Windows paths (C:\…, not Git Bash's /c/…).
  win() { if command -v cygpath >/dev/null 2>&1; then cygpath -w "$1"; else echo "$1"; fi; }
  zip_win="$(win "$(cd "$dist" && pwd)/$name.zip")"
  (cd "$(dirname "$stage")" && 7z a -tzip "$zip_win" "$name" >/dev/null 2>&1 \
    || powershell -NoProfile -Command "Compress-Archive -Path '$name' -DestinationPath '$zip_win' -Force")
  echo "→ $dist/$name.zip"

  # The installer (what the in-app updater downloads).
  if command -v makensis >/dev/null 2>&1; then
    bin_win="$(win "$(cd "$bin_dir" && pwd)/dissonance.exe")"
    out_win="$(win "$(cd "$dist" && pwd)/$name-setup.exe")"
    with_helper=()
    if [ -f "$helper" ]; then
      with_helper=("-DHELPER=$(win "$stage/dissonance-ffmpeg.exe")" "-DLICENSES=$(win "$stage/licenses")")
    fi
    makensis -V2 "-DVERSION=$version" "-DBIN=$bin_win" "-DOUT=$out_win" "${with_helper[@]}" packaging/windows/installer.nsi
    echo "→ $dist/$name-setup.exe"
  elif [ -n "${REQUIRE_INSTALLER:-}" ]; then
    echo "makensis not found and REQUIRE_INSTALLER is set" >&2
    exit 1
  else
    echo "makensis not installed: skipping the installer (winget install NSIS.NSIS)"
  fi
  ;;

*)
  echo "unknown kind: $kind" >&2
  exit 2
  ;;
esac
