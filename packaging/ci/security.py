# SPDX-License-Identifier: GPL-3.0-only
"""Read Trivy findings, verify available Cargo fixes and confirm rescans."""
import base64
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


def compatibility(value):
    """Classify Cargo versions by the first nonzero component."""
    match = re.fullmatch(r"[=~^ ]*v?(\d+)(?:\.(\d+)(?:\.(\d+))?)?(?:\+[\w.-]+)?", value)
    if not match:
        return None
    major, minor, patch = (int(piece) if piece is not None else None for piece in match.groups())
    if major:
        return (major,)
    if minor:
        return (0, minor)
    return (0, 0, patch) if patch is not None else None


def scan_results(folder, sha, filename="repository.json"):
    folder = Path(folder)
    if (folder / "source").read_text().strip() != sha:
        raise SystemExit("MAKO-CI-0009: Trivy report SHA does not match the target commit")
    data = json.loads((folder / filename).read_text())
    results = data.get("Results", [])
    if data.get("SchemaVersion") != 2 or not any(
            x.get("Type") == "cargo" and x.get("Packages") for x in results):
        raise SystemExit("MAKO-CI-0010: Trivy did not inspect the Cargo dependency inventory")
    return results


def rows(results):
    for result in results:
        for issue in result.get("Vulnerabilities") or ():
            yield result["Target"], result.get("Type", "unknown"), issue


def findings(folder, sha):
    for _, platform, issue in rows(scan_results(folder, sha)):
        yield platform, issue


def finding_key(target, platform, issue):
    return (target, platform, issue["VulnerabilityID"], issue["PkgName"],
            issue["InstalledVersion"], issue.get("PkgPath", ""),
            issue.get("PkgIdentifier", {}).get("PURL", ""))


def suppressed(folder, sha, raw):
    snapshot = Path(folder) / "waivers.json"
    if not snapshot.is_file():
        return {}
    entries = json.loads(snapshot.read_text())
    filtered = scan_results(folder, sha, "filtered.json")
    remaining = {finding_key(*item) for item in rows(filtered)}
    inventory = {finding_key(*item) for item in rows(raw)}
    raw_targets = {(r["Target"], r.get("Type"), len(r.get("Packages") or ())) for r in raw}
    gated_targets = {(r["Target"], r.get("Type"), len(r.get("Packages") or ())) for r in filtered}
    if raw_targets != gated_targets or not remaining <= inventory:
        raise SystemExit("MAKO-CI-0037: The native waiver scan does not match the full scan")
    waived = {}
    for result in filtered:
        for finding in result.get("ExperimentalModifiedFindings", ()):
            if (finding["Type"], finding["Status"], Path(finding["Source"]).name) != (
                    "vulnerability", "ignored", "waivers.yaml"):
                continue
            key = finding_key(result["Target"], result["Type"], finding["Finding"])
            waived[key] = [entry for entry in entries
                           if (entry["id"], entry["statement"]) == (key[2], finding["Statement"])]
    for key in inventory - remaining:
        if not waived.get(key):
            raise SystemExit(f"MAKO-CI-0038: Trivy suppressed {key[2]} without a matching waiver")
    return {key: waived[key] for key in inventory - remaining}


def summary_row(values):
    safe = [str(x).replace("\n", " ").replace("|", "&#124;")
            .replace("<", "&lt;").replace(">", "&gt;") for x in values]
    return "| " + " | ".join(safe) + " |\n"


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
    candidates = []
    for segment in issue.get("FixedVersion", "").split(","):
        target = re.fullmatch(r"\s*(?:>=\s*)?(\d+\.\d+\.\d+)\s*", segment)
        if target and tuple(map(int, target[1].split("."))) > old and published(name, target[1]):
            candidates.append(target[1])
    return min(candidates, key=lambda version: tuple(map(int, version.split("."))), default=None)


def report(folder, sha, release):
    raw = scan_results(folder, sha)
    active = {tuple(line.split("\t")) for line in
              (Path(folder) / "linux-packages.tsv").read_text().splitlines()}
    if not active:
        raise SystemExit("MAKO-CI-0033: The Linux build inventory is empty")
    release_candidates = []
    records = list(rows(raw))
    with Path(os.environ["GITHUB_STEP_SUMMARY"]).open("a") as out:
        out.write(f"## Trivy on `{sha}`\n\n")
        if records:
            out.write("| Severity | Advisory | Package | Platform | Installed | Fixed |\n"
                      "| --- | --- | --- | --- | --- | --- |\n")
        else:
            out.write("No vulnerability findings.\n")
        for path, platform, item in records:
            affects_linux = platform == "cargo" and (item["PkgName"], item["InstalledVersion"]) in active
            if release and affects_linux and item["Severity"] in {"HIGH", "CRITICAL"}:
                release_candidates.append((path, platform, item))
            target = "Cargo / x86_64 Linux" if affects_linux else f"{platform} / lockfile"
            values = [item["Severity"], item["VulnerabilityID"], item["PkgName"], target,
                      item["InstalledVersion"], item.get("FixedVersion") or "Unfixed"]
            out.write(summary_row(values))
    if not release:
        return
    applied = suppressed(folder, sha, raw)
    blockers = set()
    waived_blockers = set()
    for path, platform, item in release_candidates:
        if fixed_version(platform, item):
            exemptions = applied.get(finding_key(path, platform, item))
            if exemptions:
                waived_blockers.update((entry["id"], entry["statement"], entry["expired_at"])
                                       for entry in exemptions)
            else:
                blockers.add(item["VulnerabilityID"])
    if waived_blockers:
        with Path(os.environ["GITHUB_STEP_SUMMARY"]).open("a") as out:
            out.write("\n### Active waivers for release blockers\n\n"
                      "| Advisory | Reason | Expires (UTC) |\n| --- | --- | --- |\n")
            for entry in sorted(waived_blockers):
                out.write(summary_row(entry))
    if blockers:
        raise SystemExit("MAKO-CI-0011: Fixable HIGH or CRITICAL findings: " + ", ".join(sorted(blockers)))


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


def offered_locks():
    repo = os.environ.get("GITHUB_REPOSITORY")
    if not repo:
        return
    endpoint = f"repos/{repo}/pulls?state=open&base=main&per_page=100"
    records = subprocess.check_output(["gh", "api", "--paginate", endpoint, "--jq", ".[] | @json"],
                                      text=True)
    for line in records.splitlines():
        pr = json.loads(line)
        head = pr["head"]
        if pr["draft"] or not head["repo"] or head["repo"]["full_name"] != repo:
            continue
        if pr["user"]["login"] not in {"dependabot[bot]", "github-actions[bot]"}:
            continue
        commit = head["sha"]
        if not re.fullmatch(r"[a-f0-9]{40}", commit):
            continue
        path = f"repos/{repo}/contents/Cargo.lock?ref={commit}"
        result = subprocess.run(["gh", "api", path], capture_output=True, check=True)
        record = json.loads(result.stdout)
        if record.get("encoding") != "base64":
            raise SystemExit("MAKO-CI-0032: Could not verify an open dependency lockfile")
        data = tomllib.loads(base64.b64decode(record["content"]).decode())
        yield pr["number"], {(p["name"], p["version"]) for p in data["package"]}


def covers_fix(packages, name, installed, fixed):
    if (name, installed) in packages:
        return False
    minimum = tuple(map(int, fixed.split(".")))
    for package, version in packages:
        if package == name and VERSION.fullmatch(version):
            candidate = tuple(map(int, version.split(".")))
            if compatibility(version) == compatibility(fixed) and candidate >= minimum:
                return True
    return False


def resolve_one(manifest, lock, name, installed, fixed):
    old_manifest, old_lock = manifest.read_bytes(), lock.read_bytes()
    command = ["cargo", "update", "-p", f"{name}@{installed}", "--precise", fixed]
    cargo_env = {key: value for key, value in os.environ.items()
                 if key not in {"GH_TOKEN", "GITHUB_TOKEN"}}
    if subprocess.run(command, capture_output=True, env=cargo_env).returncode:
        manifest.write_bytes(old_manifest)
        lock.write_bytes(old_lock)
        if not update_direct_requirement(manifest, name, fixed):
            return False
        if subprocess.run(command, capture_output=True, env=cargo_env).returncode:
            manifest.write_bytes(old_manifest)
            lock.write_bytes(old_lock)
            return False
    return lock.read_bytes() != old_lock


def propose(folder, sha, advisories, *, major_only):
    manifest, lock = Path("Cargo.toml"), Path("Cargo.lock")
    raw = scan_results(folder, sha)
    skipped = suppressed(folder, sha, raw)
    by_package = {}
    for path, platform, item in rows(raw):
        if finding_key(path, platform, item) in skipped:
            continue
        package, installed, advisory = (item[key] for key in
                                        ("PkgName", "InstalledVersion", "VulnerabilityID"))
        if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9.-]{1,63}", advisory) or not VERSION.fullmatch(installed):
            continue
        fixed = fixed_version(platform, item)
        if fixed:
            by_package.setdefault((package, installed), {})[advisory] = fixed
    updated = []
    existing = list(offered_locks()) if by_package else []
    for (name, installed), issues in by_package.items():
        fixed = max(issues.values(), key=lambda value: tuple(map(int, value.split("."))))
        if (compatibility(fixed) != compatibility(installed)) != major_only:
            continue
        offer = next((pr for pr, packages in existing
                      if covers_fix(packages, name, installed, fixed)), None)
        if offer is not None:
            print(f"{name} {fixed}: already proposed in dependency PR #{offer}")
            continue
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
    {"report": lambda f, s, flag: report(f, s, flag == "true"),
     "propose": lambda f, s, option: propose(f, s, option, major_only=False),
     "propose-major": lambda f, s, option: propose(f, s, option, major_only=True)}[command](folder, sha, option)
