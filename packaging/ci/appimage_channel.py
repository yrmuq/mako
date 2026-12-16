# SPDX-License-Identifier: GPL-3.0-only
"""Verify the zsync control file against the final AppImage."""
import hashlib
import re
import sys
from pathlib import Path


def verify(image, control, url):
    fields = {}
    with Path(control).open("rb") as stream:
        for _ in range(24):
            raw = stream.readline(4096)
            if raw in (b"\n", b"\r\n"):
                break
            key, separator, value = raw.rstrip(b"\r\n").partition(b": ")
            if not separator or key in fields:
                raise SystemExit("MAKO-CI-0005: Invalid zsync header")
            fields[key] = value
        else:
            raise SystemExit("MAKO-CI-0005: Missing zsync header terminator")
        table_size = Path(control).stat().st_size - stream.tell()
    block = fields.get(b"Blocksize", b"")
    hashes = re.fullmatch(rb"[12],([1-4]),([1-9]|1[0-6])", fields.get(b"Hash-Lengths", b""))
    if not fields.get(b"zsync") or not block.isdigit() or not hashes:
        raise SystemExit("MAKO-CI-0005: Invalid zsync block parameters")
    size = int(block)
    length = Path(image).stat().st_size
    if not size or size & (size - 1) or not length or table_size != (
            (length + size - 1) // size * (int(hashes[1]) + int(hashes[2]))):
        raise SystemExit("MAKO-CI-0066: Invalid zsync checksum table length")
    with Path(image).open("rb") as stream:
        digest = hashlib.file_digest(stream, lambda: hashlib.sha1(usedforsecurity=False)).hexdigest()
    if (fields.get(b"Length") != str(Path(image).stat().st_size).encode()
            or fields.get(b"SHA-1") != digest.encode() or fields.get(b"URL") != url.encode()
            or fields.get(b"Filename") != Path(image).name.encode()):
        raise SystemExit("MAKO-CI-0006: The zsync file does not describe the published AppImage")


if __name__ == "__main__":
    verify(*sys.argv[1:])
