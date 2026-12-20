#!/bin/sh
set -eu
channel=${1:?Flatpak channel required}
app=io.github.yrmuq.mako
sh packaging/tests/install-ci-tools.sh dbus-daemon labwc weston xvfb xauth x11-utils python3-dbus-next python3-pil
export FLATPAK_USER_DIR
FLATPAK_USER_DIR=$(mktemp -d)
trap 'find "$FLATPAK_USER_DIR" -depth -delete' EXIT
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
case "$channel" in
    stable)
        flatpak remote-add --user --gpg-import=flatpak-repo/mako.gpg mako "file://$PWD/flatpak-repo"
        flatpak install --user --noninteractive mako "$app//stable"
        ;;
    test)
        runtime=$(jq -er '."runtime-version"' packaging/flatpak/io.github.yrmuq.mako.json)
        flatpak install --user --noninteractive flathub "org.freedesktop.Platform//$runtime"
        flatpak install --user --noninteractive --bundle dist/Mako-x86_64.flatpak
        ;;
    *) exit 1 ;;
esac
dbus-run-session -- sh shared-ci/desktop/gui.sh flatpak wayland "$app"
dbus-run-session -- xvfb-run -a sh shared-ci/desktop/gui.sh flatpak x11 "$app"
if [ "$channel" = test ]; then
    XDG_SESSION_TYPE=x11 dbus-run-session -- xvfb-run -a /usr/bin/python3 \
        packaging/tests/live-theme.py flatpak run --nosocket=wayland "$app"
    sh packaging/tests/install-ci-tools.sh kwin-wayland plasma-desktop papirus-icon-theme strace
    KDE_FULL_SESSION=true KDE_SESSION_VERSION=6 XDG_CURRENT_DESKTOP=KDE XDG_SESSION_TYPE=wayland \
        dbus-run-session -- sh packaging/tests/plasma-flatpak.sh
fi
