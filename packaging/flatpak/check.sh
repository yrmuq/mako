#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail
. packaging/flatpak/repository.sh

source=$(realpath "${1:?Exported Flatpak repository}")
work=$(mktemp -d)
trap 'kill "${server:-}" 2>/dev/null || true; gpgconf --kill gpg-agent; rm -rf "$work"' EXIT
export GNUPGHOME="$work/gnupg"
mkdir -m 700 "$GNUPGHOME"
gpg --batch --passphrase '' --quick-generate-key 'mako CI <test@example.invalid>' rsa3072 sign 0
signer=$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1=="fpr" { print $10; exit }')
gpg --batch --export "$signer" > "$work/key.gpg"
repository="$work/repo"
ostree --repo="$repository" init --mode=archive
commit_flatpak "$signer" "$source" "$repository" previous

python3 -u -m http.server 0 --bind 127.0.0.1 --directory "$work" > "$work/http.log" 2>&1 &
server=$!
for _ in {1..50}; do
    port=$(awk '/^Serving HTTP/ { print $6 }' "$work/http.log")
    if [[ $port =~ ^[0-9]+$ ]]; then break; fi
    sleep .1
done
write_ref "http://127.0.0.1:$port/repo/" "$work/key.gpg" > "$work/$app_id.flatpakref"
flatpak install --user --noninteractive --assumeyes --from "$work/$app_id.flatpakref"
installed=$(flatpak info --user --show-commit "$app_id")
test "$(flatpak info --user --show-origin "$app_id")" = "$remote_name"
dbus-run-session -- flatpak run --command=sh "$app_id" -ec '
    mkdir -p "$XDG_CONFIG_HOME/mako"
    printf "width = 90\n" > "$XDG_CONFIG_HOME/mako/config.toml"
'

commit_flatpak "$signer" "$source" "$repository" current
flatpak update --user --noninteractive --assumeyes "$app_id"
test "$(flatpak info --user --show-commit "$app_id")" != "$installed"
test "$(flatpak info --user --show-origin "$app_id")" = "$remote_name"
dbus-run-session -- flatpak run --command=sh "$app_id" -ec '
    grep -Fx "width = 90" "$XDG_CONFIG_HOME/mako/config.toml"
'
echo 'Verified signed Flatpak installation, update and settings preservation'

dbus-run-session -- xvfb-run -a -s '-screen 0 960x540x24 +extension COMPOSITE -nolisten tcp' \
    bash packaging/appimage/smoke.sh x11 flatpak run "$app_id"
dbus-run-session -- bash packaging/appimage/smoke.sh wayland flatpak run --env=WAYLAND_DEBUG=client "$app_id"
