#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
set -eu
tag="${1:?tag}"
repo="${GITHUB_REPOSITORY:?}"
image=Mako-x86_64.AppImage
bundle=Mako-x86_64.flatpak
installer=Mako.flatpakref
checksums=SHA256SUMS
asset_url="https://github.com/$repo/releases/download/$tag/$image"

verify_files() {
    directory=$1
    (
        cd "$directory"
        sha256sum "$image" "$image.zsync" "$bundle" "$installer" | cmp - "$checksums"
    )
    test "$(readelf --string-dump=.upd_info "$directory/$image" | sed -n 's/^  \[[^]]*\]  //p')" = \
        "gh-releases-zsync|${repo%/*}|${repo#*/}|latest|$image.zsync"
    python3 packaging/ci/appimage_channel.py "$directory/$image" "$directory/$image.zsync" "$asset_url"
}

published=dist
if found="$(gh release view "$tag" --repo "$repo" --json isDraft,isPrerelease 2>&1)"; then
    state=$(printf '%s' "$found" | jq -r '[.isDraft,.isPrerelease] | @tsv')
    test "$state" = "$(printf 'false\tfalse')"
    published="$(mktemp -d)"
    trap 'rm -rf "$published"' EXIT
    gh release download "$tag" --repo "$repo" --dir "$published" \
        --pattern "$image" --pattern "$image.zsync" --pattern "$bundle" --pattern "$installer" --pattern "$checksums"
    verify_files "$published"
else
    case "$found" in *'release not found'*) ;; *) printf '%s\n' "$found" >&2; exit 1 ;; esac
    chmod +x "dist/$image"
    (cd dist && sha256sum "$image" "$image.zsync" "$bundle" "$installer" > "$checksums")
    verify_files dist
    gh release create "$tag" "dist/$image" "dist/$image.zsync" "dist/$bundle" "dist/$installer" "dist/$checksums" \
        --verify-tag --repo "$repo" --latest --title "mako ${tag#v}" --generate-notes
fi

assets=$(gh api "repos/$repo/releases/tags/$tag" --jq '.assets')
expected_names=$(printf '%s\n' "$image" "$image.zsync" "$bundle" "$installer" "$checksums" | LC_ALL=C sort)
actual_names=$(printf '%s\n' "$assets" | jq -r '.[].name' | LC_ALL=C sort)
test "$actual_names" = "$expected_names"
for name in "$image" "$image.zsync" "$bundle" "$installer" "$checksums"; do
    expected=$(sha256sum "$published/$name" | cut -d ' ' -f1)
    actual=$(printf '%s\n' "$assets" | jq -r --arg name "$name" '.[] | select(.name == $name and .state == "uploaded") | .digest')
    test "$actual" = "sha256:$expected"
done
test "$(gh api "repos/$repo/releases/latest" --jq .tag_name)" = "$tag"
