# SPDX-License-Identifier: GPL-3.0-only
"""Classify program changes using the repository's shared release rules."""
import subprocess

NON_PROGRAM = (".github/", "docs/", "chit/", "assets/")
NON_PROGRAM_FILES = {"README.md", ".trivyignore.yaml", "renovate.json", "VERSION"}


def program_file(path):
    return path not in NON_PROGRAM_FILES and not path.startswith(NON_PROGRAM)


def program_changed(before, after):
    if before and set(before) != {"0"}:
        command = ["git", "diff", "--name-only", "--no-renames", "-z", before, after]
    else:
        command = ["git", "ls-tree", "-r", "--name-only", "-z", after]
    files = subprocess.check_output(command, text=True).split("\0")
    return any(program_file(path) for path in files if path)


if __name__ == "__main__":
    import os
    import sys

    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        before, source = sys.argv[1:]
        ahead = program_changed("origin/main", source)
        changed = not before or program_changed(before, source)
        print(f"program={str(ahead and changed).lower()}", file=out)
