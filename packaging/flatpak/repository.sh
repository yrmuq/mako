#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

app_id=io.github.yrmuq.mako
app_ref=app/$app_id/x86_64/stable
remote_name=mako
runtime_repo=https://dl.flathub.org/repo/flathub.flatpakrepo

export_bundle() {
    local repository=$1 filename=$2 url=$3 key=$4
    flatpak build-bundle --arch=x86_64 --repo-url="$url" --runtime-repo="$runtime_repo" \
        --gpg-keys="$key" "$repository" "$filename" "$app_id" stable
}

write_ref() {
    local url=$1 key=$2
    cat <<EOF
[Flatpak Ref]
Name=$app_id
Branch=stable
Title=mako
Url=$url
SuggestRemoteName=$remote_name
RuntimeRepo=$runtime_repo
IsRuntime=false
GPGKey=$(base64 -w0 "$key")
EOF
}

commit_flatpak() {
    local signer=$1 source=$2 repository=$3 version=$4
    flatpak build-commit-from --force --src-repo="$source" --no-update-summary \
        --gpg-sign="$signer" --gpg-homedir="$GNUPGHOME" --subject="mako $version" "$repository" "$app_ref"
    flatpak build-update-repo --gpg-sign="$signer" --gpg-homedir="$GNUPGHOME" "$repository"
}

restore_flatpak() {
    local repository=$1 public_key=$2 url=$3
    ostree --repo="$repository" remote add --set=gpg-verify-summary=true \
        --gpg-import="$public_key" previous "$url" || return
    ostree --repo="$repository" pull --mirror --depth=1 previous "$app_ref" || return
    ostree --repo="$repository" rev-parse "$app_ref" >/dev/null || return
    ostree --repo="$repository" remote delete previous
}
