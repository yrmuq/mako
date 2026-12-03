# SPDX-License-Identifier: GPL-3.0-only
"""Validate, copy and clean up temporary Trivy vulnerability waivers."""
import json
import re
import sys
from datetime import date, datetime, timedelta, timezone
from pathlib import Path, PurePosixPath

ADVISORY = re.compile(r"[A-Za-z0-9][A-Za-z0-9.-]{1,63}")


def scan_day():
    return datetime.now(timezone.utc).date()


def read(path):
    import yaml

    try:
        if path.is_symlink() or not path.is_file():
            raise ValueError("a waiver must be an ordinary file")
        document = yaml.safe_load(path.read_text())
        if not isinstance(document, dict) or set(document) != {"vulnerabilities"}:
            raise ValueError("expected a vulnerabilities list")
        if not isinstance(document["vulnerabilities"], list):
            raise ValueError("vulnerabilities must be a list")
        entries = []
        for entry in document["vulnerabilities"]:
            if not isinstance(entry, dict) or not isinstance(entry.get("id"), str) \
                    or not ADVISORY.fullmatch(entry["id"]):
                raise ValueError("invalid advisory ID")
            if not isinstance(entry.get("statement"), str) or not entry["statement"].strip():
                raise ValueError(f"{entry['id']} needs a reason")
            expiry = date.fromisoformat(str(entry.get("expired_at", "")))
            if expiry > scan_day() + timedelta(days=30):
                raise ValueError(f"{entry['id']} expires more than 30 days from today")
            paths, purls = entry.get("paths", []), entry.get("purls", [])
            if not isinstance(paths, list) or not isinstance(purls, list) or not (paths or purls):
                raise ValueError(f"{entry['id']} needs a path or package scope")
            if not all(isinstance(p, str) and p == PurePosixPath(p).as_posix()
                       and p != "." and not p.startswith("/") and ".." not in p.split("/")
                       and not any(c in p for c in "*?[\\") for p in paths):
                raise ValueError(f"{entry['id']} needs exact repository paths")
            if not all(isinstance(p, str) and p.startswith("pkg:") for p in purls):
                raise ValueError(f"{entry['id']} has a non-PURL package scope")
            entries.append({**entry, "expired_at": expiry.isoformat()})
        return entries
    except (OSError, ValueError, yaml.YAMLError) as error:
        raise SystemExit(f"MAKO-CI-0036: Invalid Trivy waiver file: {error}") from error


def retain(entries, observed):
    return [entry for entry in entries if entry["id"] in observed
            and date.fromisoformat(entry["expired_at"]) > scan_day()]


def write(path, entries):
    import yaml

    dated = [{**entry, "expired_at": date.fromisoformat(entry["expired_at"])}
             for entry in entries]
    path.write_text(yaml.safe_dump({"vulnerabilities": dated}, sort_keys=False))


if __name__ == "__main__":
    source, output = map(Path, sys.argv[1:])
    waivers = read(source)
    if waivers:
        (output / "waivers.yaml").write_bytes(source.read_bytes())
        (output / "waivers.json").write_text(json.dumps(waivers))
