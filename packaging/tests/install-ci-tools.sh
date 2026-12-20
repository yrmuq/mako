#!/bin/sh
set -eu

sources="${RUNNER_TEMP:?}/mako-ubuntu.sources"
sed -E 's@https?://(azure.archive|archive|security).ubuntu.com/ubuntu/?@https://mirror.math.princeton.edu/pub/ubuntu/@g' \
    /etc/apt/sources.list.d/ubuntu.sources > "$sources"
apt() {
    sudo apt-get -o Dir::Etc::sourceparts=- -o "Dir::Etc::sourcelist=$sources" \
        -o Acquire::http::Timeout=15 -o Acquire::https::Timeout=15 -o Acquire::Retries=2 "$@"
}
apt update
apt install -y --no-install-recommends "$@"
