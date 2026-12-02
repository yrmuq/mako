# SPDX-License-Identifier: GPL-3.0-only
"""Update the three fields that identify a mako package version."""
import re
import sys
from pathlib import Path

SEMVER = re.compile(r"(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)")


def number(value):
    match = SEMVER.fullmatch(value.removeprefix("v"))
    if not match:
        raise ValueError(f"Invalid release version: {value}")
    return tuple(map(int, match.groups()))


def write_version(value):
    number(value)
    for name, anchor in (
        ("Cargo.toml", r'^\[package\]\nname = "mako"\nversion = "'),
        ("Cargo.lock", r'^\[\[package\]\]\nname = "mako"\nversion = "'),
    ):
        path = Path(name)
        content, count = re.subn(f'({anchor})[^"\n]+(")', rf'\g<1>{value}\2', path.read_text(), flags=re.MULTILINE)
        if count != 1:
            raise SystemExit(f"MAKO-CI-0013: Could not identify mako's version in {name}")
        path.write_text(content)
    Path("VERSION").write_text(value + "\n")


if __name__ == "__main__":
    write_version(sys.argv[1])
