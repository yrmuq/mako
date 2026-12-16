# SPDX-License-Identifier: GPL-3.0-only
"""Validate updater PRs and merge only the candidate checked by the trusted workflow."""
import base64
import json
import os
import re
import sys
import time
import tomllib
from pathlib import Path

from release import REPO, SHA, api, gh, outputs, paginated
from security import compatibility, confirm

PIN_BRANCH = "automation/mako-tool-pins"
SECURITY_BRANCH = "automation/mako-security-fixes"
MAJOR_BRANCH = "automation/mako-security-major"
WAIVER_BRANCH = "automation/mako-waiver-cleanup"
WORKFLOW = re.compile(r"\.github/(workflows/[^/]+\.yml|actions/[^/]+/action\.yml)")
MANIFESTS = {"Cargo.lock", "Cargo.toml"}
UPDATERS = {
    SECURITY_BRANCH: MANIFESTS,
    MAJOR_BRANCH: MANIFESTS,
    PIN_BRANCH: {"packaging/ci/rust-version", "packaging/appimage/build.sh",
                 "packaging/flatpak/io.github.yrmuq.mako.yml"},
    WAIVER_BRANCH: {".trivyignore.yaml"},
}
ACTION = re.compile(r"(?m)^\s*(?:-\s+)?uses:\s*(\S+?)@([\w./-]+)(?:\s*#\s*(\S+))?\s*$")


def pull(number):
    return api(f"pulls/{int(number)}")


def files(number):
    return paginated(f"pulls/{int(number)}/files?per_page=100")


def validate(pr):
    head = pr["head"]
    if not (pr["state"] == "open" and not pr["draft"] and pr["base"]["ref"] == "main"
            and head["repo"] and head["repo"]["full_name"] == REPO):
        return []
    author = pr["user"]["login"]
    dep = author == "dependabot[bot]" and head["ref"].startswith("dependabot/")
    bot = author == "github-actions[bot]" and head["ref"] in UPDATERS
    if not (dep or bot):
        return []
    changes = []
    for item in files(pr["number"]):
        path = item["filename"]
        allowed = path in (MANIFESTS if dep else UPDATERS[head["ref"]])
        allowed |= (dep or head["ref"] == PIN_BRANCH) and bool(WORKFLOW.fullmatch(path))
        if not allowed or item["status"] != "modified":
            raise SystemExit(f"MAKO-CI-0019: Dependency PR changes an out-of-scope file: {path}")
        changes.append(path)
    return changes


def read(path, ref):
    document = api(f"contents/{path}?ref={ref}")
    if document.get("encoding") != "base64":
        raise SystemExit(f"MAKO-CI-0046: GitHub did not return dependency file {path}")
    return base64.b64decode(document["content"]).decode()


def major(value):
    match = re.match(r"[=~^ ]*v?(\d+)(?:\.|$)", value)
    return int(match[1]) if match else None


def cargo_majors(text):
    versions = {}
    packages = tomllib.loads(text)["package"]
    for package in packages:
        key = (package["name"], package.get("source", "").split("#", 1)[0])
        versions.setdefault(key, set()).add(compatibility(package["version"]))
    return versions


def direct_majors(text):
    versions = {}
    data = tomllib.loads(text)
    sections = [data, *data.get("target", {}).values()]
    for section in sections:
        for kind in ("dependencies", "dev-dependencies", "build-dependencies"):
            for name, spec in section.get(kind, {}).items():
                name, value = (name, spec) if isinstance(spec, str) else (spec.get("package", name), spec.get("version", ""))
                versions.setdefault(name, set()).add(compatibility(value))
    return versions


def action_majors(text):
    versions = {}
    for name, ref, comment in ACTION.findall(text):
        versions.setdefault(name, set()).add(major(comment or ref))
    return versions


def crosses_major(path, before, after):
    classify = {"Cargo.lock": cargo_majors, "Cargo.toml": direct_majors}.get(path, action_majors)
    old, new = classify(before), classify(after)
    if path in MANIFESTS:
        if before != after and any(None in values for values in (*old.values(), *new.values())):
            return True
        return old != new
    if WORKFLOW.fullmatch(path):
        old_unknown = {(name, ref) for name, ref, comment in ACTION.findall(before) if major(comment or ref) is None}
        new_unknown = {(name, ref) for name, ref, comment in ACTION.findall(after) if major(comment or ref) is None}
        if old_unknown != new_unknown:
            return True
    for name in old.keys() & new.keys():
        if old[name] != new[name] and (None in old[name] | new[name] or new[name] - old[name]):
            return True
    if WORKFLOW.fullmatch(path) and old.keys() != new.keys():
        return True
    return False


def eligible(pr, changes, base):
    head = pr["head"]
    if head["ref"] == MAJOR_BRANCH:
        print(f"PR #{pr['number']} contains major security updates; manual review required")
        return False
    if head["ref"] in {PIN_BRANCH, WAIVER_BRANCH}:
        return True
    common = api(f"compare/{base}...{head['sha']}")["merge_base_commit"]["sha"]
    for path in changes:
        if crosses_major(path, read(path, common), read(path, head["sha"])):
            print(f"PR #{pr['number']} contains a major or unverified update of {path}; manual review required")
            return False
    return True


def dispatch(pr):
    head = pr["head"]["sha"]
    if not SHA.fullmatch(head):
        raise SystemExit("MAKO-CI-0020: Invalid PR head SHA")
    gh("workflow", "run", "dependency-checks.yml", "--repo", REPO, "--ref", "main",
       "-f", f"pr={pr['number']}", "-f", f"head={head}")


def route():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())["pull_request"]
    pr = pull(event["number"])
    if pr["head"]["sha"] == event["head"]["sha"] and validate(pr):
        dispatch(pr)


def main_sha():
    return api("git/ref/heads/main")["object"]["sha"]


def parents(sha):
    return [parent["sha"] for parent in api(f"git/commits/{sha}")["parents"]]


def prepare(number, head):
    pr = pull(number)
    changes = validate(pr)
    if not changes or pr["head"]["sha"] != head:
        return
    base = main_sha()
    if not eligible(pr, changes, base):
        return
    for attempt in range(5):
        if pr["head"]["sha"] != head or pr["mergeable"] is False:
            return
        source = pr.get("merge_commit_sha") or ""
        if pr["mergeable"] is True and SHA.fullmatch(source) and parents(source) == [base, head]:
            outputs(source=source, base=base, head=head)
            return
        if attempt == 0 and pr["mergeable"] is True:
            gh("api", "-X", "PUT", f"repos/{REPO}/pulls/{number}/update-branch",
               "-f", f"expected_head_sha={head}")
        time.sleep(3)
        pr = pull(number)
        new_head = pr["head"]["sha"]
        if new_head != head:
            if SHA.fullmatch(new_head) and parents(new_head) == [head, base] and validate(pr):
                dispatch(pr)
            return
    raise SystemExit("MAKO-CI-0021: GitHub did not provide a current conflict-free candidate")


def merge(number, head, base, source, report):
    pr = pull(number)
    changes = validate(pr)
    if not changes or pr["head"]["sha"] != head or pr["mergeable"] is False:
        return
    if (pr["mergeable"] is not True or main_sha() != base
            or pr.get("merge_commit_sha") != source):
        print("The merge candidate changed; requesting checks for the current candidate")
        dispatch(pr)
        return
    if not eligible(pr, changes, base):
        return
    confirm(report, source, [])
    if pr["head"]["ref"] == SECURITY_BRANCH:
        marker = re.search(r"<!-- mako-advisories: (\[[^\n]+\]) -->", pr["body"] or "")
        if not marker or not (records := json.loads(marker[1])):
            raise SystemExit("MAKO-CI-0022: Missing verified advisories for the security proposal")
        confirm(report, source, records)
    if main_sha() != base:
        dispatch(pr)
        return
    gh("pr", "merge", str(pr["number"]), "--repo", REPO, "--merge",
       "--match-head-commit", head, "--delete-branch")
    outputs(merged="true")


if __name__ == "__main__":
    {"route": route, "prepare": prepare, "merge": merge}[sys.argv[1]](*sys.argv[2:])
