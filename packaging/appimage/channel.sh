# SPDX-License-Identifier: GPL-3.0-only
channel="${MAKO_CHANNEL:-stable}"
case "$channel" in
    draft) update_info= ;;
    stable) update_info="gh-releases-zsync|yrmuq|mako|latest|mako-$ARCH.AppImage.zsync" ;;
    *) echo "MAKO-CI-0003: Unknown channel: $channel" >&2; exit 1 ;;
esac
