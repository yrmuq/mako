#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
set -eu
tag="${1:?tag}"
channel="${2:?channel}"
repo="${GITHUB_REPOSITORY:?}"
image=mako-x86_64.AppImage
(cd dist && sha256sum -c "$image.sha256")
test -s "dist/$image.zsync"
asset_url="https://github.com/$repo/releases/download/$tag/$image"
python3 packaging/ci/appimage_channel.py verify "dist/$image" "dist/$image.zsync" "$asset_url"
case "$channel" in
    prerelease) flags=--prerelease ;;
    stable) flags=--latest ;;
    *) exit 2 ;;
esac
if found="$(gh release view "$tag" --repo "$repo" --json isDraft,isPrerelease 2>&1)"; then
    state=$(printf '%s' "$found" | jq -r '[.isDraft,.isPrerelease] | @tsv')
    expected=$(printf 'false\t%s' "$(if [ "$channel" = prerelease ]; then echo true; else echo false; fi)")
    test "$state" = "$expected"
else
    case "$found" in *'release not found'*) ;; *) printf '%s\n' "$found" >&2; exit 1 ;; esac
    gh release create "$tag" "dist/$image" "dist/$image.zsync" "dist/$image.sha256" \
        --verify-tag --repo "$repo" "$flags" --title "mako ${tag#v}" --generate-notes
fi
for name in "$image" "$image.zsync" "$image.sha256"; do
    expected=$(sha256sum "dist/$name" | cut -d ' ' -f1)
    actual=$(gh api "repos/$repo/releases/tags/$tag" --jq ".assets[] | select(.name == \"$name\" and .state == \"uploaded\") | .digest")
    test "$actual" = "sha256:$expected"
done
