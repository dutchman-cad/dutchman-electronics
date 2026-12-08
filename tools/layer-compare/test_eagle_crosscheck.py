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


class EdgeJobTests(unittest.TestCase):
    def test_pinned_roles_and_hash_rejection(self):
        import csv
        import hashlib
        import json
        import tempfile
        from pathlib import Path
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            production = root / 'Edge' / 'Production'
            production.mkdir(parents=True)
            suffixes = ['GTL', 'GL2', 'GL3', 'GBL', 'GTS', 'GBS',
                        'GTO', 'GBO', 'GTP', 'GBP', 'GKO',
                        'TXT.0102', 'TXT.0115', 'TXT.0116']
            inventory = root / 'inventory.tsv'
            with inventory.open('w') as target:
                writer = csv.writer(target, delimiter='\t')
                for suffix in suffixes:
                    name = 'test-Panel.' + suffix
                    data = suffix.encode()
                    (production / name).write_bytes(data)
                    writer.writerow(['Edge', 'repo', 'commit', 'Production/' + name,
                                     hashlib.sha256(data).hexdigest()])
            job = ec.write_edge_job(root, root / 'staged', inventory)
            entries = json.loads(job.read_text())['FilesAttributes']
            self.assertEqual(len(entries), 14)
            roles = {e['FileFunction']: e for e in entries}
            self.assertEqual(roles['Soldermask,Top']['FilePolarity'], 'Negative')
            self.assertIn('Plated,1,3,PTH', roles)
            (production / 'test-Panel.GTL').write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError, 'hash mismatch'):
                ec.write_edge_job(root, root / 'bad', inventory)
            self.assertFalse((root / 'bad').exists())

@unittest.skipUnless(importlib.util.find_spec('shapely'), 'requires Shapely')
class ReaderGeometryTests(unittest.TestCase):
    def test_raw_regions_ignore_display_budget(self):
        import eagle_geometry as raw
        from shapely.geometry import box
        def contour(x):
            pts = [(x, 0), (x+1, 0), (x+1, 1), (x, 1), (x, 0)]
            return dict(segments=[dict(Line=dict(
                **{'from': dict(x=a[0], y=a[1]), 'to': dict(x=b[0], y=b[1])}))
                for a, b in zip(pts, pts[1:])])
        outcome = dict(board=dict(layers=[dict(kind='Copper', side='Top', position=None)],
            copper=[dict(Region=dict(layer=0, contour=contour(i), holes=[])) for i in range(3)],
            mask_openings=[], graphics=[], texts=[]))
        result, excluded = raw.layers(outcome, box(-1, -1, 4, 2))
        self.assertAlmostEqual(result[('copper', '1', 0)]['geom'].area, 3)
        self.assertEqual(excluded, dict(texts=0))

    def test_round_hole_dimensions(self):
        import eagle_geometry as raw
        g = raw.hole_geometry(dict(Round=dict(diameter=2)), dict(x=3, y=4))
        self.assertEqual(g.bounds, (2, 3, 4, 5))
