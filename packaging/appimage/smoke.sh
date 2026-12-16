#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail
mode="${1:?platform}"
shift
scratch="$(mktemp -d)"

cleanup() {
    local pid
    for pid in "${app:-}" "${compositor:-}"; do
        [[ -n "$pid" ]] || continue
        kill -TERM -- "-$pid" 2>/dev/null || true
        for _ in {1..20}; do
            kill -0 -- "-$pid" 2>/dev/null || break
            sleep .05
        done
        kill -KILL -- "-$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
    done
    rm -rf -- "$scratch"
}
trap cleanup EXIT
export XDG_RUNTIME_DIR="$scratch/runtime"
if [[ ${1##*/} != flatpak ]]; then
    export XDG_CONFIG_HOME="$scratch/config" XDG_DATA_HOME="$scratch/data" XDG_STATE_HOME="$scratch/state"
    mkdir -m 700 "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME"
fi
export APPIMAGE_EXTRACT_AND_RUN=1 LIBGL_ALWAYS_SOFTWARE=1
mkdir -m 700 "$XDG_RUNTIME_DIR"

activate_tray() {
    local watcher="$MAKO_SMOKE_TRAY" registrations="$1" service
    for _ in {1..80}; do
        if [[ $(wc -l < "$watcher") -gt "$registrations" ]]; then
            service=$(tail -n 1 "$watcher")
            gdbus call --session --dest "$service" --object-path /StatusNotifierItem \
                --method org.kde.StatusNotifierItem.Activate 800 500 >/dev/null
            return
        fi
        sleep .1
    done
    echo 'MAKO-CI-0063: The Flatpak tray did not register before activation' >&2
    return 1
}

verify_x11_ui() {
    local settings="$1" geometry pixel
    xdotool windowsize "$settings" 420 300
    for _ in {1..40}; do
        geometry=$(xwininfo -id "$settings")
        if grep -Fq 'Width: 420' <<< "$geometry" && grep -Fq 'Height: 300' <<< "$geometry"; then
            break
        fi
        sleep .1
    done
    grep -Fq 'Width: 420' <<< "$geometry" && grep -Fq 'Height: 300' <<< "$geometry" || return 1
    for _ in {1..40}; do
        pixel=$(/usr/bin/python3 - "$settings" <<'PY'
import sys
from Xlib import X, display, error

connection = display.Display()
window = connection.create_resource_object("window", int(sys.argv[1], 16))
try:
    if window.get_attributes().map_state != X.IsViewable:
        sys.exit(0)
    sample = window.get_image(4, 70, 1, 1, X.ZPixmap, 0xffffffff).data
except error.BadMatch:
    sys.exit(0)
order = "little" if connection.display.info.image_byte_order == X.LSBFirst else "big"
print(f"{int.from_bytes(sample, order) & 0xffffff:06x}")
PY
        )
        if [[ "$pixel" == 0c1722 ]]; then
            echo 'Verified resizable settings and host KDE colors in X11'
            return 0
        fi
        sleep .1
    done
    echo "MAKO-CI-0065: Settings used unexpected KDE background pixel $pixel" >&2
    cat "$scratch/app.log" >&2
    return 1
}

registrations=0
if [[ -n ${MAKO_SMOKE_TRAY:-} ]]; then
    registrations=$(wc -l < "$MAKO_SMOKE_TRAY")
fi

case "$mode" in
    x11)
        unset WAYLAND_DISPLAY
        export XDG_SESSION_TYPE=x11
        setsid "$@" > "$scratch/app.log" 2>&1 &
        app=$!
        for _ in {1..100}; do
            kill -0 "$app" 2>/dev/null || break
            xwininfo -root -tree > "$scratch/windows"
            if [[ -n ${MAKO_SMOKE_TRAY:-} ]]; then
                settings=$(awk '/"mako":/ {
                    for (i = 1; i <= NF; i++) {
                        if ($i ~ /^[0-9]+x[0-9]+[+-]/) {
                            split($i, size, /x|[+-]/)
                            if (size[1] >= 360 && size[2] >= 260) { print $1; exit }
                        }
                    }
                }' "$scratch/windows")
                if [[ -n "$settings" ]]; then
                    verify_x11_ui "$settings"
                    activate_tray "$registrations"
                    for _ in {1..40}; do
                        xwininfo -root -tree > "$scratch/windows"
                        if grep -Eq '"mako-popup".*[0-9]+x[0-9]+' "$scratch/windows"; then
                            echo 'Verified native X11 settings and tray panel'
                            exit 0
                        fi
                        sleep .1
                    done
                    break
                fi
            elif awk '/"mako".*[0-9]+x[0-9]+/ { found = 1 } END { exit !found }' "$scratch/windows"; then
                echo 'Verified native X11 mako window'
                exit 0
            fi
            sleep .25
        done
        cat "$scratch/windows" 2>/dev/null || true
        ;;
    wayland)
        unset DISPLAY WAYLAND_DISPLAY
        export XDG_SESSION_TYPE=wayland
        if [[ ${MAKO_SMOKE_COMPOSITOR:-sway} == kwin ]]; then
            setsid kwin_wayland --virtual --width 960 --height 540 --socket wayland-mako \
                > "$scratch/wayland.log" 2>&1 &
        else
            export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
            cat > "$scratch/sway.conf" <<'CONF'
xwayland disable
output HEADLESS-1 mode 960x540
output HEADLESS-1 bg #333345 solid_color
CONF
            setsid sway -c "$scratch/sway.conf" > "$scratch/wayland.log" 2>&1 &
        fi
        compositor=$!
        for _ in {1..80}; do
            for socket in "$XDG_RUNTIME_DIR"/wayland-*; do
                if [[ -S "$socket" ]]; then
                    export WAYLAND_DISPLAY="${socket##*/}"
                    break 2
                fi
            done
            kill -0 "$compositor" 2>/dev/null || break
            sleep .25
        done
        if [[ -n "${WAYLAND_DISPLAY:-}" ]]; then
            WAYLAND_DEBUG=client setsid "$@" > "$scratch/app.log" 2>&1 &
            app=$!
            for _ in {1..100}; do
                kill -0 "$app" 2>/dev/null || break
                if grep -Eq 'get_layer_surface\(.*"mako"' "$scratch/app.log" &&
                    grep -Eq 'xdg_toplevel[@#].*set_title\("mako"\)' "$scratch/app.log" &&
                    grep -Eq 'wl_surface[@#].*attach\(wl_buffer[@#]' "$scratch/app.log"; then
                    if [[ -n ${MAKO_SMOKE_TRAY:-} ]]; then
                        activate_tray "$registrations"
                        for _ in {1..40}; do
                            if grep -Eq 'xdg_toplevel[@#].*set_title\("mako-popup"\)' "$scratch/app.log"; then
                                echo 'Verified native Wayland settings and tray panel'
                                exit 0
                            fi
                            sleep .1
                        done
                        break
                    fi
                    # The scene can attach a buffer before the settings renderer fails.
                    sleep 1
                    kill -0 "$app" 2>/dev/null || break
                    echo 'Verified native Wayland layer and settings without a tray'
                    exit 0
                fi
                sleep .25
            done
        fi
        tail -n 40 "$scratch/wayland.log"
        ;;
    *) exit 2 ;;
esac
grep -Ei 'MAKO-|panic|error|failed|libwayland' "$scratch/app.log" | tail -n 40 || true
tail -n 80 "$scratch/app.log" 2>/dev/null || true
echo "MAKO-CI-0002: mako did not map a native $mode window" >&2
exit 1
