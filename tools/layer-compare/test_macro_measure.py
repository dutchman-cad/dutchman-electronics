import math
import unittest
from macro_measure import outlines, radial_edges, signed_area


class MacroMeasurementTests(unittest.TestCase):
    def test_literal_square(self):
        name, points = outlines('%AMpad*4,1,4,1,0,0,1,-1,0,0,-1,1,0,0*%')[0]
        self.assertEqual(name, 'pad')
        self.assertEqual(signed_area(points), 2)
        measured = radial_edges(points, 1)
        self.assertEqual(measured['vertices'], 4)
        self.assertAlmostEqual(measured['max_chord_sag'], 1-math.sqrt(.5))

    def test_bad_count_and_closure(self):
        for primitive in ['4,1,3,1,0,0,1,-1,0,0,-1,1,0,0',
                          '4,1,2,1,0,0,1,-1,0,0']:
            with self.assertRaises(ValueError):
                outlines('%AMpad*'+primitive+'*%')

    def test_ring_bridge_cancels(self):
        outer = [(2,0),(0,2),(-2,0),(0,-2),(2,0)]
        inner = [(1,0),(0,-1),(-1,0),(0,1),(1,0)]
        self.assertEqual(signed_area(outer+inner+[outer[0]]), 6)
