"""We check the documentation link checker against small trees in a temporary directory."""

import importlib.util
from pathlib import Path
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "check-doc-links.py"
SPEC = importlib.util.spec_from_file_location("check_doc_links", SCRIPT)
checker = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(checker)


class CheckDocLinks(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)

    def write(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def broken(self):
        return [(str(p), n) for p, n, _ in checker.check(self.root)]

    def test_valid_links_pass(self):
        self.write("README.md", "# Top\n[a](docs/a.md) [b](docs/a.md#the-heading--more) [c](#top)\n")
        self.write("docs/a.md", "# The heading, & more!\n[up](../README.md#top)\n")
        self.write("crates/x/README.md", "[doc](../../docs/a.md)\n")
        self.assertEqual(self.broken(), [])

    def test_missing_file_is_reported_with_line(self):
        self.write("README.md", "# Top\n\ntext [gone](docs/nope.md) here\n")
        self.assertEqual(self.broken(), [("README.md", 3)])

    def test_missing_heading_is_reported(self):
        self.write("README.md", "[x](docs/a.md#absent)\n")
        self.write("docs/a.md", "# Present\n")
        self.assertEqual(self.broken(), [("README.md", 1)])

    def test_reference_style_links(self):
        self.write("README.md", "[ok]: docs/a.md\n[bad]: docs/b.md\n")
        self.write("docs/a.md", "# A\n")
        self.assertEqual(self.broken(), [("README.md", 2)])

    def test_external_links_are_skipped(self):
        self.write("README.md", "[w](https://example.com/x.md#y) [m](mailto:a@b.c) [h](http://e.com)\n")
        self.assertEqual(self.broken(), [])

    def test_code_is_ignored(self):
        self.write("README.md", "`[x](missing.md)`\n```\n[y](missing.md)\n```\n")
        self.assertEqual(self.broken(), [])

    def test_duplicate_headings_get_numbered_anchors(self):
        self.write("README.md", "# Same\n# Same\n[a](#same) [b](#same-1) [c](#same-2)\n")
        self.assertEqual(self.broken(), [("README.md", 3)])

    def test_link_text_wrapped_across_lines(self):
        self.write("README.md", "see [a long\nlink](missing.md)\n")
        self.assertEqual(self.broken(), [("README.md", 2)])

    def test_main_exit_codes(self):
        self.write("README.md", "[a](missing.md)\n")
        self.assertEqual(checker.main(["x", str(self.root)]), 1)
        self.write("missing.md", "")
        self.assertEqual(checker.main(["x", str(self.root)]), 0)


if __name__ == "__main__":
    unittest.main()
