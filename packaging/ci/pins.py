# SPDX-License-Identifier: GPL-3.0-only
"""Resolve verified releases for the tools Dependabot cannot track."""
import json
import re
import urllib.request
from pathlib import Path

from release import gh

DIGEST = re.compile(r"sha256:([a-f0-9]{64})")


def asset(repo, select):
    release = json.loads(gh("api", f"repos/{repo}/releases/latest"))
    results = [item for item in release["assets"] if select(item["name"])]
    if len(results) != 1:
        raise SystemExit(f"MAKO-CI-0027: Missing or ambiguous release asset in {repo}")
    match = DIGEST.fullmatch(results[0].get("digest") or "")
    if not match:
        raise SystemExit(f"MAKO-CI-0028: GitHub returned no verified asset digest for {repo}")
    return release["tag_name"], match[1]


def replace(path, key, value):
    path = Path(path)
    original = path.read_text()
    pattern = rf"(?m)^{key}=(.*)$"
    if (match := re.search(pattern, original)) and match[1].strip('"') == value:
        return
    text, count = re.subn(pattern, f'{key}="{value}"', original)
    if count != 1:
        raise SystemExit(f"MAKO-CI-0029: Missing pin {key} in {path}")
    path.write_text(text)


tool, digest = asset("AppImage/appimagetool", lambda name: name == "appimagetool-x86_64.AppImage")
if not re.fullmatch(r"continuous|v?\d+\.\d+\.\d+", tool):
    raise SystemExit("MAKO-CI-0034: Unexpected appimagetool release tag")
url = f"https://github.com/AppImage/appimagetool/releases/download/{tool}/appimagetool-x86_64.AppImage"
replace("packaging/appimage/build.sh", "TOOL_URL", url)
replace("packaging/appimage/build.sh", "TOOL_SHA", digest)
version, digest = asset("aquasecurity/trivy", lambda name: name.endswith("_Linux-64bit.tar.gz"))
if not re.fullmatch(r"v\d+\.\d+\.\d+", version):
    raise SystemExit("MAKO-CI-0030: Invalid Trivy release version")
replace("packaging/ci/trivy.sh", "TRIVY_VERSION", version[1:])
replace("packaging/ci/trivy.sh", "TRIVY_SHA", digest)
with urllib.request.urlopen("https://static.rust-lang.org/dist/channel-rust-stable.toml", timeout=30) as reply:
    manifest = reply.read().decode()
rust = re.search(r'(?m)^\[pkg\.rust\]\s+version = "(\d+\.\d+\.\d+) ', manifest)
if not rust:
    raise SystemExit("MAKO-CI-0031: Invalid stable Rust manifest")
Path("packaging/ci/rust-version").write_text(rust[1] + "\n")
