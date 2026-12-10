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
status=$(curl --silent --show-error --retry 3 --max-time 30 --output /dev/null \
    --write-out '%{http_code}' "${url}summary")
case "$status" in
    200)
        ostree --repo="$repository" remote add --set=gpg-verify-summary=true \
            --gpg-import="$work/key.gpg" previous "$url"
        ostree --repo="$repository" pull --mirror --depth=1 previous "$app_ref"
        ostree --repo="$repository" rev-parse "$app_ref" >/dev/null
        ostree --repo="$repository" remote delete previous
        ;;
    404)
        prior=$(gh api --paginate "repos/$GITHUB_REPOSITORY/releases?per_page=100" \
            --jq '.[] | select(.draft == false and .prerelease == false) | .assets[] | select(.name == "io.github.yrmuq.mako.flatpakref") | .name')
        if [[ -n "$prior" ]]; then
            echo 'MAKO-CI-0057: Previously published Flatpak repository is missing' >&2
            exit 1
        fi
        ;;
    *) echo "MAKO-CI-0057: Flatpak repository returned HTTP $status" >&2; exit 1 ;;
esac

tar -C "$work/export" -xf dist/mako-flatpak-repository.tar
commit_flatpak "$signer" "$work/export/repo" "$repository" "$version"
ostree --repo="$repository" fsck
commit=$(ostree --repo="$repository" rev-parse "$app_ref")
write_ref "$url" "$work/key.gpg" > "dist/$app_id.flatpakref"
cp "dist/$app_id.flatpakref" "$site/"
printf '%s\n' "$commit" > "$site/flatpak-commit"
echo "commit=$commit" >> "$GITHUB_OUTPUT"
