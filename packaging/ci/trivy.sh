#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

target="${1:?checkout path}"
output="${2:?report directory}"
sha="${3:?source SHA}"
test "$(git -C "$target" rev-parse HEAD)" = "$sha"
mkdir -p "$output"
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

TRIVY_VERSION=0.77.0
TRIVY_SHA=c9504e6ff8184b91e8e7266c84ad8538f76347f1e5488e07cb083855883cd9a6
curl -fsSLo "$scratch/trivy.tar.gz" --retry 3 \
    "https://github.com/aquasecurity/trivy/releases/download/v$TRIVY_VERSION/trivy_${TRIVY_VERSION}_Linux-64bit.tar.gz"
echo "$TRIVY_SHA  $scratch/trivy.tar.gz" | sha256sum --check
tar -xzf "$scratch/trivy.tar.gz" -C "$scratch" trivy
args=(--cache-dir "$scratch/cache" --timeout 15m)
"$scratch/trivy" fs "${args[@]}" --download-db-only
"$scratch/trivy" fs "${args[@]}" --skip-db-update --scanners vuln --list-all-pkgs \
    --format json --output "$output/repository.json" "$target"
workspace="$scratch/cargo"
mkdir -p "$workspace/src"
cp "$target/Cargo.toml" "$target/Cargo.lock" "$workspace/"
touch "$workspace/src/main.rs"
toolchain="$(cat "$(dirname "$0")/rust-version")"
rustup toolchain install "$toolchain" --profile minimal
RUSTUP_TOOLCHAIN="$toolchain" cargo tree --locked --manifest-path "$workspace/Cargo.toml" \
    --target x86_64-unknown-linux-gnu --edges normal,build --prefix none --format '{p}' |
    awk '$2 ~ /^v[0-9]/ { print $1 "\t" substr($2,2) }' |
    sort -u > "$output/linux-packages.tsv"
test -s "$output/linux-packages.tsv"
printf '%s\n' "$sha" > "$output/source"
