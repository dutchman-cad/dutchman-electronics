"""Small standard-library checks for our controlled measurement inputs."""
import math
from pathlib import Path
import tempfile
import unittest

import copper_rule_edges as edges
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

    def test_chord_controls_straddle_the_measured_threshold(self):
        for height in (0.001, 0.0029, 0.0031, 0.005):
            self.assertAlmostEqual(edges.segment_distance((0, -1-height), (-2, -1), (2, -1)), height)
        # Distance is to the segment, including its ends, not an infinite line.
        self.assertAlmostEqual(edges.segment_distance((2, 1), (0, 0), (1, 0)), math.sqrt(2))

    def test_seam_vertex_matches_keep_raw_indices(self):
        rings = [dict(points=[(0, 0), (0, 0.002504), (0, 0.21), (1, 1)])]
        matches = edges.endpoint_matches((0, 0.002504, 1.6), rings)
        self.assertEqual(len(matches), 1)
        self.assertEqual(matches[0]['vertex'], 1)
        self.assertEqual(matches[0]['neighbor_chord_distance_mm'], 0)
        self.assertEqual(edges.endpoint_matches((0.01, 0.002504, 1.6), rings), [])


if __name__ == '__main__':
    unittest.main()
