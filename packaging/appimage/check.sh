#!/bin/sh
set -eu
export APPIMAGE_EXTRACT_AND_RUN=1
ARCH=$(uname -m)
. packaging/appimage/channel.sh
image=Mako-$ARCH.AppImage
for lib in libxkbcommon-x11.so.0 libxcb-xkb.so.1 libXcursor.so.1 libXfixes.so.3 libXi.so.6 libXrender.so.1; do
    test -f "packaging/appimage/build/AppDir/usr/lib/$lib"
done
. packaging/appimage/host-libraries.sh
offset=$(env -u APPIMAGE_EXTRACT_AND_RUN "dist/$image" --appimage-offset)
files=$(unsquashfs -offset "$offset" -ls "dist/$image")
while IFS= read -r entry; do
    if host_library "${entry##*/}"; then
        echo "MAKO-CI-0043: The AppImage bundles host library $entry" >&2
        exit 1
    fi
done <<FILES
$files
FILES
"dist/$image" --help
if [ "$channel" = draft ]; then
    actual=$(env -u APPIMAGE_EXTRACT_AND_RUN "dist/$image" --appimage-updateinformation || true)
    test ! -e "dist/$image.zsync"
    test -z "$actual"
else
    actual=$(env -u APPIMAGE_EXTRACT_AND_RUN "dist/$image" --appimage-updateinformation)
    test "$actual" = "gh-releases-zsync|yrmuq|mako|latest|$image.zsync" || {
        echo "MAKO-CI-0044: The AppImage does not name its stable GitHub update asset" >&2
        exit 1
    }
    regenerated=$(mktemp)
    trap 'rm -f "$regenerated"' EXIT
    (cd dist && zsyncmake -u "$MAKO_ASSET_URL" -o "$regenerated" "$image")
    cmp "$regenerated" "dist/$image.zsync" || {
        echo "MAKO-CI-0067: Regenerated zsync checksums differ from the build" >&2
        exit 1
    }
    python3 packaging/ci/appimage_channel.py "dist/$image" "dist/$image.zsync" "${MAKO_ASSET_URL:?}"
fi
