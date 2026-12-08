"""We distinguish missing layers, geometric differences and ambiguous features."""
import importlib.util
import unittest
import eagle_crosscheck as ec


class MatchingTests(unittest.TestCase):
    def test_unique_and_ambiguous_centers(self):
        def feature(x, shape):
            return dict(x=x, y=0, geom=shape)
        measure = lambda a, b: (abs(a-b), 0)
        a = [feature(0, 1), feature(1, 1), feature(2, 1)]
        b = [feature(.009, 1.1), feature(1, 1), feature(1.001, 1)]
        self.assertEqual(ec.match_features(a, b, measure), dict(
            matched=1, unmatched_eagle=2, unmatched_reference=2,
            different_size_or_shape=1))


@unittest.skipUnless(importlib.util.find_spec('shapely'), 'requires Shapely')
class GeometryTests(unittest.TestCase):
    def test_shift_and_missing(self):
        from shapely.geometry import box
        a = {('copper', 'top', 0): dict(geom=box(0, 0, 1, 1))}
        b = {('copper', 'top', 0): dict(geom=box(.02, 0, 1.02, 1)),
             ('mask', 'bottom', 0): dict(geom=box(0, 0, 1, 1))}
        def distance(a, b):
            return (None, None) if a.is_empty or b.is_empty else (a.boundary.hausdorff_distance(b.boundary), 0)
        rows = ec.compare(a, b, distance)
        self.assertAlmostEqual(rows[0]['symmetric_difference_mm2'], .04)
        self.assertAlmostEqual(rows[0]['largest_boundary_distance_mm'], .02)
        self.assertTrue(rows[1]['missing_eagle'])
        self.assertIsNone(rows[1]['largest_boundary_distance_mm'])
