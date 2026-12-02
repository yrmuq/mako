#!/bin/sh
set -eu
export APPIMAGE_EXTRACT_AND_RUN=1
ARCH=$(uname -m)
. packaging/appimage/channel.sh
image=mako-$ARCH.AppImage
for lib in libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
    test -f "packaging/appimage/build/AppDir/usr/lib/$lib"
done
for lib in packaging/appimage/build/AppDir/usr/lib/libfontconfig.so*; do
    if [ -e "$lib" ]; then
        echo "MAKO-CI-0004: Fontconfig must come from the host: $lib" >&2
        exit 1
    fi
done
"dist/$image" --help
(cd dist && sha256sum -c "$image.sha256")
if [ "$channel" = draft ]; then
    actual=$(env -u APPIMAGE_EXTRACT_AND_RUN "dist/$image" --appimage-updateinformation || true)
    test ! -e "dist/$image.zsync"
    test -z "$actual"
else
    actual=$(env -u APPIMAGE_EXTRACT_AND_RUN "dist/$image" --appimage-updateinformation)
    test "$actual" = "$update_info"
    python3 packaging/ci/appimage_channel.py verify "dist/$image" "dist/$image.zsync" "${MAKO_ASSET_URL:?}"
fi
