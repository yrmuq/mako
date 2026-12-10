#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

app=$(realpath "${1:?AppImage}")
shift
script=$(realpath packaging/appimage/smoke.sh)

status=0
for spec in "$@"; do
    case "$spec" in
        ubuntu:*)
            install='apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends dbus-x11 fontconfig fonts-dejavu-core libegl1 libgl1 libgl1-mesa-dri libxcb-xkb1 sway x11-utils xauth xvfb'
            ;;
        fedora:*)
            # Sway's scheduling capability is outside Docker's default capability set.
            install='dnf -y install dbus-daemon dejavu-sans-fonts fontconfig libcap mesa-dri-drivers mesa-libEGL mesa-libGL shadow-utils sway xorg-x11-server-Xvfb xorg-x11-xauth xwininfo
            if test -n "$(getcap /usr/bin/sway)"; then setcap -r /usr/bin/sway; fi'
            ;;
        *) printf 'MAKO-CI-0045: Unrecognized smoke-test image %s\n' "$spec" >&2; exit 1 ;;
    esac
    docker run --rm --init --mount "type=bind,src=$app,dst=/mako.AppImage,readonly" \
        --mount "type=bind,src=$script,dst=/smoke.sh,readonly" "$spec" bash -ec "
        $install
        useradd --create-home smoke
        install -d -m 1777 /tmp/.X11-unix
        runuser -u smoke -- dbus-run-session -- bash -ec '
            Xvfb :91 -screen 0 960x540x24 +extension COMPOSITE -nolisten tcp &
            xpid=\$!
            trap \"kill \$xpid 2>/dev/null || true\" EXIT
            export DISPLAY=:91
            for _ in {1..40}; do
                if xwininfo -root >/dev/null 2>&1; then break; fi
                sleep .1
            done
            bash /smoke.sh /mako.AppImage x11
        '
        runuser -u smoke -- dbus-run-session -- bash /smoke.sh /mako.AppImage wayland
    " || status=1
done
exit "$status"
