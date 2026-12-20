#!/bin/sh
set -eu
ARCH=${1:?architecture required}
CHANNEL=${2:?channel required}
case "$ARCH" in x86_64) ;; *) exit 1 ;; esac
case "$CHANNEL" in stable|test) ;; *) exit 1 ;; esac
# Vendoring keeps the SDK build offline and tied to Cargo.lock.
mkdir -p cargo dist
sed -i "s|<release version=.*|<release version=\"$(cat VERSION)\"/>|" packaging/flatpak/io.github.yrmuq.mako.metainfo.xml
if [ ! -d vendor ]; then
    cargo vendor --locked vendor | sed 's@directory = ".*"@directory = "/run/build/mako/vendor"@' > cargo/config.toml
fi
manifest=packaging/flatpak/io.github.yrmuq.mako.json
if [ -n "${FREEDESKTOP_RUNTIME:-}" ]; then
    jq --arg version "$FREEDESKTOP_RUNTIME" '."runtime-version" = $version' "$manifest" > "$manifest.tmp"
    mv "$manifest.tmp" "$manifest"
fi
runtime=$(jq -er '."runtime-version"' packaging/flatpak/io.github.yrmuq.mako.json)
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user --noninteractive --arch="$ARCH" flathub \
    "org.freedesktop.Sdk//$runtime" "org.freedesktop.Platform//$runtime" "org.freedesktop.Sdk.Extension.rust-stable//$runtime"
flatpak update --user --noninteractive "org.freedesktop.Sdk//$runtime" "org.freedesktop.Platform//$runtime" "org.freedesktop.Sdk.Extension.rust-stable//$runtime"
flatpak-builder --user --arch="$ARCH" --force-clean --disable-rofiles-fuse \
    --default-branch="$CHANNEL" --repo=flatpak-repo \
    "flatpak-build/$ARCH" packaging/flatpak/io.github.yrmuq.mako.json
flatpak build-bundle flatpak-repo "dist/Mako-$ARCH.flatpak" io.github.yrmuq.mako "$CHANNEL" --arch="$ARCH"
# --run uses a separate parser and rejects --user.
dbus-run-session -- flatpak-builder --arch="$ARCH" --run "flatpak-build/$ARCH" \
    packaging/flatpak/io.github.yrmuq.mako.json mako --help
rm -rf "flatpak-build/$ARCH"
