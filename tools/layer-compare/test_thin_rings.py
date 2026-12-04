"""Independent checks of retained CC0 KiCad ring measurements."""
import json
import math
from pathlib import Path
import unittest
from unittest.mock import patch

import kicad_layers
import thin_rings


class ThinRingsTests(unittest.TestCase):
    def test_inner_circles_follow_polygon_corners_not_fixed_four_micrometers(self):
        evidence = Path(__file__).resolve().parents[2] / (
            'crates/dutchman-electronics/tests/data/kicad-copper-rule-evidence.json')
        probes = json.loads(evidence.read_text())['probes']
        offsets = []
        for width, inner, count in (('0.2', 1.1, 40), ('0.3', 1.05, 32), ('0.4', 1.0, 32)):
            radii = []
            for drill in ('0', '0.3'):
                record = probes[f'ring-w{width}-d{drill}']
                hole = next(r for r in record['rings'] if r['hole'] == 0)
                self.assertEqual(len(hole['points']), count)
                # A polygon circumscribed about r has corner radius r/cos(pi/n).
                predicted = inner / math.cos(math.pi / count)
                edge = next(e for w in record['top_wires'] for e in w['edges']
                            if e['kind'] == 'Circle' and inner < e['radius_mm'] < inner + .01)
                radii.append(edge['radius_mm'])
                self.assertAlmostEqual(radii[-1], predicted, delta=.000002)
                for x, y in hole['points']:
                    self.assertAlmostEqual(math.hypot(x-110, y+110), predicted, delta=.000002)
                points = hole['points']
                for a, b in zip(points, points[1:] + points[:1]):
                    ax, ay, bx, by = a[0]-110, a[1]+110, b[0]-110, b[1]+110
                    apothem = abs(ax*by-ay*bx) / math.hypot(bx-ax, by-ay)
                    self.assertAlmostEqual(apothem, inner, delta=.000002)
            self.assertEqual(*radii)
            offsets.append(radii[0] - inner)
        self.assertLess(offsets[0], .003402)
        self.assertGreater(offsets[1], .005079)
        self.assertGreater(offsets[2], .004838)

    def test_package_retains_sides_holes_and_separate_sheets(self):
        arc = dict(center=[110, -110], radius=1.1)
        area = dict(outer_arcs=[dict(arc, radius=1.3)], holes_arcs=[[arc]])
        copper = dict(kind='copper', side='top', z=1.6, areas=[area])
        manifest = dict(overlays=[copper, dict(copper, side='bottom', z=0),
                                  dict(copper, finish='gold'), dict(copper, kind='mask')])
        measured = thin_rings.package_edges(manifest)
        self.assertEqual([e['radius_mm'] for e in measured], [1.3, 1.1, 1.3, 1.1])
        self.assertEqual([e['role'] for e in measured], ['outer', 'hole-0'] * 2)
        self.assertEqual([e['side'] for e in measured], ['top'] * 2 + ['bottom'] * 2)

    def test_cli_selects_repeated_boards(self):
        with patch('sys.argv', ['kicad_layers.py', 'module', '--output', 'output',
                                '--board', 'ring-fit-20', '--board', 'ring-fit-30']), \
                patch.object(kicad_layers, 'run', return_value=0) as run:
            self.assertEqual(kicad_layers.main(), 0)
        self.assertEqual(run.call_args.kwargs['selected'], ['ring-fit-20', 'ring-fit-30'])
