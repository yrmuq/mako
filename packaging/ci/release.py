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

from changes import program_changed, program_file
from version import number, write_version

WEEK = timedelta(days=7)
SHA = re.compile(r"[a-f0-9]{40}")
RESERVATION = "mako-weekly-reserved-"
PUBLISHED = "mako-weekly-published-"
REPO = os.environ.get("GITHUB_REPOSITORY")


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def gh(*args):
    return subprocess.check_output(["gh", *args], text=True)


def api(path):
    return json.loads(gh("api", f"repos/{REPO}/{path}"))


def paginated(path):
    return [json.loads(row) for row in gh("api", "--paginate", f"repos/{REPO}/{path}",
                                          "--jq", ".[] | @json").splitlines()]


def push_refs(*refs, token=None):
    env = os.environ.copy()
    if token:
        env["GH_TOKEN"] = token
    subprocess.run(["git", "-c", "http.https://github.com/.extraheader=", "-c", "credential.helper=",
                    "-c", "credential.helper=!gh auth git-credential", "push", "origin", *refs],
                   env=env, check=True)


def outputs(**values):
    with Path(os.environ["GITHUB_OUTPUT"]).open("a") as out:
        for key, value in values.items():
            out.write(f"{key}={value}\n")


def cutoff(created):
    created = created.astimezone(timezone.utc)
    friday = created.replace(hour=17, minute=0, second=0, microsecond=0)
    friday -= timedelta(days=(friday.weekday() - 4) % 7)
    return friday - WEEK if friday > created else friday


def main_at(at):
    events = paginated("activity?ref=refs/heads/main&direction=desc&per_page=100")
    head = api("git/ref/heads/main")["object"]["sha"]
    return activity_tip(events, at, head)


def activity_tip(rows, at, head):
    expected = head
    for row in rows:
        if row["after"] != expected:
            break
        if datetime.fromisoformat(row["timestamp"]) <= at and SHA.fullmatch(expected):
            return expected
        expected = row["before"]
    raise SystemExit("MAKO-CI-0039: Repository activity does not prove the main tip at the cutoff")


def tags(pattern, *args):
    return git("tag", "--list", pattern, *args).splitlines()


def stable_releases():
    return [release["tag_name"] for release in paginated("releases?per_page=100")
            if release["published_at"] and not release["draft"] and not release["prerelease"]
            and re.fullmatch(r"v\d+\.\d+\.\d+", release["tag_name"])]


def latest_stable():
    return max(stable_releases(), key=number, default="")


def next_patch(series, values):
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
    query = (f"actions/workflows/trivy.yml/runs?head_sha={source}"
             "&event=workflow_dispatch&status=success&per_page=30")
    for run in api(query)["workflow_runs"]:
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
    previous = max(set(stable_releases()) & set(tags("v*", "--merged", parents[0])),
                   key=number, default="")
    if not program_changed(parents[0], parents[1]) or not program_changed(
            previous or os.environ.get("BEFORE"), merge):
        print("Skipping a merge without releasable program changes")
        return
    check_gate(parents[1])
    if previous:
        major, minor, _ = number(previous)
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


def weekly_eligible(previous, source):
    # A feature merge can precede the cutoff even when its release never finished.
    for commit in git("rev-list", "--first-parent", f"{previous}..{source}").splitlines():
        paths = {p for p in git("diff", "--no-renames", "--name-only", f"{commit}^", commit).splitlines()
                 if program_file(p)}
        if not paths:
            continue
        if not paths <= {"Cargo.toml", "Cargo.lock", "packaging/ci/rust-version",
                         "packaging/flatpak/io.github.yrmuq.mako.yml", "packaging/appimage/build.sh"}:
            return False
        prs = api(f"commits/{commit}/pulls")
        if not any(pr.get("merged_at") and pr["merge_commit_sha"] == commit and pr["base"]["ref"] == "main"
                   and (pr["user"]["login"] in {"dependabot[bot]", "renovate[bot]"}
                        or (pr["user"]["login"] == "github-actions[bot]" and
                            pr["head"]["ref"] in {"automation/mako-tool-pins", "automation/mako-security-fixes"}))
                   for pr in prs):
            return False
    return True


def weekly():
    created = api(f"actions/runs/{os.environ['GITHUB_RUN_ID']}")["created_at"]
    moment = cutoff(datetime.fromisoformat(created))
    day = moment.date().isoformat()
    reservation, publication = RESERVATION + day, PUBLISHED + day
    if tags(publication):
        print("This cutoff has already been published")
        return
    if tags(reservation):
        state = json.loads(git("for-each-ref", "--format=%(contents)", f"refs/tags/{reservation}"))
        source, version, previous = (state[key] for key in ("source", "version", "previous"))
        build = git("rev-parse", f"{reservation}^{{commit}}")
        if not SHA.fullmatch(source) or git("rev-parse", f"{build}^") != source:
            raise SystemExit("MAKO-CI-0016: Weekly reservation does not match the stored source")
    else:
        source = main_at(moment)
        previous = latest_stable()
        if not previous:
            raise SystemExit("MAKO-CI-0017: A weekly release requires a stable version")
        if not is_ancestor(previous, source):
            print("The latest stable release already covers this cutoff or is newer than its snapshot")
            return
        if not program_changed(previous, source):
            print("No releasable program changes at the cutoff")
            return
        if not weekly_eligible(previous, source):
            print("Skipping weekly patch: unpublished features or unverified changes")
            return
        used = set(stable_releases()) | {tag for tag in tags("v*") if re.fullmatch(r"v\d+\.\d+\.\d+", tag)}
        for tag in tags(RESERVATION + "*"):
            allocated = json.loads(git("for-each-ref", "--format=%(contents)", f"refs/tags/{tag}"))["version"]
            if not tags(PUBLISHED + tag.removeprefix(RESERVATION)) and number(allocated) > number(previous):
                print("An earlier weekly reservation is still pending")
                return
            used.add(allocated)
        version = next_patch(number(previous), used)
        build = version_commit(source, version)
        git("-c", "user.name=github-actions[bot]",
            "-c", "user.email=41898282+github-actions[bot]@users.noreply.github.com", "tag", "-a",
            reservation, "-m", json.dumps({"source": source, "version": version, "previous": previous}), build)
        push_refs(f"refs/tags/{reservation}", token=weekly_token())
    outputs(source=source, build=build, tag="v" + version, previous=previous, publication=publication)


def is_ancestor(ancestor, descendant):
    return subprocess.run(["git", "merge-base", "--is-ancestor", ancestor, descendant]).returncode == 0


def integrate_version(source, build, tag):
    git("fetch", "origin", "refs/heads/main:refs/remotes/origin/main")
    main = git("rev-parse", "origin/main")
    if not is_ancestor(source, main):
        raise SystemExit("MAKO-CI-0040: The release source is absent from main")
    if is_ancestor(build, main):
        return
    if main != source:
        git("checkout", "--detach", main)
        git("-c", "user.name=github-actions[bot]",
            "-c", "user.email=41898282+github-actions[bot]@users.noreply.github.com",
            "merge", "--strategy=ours", "--no-ff", "--no-commit", build)
        write_version(tag[1:])
        git("add", "VERSION", "Cargo.toml", "Cargo.lock")
        git("-c", "user.name=github-actions[bot]",
            "-c", "user.email=41898282+github-actions[bot]@users.noreply.github.com",
            "commit", "-m", f"Integrate version {tag[1:]} into main")
        build = git("rev-parse", "HEAD")
    push_refs(f"{build}:refs/heads/main")


def weekly_token():
    token = os.environ.get("MAKO_RELEASE_TOKEN")
    if not token:
        raise SystemExit("MAKO-CI-0052: The weekly Git tag token is unavailable")
    return token


def verify_release_source(source, build, tag):
    if tags(tag) and git("rev-parse", f"{tag}^{{commit}}") != build:
        raise SystemExit("MAKO-CI-0041: The release tag already points to a different commit")
    if git("rev-parse", f"{build}^") != source:
        raise SystemExit("MAKO-CI-0051: The release build does not match the verified source")
    latest = latest_stable()
    if latest and number(latest) > number(tag):
        raise SystemExit("MAKO-CI-0053: A newer stable release is already published")
    return latest


def prepare_publish(source, build, tag):
    latest = verify_release_source(source, build, tag)
    outputs(ready="true", deploy=str(latest != tag).lower())


def publish_version(source, build, tag, *, token=None):
    verify_release_source(source, build, tag)
    if not tags(tag):
        git("tag", tag, build)
        push_refs(f"refs/tags/{tag}", token=token)
    if git("rev-parse", f"{tag}^{{commit}}") != build:
        raise SystemExit("MAKO-CI-0041: The release tag already points to a different commit")
    subprocess.run(["sh", "packaging/ci/publish.sh", tag], check=True)
    integrate_version(source, build, tag)


def weekly_ready(source, tag, previous):
    latest = latest_stable()
    if latest != tag and not weekly_eligible(previous, source):
        print("Weekly reservation contains unverified changes")
        return False
    if latest not in {previous, tag}:
        print("The stable release changed after the weekly reservation")
        return False
    main = git("rev-parse", "origin/main")
    if not is_ancestor(source, main):
        raise SystemExit("MAKO-CI-0040: The reserved source is absent from main")
    if latest != tag and any(line == "Merge branch 'dev'" for line in
                             git("log", "--first-parent", "--format=%s", f"{source}..{main}").splitlines()):
        print("A feature release is pending on main")
        return False
    return True


def weekly_prepare_publish(source, build, tag, previous):
    if weekly_ready(source, tag, previous):
        prepare_publish(source, build, tag)


def weekly_publish(source, build, tag, previous, publication):
    if not weekly_ready(source, tag, previous):
        return
    token = weekly_token()
    publish_version(source, build, tag, token=token)
    if not tags(publication):
        git("tag", publication, build)
        push_refs(f"refs/tags/{publication}", token=token)
    outputs(published="true")


if __name__ == "__main__":
    {"stable": stable, "prepare-publish": prepare_publish, "stable-publish": publish_version,
     "weekly": weekly, "weekly-prepare-publish": weekly_prepare_publish,
     "weekly-publish": weekly_publish}[sys.argv[1]](*sys.argv[2:])
