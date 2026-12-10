# SPDX-License-Identifier: GPL-3.0-only
"""Resolve verified releases for the tools Dependabot cannot track."""
import json
import re
import subprocess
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


def raw(repo, path):
    return gh("api", "-H", "Accept: application/vnd.github.raw+json", f"repos/{repo}/contents/{path}")


def image_tags(name):
    config = raw("docker-library/official-images", f"library/{name}")
    return [line.split(", ") for line in re.findall(r"(?m)^Tags: (.+)$", config)]


def update_platforms():
    catalog = raw("actions/runner-images", "README.md")
    labels = [match[1] for line in catalog.splitlines()
              if line.startswith("| Ubuntu ") and "| x64 |" in line
              and "preview" not in line.lower() and "beta" not in line.lower()
              for match in [re.search(r"`ubuntu-(\d+\.04)`", line)] if match]
    if not labels:
        raise SystemExit("MAKO-CI-0047: No supported Ubuntu LTS runner found")
    ubuntu = max(labels, key=lambda version: int(version.split(".")[0]))
    if not any(ubuntu in tags for tags in image_tags("ubuntu")):
        raise SystemExit("MAKO-CI-0048: The matching Ubuntu LTS smoke image is unavailable")
    fedora = next((tag for tags in image_tags("fedora") if "latest" in tags
                   for tag in tags if tag.isdecimal()), None)
    if fedora is None:
        raise SystemExit("MAKO-CI-0049: No stable Fedora smoke image found")
    for path in Path(".github/workflows").glob("*.yml"):
        original = path.read_text()
        updated = re.sub(r"(?m)^( +runs-on: )ubuntu-\d+\.04(-arm)?$",
                         lambda match: f"{match[1]}ubuntu-{ubuntu}{match[2] or ''}", original)
        updated = re.sub(r"(mako-check-ubuntu)\d+\.04", rf"\g<1>{ubuntu}", updated)
        if updated != original:
            path.write_text(updated)
    build = Path(".github/actions/build/action.yml")
    original = build.read_text()
    updated = re.sub(r"(mako-appimage-ubuntu)\d+\.04", rf"\g<1>{ubuntu}", original)
    updated = re.sub(r"ubuntu:\d+\.04 fedora:\d+", f"ubuntu:{ubuntu} fedora:{fedora}", updated)
    if updated != original:
        build.write_text(updated)


def update_flatpak_runtime():
    result = subprocess.check_output([
        "flatpak", "remote-ls", "--user", "--runtime", "--arch=x86_64",
        "--columns=application,branch", "flathub",
    ], text=True)
    refs = {}
    for line in result.splitlines():
        if match := re.fullmatch(r"(org\.freedesktop\.\S+)\s+(\d+\.08)", line.strip()):
            refs.setdefault(match[2], set()).add(match[1])
    required = {"org.freedesktop.Platform", "org.freedesktop.Sdk", "org.freedesktop.Sdk.Extension.rust-stable"}
    branches = [branch for branch, available in refs.items() if required <= available]
    if not branches:
        raise SystemExit("MAKO-CI-0059: Flathub has no stable Freedesktop runtime for x86_64")
    branch = max(branches, key=lambda version: int(version.split(".")[0]))
    manifest = Path("packaging/flatpak/io.github.yrmuq.mako.yml")
    original = manifest.read_text()
    updated = re.sub(r"(?m)^runtime-version: '[^']+'$", f"runtime-version: '{branch}'", original)
    if updated != original:
        manifest.write_text(updated)


tool, digest = asset("AppImage/appimagetool", lambda name: name == "appimagetool-x86_64.AppImage")
if not re.fullmatch(r"continuous|v?\d+\.\d+\.\d+", tool):
    raise SystemExit("MAKO-CI-0050: Unexpected appimagetool release tag")
url = f"https://github.com/AppImage/appimagetool/releases/download/{tool}/appimagetool-x86_64.AppImage"
replace("packaging/appimage/build.sh", "TOOL_URL", url)
replace("packaging/appimage/build.sh", "TOOL_SHA", digest)
with urllib.request.urlopen("https://static.rust-lang.org/dist/channel-rust-stable.toml", timeout=30) as reply:
    manifest = reply.read().decode()
rust = re.search(r'(?m)^\[pkg\.rust\]\s+version = "(\d+\.\d+\.\d+) ', manifest)
if not rust:
    raise SystemExit("MAKO-CI-0031: Invalid stable Rust manifest")
Path("packaging/ci/rust-version").write_text(rust[1] + "\n")

update_platforms()
update_flatpak_runtime()
