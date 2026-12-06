"""We keep the two different via connections in the original CC0 exports."""
from pathlib import Path
import importlib.util
import unittest

ROOT = Path(__file__).resolve().parents[2]


@unittest.skipUnless(importlib.util.find_spec('shapely'), 'requires Shapely')
class SlotEnd(unittest.TestCase):
    def test_slot_meets_isolated_via_on_inner_two(self):
        import slot_end
        folder = ROOT / 'crates/gerber/tests/boards/altium-all-features'
        rows = [slot_end.measure((folder / f'all-features_Copper_Plane_{i}.gbr').read_text())
                for i in (1, 2)]
        self.assertEqual(len(rows[1]['flash_intersections_mm']), 2)
        right = max(rows[1]['flash_intersections_mm'])
        self.assertAlmostEqual(right[0], 34.079873, places=5)
        self.assertAlmostEqual(right[1], 5.653126, places=5)
        self.assertNotEqual(rows[0]['flash_intersections_mm'], rows[1]['flash_intersections_mm'])
        self.assertAlmostEqual(rows[1]['old_package_slot_sag_mm'], .003770123, places=8)
        self.assertAlmostEqual(rows[1]['old_package_via_sag_mm'], .003168551, places=8)

    def test_nonintersecting_circles_are_rejected(self):
        import slot_end
        with self.assertRaises(ValueError):
            slot_end.circle_intersections((0, 0), 1, (3, 0), 1)
