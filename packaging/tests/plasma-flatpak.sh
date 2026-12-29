#!/bin/sh
set -eu

app=${1:-io.github.yrmuq.mako}
slug=mako
panel=mako-chibis
if [ "$app" = io.github.yrmuq.mako.Devel ]; then
    slug=mako-dev
    panel=mako-chibis-dev
fi
probe=$(mktemp -d "$HOME/.mako-plasma-test.XXXXXX")
kwin_pid=
shell_pid=
app_pid=
animated_pid=
trace_pid=
cleanup() {
    if [ "$?" -ne 0 ]; then
        grep -E 'MAKO-|mako-chibis|set_size|wl_region.*304, |panicked|error' "$probe/animated.log" 2>/dev/null | tail -25 || true
    fi
    for pid in "$animated_pid" "$trace_pid" "$app_pid" "$shell_pid" "$kwin_pid"; do
        if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; fi
    done
    grep -E "MAKO-|get_layer_surface|set_anchor|set_margin|get_toplevel|panicked|error" "$probe/app.log" 2>/dev/null | tail -25 || true
    grep -E 'mako|QML' "$probe/kwin.log" 2>/dev/null | tail -40 || true
    rm -rf "$probe"
}
trap cleanup EXIT
unset DISPLAY WAYLAND_SOCKET
export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=KDE KDE_FULL_SESSION=true
export XDG_RUNTIME_DIR="$probe/run" XDG_CONFIG_HOME="$probe/config"
export WAYLAND_DISPLAY=wayland-mako-plasma LIBGL_ALWAYS_SOFTWARE=1 QT_QUICK_BACKEND=software
export QT_QPA_PLATFORM=wayland
mkdir -m 700 "$XDG_RUNTIME_DIR" "$XDG_CONFIG_HOME"
printf '[Icons]\nTheme=Papirus\n' > "$XDG_CONFIG_HOME/kdeglobals"

wait_for() {
    label=$1
    shift
    for _ in $(seq 1 80); do
        if "$@"; then return 0; fi
        sleep 0.25
    done
    printf 'Timed out waiting for %s\n' "$label" >&2
    tail -30 "$probe/kwin.log" "$probe/plasma.log" 2>/dev/null || true
    tail -25 "$probe/animated.log" 2>/dev/null || true
    return 1
}

kwin_wayland --virtual --width 1280 --height 800 --no-lockscreen --socket "$WAYLAND_DISPLAY" \
    > "$probe/kwin.log" 2>&1 &
kwin_pid=$!
wait_for 'KWin Wayland' test -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY"
dbus-update-activation-environment XDG_RUNTIME_DIR XDG_CONFIG_HOME XDG_SESSION_TYPE XDG_CURRENT_DESKTOP QT_QPA_PLATFORM WAYLAND_DISPLAY
kbuildsycoca6 --noincremental > "$probe/kbuildsycoca.log" 2>&1
plasmashell --no-respawn > "$probe/plasma.log" 2>&1 &
shell_pid=$!

dbus() { gdbus call --session "$@"; }
watcher_items() {
    dbus --dest org.kde.StatusNotifierWatcher --object-path /StatusNotifierWatcher \
        --method org.freedesktop.DBus.Properties.Get org.kde.StatusNotifierWatcher RegisteredStatusNotifierItems
}
wait_for 'Plasma system tray' sh -c 'gdbus call --session --dest org.kde.StatusNotifierWatcher --object-path /StatusNotifierWatcher --method org.freedesktop.DBus.Properties.Get org.kde.StatusNotifierWatcher RegisteredStatusNotifierItems >/dev/null 2>&1'

flatpak run --command=sh "$app" -c '
    printf "Flatpak host config: %s\n" "${HOST_XDG_CONFIG_HOME:-$HOME/.config}"
    grep -H "^Theme=" "${HOST_XDG_CONFIG_HOME:-$HOME/.config}/kdeglobals" /run/host/share/icons/Papirus/index.theme || true
    test -r /run/host/share/icons/Papirus/index.theme
'
flatpak run --nosocket=x11 --nosocket=fallback-x11 --env=WAYLAND_DEBUG=client --env=PROFILE_SLUG="$slug" --env=MAKO_KWIN_PROBE=1 --command=sh "$app" -ec '
    XDG_CONFIG_HOME=$(mktemp -d)
    export XDG_CONFIG_HOME
    export XDG_STATE_HOME="$XDG_CONFIG_HOME" XDG_DATA_HOME="$XDG_CONFIG_HOME"
    mkdir "$XDG_CONFIG_HOME/$PROFILE_SLUG"
    printf "tray_animations = false\nautostart = false\n" > "$XDG_CONFIG_HOME/$PROFILE_SLUG/config.toml"
    exec mako --background
' > "$probe/app.log" 2>&1 &
app_pid=$!

find_item() {
    for item in $(watcher_items 2>/dev/null | grep -oE ':[0-9.]+/[A-Za-z0-9_/]+' || true); do
        service=${item%%/*}
        object=/${item#*/}
        if dbus --dest "$service" --object-path "$object" \
            --method org.freedesktop.DBus.Properties.Get org.kde.StatusNotifierItem Id 2>/dev/null | grep -q "'$slug'"; then
            return 0
        fi
    done
    return 1
}
wait_for 'Mako tray registration' find_item
check_tracking() {
    if [ "$slug" = mako-dev ]; then
        wait_for 'KWin output report' grep -Fq 'Mako KWin output ready' "$1"
    elif grep -Fq 'MAKO-UI-0003' "$1"; then
        echo "KWin did not deliver the initial output geometry to Mako" >&2
        return 1
    fi
}
check_tracking "$probe/app.log"
wait_for 'Mako process' pgrep -x mako
sudo timeout 18s strace -f -e trace=openat -s 256 -o "$probe/icons.log" -p "$(pgrep -n -x mako)" &
trace_pid=$!
wait_for 'file access tracer' test -f "$probe/icons.log"
activate() {
    dbus --dest "$service" --object-path "$object" --method org.kde.StatusNotifierItem.Activate 1150 775
}
rendered() {
    grep -Eq 'zwlr_layer_surface_v1.*\.set_size\([0-9]+, [1-9][0-9]{2,}\)' "$probe/$1" &&
        grep -Eq 'wl_surface[^.]*\.attach\(wl_buffer' "$probe/$1"
}
activate
wait_for 'layer-shell popup' grep -Eq "zwlr_layer_shell_v1.*get_layer_surface.*\"$panel\"" "$probe/app.log"
wait_for 'desktop pet surface' grep -Eq "get_layer_surface.*\"$slug\"" "$probe/app.log"
wait_for 'non-animated panel' rendered app.log
grep -Eq 'zwlr_layer_surface_v1.*\.set_margin\([0-9]+, [0-9]+, 0, ' "$probe/app.log"
sleep 0.5
activate
wait_for 'tray panel close' grep -Eq 'zwlr_layer_surface_v1.*\.destroy\(' "$probe/app.log"
sleep 0.5
offset=$(wc -l < "$probe/app.log")
reopened() {
    tail -n "+$((offset + 1))" "$probe/app.log" > "$probe/reopened.log"
    grep -Eq "get_layer_surface.*\"$panel\"" "$probe/reopened.log" && rendered reopened.log
}
activate
wait_for 'tray panel reopen' reopened
kill -0 "$app_pid"
test "$(grep -c "get_layer_surface.*\"$panel\"" "$probe/app.log")" -eq 2
if grep -Eq 'xdg_surface.*\.get_toplevel\(' "$probe/app.log"; then
    echo "Tray activation created a regular window" >&2
    exit 1
fi
grep -Eq 'wl_region.*\.add\(0, 0, 304, 144\)' "$probe/app.log"
if grep -Eq 'wl_region.*\.add\(0, 143, 304, 1\)' "$probe/app.log"; then
    echo "Tray panel used a slide transition with animations disabled" >&2
    exit 1
fi

# Verify the default animation alongside the live scene in a fresh sandbox.
flatpak run --nosocket=x11 --nosocket=fallback-x11 --env=WAYLAND_DEBUG=client --env=PROFILE_SLUG="$slug" --env=MAKO_KWIN_PROBE=1 --command=sh "$app" -ec '
    XDG_CONFIG_HOME=$(mktemp -d)
    export XDG_CONFIG_HOME
    export XDG_STATE_HOME="$XDG_CONFIG_HOME" XDG_DATA_HOME="$XDG_CONFIG_HOME"
    mkdir "$XDG_CONFIG_HOME/$PROFILE_SLUG"
    echo "autostart = false" > "$XDG_CONFIG_HOME/$PROFILE_SLUG/config.toml"
    exec mako --window
' > "$probe/animated.log" 2>&1 &
animated_pid=$!
wait_for 'animated tray panel' rendered animated.log
wait_for 'first animated frame' grep -Eq 'wl_region.*\.add\(0, 143, 304, 1\)' "$probe/animated.log"
wait_for 'full tray height' grep -Eq 'wl_region.*\.add\(0, 0, 304, 144\)' "$probe/animated.log"
check_tracking "$probe/animated.log"
grep -Eq 'zwlr_layer_surface_v1.*\.set_size\(304, 144\)' "$probe/animated.log"
if [ "$(grep -Ec 'zwlr_layer_surface_v1.*\.set_size\(304, 144\)' "$probe/animated.log")" -ne 1 ]; then
    echo "Tray animation resized the layer surface" >&2
    exit 1
fi
wait_for 'ARGB tray buffer' grep -Eq 'wl_shm_pool.*\.create_buffer\(.*,[[:space:]]*0\)' "$probe/animated.log"
grep 'set_multiplier' "$probe/animated.log" | tail -3 || true
kill -0 "$animated_pid"
printf '%s\n' 'Plasma verified instant and animated tray opening with zero bottom margin'
grep 'Papirus' "$probe/icons.log" | tail -12 || true
printf '%s\n' 'Plasma rendered and reopened the tray panel without a taskbar window'
