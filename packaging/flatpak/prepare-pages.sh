#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail
. packaging/flatpak/repository.sh

version=${1:?Release tag}
work=$(mktemp -d)
trap 'gpgconf --kill gpg-agent; rm -rf "$work"' EXIT
export GNUPGHOME="$work/gnupg"
mkdir -m 700 "$GNUPGHOME"
public_key=packaging/flatpak/repository.asc
gpg --batch --import "$public_key"
signer=$(gpg --batch --with-colons --list-keys | awk -F: '$1=="fpr" { print $10; exit }')
if [[ -z ${MAKO_FLATPAK_GPG_KEY:-} ]] ||
    ! printf '%s\n' "$MAKO_FLATPAK_GPG_KEY" | gpg --batch --import ||
    ! gpg --batch --list-secret-keys "$signer" >/dev/null; then
    echo 'MAKO-CI-0056: The Flatpak signing secret does not match the published key' >&2
    exit 1
fi
unset MAKO_FLATPAK_GPG_KEY
gpg --batch --export "$signer" > "$work/key.gpg"

url=https://yrmuq.github.io/mako/flatpak/
site="$RUNNER_TEMP/flatpak-site"
repository="$site/flatpak"
mkdir -p "$site" "$work/export"
ostree --repo="$repository" init --mode=archive
if ! restore_flatpak "$repository" "$work/key.gpg" "$url"; then
    echo 'MAKO-CI-0057: Could not restore the signed Flatpak repository from GitHub Pages' >&2
    exit 1
fi

tar -C "$work/export" -xf dist/mako-flatpak-repository.tar
commit_flatpak "$signer" "$work/export/repo" "$repository" "$version"
ostree --repo="$repository" fsck
commit=$(ostree --repo="$repository" rev-parse "$app_ref")
write_ref "$url" "$work/key.gpg" > dist/Mako.flatpakref
export_bundle "$repository" dist/Mako-x86_64.flatpak "$url" "$work/key.gpg"
cp dist/Mako.flatpakref "$site/"
cp "$public_key" "$site/Mako.asc"
printf '%s\n' "$commit" > "$site/flatpak-commit"
echo "commit=$commit" >> "$GITHUB_OUTPUT"
