# SPDX-License-Identifier: GPL-3.0-only
from datetime import datetime
import unittest
from unittest.mock import patch

from appimage_channel import IMAGE, choose
from release import cutoff, next_prerelease
from security import fixed_version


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

    @patch("security.published", side_effect=lambda _, version: version == "1.3.0")
    def test_only_a_released_cargo_fix_passes_verification(self, _):
        finding = {"PkgName": "example", "InstalledVersion": "1.1.0", "FixedVersion": "1.2.0, >=1.3.0"}
        self.assertEqual(fixed_version("cargo", finding), "1.3.0")
        self.assertIsNone(fixed_version("deb", finding))
