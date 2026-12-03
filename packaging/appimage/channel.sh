# SPDX-License-Identifier: GPL-3.0-only
channel="${MAKO_CHANNEL:-stable}"
if [ "${MAKO_DEV_DRAFT:-false}" = true ]; then channel=draft; fi
case "$channel" in
    draft) update_info= ;;
    stable) update_info="gh-releases-zsync|yrmuq/mako|latest|mako-$ARCH.AppImage.zsync" ;;
    prerelease) update_info="zsync|https://yrmuq.github.io/mako/mako-$ARCH.AppImage.zsync" ;;
    *) echo "MAKO-CI-0003: Unknown channel: $channel" >&2; exit 1 ;;
esac
