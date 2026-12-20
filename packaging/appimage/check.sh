#!/bin/sh
set -eu
export APPIMAGE_EXTRACT_AND_RUN=1
ARCH=$(uname -m)
file packaging/appimage/build/AppDir/.DirIcon | grep -F "PNG image data, 256 x 256"
dist/Mako-$ARCH.AppImage --help
if [ "${CHANNEL:-}" = test ]; then
    sudo apt-get install -y --no-install-recommends xvfb xauth python3-dbus-next python3-pil
    XDG_SESSION_TYPE=x11 dbus-run-session -- xvfb-run -a /usr/bin/python3 \
        packaging/tests/live-theme.py "dist/Mako-$ARCH.AppImage"
fi
