# SPDX-License-Identifier: GPL-3.0-only
"""Verify zsync control files and publish the prerelease channel index."""
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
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


def choose(releases):
    candidates = []
    for release in releases:
        value = re.fullmatch(r"v(\d+)\.(\d+)\.(\d+)", release["tag_name"])
        if not value or release["draft"] or not release["published_at"]:
            continue
        version = tuple(map(int, value.groups()))
        if release["prerelease"] != (version[2] > 0):
            continue
        for asset in release["assets"]:
            if asset["name"] == IMAGE and asset["state"] == "uploaded":
                candidates.append((version, release["tag_name"], asset))
                break
    if not candidates:
        raise SystemExit("MAKO-CI-0007: No published AppImage serves the prerelease channel")
    return max(candidates, key=lambda item: item[0])[1:]


def publish():
    repo = os.environ["GITHUB_REPOSITORY"]
    pages = json.loads(subprocess.check_output(
        ["gh", "api", "--paginate", "--slurp", f"repos/{repo}/releases?per_page=100"]))
    tag, asset = choose(release for page in pages for release in page)
    target = f"https://github.com/{repo}/releases/download/{tag}/{IMAGE}"
    site = Path("update-site")
    site.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as work:
        image = Path(work) / IMAGE
        subprocess.run(["gh", "release", "download", tag, "--repo", repo,
                        "--pattern", IMAGE, "--dir", work], check=True)
        with image.open("rb") as stream:
            digest = "sha256:" + hashlib.file_digest(stream, "sha256").hexdigest()
        if asset["digest"] != digest:
            raise SystemExit("MAKO-CI-0008: Published AppImage digest differs from its release asset")
        control = site / (IMAGE + ".zsync")
        subprocess.run(["zsyncmake", "-u", target, "-o", str(control), str(image)], check=True)
        verify(image, control, target)
    print(f"Prerelease update channel points to {tag}")


if __name__ == "__main__":
    if sys.argv[1:] == ["publish"]:
        publish()
    else:
        verify(*sys.argv[2:])
