#!/bin/sh
# Update the dev draft for this commit. A superseded dev head is left untouched.
# Drafts are omitted by the get-release-by-tag endpoint, so this lists releases.
set -eu
repo="${GITHUB_REPOSITORY:?}"
commit="${MAKO_DRAFT_SHA:-${GITHUB_SHA:?}}"
current=$(gh api "repos/$repo/git/ref/heads/dev" --jq .object.sha)
if [ "$current" != "$commit" ]; then
    echo "Skipping a superseded development build"
    exit 0
fi
test -s dist/Mako-x86_64.AppImage
test ! -e dist/Mako-x86_64.AppImage.zsync
found=$(gh api --paginate "repos/$repo/releases?per_page=100" --jq '.[] | select(.tag_name=="dev") | "\(.id) \(.draft)"')
id=$(printf '%s\n' "$found" | awk 'NR==1 { print $1 }')
draft=$(printf '%s\n' "$found" | awk 'NR==1 { print $2 }')
if [ -n "$id" ] && [ "$draft" != "true" ]; then
    echo "The dev release is published; refusing to change it" >&2
    exit 1
fi
payload=$(printf '%s' "{\"tag_name\":\"dev\",\"target_commitish\":\"$commit\",\"name\":\"mako dev\",\"draft\":true,\"prerelease\":false,\"body\":\"Development build without automatic updates.\"}")
if [ -n "$id" ]; then
    printf '%s' "$payload" | gh api -X PATCH "repos/$repo/releases/$id" --input - >/dev/null
else
    id=$(printf '%s' "$payload" | gh api -X POST "repos/$repo/releases" --input - --jq .id)
fi
set -- Mako-x86_64.AppImage
if [ "${MAKO_DRAFT_FLATPAK:-false}" = true ]; then
    test -s dist/Mako-x86_64.flatpak
    set -- "$@" Mako-x86_64.flatpak
fi
asset_names=$(printf '%s\n' "$@" | jq -Rsc 'split("\n")[:-1]')
# GitHub treats asset names that differ only by case as duplicates.
extra=$(gh api "repos/$repo/releases/$id/assets" --jq ".[] | select(.name as \$name | $asset_names | index(\$name) | not) | .id")
for asset in $extra; do
    gh api -X DELETE "repos/$repo/releases/assets/$asset"
done
(cd dist && gh release upload dev "$@" --repo "$repo" --clobber)
test "$(gh api "repos/$repo/releases/$id" --jq 'select(.draft and (.prerelease | not)) | .target_commitish')" = "$commit"
for name in "$@"; do
    expected=$(sha256sum "dist/$name" | cut -d ' ' -f1)
    actual=$(gh api "repos/$repo/releases/$id/assets" --jq ".[] | select(.name == \"$name\" and .state == \"uploaded\") | .digest")
    test "$actual" = "sha256:$expected"
done
gh api "repos/$repo/releases/$id" --jq .html_url
