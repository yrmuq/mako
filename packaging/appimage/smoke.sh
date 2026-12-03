#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail
image="$(realpath "${1:?AppImage}")"
mode="${2:?platform}"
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
export XDG_RUNTIME_DIR="$scratch/runtime" XDG_CONFIG_HOME="$scratch/config" XDG_DATA_HOME="$scratch/data"
export XDG_STATE_HOME="$scratch/state"
export APPIMAGE_EXTRACT_AND_RUN=1 LIBGL_ALWAYS_SOFTWARE=1
mkdir -m 700 "$XDG_RUNTIME_DIR" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME"

case "$mode" in
    x11)
        unset WAYLAND_DISPLAY
        export XDG_SESSION_TYPE=x11
        setsid "$image" > "$scratch/app.log" 2>&1 &
        app=$!
        for _ in {1..100}; do
            kill -0 "$app" 2>/dev/null || break
            if xwininfo -root -tree > "$scratch/windows" &&
                awk '/"mako".*[0-9]+x[0-9]+/ { found = 1 } END { exit !found }' "$scratch/windows"; then
                echo 'Verified native X11 mako window'
                exit 0
            fi
            sleep .25
        done
        cat "$scratch/windows" 2>/dev/null || true
        ;;
    wayland)
        unset DISPLAY WAYLAND_DISPLAY
        export XDG_SESSION_TYPE=wayland WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
        if [[ "${MAKO_CHANNEL:-draft}" == draft ]]; then
            mkdir "$XDG_STATE_HOME/mako"
            cat > "$XDG_STATE_HOME/mako/scene.json" <<'SCENE'
{"version":1,"chibis":["bear-girl","builtin.lion-girl","builtin.kazuki-yasaka"],"winter":{"year":null,"piles":[],"snowman":null}}
SCENE
        fi
        cat > "$scratch/sway.conf" <<'CONF'
xwayland disable
output HEADLESS-1 mode 960x540
output HEADLESS-1 bg #333345 solid_color
CONF
        setsid sway -c "$scratch/sway.conf" > "$scratch/sway.log" 2>&1 &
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
            WAYLAND_DEBUG=client setsid "$image" > "$scratch/app.log" 2>&1 &
            app=$!
            for _ in {1..100}; do
                kill -0 "$app" 2>/dev/null || break
                if grep -Eq 'get_layer_surface\(.*"mako"' "$scratch/app.log" &&
                    grep -Eq 'wl_surface[@#].*attach\(wl_buffer[@#]' "$scratch/app.log"; then
                    echo 'Verified native Wayland mako layer surface'
                    if [[ "${MAKO_CHANNEL:-draft}" == draft ]]; then
                        sleep 1
                        grim -o HEADLESS-1 "$scratch/screenshot.png"
                        cwebp -quiet -q 87 "$scratch/screenshot.png" -o dist/screenshot.webp
                    fi
                    exit 0
                fi
                sleep .25
            done
        fi
        tail -n 40 "$scratch/sway.log"
        ;;
    *) exit 2 ;;
esac
tail -n 80 "$scratch/app.log" 2>/dev/null || true
echo "MAKO-CI-0002: The AppImage did not map a native $mode window" >&2
exit 1
