# SPDX-License-Identifier: GPL-3.0-only
"""Read Trivy findings, verify available Cargo fixes and confirm rescans."""
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.request
import tomllib
from functools import lru_cache
from pathlib import Path

PACKAGE = re.compile(r"[A-Za-z0-9][A-Za-z0-9_-]*")
VERSION = re.compile(r"\d+\.\d+\.\d+")
ADVISORY = re.compile(r"[A-Za-z0-9][A-Za-z0-9.-]{1,63}")


def findings(folder, sha):
    folder = Path(folder)
    if (folder / "source").read_text().strip() != sha:
        raise SystemExit("MAKO-CI-0009: Trivy report SHA does not match the target commit")
    data = json.loads((folder / "repository.json").read_text())
    results = data.get("Results", [])
    if data.get("SchemaVersion") != 2 or not any(
            x.get("Type") == "cargo" and x.get("Packages") for x in results):
        raise SystemExit("MAKO-CI-0010: Trivy did not inspect the Cargo dependency inventory")
    for result in results:
        for issue in result.get("Vulnerabilities", []):
            yield result.get("Type", "unknown"), issue


@lru_cache(maxsize=None)
def published(package, version):
    url = f"https://crates.io/api/v1/crates/{package}/{version}"
    request = urllib.request.Request(url, headers={"User-Agent": "yrmuq/mako CI dependency verification"})
    try:
        with urllib.request.urlopen(request, timeout=20) as response:
            record = json.load(response)["version"]
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return False
        raise
    return record["num"] == version and not record["yanked"]


def fixed_version(platform, issue):
    name = issue.get("PkgName", "")
    if platform != "cargo" or not PACKAGE.fullmatch(name):
        return None
    match = re.match(r"^(\d+\.\d+\.\d+)", issue.get("InstalledVersion", ""))
    if not match:
        return None
    old = tuple(map(int, match[0].split(".")))
    for segment in issue.get("FixedVersion", "").split(","):
        target = re.fullmatch(r"\s*(?:>=\s*)?(\d+\.\d+\.\d+)\s*", segment)
        if target and tuple(map(int, target[1].split("."))) > old and published(name, target[1]):
            return target[1]
    return None


def report(folder, sha, release):
    rows = list(findings(folder, sha))
    blockers = []
    with Path(os.environ["GITHUB_STEP_SUMMARY"]).open("a") as out:
        out.write(f"## Trivy on `{sha}`\n\n")
        if rows:
            out.write("| Severity | Advisory | Package | Platform | Installed | Fixed |\n"
                      "| --- | --- | --- | --- | --- | --- |\n")
        else:
            out.write("No vulnerability findings.\n")
        for platform, item in rows:
            if release and item["Severity"] in {"HIGH", "CRITICAL"}:
                if fixed_version(platform, item):
                    blockers.append(item["VulnerabilityID"])
            values = [item["Severity"], item["VulnerabilityID"], item["PkgName"], platform,
                      item["InstalledVersion"], item.get("FixedVersion") or "Unfixed"]
            safe = [str(x).replace("\n", " ").replace("|", "&#124;")
                    .replace("<", "&lt;").replace(">", "&gt;") for x in values]
            out.write("| " + " | ".join(safe) + " |\n")
    if blockers:
        raise SystemExit("MAKO-CI-0011: Fixable HIGH or CRITICAL findings: " + ", ".join(blockers))


def update_direct_requirement(path, package, fixed):
    text = path.read_text()
    cargo = tomllib.loads(text)
    direct = {name for section in ("dependencies", "dev-dependencies", "build-dependencies")
              for name, spec in cargo.get(section, {}).items()
              if (spec.get("package", name) if isinstance(spec, dict) else name) == package
              and (isinstance(spec, str) or "version" in spec)}
    lines = text.splitlines(keepends=True)
    in_dependencies = False
    changed = False
    for index, line in enumerate(lines):
        if line.startswith("["):
            in_dependencies = line.strip() in {"[dependencies]", "[dev-dependencies]", "[build-dependencies]"}
        if not in_dependencies:
            continue
        key = line.partition("=")[0].strip()
        if key not in direct:
            continue
        if line.partition("=")[2].lstrip().startswith("{"):
            pattern = r'(\bversion\s*=\s*")([^"]+)(")'
        else:
            pattern = r'(^[^=]+=\s*")([^"]+)(")'
        def replace(match):
            prefix = "=" if match[2].startswith("=") else ""
            return match[1] + prefix + fixed + match[3]
        lines[index], count = re.subn(pattern, replace, line, count=1)
        changed |= bool(count)
    if changed:
        path.write_text("".join(lines))
    return changed


def resolve_one(manifest, lock, name, installed, fixed):
    old_manifest, old_lock = manifest.read_bytes(), lock.read_bytes()
    command = ["cargo", "update", "-p", f"{name}@{installed}", "--precise", fixed]
    if subprocess.run(command, capture_output=True).returncode:
        manifest.write_bytes(old_manifest)
        lock.write_bytes(old_lock)
        if not update_direct_requirement(manifest, name, fixed):
            return False
        if subprocess.run(command, capture_output=True).returncode:
            manifest.write_bytes(old_manifest)
            lock.write_bytes(old_lock)
            return False
    return lock.read_bytes() != old_lock


def propose(folder, sha, advisories):
    manifest, lock = Path("Cargo.toml"), Path("Cargo.lock")
    by_package = {}
    for platform, item in findings(folder, sha):
        package, installed, advisory = (item[key] for key in
                                        ("PkgName", "InstalledVersion", "VulnerabilityID"))
        if not ADVISORY.fullmatch(advisory) or not VERSION.fullmatch(installed):
            continue
        fixed = fixed_version(platform, item)
        if fixed:
            by_package.setdefault((package, installed), {})[advisory] = fixed
    updated = []
    for (name, installed), issues in by_package.items():
        fixed = max(issues.values(), key=lambda value: tuple(map(int, value.split("."))))
        if resolve_one(manifest, lock, name, installed, fixed):
            updated.extend({"advisory": advisory, "package": name, "fixed": fixed,
                            "installed": installed} for advisory in issues)
        else:
            print(f"{name} {installed}: cargo could not resolve the released fix {fixed}")
    Path(advisories).write_text(json.dumps(updated))


def confirm(folder, sha, records):
    expected = {(x["package"], x["advisory"]) for x in records}
    present = {(x["PkgName"], x["VulnerabilityID"]) for _, x in findings(folder, sha)}
    unresolved = expected & present
    if unresolved:
        raise SystemExit(f"MAKO-CI-0012: The dependency update leaves advisories open: {sorted(unresolved)}")


if __name__ == "__main__":
    command, folder, sha, option = sys.argv[1:]
    if command == "report":
        report(folder, sha, option == "true")
    else:
        propose(folder, sha, option)
