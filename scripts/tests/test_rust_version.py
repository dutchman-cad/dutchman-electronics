"""Every workflow names one Rust version, and we raise it on purpose.

A floating "stable" lets the clippy of a new Rust release block every pull request on the day it
comes out, and it builds a release with another compiler than the one that ran its tests.
"""
import re
import unittest
from pathlib import Path

WORKFLOWS = Path(__file__).parents[2] / ".github/workflows"
# Fuzzing needs a nightly compiler.
NIGHTLY = {"fuzz.yml"}


class RustVersion(unittest.TestCase):
    def test_every_workflow_names_the_same_version(self):
        found = {}
        for path in sorted(WORKFLOWS.glob("*.y*ml")):
            for version in re.findall(r"dtolnay/rust-toolchain@(\S+)", path.read_text("utf-8")):
                if version == "nightly" and path.name in NIGHTLY:
                    continue
                found.setdefault(version, set()).add(path.name)
        self.assertEqual(len(found), 1, found)
        version, files = found.popitem()
        self.assertRegex(version, r"^\d+\.\d+\.\d+$")
        self.assertLessEqual({"ci.yml", "release.yml"}, files)


if __name__ == "__main__":
    unittest.main()
