"""Regression tests for prose detection and protected input data."""
import importlib.util
from pathlib import Path
import tempfile
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / 'check-serial-comma.py'
SPEC = importlib.util.spec_from_file_location('serial_comma', SCRIPT)
CHECK = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECK)


class SerialCommaTests(unittest.TestCase):
    def test_missing_and_correct_lists(self):
        for conjunction in ('and', 'or'):
            for text in (f'a, b {conjunction} c',
                         f'tracks, round pads {conjunction} filled zones',
                         f'a resistor, a capacitor {conjunction} an inductor',
                         f'1, 2 {conjunction} 3 layers'):
                self.assertTrue(list(CHECK.missing(text)), text)
            for text in ('a', f'a {conjunction} b', f'a, b, {conjunction} c'):
                self.assertFalse(list(CHECK.missing(text)), text)

    def test_nonlists(self):
        for text in ('In ODB++, layers and steps describe the job.',
                     'At 1.5 mm, the ink and copper differ.',
                     'Read the board, then draw copper and mask.',
                     'Coordinates (1, 2) and (3, 4) stay fixed.',
                     'Pass 1, if enabled, reads copper and mask.'):
            self.assertFalse(list(CHECK.missing(text)), text)

    def test_markdown_wrapping_code_and_names(self):
        self.assertTrue(list(CHECK.missing(CHECK.markdown('`a`, `b` and `c`'))))
        self.assertTrue(list(CHECK.missing(CHECK.markdown('a, b\nand c'))))
        for fence in ('```', '~~~'):
            self.assertFalse(list(CHECK.missing(CHECK.markdown(
                f'{fence}text\na, b and c\n{fence}\n'))))
        self.assertFalse(list(CHECK.missing(CHECK.markdown(
            '[guide](https://example.invalid/a,b and c)'))))

    def test_rust_literals_and_comments(self):
        source = '''// "a, b and c"
/* outer /* "a, b or c" */ still a comment */
let c = '"';
let byte = b"a, b and c";
let one = "a, b and c";
let two = r##"a, b or c"##;
let three = "a, b \\
    and c";
'''
        strings = list(CHECK.rust_strings(source))
        self.assertEqual(len(strings), 3)
        self.assertTrue(all(list(CHECK.missing(s)) for _, s in strings))
        for offset, _ in strings:
            self.assertIn(source[offset], ('"', 'r'))

    def test_paths_exceptions_and_future_release_notes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            paths = ['README.md', 'docs/release-notes/0.4.1.md',
                     'crates/example/src/lib.rs', 'crates/example/tests/boards/README.md',
                     'crates/example/tests/fixtures/source.rs',
                     'crates/example/tests/open-hardware/README.md',
                     'docs/release-notes/0.3.1.md', 'docs/release-notes/0.1.4.md']
            for name in paths:
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text('"a, b and c"', encoding='utf-8')
            self.assertEqual(len(CHECK.check(root, [])), 3)
            allow = [{'path': 'README.md', 'text': 'a, b and c',
                      'reason': 'Verbatim external quotation.'}]
            self.assertEqual(len(CHECK.check(root, allow)), 2)
            # An exception for one quotation must not suppress a different list.
            (root / 'README.md').write_text('a, b and c; x, y or z', encoding='utf-8')
            errors = CHECK.check(root, allow)
            self.assertEqual(len(errors), 3)
            self.assertTrue(any('x, y or z' in error for error in errors))


if __name__ == '__main__':
    unittest.main()
