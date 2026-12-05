"""We check the measurement against both original CC0 X2 planes."""
from pathlib import Path
import unittest

from cutout_pullback import measure

ROOT = Path(__file__).resolve().parents[2]


class CutoutPullback(unittest.TestCase):
    def test_both_planes_have_the_same_circumscribed_cutout(self):
        folder = ROOT / 'crates/gerber/tests/boards/altium-all-features'
        measured = [measure(p.read_text()) for p in sorted(folder.glob('*Copper_Plane*'))]
        self.assertEqual(len(measured), 2)
        self.assertEqual(measured[0], measured[1])
        row = measured[0]
        self.assertAlmostEqual(row['grown_radius_max_mm'], 2.01526362, places=8)
        self.assertAlmostEqual(row['radial_excess_mm'], 0.00726362, places=8)
        self.assertEqual(row['sides'], 32)

    def test_different_pen_is_rejected(self):
        path = ROOT / ('crates/gerber/tests/boards/altium-all-features/'
                       'all-features_Copper_Plane_1.gbr')
        with self.assertRaises(ValueError):
            measure(path.read_text().replace('ADD39C,1.01600', 'ADD39C,1.00000'))
