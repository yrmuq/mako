# SPDX-License-Identifier: GPL-3.0-only
"""Route updater PRs and merge only the candidate checked by the trusted workflow."""
import json
import os
import re
import subprocess
import sys
from pathlib import Path

from release import REPO, SHA, api, gh, outputs
from security import confirm

UPDATERS = {
    "automation/mako-security-fixes": {"Cargo.lock", "Cargo.toml"},
    "automation/mako-tool-pins": {"packaging/ci/rust-version", "packaging/appimage/build.sh"},
    "automation/mako-waiver-cleanup": {".trivyignore.yaml"},
}


def pull(number):
    return api(f"pulls/{int(number)}")


def files(number):
    pages = json.loads(gh("api", "--paginate", "--slurp",
                          f"repos/{REPO}/pulls/{int(number)}/files?per_page=100"))
    return [item for page in pages for item in page]


def validate(pr, base):
    head = pr["head"]
    if not (pr["state"] == "open" and not pr["draft"] and pr["base"]["ref"] == base
            and head["repo"] and head["repo"]["full_name"] == REPO):
        return False
    author = pr["user"]["login"]
    dep = author == "dependabot[bot]" and head["ref"].startswith("dependabot/")
    bot = author == "github-actions[bot]" and base == "deps" and head["ref"] in UPDATERS
    if not (dep or bot):
        return False
    changes = files(pr["number"])
    for item in changes:
        path = item["filename"]
        if dep:
            allowed = (path in {"Cargo.lock", "Cargo.toml"}
                       or re.fullmatch(r"\.github/(workflows/[^/]+\.yml|actions/build/action\.yml)", path))
        else:
            allowed = path in UPDATERS[head["ref"]]
        if not allowed or item["status"] != "modified":
            raise SystemExit(f"MAKO-CI-0019: Dependency PR changes an out-of-scope file: {path}")
    return bool(changes)


def dispatch(pr):
    head = pr["head"]["sha"]
    if not SHA.fullmatch(head):
        raise SystemExit("MAKO-CI-0020: Invalid PR head SHA")
    gh("workflow", "run", "dependency-checks.yml", "--repo", REPO, "--ref", "main",
       "-f", f"pr={pr['number']}", "-f", f"head={head}")


def route():
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())["pull_request"]
    pr = pull(event["number"])
    base = pr["base"]["ref"]
    if pr["head"]["sha"] != event["head"]["sha"] or not validate(pr, base):
        return
    if base == "main":
        patch = gh("pr", "diff", str(pr["number"]), "--repo", REPO)
        if patch and subprocess.run(["git", "apply", "--reverse", "--check", "-"], input=patch,
                                    cwd=os.environ["DEPS_WORKTREE"], text=True).returncode == 0:
            gh("pr", "close", str(pr["number"]), "--repo", REPO, "--delete-branch",
               "--comment", "The complete dependency patch is already present in deps.")
            return
        gh("pr", "edit", str(pr["number"]), "--repo", REPO, "--base", "deps")
        pr = pull(pr["number"])
    dispatch(pr)


def prepare(number, head):
    pr = pull(number)
    if not validate(pr, "deps") or pr["head"]["sha"] != head:
        print("The checked revision is no longer an approved updater PR")
        return
    if pr["mergeable"] is False:
        print("The update has conflicts and stays open")
        return
    source = pr.get("merge_commit_sha") or ""
    if not SHA.fullmatch(source) or pr["mergeable"] is not True:
        raise SystemExit("MAKO-CI-0021: GitHub did not provide a conflict-free candidate")
    outputs(source=source, base=pr["base"]["sha"], head=head)


def merge(number, head, base, source, report):
    pr = pull(number)
    if not validate(pr, "deps") or pr["head"]["sha"] != head:
        return
    if pr["mergeable"] is not True:
        print("An unavailable or conflicting candidate stays open")
        return
    if pr["base"]["sha"] != base or pr["merge_commit_sha"] != source:
        print("The merge candidate changed; requesting checks for the current candidate")
        dispatch(pr)
        return
    confirm(report, source, [])
    if pr["head"]["ref"] == "automation/mako-security-fixes":
        marker = re.search(r"<!-- mako-advisories: (\[[^\n]+\]) -->", pr["body"] or "")
        if not marker or not (records := json.loads(marker[1])):
            raise SystemExit("MAKO-CI-0022: Missing verified advisories for the security proposal")
        confirm(report, source, records)
    gh("pr", "merge", str(pr["number"]), "--repo", REPO, "--merge",
       "--match-head-commit", head, "--delete-branch")


if __name__ == "__main__":
    {"route": route, "prepare": prepare, "merge": merge}[sys.argv[1]](*sys.argv[2:])
