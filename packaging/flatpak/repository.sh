#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

app_id=io.github.yrmuq.mako
app_ref=app/$app_id/x86_64/stable
remote_name=mako
runtime_repo=https://dl.flathub.org/repo/flathub.flatpakrepo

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
        --gpg-sign="$signer" --subject="mako $version" "$repository" "$app_ref"
    flatpak build-update-repo --gpg-sign="$signer" "$repository"
}
