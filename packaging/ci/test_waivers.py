# SPDX-License-Identifier: GPL-3.0-only
import json
import os
import unittest
from datetime import date
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from security import report
from waivers import retain


class WaiverTests(unittest.TestCase):
    @patch("waivers.scan_day", return_value=date(2026, 12, 3))
    @patch("security.published", return_value=True)
    def test_release_reports_waived_blocker_and_rejects_remaining_blocker(self, *_):
        def issue(advisory, package):
            return {"VulnerabilityID": advisory, "PkgName": package, "InstalledVersion": "1.0.0",
                    "Severity": "HIGH", "FixedVersion": "2.0.0"}

        def scan(issues):
            return json.dumps({"SchemaVersion": 2, "Results": [{
                "Target": "Cargo.lock", "Type": "cargo", "Packages": [{}, {}],
                "Vulnerabilities": issues,
            }]})

        waived = issue("TEST-WAIVED", "package-a")
        blocker = issue("TEST-VERIFIED", "package-b")
        with TemporaryDirectory() as work:
            folder = Path(work)
            summary = folder / "summary"
            (folder / "source").write_text("exact-sha\n")
            (folder / "linux-packages.tsv").write_text("package-a\t1.0.0\npackage-b\t1.0.0\n")
            (folder / "repository.json").write_text(scan([waived, blocker]))
            (folder / "filtered.json").write_text(scan([blocker]))
            config = [{"id": "TEST-WAIVED", "paths": ["Cargo.lock"],
                       "statement": "Compatibility fixture", "expired_at": "2026-12-10"}]
            (folder / "waivers.json").write_text(json.dumps(config))
            with patch.dict(os.environ, {"GITHUB_STEP_SUMMARY": str(summary)}):
                with self.assertRaisesRegex(SystemExit, "findings: TEST-VERIFIED$"):
                    report(folder, "exact-sha", True)
            text = summary.read_text()
            self.assertIn("| HIGH | TEST-WAIVED | package-a |", text)
            self.assertIn("| HIGH | TEST-VERIFIED | package-b |", text)
            self.assertIn("| TEST-WAIVED | Compatibility fixture | 2026-12-10 |", text)

    @patch("waivers.scan_day", return_value=date(2026, 12, 3))
    def test_expired_and_disappeared_waivers_are_removed(self, _):
        active = {"id": "TEST-ACTIVE", "expired_at": "2026-12-10"}
        expired = {"id": "TEST-EXPIRED", "expired_at": "2026-12-03"}
        absent = {"id": "TEST-ABSENT", "expired_at": "2026-12-11"}
        self.assertEqual(retain([active, expired, absent], {"TEST-ACTIVE", "TEST-EXPIRED"}),
                         [active])
