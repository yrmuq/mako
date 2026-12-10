#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
set -eu
tag="${1:?tag}"
repo="${GITHUB_REPOSITORY:?}"
image=mako-x86_64.AppImage
installer=io.github.yrmuq.mako.flatpakref
(cd dist && sha256sum -c "$image.sha256")
test -s "dist/$image.zsync"
asset_url="https://github.com/$repo/releases/download/$tag/$image"
python3 packaging/ci/appimage_channel.py "dist/$image" "dist/$image.zsync" "$asset_url"
published=dist
if found="$(gh release view "$tag" --repo "$repo" --json isDraft,isPrerelease 2>&1)"; then
    state=$(printf '%s' "$found" | jq -r '[.isDraft,.isPrerelease] | @tsv')
    test "$state" = "$(printf 'false\tfalse')"
    published="$(mktemp -d)"
    trap 'rm -rf "$published"' EXIT
    gh release download "$tag" --repo "$repo" --dir "$published" \
        --pattern "$image" --pattern "$image.zsync" --pattern "$image.sha256" --pattern "$installer"
    (cd "$published" && sha256sum -c "$image.sha256")
    python3 packaging/ci/appimage_channel.py "$published/$image" "$published/$image.zsync" "$asset_url"
else
    case "$found" in *'release not found'*) ;; *) printf '%s\n' "$found" >&2; exit 1 ;; esac
    test -s "dist/$installer"
    gh release create "$tag" "dist/$image" "dist/$image.zsync" "dist/$image.sha256" "dist/$installer" \
        --verify-tag --repo "$repo" --latest --title "mako ${tag#v}" --generate-notes
fi
for name in "$image" "$image.zsync" "$image.sha256" "$installer"; do
    expected=$(sha256sum "$published/$name" | cut -d ' ' -f1)
    actual=$(gh api "repos/$repo/releases/tags/$tag" --jq ".assets[] | select(.name == \"$name\" and .state == \"uploaded\") | .digest")
    test "$actual" = "sha256:$expected"
done
