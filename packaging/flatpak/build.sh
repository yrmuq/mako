#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail

work=$(realpath -m "${1:?Flatpak work directory}")
release_date=$(git show -s --format=%cs HEAD)
mkdir -p "$work/source"
git archive HEAD | tar -x -C "$work/source"
cd "$work/source"
python3 - "$release_date" <<'PY'
from pathlib import Path
import sys
import xml.etree.ElementTree as ET

metadata = Path("packaging/flatpak/io.github.yrmuq.mako.metainfo.xml")
tree = ET.parse(metadata)
releases = ET.SubElement(tree.getroot(), "releases")
ET.SubElement(releases, "release", version=Path("VERSION").read_text().strip(), date=sys.argv[1])
ET.indent(tree, space="  ")
tree.write(metadata, encoding="UTF-8", xml_declaration=True)
PY
mkdir -p .cargo
toolchain=$(cat packaging/ci/rust-version)
rustup toolchain install "$toolchain" --profile minimal
cargo "+$toolchain" vendor --locked vendor > .cargo/config.toml

flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak-builder --user --install-deps-from=flathub --disable-rofiles-fuse --disable-updates \
    --state-dir="$work/state" --repo="$work/repo" --default-branch=stable \
    "$work/build" packaging/flatpak/io.github.yrmuq.mako.yml
test -n "$(ostree --repo="$work/repo" rev-parse app/io.github.yrmuq.mako/x86_64/stable)"
