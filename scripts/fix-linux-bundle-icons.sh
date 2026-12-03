#!/usr/bin/env bash
# Post-process Tauri Linux bundles so icons/desktop match the GTK app id
# (io.github.asafelobotomy.emobie). Tauri installs them as "emobie" by default.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BUNDLE="${1:-$ROOT/src-tauri/target/release/bundle}"
ICON_ID="io.github.asafelobotomy.emobie"

fix_hicolor() {
  local icons_root="$1"
  [[ -d "$icons_root" ]] || return 0

  # Tauri maps 128x128@2x → invalid hicolor/256x256@2 — normalize to 256x256.
  if [[ -d "$icons_root/256x256@2/apps" ]]; then
    mkdir -p "$icons_root/256x256/apps"
    for f in "$icons_root/256x256@2/apps/"*; do
      [[ -e "$f" ]] || continue
      local base ext
      base="$(basename "$f")"
      ext="${base##*.}"
      mv -f "$f" "$icons_root/256x256/apps/${ICON_ID}.${ext}"
    done
    rm -rf "$icons_root/256x256@2"
  fi

  for apps in "$icons_root"/*/apps; do
    [[ -d "$apps" ]] || continue
    if [[ -f "$apps/emobie.png" ]]; then
      mv -f "$apps/emobie.png" "$apps/${ICON_ID}.png"
    fi
    if [[ -f "$apps/emobie.svg" ]]; then
      mv -f "$apps/emobie.svg" "$apps/${ICON_ID}.svg"
    fi
  done
}

APP_EXEC="${APP_EXEC:-emobie}"

normalize_desktop_file() {
  local desktop="$1"
  [[ -f "$desktop" ]] || return 0
  if [[ ! -s "$desktop" ]] || ! grep -q '^Exec=' "$desktop" || grep -q '{{exec}}' "$desktop"; then
    if [[ -f "$ROOT/packaging/io.github.asafelobotomy.emobie.desktop" ]]; then
      install -Dm644 "$ROOT/packaging/io.github.asafelobotomy.emobie.desktop" "$desktop"
    elif ! grep -q '^Exec=' "$desktop"; then
      printf '\nExec=%s\n' "$APP_EXEC" >>"$desktop"
    fi
  fi
  sed -i \
    -e "s|^Exec=.*|Exec=${APP_EXEC}|" \
    -e "s|^Icon=.*|Icon=${ICON_ID}|" \
    -e "s|^StartupWMClass=.*|StartupWMClass=${ICON_ID}|" \
    "$desktop"
}

fix_desktop_dir() {
  local apps="$1"
  [[ -d "$apps" ]] || return 0
  local canonical="$apps/${ICON_ID}.desktop"

  if [[ ! -f "$canonical" ]]; then
    if [[ -f "$apps/emobie.desktop" && ! -L "$apps/emobie.desktop" ]]; then
      mv -f "$apps/emobie.desktop" "$canonical"
    elif [[ -f "$ROOT/packaging/io.github.asafelobotomy.emobie.desktop" ]]; then
      install -Dm644 "$ROOT/packaging/io.github.asafelobotomy.emobie.desktop" "$canonical"
    else
      return 0
    fi
  fi

  rm -f "$apps/emobie.desktop"

  normalize_desktop_file "$canonical"
  ln -sfn "${ICON_ID}.desktop" "$apps/emobie.desktop"
}

fix_appdir() {
  local appdir="$1"
  [[ -d "$appdir" ]] || return 0
  echo "Fixing AppDir icons: $appdir"
  fix_hicolor "$appdir/usr/share/icons/hicolor"
  fix_desktop_dir "$appdir/usr/share/applications"
  # AppImage root icon should be a decent size, not 32px.
  local root_icon=""
  for size in 512 256 128; do
    if [[ -f "$appdir/usr/share/icons/hicolor/${size}x${size}/apps/${ICON_ID}.png" ]]; then
      root_icon="$appdir/usr/share/icons/hicolor/${size}x${size}/apps/${ICON_ID}.png"
      break
    fi
  done
  if [[ -n "$root_icon" ]]; then
    cp -f "$root_icon" "$appdir/${ICON_ID}.png"
    ln -sfn "${ICON_ID}.png" "$appdir/emobie.png"
    ln -sfn "${ICON_ID}.png" "$appdir/.DirIcon"
  elif [[ -f "$appdir/emobie.png" ]]; then
    cp -f "$appdir/emobie.png" "$appdir/${ICON_ID}.png"
  fi
  if [[ -f "$appdir/usr/share/applications/${ICON_ID}.desktop" ]]; then
    rm -f "$appdir/${ICON_ID}.desktop" "$appdir/emobie.desktop"
    cp -f "$appdir/usr/share/applications/${ICON_ID}.desktop" "$appdir/${ICON_ID}.desktop"
    cp -f "$appdir/usr/share/applications/${ICON_ID}.desktop" "$appdir/emobie.desktop"
  fi
  stage_inputd_in_appdir "$appdir"
  stage_webkit_helpers_in_appdir "$appdir"
  strip_bundled_wayland_libs "$appdir"
}

# linuxdeploy's gtk plugin bundles libwayland-*, but these must stay in lockstep
# with the host's Mesa driver. A copy built on an older CI host shadows the
# system's (via LD_LIBRARY_PATH) and lacks symbols (e.g. wl_fixes_interface)
# that the host's libEGL_mesa expects, so EGL init aborts with EGL_BAD_PARAMETER
# and the window never appears (blank screen). Drop them so the app falls back
# to the host's own libwayland-client/-cursor/-egl/-server at runtime.
strip_bundled_wayland_libs() {
  local appdir="$1"
  local removed=0
  for lib in libwayland-client.so.0 libwayland-cursor.so.0 libwayland-egl.so.1 libwayland-server.so.0; do
    if [[ -f "$appdir/usr/lib/$lib" ]]; then
      rm -f "$appdir/usr/lib/$lib"
      removed=1
    fi
  done
  if [[ "$removed" -eq 1 ]]; then
    echo "Stripped bundled libwayland-* from AppImage (use host's to match its Mesa driver)"
  fi
}

stage_inputd_in_appdir() {
  local appdir="$1"
  local stage="$ROOT/src-tauri/inputd-bundle"
  [[ -d "$stage" ]] || return 0
  local dest="$appdir/usr/share/emobie"
  mkdir -p "$dest"
  echo "Bundling input helper in AppImage: $dest"
  cp -a "$stage"/. "$dest"/
}

# linuxdeploy's gtk plugin rewrites /usr → ././ in libwebkit* but does not copy
# WebKitNetworkProcess/WebKitWebProcess; they must live under $APPDIR/lib/webkit2gtk-4.1/.
stage_webkit_helpers_in_appdir() {
  local appdir="$1"
  [[ -f "$appdir/usr/lib/libwebkit2gtk-4.1.so.0" ]] || return 0

  local src=""
  for candidate in \
    /usr/lib/webkit2gtk-4.1 \
    /usr/lib64/webkit2gtk-4.1 \
    /usr/lib/x86_64-linux-gnu/webkit2gtk-4.1; do
    if [[ -d "$candidate" && -x "$candidate/WebKitNetworkProcess" ]]; then
      src="$candidate"
      break
    fi
  done
  if [[ -z "$src" ]]; then
    echo "WARNING: system webkit2gtk-4.1 helpers not found; AppImage WebView may fail" >&2
    return 0
  fi

  echo "Bundling WebKit helpers from $src"
  mkdir -p "$appdir/usr/lib/webkit2gtk-4.1" "$appdir/lib/webkit2gtk-4.1"
  cp -a "$src"/. "$appdir/usr/lib/webkit2gtk-4.1"/
  cp -a "$src"/. "$appdir/lib/webkit2gtk-4.1"/
  find "$appdir/usr/lib" "$appdir/lib" -name 'libwebkit*' -exec \
    sed -i -e 's|/usr|././|g' '{}' \;

  local hook="$appdir/apprun-hooks/linuxdeploy-plugin-gtk.sh"
  if [[ -f "$hook" ]]; then
    if ! grep -q 'dirname "$(realpath "$0")"' "$hook"; then
      sed -i \
        -e 's|^export APPDIR=.*|export APPDIR="$(dirname "$(realpath "$0")")"|' \
        "$hook"
    fi
    # Always ensure cwd is APPDIR — current linuxdeploy hooks often set APPDIR
    # via realpath but never cd, which breaks relative ././ WebKit paths.
    if ! grep -q '^cd "$APPDIR"$' "$hook"; then
      sed -i '/^export APPDIR=/a cd "$APPDIR"' "$hook"
    fi
  fi
}

repack_deb() {
  local deb="$1"
  local tmp
  tmp="$(mktemp -d)"
  (
    cd "$tmp"
    ar x "$deb"
    mkdir data control
    tar -C data -xf data.tar.*
    tar -C control -xf control.tar.*
    fix_hicolor "$tmp/data/usr/share/icons/hicolor"
    fix_desktop_dir "$tmp/data/usr/share/applications"
    # Ensure expected sizes from repo icons if bundler omitted them.
    local share="$tmp/data/usr/share/icons/hicolor"
    local src_icons="$ROOT/src-tauri/icons"
    for pair in \
      "16:16x16.png" "22:22x22.png" "24:24x24.png" "32:32x32.png" \
      "48:48x48.png" "64:64x64.png" "128:128x128.png" "256:256x256.png" \
      "512:icon.png"; do
      local size="${pair%%:*}"
      local file="${pair##*:}"
      [[ -f "$src_icons/$file" ]] || continue
      install -Dm644 "$src_icons/$file" \
        "$share/${size}x${size}/apps/${ICON_ID}.png"
    done
    if [[ -f "$tmp/data/usr/share/applications/${ICON_ID}.desktop" ]]; then
      : # ok
    elif [[ -f "$ROOT/packaging/io.github.asafelobotomy.emobie.desktop" ]]; then
      install -Dm644 "$ROOT/packaging/io.github.asafelobotomy.emobie.desktop" \
        "$tmp/data/usr/share/applications/${ICON_ID}.desktop"
      ln -sfn "${ICON_ID}.desktop" \
        "$tmp/data/usr/share/applications/emobie.desktop"
    fi
    # Icons/desktop files were renamed above, so the control tarball's md5sums
    # would list paths that no longer exist (dpkg --verify / debsums noise).
    if [[ -f control/md5sums ]]; then
      (cd data && find . -type f -print0 | sort -z | xargs -0 md5sum | sed 's|  \./|  |') \
        >control/md5sums
    fi
    tar -C data -cJf data.tar.xz --owner=root --group=root .
    tar -C control -czf control.tar.gz .
    local out="$tmp/fixed.deb"
    ar rcs "$out" debian-binary control.tar.gz data.tar.xz
    cp -f "$out" "$deb"
  )
  rm -rf "$tmp"
  echo "Repacked deb icons: $deb"
}

repack_rpm() {
  # RPM rewrite is heavier; fix the extracted rpmbuild tree if present, else skip.
  local rpm_dir="$BUNDLE/rpm"
  [[ -d "$rpm_dir" ]] || return 0
  find "$rpm_dir" -type d -name hicolor 2>/dev/null | while read -r h; do
    fix_hicolor "$h"
  done
  find "$rpm_dir" -type d -name applications 2>/dev/null | while read -r a; do
    fix_desktop_dir "$a"
  done
}

repack_appimage() {
  local appimage="$1"
  if ! command -v appimagetool >/dev/null 2>&1; then
    echo "appimagetool is required to seal inputd-host-bundle into the AppImage" >&2
    exit 1
  fi
  local appdir
  appdir="$(find "$BUNDLE/appimage" -maxdepth 1 -type d -name '*.AppDir' | head -n1 || true)"
  if [[ -z "$appdir" ]]; then
    echo "No AppDir found under $BUNDLE/appimage" >&2
    exit 1
  fi
  fix_appdir "$appdir"
  if [[ ! -f "$appdir/usr/share/emobie/inputd-host-bundle.tgz" ]]; then
    echo "AppDir missing usr/share/emobie/inputd-host-bundle.tgz after staging" >&2
    exit 1
  fi
  ARCH=x86_64 appimagetool "$appdir" "$appimage"
  chmod +x "$appimage"
  echo "Repacked AppImage icons: $appimage"
}

main() {
  echo "Fixing Linux bundle icons under $BUNDLE"
  local deb appimage
  deb="$(find "$BUNDLE/deb" -name '*.deb' 2>/dev/null | head -n1 || true)"
  if [[ -n "$deb" ]]; then
    repack_deb "$deb"
  fi
  # Unpackaged deb data dir (tauri intermediate)
  if [[ -d "$BUNDLE/deb" ]]; then
    find "$BUNDLE/deb" -type d -path '*/data/usr/share/icons/hicolor' 2>/dev/null | while read -r h; do
      fix_hicolor "$h"
    done
    find "$BUNDLE/deb" -type d -path '*/data/usr/share/applications' 2>/dev/null | while read -r a; do
      fix_desktop_dir "$a"
    done
  fi
  repack_rpm
  local appdir
  appdir="$(find "$BUNDLE/appimage" -maxdepth 1 -type d -name '*.AppDir' 2>/dev/null | head -n1 || true)"
  if [[ -n "$appdir" ]]; then
    fix_appdir "$appdir"
  fi
  appimage="$(find "$BUNDLE/appimage" -name '*.AppImage' 2>/dev/null | head -n1 || true)"
  if [[ -z "$appimage" && -n "$appdir" ]]; then
    local ver
    ver="$(node -p "require('$ROOT/package.json').version")"
    appimage="$BUNDLE/appimage/emobie_${ver}_amd64.AppImage"
  fi
  if [[ -n "$appimage" && -n "$appdir" ]]; then
    repack_appimage "$appimage"
  fi
  echo "Done."
}

main "$@"
