#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-only
set -eu

for attempt in 1 2; do
    git fetch origin refs/heads/dev:refs/remotes/origin/dev refs/heads/main:refs/remotes/origin/main >&2
    before=$(git rev-parse origin/dev)
    git checkout --detach "$before" >&2
    if git merge-base --is-ancestor origin/main HEAD; then
        exit 0
    fi
    if git merge-base --is-ancestor HEAD origin/main; then
        git merge --ff-only origin/main >&2
    elif ! git -c user.name='github-actions[bot]' \
        -c user.email='41898282+github-actions[bot]@users.noreply.github.com' \
        merge --no-ff origin/main -m "Merge branch 'main' into dev" >&2; then
        if git rev-parse --verify -q MERGE_HEAD >/dev/null; then
            git merge --abort
            echo "MAKO-CI-0018: Sync stopped because main conflicts with dev" >&2
            exit 0
        fi
        echo "MAKO-CI-0035: Could not start merging main into dev" >&2
        exit 1
    fi
    if git push origin HEAD:refs/heads/dev >&2; then
        printf 'before=%s\nsource=%s\n' "$before" "$(git rev-parse HEAD)" >> "$GITHUB_OUTPUT"
        exit 0
    fi
done
echo "MAKO-CI-0055: Could not push the synchronized dev branch after retry" >&2
exit 1
