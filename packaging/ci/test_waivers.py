# SPDX-License-Identifier: GPL-3.0-only
import json
import os
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from security import report


class WaiverTests(unittest.TestCase):
    @patch("security.published", return_value=True)
    def test_release_reports_waived_blocker_and_rejects_remaining_blocker(self, _):
        def issue(advisory, package):
            return {"VulnerabilityID": advisory, "PkgName": package, "InstalledVersion": "1.0.0",
                    "Severity": "HIGH", "FixedVersion": "2.0.0"}

        def scan(issues, ignored=()):
            return json.dumps({"SchemaVersion": 2, "Results": [{
                "Target": "Cargo.lock", "Type": "cargo", "Packages": [{}, {}],
                "Vulnerabilities": issues,
                "ExperimentalModifiedFindings": ignored,
            }]})

        waived = issue("TEST-WAIVED", "package-a")
        blocker = issue("TEST-VERIFIED", "package-b")
        with TemporaryDirectory() as work:
            folder = Path(work)
            summary = folder / "summary"
            (folder / "source").write_text("exact-sha\n")
            (folder / "linux-packages.tsv").write_text("package-a\t1.0.0\npackage-b\t1.0.0\n")
            (folder / "repository.json").write_text(scan([waived, blocker]))
            ignored = [{"Type": "vulnerability", "Status": "ignored",
                        "Source": "scan-report/waivers.yaml", "Statement": "Compatibility fixture",
                        "Finding": waived}]
            (folder / "filtered.json").write_text(scan([blocker], ignored))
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
