"""We check signed difference exports independently of STEP classification."""
import importlib.util
import unittest

from difference_polygons import differences

AVAILABLE = importlib.util.find_spec('shapely') is not None


@unittest.skipUnless(AVAILABLE, 'requires Shapely')
class DifferenceTests(unittest.TestCase):
    def test_signed_pieces_preserve_holes_and_sort_by_area(self):
        from shapely.geometry import box, shape
        reference = box(0, 0, 4, 4).difference(box(1, 1, 2, 2))
        module = box(8, 0, 10, 1)
        def measure(a, b):
            measure.worst = dict(source=[0, 0], target=[8, 0])
            return 8., 7.
        report = differences(reference, module, measure)
        self.assertEqual([f['properties']['direction'] for f in report['features']],
                         ['missing', 'extra'])
        self.assertEqual([f['properties']['area_mm2'] for f in report['features']], [15, 2])
        self.assertEqual(len(shape(report['features'][0]['geometry']).interiors), 1)
        self.assertEqual(report['worst']['source'], [0, 0])
        self.assertEqual(report['hausdorff_mm'], 8.)

    def test_empty_layer_cannot_reuse_previous_witness(self):
        from shapely.geometry import box
        def measure(a, b):
            return None, None
        measure.worst = {'source': [99, 99]}
        report = differences(None, box(0, 0, 1, 1), measure)
        self.assertIsNone(report['worst'])
        self.assertIsNone(report['hausdorff_mm'])
        self.assertEqual(report['features'][0]['properties']['direction'], 'extra')

    def test_matching_polygons_have_no_difference_pieces(self):
        from shapely.geometry import box
        report = differences(box(0, 0, 1, 1), box(0, 0, 1, 1), lambda a, b: (0., 0.))
        self.assertEqual(report['features'], [])
        self.assertEqual(report['hausdorff_mm'], 0.)
