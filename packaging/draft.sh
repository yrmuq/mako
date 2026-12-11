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
test -f dist/mako-x86_64.AppImage
test -f dist/mako-x86_64.AppImage.sha256
test ! -e dist/mako-x86_64.AppImage.zsync
(cd dist && sha256sum -c mako-x86_64.AppImage.sha256)
found=$(gh api --paginate "repos/$repo/releases?per_page=100" --jq '.[] | select(.tag_name=="dev") | "\(.id) \(.draft)"')
id=$(printf '%s\n' "$found" | awk 'NR==1 { print $1 }')
draft=$(printf '%s\n' "$found" | awk 'NR==1 { print $2 }')
if [ -n "$id" ] && [ "$draft" != "true" ]; then
    echo "The dev release is published; refusing to change it" >&2
    exit 1
fi
payload=$(printf '%s' "{\"tag_name\":\"dev\",\"target_commitish\":\"$commit\",\"name\":\"mako dev\",\"draft\":true,\"prerelease\":true,\"body\":\"Development build. This is not a stable release and it does not update itself.\"}")
if [ -n "$id" ]; then
    printf '%s' "$payload" | gh api -X PATCH "repos/$repo/releases/$id" --input - >/dev/null
else
    id=$(printf '%s' "$payload" | gh api -X POST "repos/$repo/releases" --input - --jq .id)
fi
set -- mako-x86_64.AppImage mako-x86_64.AppImage.sha256
if [ "${MAKO_DRAFT_FLATPAK:-false}" = true ]; then
    test -s dist/io.github.yrmuq.mako-x86_64.flatpak
    set -- "$@" io.github.yrmuq.mako-x86_64.flatpak
fi
asset_names=$(printf '%s\n' "$@" | jq -Rsc 'split("\n")[:-1]')
(cd dist && gh release upload dev "$@" --repo "$repo" --clobber)
extra=$(gh api "repos/$repo/releases/$id/assets" --jq ".[] | select(.name as \$name | $asset_names | index(\$name) | not) | .id")
for asset in $extra; do
    gh api -X DELETE "repos/$repo/releases/assets/$asset"
done
test "$(gh api "repos/$repo/releases/$id" --jq .target_commitish)" = "$commit"
for name in "$@"; do
    expected=$(sha256sum "dist/$name" | cut -d ' ' -f1)
    actual=$(gh api "repos/$repo/releases/$id/assets" --jq ".[] | select(.name == \"$name\" and .state == \"uploaded\") | .digest")
    test "$actual" = "sha256:$expected"
done
gh api "repos/$repo/releases/$id" --jq .html_url
