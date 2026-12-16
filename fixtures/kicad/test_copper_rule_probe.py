"""Small standard-library checks for our controlled measurement inputs."""
import math
from pathlib import Path
import tempfile
import unittest

import copper_rule_probe as probe


class CopperProbeInputs(unittest.TestCase):
    def test_checked_in_boards_reproduce_exactly(self):
        checked_in = Path(__file__).resolve().parents[2] / 'crates/kicad-pcb/tests/boards'
        with tempfile.TemporaryDirectory() as folder:
            probe.write(Path(folder))
            files = sorted(Path(folder).iterdir())
            self.assertEqual(len(files), 40)
            for path in files:
                self.assertEqual(path.read_bytes(), (checked_in / path.name).read_bytes())
                if path.suffix == '.txt':
                    self.assertTrue(path.read_text().startswith(probe.CC0))

    def test_generated_boards_have_balanced_forms(self):
        # These original inputs have no parentheses inside quoted strings.
        for c in probe.cases():
            depth = 0
            for ch in probe.render(c):
                depth += (ch == '(') - (ch == ')')
                self.assertGreaterEqual(depth, 0, c['name'])
            self.assertEqual(depth, 0, c['name'])

    def test_drill_pairs_keep_the_same_top_shape(self):
        cases = {c['name']: c for c in probe.cases()}
        for name, c in cases.items():
            if not name.endswith('-d0'):
                continue
            partner = cases[name[:-2] + 'd0.3']
            for field in ('shape', 'x', 'y', 'zone', 'ring'):
                self.assertEqual(c[field], partner[field])
            self.assertEqual(partner['drill'], 0.3)


if __name__ == '__main__':
    unittest.main()
