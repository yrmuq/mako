#!/bin/sh
# Copyright (C) 2026 yrmuq.
# SPDX-License-Identifier: GPL-3.0-or-later
set -eu

ROOT="$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
PACK="$ROOT/packaging/appimage"
APPDIR="$PACK/build/AppDir"
DIST="$ROOT/dist"
mkdir -p "$DIST"

test -r shared-ci/desktop/excluded-library.sh || { echo "Missing shared desktop CI scripts" >&2; exit 1; }
ARCH=$(uname -m)
case "$ARCH" in
    x86_64) ;;
    *) echo "Unsupported architecture: $ARCH" >&2; exit 1 ;;
esac
cd "$ROOT"
cargo build --locked --release
BIN="${CARGO_TARGET_DIR:-$ROOT/target}/release/mako"
test -x "$BIN"

rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/scalable/apps" \
    "$APPDIR/usr/share/doc/mako"
cp "$BIN" "$APPDIR/usr/bin/mako"
mkdir -p "$APPDIR/usr/share/mako/languages"
cp "$ROOT"/languages/*.ini "$APPDIR/usr/share/mako/languages/"
cp "$ROOT/LICENSE" "$ROOT/NOTICE" "$ROOT/README.md" "$PACK/BUNDLED.txt" \
    "$ROOT/ui/icons/COPYING" \
    "$APPDIR/usr/share/doc/mako/"
mkdir -p "$APPDIR/usr/share/doc/mako/assets"
cp "$ROOT/resources/icon.svg" "$ROOT/assets/logo.webp" "$ROOT/assets/screenshot.webp" "$APPDIR/usr/share/doc/mako/assets/"

# Graphics and display transports stay on the host with its GPU driver.
ldd "$BIN" | awk '/=>/ { print $3 }' | while read -r lib; do
    [ -f "$lib" ] || continue
    base=$(basename "$lib")
    if sh shared-ci/desktop/excluded-library.sh "$base"; then continue; fi
    cp -L "$lib" "$APPDIR/usr/lib/$base"
done
# The X11 backend loads its X11 keyboard support at runtime, so ldd does not see it.
for soname in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
    lib=$(ldconfig -p | awk -v name="$soname" '$1 == name && $0 ~ /x86-64/ {print $NF; exit}')
    if [ ! -f "$lib" ]; then
        printf 'Missing AppImage library: %s\n' "$soname" >&2
        exit 1
    fi
    cp -L "$lib" "$APPDIR/usr/lib/$soname"
done
find "$APPDIR/usr/lib" -type f -printf '%f\n' | sort > "$APPDIR/usr/share/doc/mako/LIBS.txt"
mkdir -p "$APPDIR/usr/share/doc/mako/system-licenses"
for package in libpng16-16t64 libbrotli1 libbz2-1.0 libxkbcommon0 libxkbcommon-x11-0 libxcb-xkb1; do
    if [ -f "/usr/share/doc/$package/copyright" ]; then
        cp -L "/usr/share/doc/$package/copyright" "$APPDIR/usr/share/doc/mako/system-licenses/$package"
    fi
done

cp "$PACK/AppRun" "$APPDIR/AppRun"
chmod +x "$APPDIR/AppRun"
cp "$ROOT/packaging/io.github.yrmuq.mako.desktop" "$APPDIR/mako.desktop"
cp "$APPDIR/mako.desktop" "$APPDIR/usr/share/applications/io.github.yrmuq.mako.desktop"
cp "$ROOT/resources/icon.svg" "$APPDIR/mako.svg"
rsvg-convert -w 256 -h 256 "$APPDIR/mako.svg" -o "$APPDIR/mako.png"
cp "$APPDIR/mako.png" "$APPDIR/.DirIcon"
cp "$APPDIR/mako.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/mako.svg"

sh shared-ci/desktop/appimage.sh "$APPDIR"
