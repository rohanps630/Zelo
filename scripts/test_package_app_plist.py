#!/usr/bin/env python3
"""P2-15 packaging tests: `scripts/package_app.sh` XML-escapes every
Info.plist value, and the generated plist parses back to the original
names. Deterministic; runs without Xcode (a shell stand-in binary)."""

import plistlib
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "package_app.sh"


def package(app_name: str, bundle_id: str = "org.zelo.test"):
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        binary = tmp_path / "zelo-test-bin"
        binary.write_text("#!/bin/sh\n")
        binary.chmod(0o755)
        dest = tmp_path / "Out.app"
        env = {"ZELO_APP_ICON": str(tmp_path / "missing.icns"), "PATH": "/usr/bin:/bin"}
        result = subprocess.run(
            ["bash", str(SCRIPT), str(binary), app_name, str(dest), bundle_id],
            capture_output=True,
            text=True,
            env=env,
        )
        assert result.returncode == 0, result.stderr
        plist_path = dest / "Contents" / "Info.plist"
        return plistlib.loads(plist_path.read_bytes())


class PlistEscaping(unittest.TestCase):
    def test_names_requiring_escaping_round_trip(self):
        names = [
            "A & B",
            "Ampersand & <angle>",
            "Quote \"name\"",
            "Apostrophe 'name'",
            "Combined & <both> \"quoted\" 'apostrophe'",
            "Zelo — Unicode ✓ 日本語",
            "Spaced  Name",
        ]
        for name in names:
            with self.subTest(name=name):
                plist = package(name)
                self.assertEqual(plist["CFBundleDisplayName"], name)
                self.assertEqual(plist["CFBundleName"], name)
                self.assertEqual(plist["CFBundleExecutable"], "zelo-test-bin")

    def test_bundle_identifier_round_trips(self):
        plist = package("Plain", bundle_id="org.zelo.a&b")
        self.assertEqual(plist["CFBundleIdentifier"], "org.zelo.a&b")


if __name__ == "__main__":
    unittest.main()
