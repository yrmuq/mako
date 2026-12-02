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
if ! git merge --no-ff --no-commit origin/main >&2; then
    conflicts="$(git diff --name-only --diff-filter=U)"
    if [ "$conflicts" != VERSION ]; then
        echo "MAKO-CI-0018: $branch has merge conflicts outside VERSION: $conflicts" >&2
        exit 1
    fi
fi
git show origin/main:VERSION > VERSION
git add VERSION
git -c user.name='github-actions[bot]' \
    -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
    commit -m "Merge branch 'main' into $branch" >&2
git push origin "HEAD:refs/heads/$branch" >&2
git rev-parse HEAD
