# SPDX-License-Identifier: GPL-3.0-only
"""Prepare exact stable and weekly versions, and verify the release gate."""
import json
import os
import re
import subprocess
import sys
import tempfile
from datetime import datetime, timedelta, timezone
from pathlib import Path

from version import number, write_version

WEEK = timedelta(days=7)
SHA = re.compile(r"[a-f0-9]{40}")
RESERVATION = "mako-deps-week-"
PUBLISHED = "mako-deps-published-"
REPO = os.environ.get("GITHUB_REPOSITORY")


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def gh(*args):
    return subprocess.check_output(["gh", *args], text=True)


def api(path):
    return json.loads(gh("api", f"repos/{REPO}/{path}"))


def outputs(**values):
    with Path(os.environ["GITHUB_OUTPUT"]).open("a") as out:
        for key, value in values.items():
            out.write(f"{key}={value}\n")


def cutoff(created):
    created = created.astimezone(timezone.utc)
    friday = created.replace(hour=17, minute=0, second=0, microsecond=0)
    friday -= timedelta(days=(friday.weekday() - 4) % 7)
    return friday - WEEK if friday > created else friday


def tip_at(ref, at):
    return git("rev-list", "--first-parent", "-1", "--before=" + at.isoformat(), ref)


def tags(pattern, *args):
    return git("tag", "--list", pattern, *args).splitlines()


def stable_versions(values):
    return [(v, number(v)) for v in values if re.fullmatch(r"v\d+\.\d+\.0", v)]


def next_prerelease(series, values):
    patches = []
    for value in values:
        version = number(value)
        if version[:2] == series[:2]:
            patches.append(version[2])
    return f"{series[0]}.{series[1]}.{max(patches, default=0) + 1}"


def version_commit(source, version):
    git("checkout", "--detach", source)
    write_version(version)
    git("add", "VERSION", "Cargo.toml", "Cargo.lock")
    timestamp = git("show", "-s", "--format=%cI", source)
    subprocess.run(["git", "-c", "user.name=github-actions[bot]", "-c",
                    "user.email=41898282+github-actions[bot]@users.noreply.github.com",
                    "-c", "commit.gpgsign=false", "commit", "--allow-empty", "--date", timestamp,
                    "-m", f"Set version {version}"], check=True,
                   env={**os.environ, "GIT_COMMITTER_DATE": timestamp})
    return git("rev-parse", "HEAD")


def check_gate(source):
    recent = datetime.now(timezone.utc) - timedelta(hours=4)
    for workflow in ("dev.yml", "trivy.yml"):
        query = (f"actions/workflows/{workflow}/runs?head_sha={source}"
                 "&event=workflow_dispatch&status=success&per_page=30")
        result = subprocess.run(["gh", "api", f"repos/{REPO}/{query}"], text=True, capture_output=True)
        if result.returncode:
            if "404" in result.stderr:
                continue
            raise SystemExit(result.stderr)
        for run in json.loads(result.stdout)["workflow_runs"]:
            if (run["head_sha"] != source or run["head_branch"] != "dev"
                    or datetime.fromisoformat(run["created_at"]) < recent):
                continue
            with tempfile.TemporaryDirectory() as work:
                download = subprocess.run(["gh", "run", "download", str(run["id"]), "--name",
                                           "trivy-report", "--repo", REPO, "--dir", work],
                                          capture_output=True)
                if download.returncode:
                    continue
                folder = Path(work)
                if ((folder / "source").read_text().strip() == source
                        and (folder / "purpose").read_text().strip() == "release"):
                    print(f"Verified the fresh dev scanner run: {run['html_url']}")
                    return
    raise SystemExit("MAKO-CI-0014: No fresh, passing release Trivy scan for the dev merge parent")


def stable(merge, bundle):
    parents = git("show", "-s", "--format=%P", merge).split()
    if len(parents) != 2 or git("show", "-s", "--format=%s", merge) != "Merge branch 'dev'":
        return
    check_gate(parents[1])
    previous = stable_versions(tags("v*", "--merged", parents[0]))
    if previous:
        _, (major, minor, _) = max(previous, key=lambda x: x[1])
        version = f"{major}.{minor + 1}.0"
    else:
        version = git("show", f"{merge}:VERSION")
        if number(version)[2] != 0:
            raise SystemExit("MAKO-CI-0015: Initial stable version must end in .0")
    tag = "v" + version
    build = version_commit(merge, version)
    git("branch", "mako-stable-build", build)
    git("bundle", "create", bundle, "refs/heads/mako-stable-build", "^" + merge)
    outputs(tag=tag, build=build)


def weekly():
    created = api(f"actions/runs/{os.environ['GITHUB_RUN_ID']}")["created_at"]
    moment = cutoff(datetime.fromisoformat(created))
    day = moment.date().isoformat()
    reservation, publication = RESERVATION + day, PUBLISHED + day
    git("fetch", "origin", "--tags", "deps:refs/remotes/origin/deps", "main:refs/remotes/origin/main")
    if tags(publication):
        outputs(published="true")
        return
    if tags(reservation):
        state = json.loads(git("for-each-ref", "--format=%(contents)", f"refs/tags/{reservation}"))
        source, version = state["source"], state["version"]
        build = git("rev-parse", f"{reservation}^{{commit}}")
        if not SHA.fullmatch(source) or git("rev-parse", f"{build}^") != source:
            raise SystemExit("MAKO-CI-0016: Weekly reservation does not match the stored source")
    else:
        source = tip_at("origin/deps", moment)
        if not source or source == tip_at("origin/deps", moment - WEEK):
            print("No changes entered deps between Friday cutoffs")
            return
        pages = json.loads(gh("api", "--paginate", "--slurp", f"repos/{REPO}/releases?per_page=100"))
        published = (r["tag_name"] for page in pages for r in page
                     if not r["draft"] and not r["prerelease"] and r["published_at"]
                     and datetime.fromisoformat(r["published_at"]) <= moment)
        previous = stable_versions(published)
        if not previous:
            raise SystemExit("MAKO-CI-0017: A weekly release requires a stable version")
        _, series = max(previous, key=lambda x: x[1])
        used = [tag for tag in tags("v*") if re.fullmatch(r"v\d+\.\d+\.\d+", tag)]
        for tag in tags(RESERVATION + "*"):
            used.append(json.loads(git("for-each-ref", "--format=%(contents)", f"refs/tags/{tag}"))["version"])
        version = next_prerelease(series, used)
        build = version_commit(source, version)
        git("-c", "user.name=github-actions[bot]", "-c",
            "user.email=41898282+github-actions[bot]@users.noreply.github.com", "tag", "-a",
            reservation, "-m", json.dumps({"source": source, "version": version}), build)
        git("push", "origin", f"refs/tags/{reservation}")
    outputs(source=source, build=build, tag="v" + version, publication=publication, published="false")


if __name__ == "__main__":
    if sys.argv[1] == "stable":
        stable(*sys.argv[2:])
    else:
        weekly()
