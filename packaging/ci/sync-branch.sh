#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
set -eu

branch="${1:?branch}"
case "$branch" in
    dev|deps) ;;
    *) exit 2 ;;
esac
git fetch origin "refs/heads/$branch:refs/remotes/origin/$branch" refs/heads/main:refs/remotes/origin/main >&2
git checkout --detach "origin/$branch" >&2
if git merge-base --is-ancestor origin/main HEAD; then
    git rev-parse HEAD
    exit 0
fi
if git merge-base --is-ancestor HEAD origin/main; then
    git merge --ff-only origin/main >&2
else
    export GIT_AUTHOR_NAME='github-actions[bot]'
    export GIT_AUTHOR_EMAIL='41898282+github-actions[bot]@users.noreply.github.com'
    export GIT_COMMITTER_NAME="$GIT_AUTHOR_NAME" GIT_COMMITTER_EMAIL="$GIT_AUTHOR_EMAIL"
    if ! git merge --no-ff --no-commit origin/main >&2; then
        conflicts="$(git diff --name-only --diff-filter=U)"
        if [ -z "$conflicts" ]; then
            echo "MAKO-CI-0035: Could not start merging main into $branch" >&2
            exit 1
        fi
        if [ "$conflicts" != VERSION ]; then
            echo "MAKO-CI-0018: $branch has merge conflicts outside VERSION: $conflicts" >&2
            exit 1
        fi
    fi
    git show origin/main:VERSION > VERSION
    git add VERSION
    git commit -m "Merge branch 'main' into $branch" >&2
fi
git push origin "HEAD:refs/heads/$branch" >&2
git rev-parse HEAD
