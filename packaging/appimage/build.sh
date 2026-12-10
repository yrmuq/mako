#!/bin/sh
# Copyright (C) 2026 yrmuq.
# SPDX-License-Identifier: GPL-3.0-only
set -eu

ROOT="$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
PACK="$ROOT/packaging/appimage"
. "$PACK/host-libraries.sh"
APPDIR="$PACK/build/AppDir"
CACHE="$PACK/build/cache"
DIST="$ROOT/dist"
mkdir -p "$CACHE" "$DIST"

ARCH=$(uname -m)
case "$ARCH" in
    x86_64) ;;
    *) echo "MAKO-CI-0042: Unsupported AppImage architecture: $ARCH" >&2; exit 1 ;;
esac
TOOL="$CACHE/appimagetool-x86_64.AppImage"
TOOL_URL="https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
TOOL_SHA="e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03"
if [ ! -s "$TOOL" ] || ! echo "$TOOL_SHA  $TOOL" | sha256sum -c - >/dev/null 2>&1; then
    curl -fL --retry 3 -o "$TOOL.part" "$TOOL_URL"
    echo "$TOOL_SHA  $TOOL.part" | sha256sum -c -
    mv "$TOOL.part" "$TOOL"
fi
chmod +x "$TOOL"

cd "$ROOT"
cargo build --locked --release
BIN="${CARGO_TARGET_DIR:-$ROOT/target}/release/mako"
test -x "$BIN"

rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/lib" \
    "$APPDIR/usr/share/applications" \
    "$APPDIR/usr/share/icons/hicolor/scalable/apps" \
    "$APPDIR/usr/share/mako/languages" \
    "$APPDIR/usr/share/doc/mako"
cp "$BIN" "$APPDIR/usr/bin/mako"
cp "$ROOT"/languages/*.ini "$APPDIR/usr/share/mako/languages/"
cp "$ROOT/LICENSE" "$ROOT/NOTICE" "$ROOT/README.md" "$PACK/BUNDLED.txt" \
    "$APPDIR/usr/share/doc/mako/"
cp "$ROOT/ui/icons/COPYING" "$APPDIR/usr/share/doc/mako/Breeze-LICENSE.txt"

# Keep graphics drivers and the font stack paired with the host desktop.
ldd "$BIN" | awk '/=>/ { print $3 }' | while read -r lib; do
    [ -f "$lib" ] || continue
    base=$(basename "$lib")
    if host_library "$base"; then continue; fi
    cp -L "$lib" "$APPDIR/usr/lib/$base"
done

# Winit loads X11 toolkit extensions at runtime, outside the binary's ldd inventory.
for library in libxkbcommon-x11.so.0 libxcb-xkb.so.1 libXcursor.so.1 libXfixes.so.3 libXi.so.6 libXrender.so.1; do
    if [ -n "${MAKO_X11_BUNDLE:-}" ]; then
        source="$MAKO_X11_BUNDLE/lib/x86_64-linux-gnu/$library"
    else
        source="$(ldconfig -p | awk -v name="$library" '$1 == name && /x86-64/ { print $NF; exit }')"
    fi
    if [ ! -f "$source" ]; then
        echo "MAKO-CI-0034: Missing X11 packaging library $library" >&2
        exit 1
    fi
    cp -L "$source" "$APPDIR/usr/lib/$library"
done
for package in libxkbcommon-x11-0 libxcb-xkb1 libxcursor1 libxfixes3 libxi6 libxrender1; do
    copyright="${MAKO_X11_BUNDLE:-/usr}/share/doc/$package/copyright"
    if [ -r "$copyright" ]; then
        cp "$copyright" "$APPDIR/usr/share/doc/mako/$package-LICENSE.txt"
    fi
done

cp "$PACK/AppRun" "$APPDIR/AppRun"
chmod +x "$APPDIR/AppRun"
cp "$ROOT/packaging/io.github.yrmuq.mako.desktop" "$APPDIR/mako.desktop"
cp "$APPDIR/mako.desktop" "$APPDIR/usr/share/applications/io.github.yrmuq.mako.desktop"
cp "$ROOT/assets/icon.svg" "$APPDIR/mako.svg"
cp "$ROOT/assets/icon.png" "$APPDIR/.DirIcon"
cp "$APPDIR/mako.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/mako.svg"

OUT="$DIST/mako-$ARCH.AppImage"
cd "$DIST"
set -- "mako-$ARCH.AppImage"
. "$PACK/channel.sh"
if [ "$channel" = draft ]; then
    rm -f "$1.zsync"
    APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$ARCH" "$TOOL" --no-appstream "$APPDIR" "$OUT"
else
    APPIMAGE_EXTRACT_AND_RUN=1 ARCH="$ARCH" "$TOOL" --no-appstream -u "$update_info" "$APPDIR" "$OUT"
    zsyncmake -u "${MAKO_ASSET_URL:?Exact release AppImage URL is required}" -o "$1.zsync" "$1"
    set -- "$1" "$1.zsync"
fi
chmod +x "$OUT"
sha256sum "$@" > "mako-$ARCH.AppImage.sha256"
