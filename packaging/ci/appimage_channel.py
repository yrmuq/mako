# SPDX-License-Identifier: GPL-3.0-only
"""Verify the zsync control file against the final AppImage."""
import hashlib
import sys
from pathlib import Path

IMAGE = "mako-x86_64.AppImage"


def verify(image, control, url):
    fields = {}
    with Path(control).open("rb") as stream:
        for _ in range(24):
            line = stream.readline(4096).strip()
            if not line:
                break
            key, separator, value = line.partition(b": ")
            if not separator or key in fields:
                raise SystemExit("MAKO-CI-0005: Invalid zsync header")
            fields[key] = value
    with Path(image).open("rb") as stream:
        digest = hashlib.file_digest(stream, lambda: hashlib.sha1(usedforsecurity=False)).hexdigest()
    if (fields.get(b"Length") != str(Path(image).stat().st_size).encode()
            or fields.get(b"SHA-1") != digest.encode() or fields.get(b"URL") != url.encode()
            or fields.get(b"Filename") != Path(image).name.encode()):
        raise SystemExit("MAKO-CI-0006: The zsync file does not describe the published AppImage")


if __name__ == "__main__":
    verify(*sys.argv[1:])
