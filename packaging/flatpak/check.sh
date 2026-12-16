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
# Never replace a developer's existing installation or personal data.
if flatpak info --user "$app_id" >/dev/null 2>&1 || [[ -e "$HOME/.var/app/$app_id" ]]; then
    echo "MAKO-CI-0068: Flatpak upgrade checks found an existing installation or profile" >&2
    exit 1
fi
previous="$work/Mako-x86_64.flatpak"
metadata=${2:-"$work/latest.json"}
if [[ -z ${2:-} ]]; then
    curl --fail --location --retry 3 https://api.github.com/repos/yrmuq/mako/releases/latest -o "$metadata"
fi
url=$(jq -er '.assets[] | select(.name=="Mako-x86_64.flatpak") | .browser_download_url' "$metadata")
digest=$(jq -er '.assets[] | select(.name=="Mako-x86_64.flatpak") | .digest' "$metadata")
[[ $url == https://github.com/yrmuq/mako/releases/download/v*/Mako-x86_64.flatpak ]]
curl --fail --location --retry 3 "$url" -o "$previous"
[[ $digest == "sha256:$(sha256sum "$previous" | cut -d " " -f1)" ]] || {
    echo 'MAKO-CI-0069: Previous stable Flatpak digest mismatch' >&2
    exit 1
}
ostree --repo="$work/stable" init --mode=archive
flatpak build-import-bundle "$work/stable" "$previous"
commit_flatpak "$signer" "$work/stable" "$repository" previous

python3 -u -m http.server 0 --bind 127.0.0.1 --directory "$work" > "$work/http.log" 2>&1 &
server=$!
for _ in {1..50}; do
    port=$(awk '/^Serving HTTP/ { print $6 }' "$work/http.log")
    if [[ $port =~ ^[0-9]+$ ]]; then break; fi
    sleep .1
done
url="http://127.0.0.1:$port/repo/"
write_ref "$url" "$work/key.gpg" > "$work/Mako.flatpakref"
if ! flatpak install --user --noninteractive --assumeyes --from "$work/Mako.flatpakref" ||
    [[ $(flatpak info --user --show-origin "$app_id") != "$remote_name" ]]; then
    echo 'MAKO-CI-0060: The signed installer did not install from the expected Flatpak remote' >&2
    exit 1
fi
installed=$(flatpak info --user --show-commit "$app_id")
dbus-run-session -- flatpak run --command=sh "$app_id" -ec '
    XDG_STATE_HOME=${XDG_STATE_HOME:-$HOME/.local/state}
    mkdir -p "$XDG_CONFIG_HOME/mako" "$XDG_STATE_HOME/mako"
    echo "{\"version\":1,\"chibis\":[\"bear-girl\"],\"winter\":{\"year\":null,\"piles\":[]},\"star\":0.41}" > "$XDG_STATE_HOME/mako/scene.json"
    printf "width = 90\n" > "$XDG_CONFIG_HOME/mako/config.toml"
'

launch_installed() {
    dbus-run-session -- xvfb-run -a bash packaging/appimage/smoke.sh x11 flatpak run "$app_id" --settings
}
launch_installed

ostree --repo="$work/next" init --mode=archive
restore_flatpak "$work/next" "$work/key.gpg" "$url"
test "$(ostree --repo="$work/next" rev-parse "$app_ref")" = "$installed"
commit_flatpak "$signer" "$source" "$work/next" current
mv "$repository" "$work/prior"
mv "$work/next" "$repository"
if ! flatpak update --user --noninteractive --assumeyes "$app_id" ||
    [[ $(flatpak info --user --show-commit "$app_id") == "$installed" ]] ||
    [[ $(flatpak info --user --show-origin "$app_id") != "$remote_name" ]]; then
    echo 'MAKO-CI-0061: The existing Flatpak installation did not advance on the same remote' >&2
    exit 1
fi
launch_installed
if ! dbus-run-session -- flatpak run --command=sh "$app_id" -ec '
    XDG_STATE_HOME=${XDG_STATE_HOME:-$HOME/.local/state}
    grep -Eq "\"star\"[[:space:]]*:[[:space:]]*0[.]41" "$XDG_STATE_HOME/mako/scene.json"
    grep -Fx "width = 90" "$XDG_CONFIG_HOME/mako/config.toml"
'; then
    echo 'MAKO-CI-0062: The Flatpak update did not preserve the installed settings' >&2
    exit 1
fi
echo 'Verified signed Flatpak installation, update and settings preservation'

export_bundle "$repository" "$work/Mako-x86_64.flatpak" "$url" "$work/key.gpg"
expected_commit=$(ostree --repo="$repository" rev-parse "$app_ref")
flatpak uninstall --user --noninteractive --assumeyes "$app_id"
if ! flatpak install --user --noninteractive --assumeyes "$work/Mako-x86_64.flatpak" ||
    [[ $(flatpak info --user --show-commit "$app_id") != "$expected_commit" ]]; then
    echo 'MAKO-CI-0064: The standalone Flatpak did not install the expected signed commit' >&2
    exit 1
fi

mkdir "$work/host-config"
cat > "$work/host-config/kdeglobals" <<'KDE'
[General]
font=DejaVu Sans,15,-1,5,50,0
[Colors:Window]
BackgroundNormal=12,23,34
ForegroundNormal=250,250,250
KDE
XDG_CONFIG_HOME="$work/host-config" dbus-run-session -- bash -ec '
    export MAKO_SMOKE_TRAY="$1/registrations"
    touch "$MAKO_SMOKE_TRAY"
    /usr/bin/python3 packaging/flatpak/test-watcher.py "$1/registrations" "$1/watcher-ready" &
    trap "kill $! 2>/dev/null || true" EXIT
    for _ in {1..50}; do
        if [[ -f $1/watcher-ready ]]; then break; fi
        sleep .1
    done
    xvfb-run -a -s "-screen 0 960x540x24 +extension COMPOSITE -nolisten tcp" \
        bash packaging/appimage/smoke.sh x11 flatpak run "$2" --settings
    MAKO_SMOKE_COMPOSITOR=kwin bash packaging/appimage/smoke.sh wayland flatpak run --env=WAYLAND_DEBUG=client "$2" --settings
    if [[ ! -s $1/registrations ]] || [[ $(wc -l < "$1/registrations") -lt 2 ]]; then
        echo "MAKO-CI-0063: The Flatpak tray did not register in both native sessions" >&2
        exit 1
    fi
' -- "$work" "$app_id"
