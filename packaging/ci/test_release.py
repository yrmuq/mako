# SPDX-License-Identifier: GPL-3.0-only
from datetime import datetime
from pathlib import Path
from tempfile import TemporaryDirectory
import os
import unittest
from unittest.mock import patch

from appimage_channel import IMAGE, choose
from release import cutoff, next_prerelease
from security import covers_fix, fixed_version
from version import write_version


class ReleaseTests(unittest.TestCase):
    def test_friday_cutoff_is_fixed_when_a_job_starts_late(self):
        for start in ["2026-12-04T17:00:00+00:00", "2026-12-06T09:30:00+00:00",
                      "2026-12-11T16:59:59+00:00"]:
            self.assertEqual(cutoff(datetime.fromisoformat(start)).isoformat(),
                             "2026-12-04T17:00:00+00:00")

    def test_reserved_versions_stay_in_use(self):
        self.assertEqual(next_prerelease((0, 2, 0), ["v0.2.1", "0.2.7", "v0.1.12"]), "0.2.8")

    def test_appimage_channel_uses_numeric_versions_and_ignores_drafts(self):
        def release(tag, draft=False):
            return {"tag_name": tag, "draft": draft, "published_at": "2026-12-04T17:00:00Z",
                    "prerelease": not tag.endswith(".0"),
                    "assets": [{"name": IMAGE, "state": "uploaded"}]}
        releases = [release("v0.2.9"), release("v0.2.10"), release("v0.3.0", draft=True)]
        self.assertEqual(choose(releases)[0], "v0.2.10")
        self.assertEqual(choose(releases + [release("v0.3.0")])[0], "v0.3.0")

    def test_version_bump_keeps_dependency_versions(self):
        previous = Path.cwd()
        with TemporaryDirectory() as work:
            os.chdir(work)
            try:
                Path("Cargo.toml").write_text('[package]\nname = "mako"\nversion = "0.1.0"\n')
                Path("Cargo.lock").write_text('[[package]]\nname = "mako"\nversion = "0.1.0"\n'
                                             '[[package]]\nname = "crate"\nversion = "2.0.0"\n')
                write_version("0.2.0")
                self.assertIn('version = "0.2.0"', Path("Cargo.toml").read_text())
                self.assertIn('name = "mako"\nversion = "0.2.0"', Path("Cargo.lock").read_text())
                self.assertIn('name = "crate"\nversion = "2.0.0"', Path("Cargo.lock").read_text())
                self.assertEqual(Path("VERSION").read_text(), "0.2.0\n")
            finally:
                os.chdir(previous)

    @patch("security.published", side_effect=lambda _, version: version == "1.3.0")
    def test_only_a_released_cargo_fix_passes_verification(self, _):
        finding = {"PkgName": "example", "InstalledVersion": "1.1.0", "FixedVersion": "1.2.0, >=1.3.0"}
        self.assertEqual(fixed_version("cargo", finding), "1.3.0")
        self.assertIsNone(fixed_version("deb", finding))

    def test_existing_dependency_update_must_cover_the_fix(self):
        fixed = {("zip", "9.8.0")}
        self.assertTrue(covers_fix(fixed, "zip", "2.6.1", "9.0.5"))
        self.assertFalse(covers_fix(fixed | {("zip", "2.6.1")}, "zip", "2.6.1", "9.0.5"))
        self.assertFalse(covers_fix({("zip", "9.0.0")}, "zip", "2.6.1", "9.0.5"))
