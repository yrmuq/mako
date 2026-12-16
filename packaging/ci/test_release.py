# SPDX-License-Identifier: GPL-3.0-only
from datetime import datetime
from pathlib import Path
from tempfile import TemporaryDirectory
import hashlib
import os
import unittest
from unittest.mock import patch

from appimage_channel import verify
from changes import program_file
from dependency import crosses_major
from release import activity_tip, cutoff, next_patch, prepare_publish, weekly_eligible
from security import covers_fix, fixed_version
from version import write_version


class ReleaseTests(unittest.TestCase):
    def test_friday_cutoff_is_fixed_when_a_job_starts_late(self):
        for start in ["2026-12-04T17:00:00+00:00", "2026-12-06T09:30:00+00:00",
                      "2026-12-11T16:59:59+00:00"]:
            self.assertEqual(cutoff(datetime.fromisoformat(start)).isoformat(),
                             "2026-12-04T17:00:00+00:00")

    def test_reserved_versions_stay_in_use(self):
        self.assertEqual(next_patch((0, 2, 0), ["v0.2.1", "0.2.7", "v0.1.12"]), "0.2.8")

    def test_cutoff_uses_repository_push_time(self):
        old, middle, late = "a" * 40, "b" * 40, "c" * 40
        rows = [{"before": middle, "after": late, "timestamp": "2026-12-04T17:01:00Z"},
                {"before": old, "after": middle, "timestamp": "2026-12-04T17:00:00Z"}]
        at = datetime.fromisoformat("2026-12-04T17:00:00Z")
        self.assertEqual(activity_tip(rows, at, late), middle)
        with self.assertRaisesRegex(SystemExit, "does not prove"):
            activity_tip(rows[1:], at, late)

    def test_non_program_edits_do_not_require_a_build(self):
        for path in (".github/a.yml", "docs/errors.md", "chit/lore.md", "assets/chibi.png",
                     "README.md", ".trivyignore.yaml", "renovate.json", "VERSION"):
            self.assertFalse(program_file(path), path)
        self.assertTrue(program_file("Cargo.lock"))
        self.assertTrue(program_file("src/desktop.rs"))
        self.assertTrue(program_file("resources/bear-girl/builtin-body"))

    def test_grouped_major_updates_are_kept_for_manual_review(self):
        old = '[[package]]\nname = "foo"\nversion = "1.0.0"'
        self.assertFalse(crosses_major("Cargo.lock", old, old.replace("1.0.0", "1.1.0")))
        self.assertTrue(crosses_major("Cargo.lock", old, old.replace("1.0.0", "2.0.0")))
        old_action = "      - uses: actions/example@a # v1.0.0"
        self.assertFalse(crosses_major(".github/workflows/test.yml", old_action,
                                       old_action.replace("@a", "@b").replace("1.0.0", "1.1.0")))
        self.assertTrue(crosses_major(".github/workflows/test.yml", old_action,
                                      old_action.replace("@a", "@b").replace("1.0.0", "2.0.0")))

    def test_zero_major_cargo_compatibility(self):
        for old, new, review in [("0.3.8", "0.4.0", True), ("0.0.1", "0.0.2", True),
                                 ("0.3.8", "0.3.9", False), ("1.2", "1.3", False)]:
            for path, body in [("Cargo.toml", '[dependencies]\nfoo = "' + old + '"'),
                               ("Cargo.lock", '[[package]]\nname="foo"\nversion="' + old + '"')]:
                self.assertEqual(crosses_major(path, body, body.replace(old, new)), review)
        self.assertFalse(covers_fix({("zip", "0.4.0")}, "zip", "0.3.0", "0.3.2"))

    @patch("release.api")
    @patch("release.git")
    def test_unpublished_merge_cannot_be_a_weekly_patch(self, git, api):
        git.side_effect = ["feature\ndependency", "src/game.rs"]
        self.assertFalse(weekly_eligible("v0.8.0", "tip"))
        api.assert_not_called()
        git.side_effect = ["change", "Cargo.lock"]
        api.return_value = []
        self.assertFalse(weekly_eligible("v0.8.0", "tip"))
        git.side_effect = ["change", "Cargo.lock"]
        api.return_value = [dict(merged_at="today", merge_commit_sha="change", base={"ref": "main"},
                                 user={"login": "dependabot[bot]"})]
        self.assertTrue(weekly_eligible("v0.8.0", "tip"))

    @patch("release.outputs")
    @patch("release.git", side_effect=["v0.8.1", "other"])
    def test_existing_tag_conflict_prevents_deployment(self, _, outputs):
        with self.assertRaisesRegex(SystemExit, "MAKO-CI-0041"):
            prepare_publish("source", "build", "v0.8.1")
        outputs.assert_not_called()

    def test_zsync_needs_the_entire_table_including_the_partial_block(self):
        with TemporaryDirectory() as work:
            image = Path(work, "test.AppImage")
            data = b"x" * 2049
            image.write_bytes(data)
            control = Path(work, "test.zsync")
            digest = hashlib.sha1(data, usedforsecurity=False).hexdigest()
            header = (f"zsync: 0.6.2\nLength: 2049\nFilename: test.AppImage\nURL: test\nSHA-1: {digest}\n"
                      "Blocksize: 2048\nHash-Lengths: 2,2,5\n\n").encode()
            for size in (0, 7, 13, 15):
                control.write_bytes(header + bytes(size))
                with self.assertRaisesRegex(SystemExit, "MAKO-CI-0066"):
                    verify(image, control, "test")
            control.write_bytes(header + bytes(14))
            verify(image, control, "test")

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
