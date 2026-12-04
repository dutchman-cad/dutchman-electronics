"""Check measured counterexamples to proposed copper writer rules, without KiCad."""
import hashlib
import json
import math
from pathlib import Path
import unittest

from copper_rule_evidence import retained
from copper_rule_probe import cases, render

ROOT = Path(__file__).resolve().parents[2]
EVIDENCE = ROOT / 'crates/dutchman-electronics/tests/data/kicad-copper-rule-evidence.json'

# Independent, translated-coordinate evaluation of the existing silkscreen
# circle eligibility and first/earlier-middle/last fit. No production rule.
def circle(a,b,c):
 bx,by=b[0]-a[0],b[1]-a[1];cx,cy=c[0]-a[0],c[1]-a[1];d=2*(bx*cy-by*cx)
 if abs(d)<1e-14:return
 x=(cy*(bx*bx+by*by)-by*(cx*cx+cy*cy))/d;y=(bx*(cx*cx+cy*cy)-cx*(bx*bx+by*by))/d
 return (a[0]+x,a[1]+y,math.hypot(x,y))
def arc(p):
 c=circle(*p[:3])
 if not c or any(abs(math.dist(q,c[:2])-c[2])>0.001 for q in p[3:]):return
 ls=[math.dist(a,b) for a,b in zip(p,p[1:])]
 if any(x>5*ls[0] or x*5<ls[0] for x in ls):return
 sign=0
 for i,(a,b,c) in enumerate(zip(p,p[1:],p[2:])):
  cross=(b[0]-a[0])*(c[1]-b[1])-(b[1]-a[1])*(c[0]-b[0])
  if cross==0 or cross*sign<0:return
  sign=cross
  turn=abs((math.atan2(c[1]-b[1],c[0]-b[0])-math.atan2(b[1]-a[1],b[0]-a[0])+math.pi)%(2*math.pi)-math.pi)*180/math.pi
  if turn>46 or (turn>=30 and max(ls[i:i+2])>=0.1):return
 return circle(p[0],p[(len(p)-1)//2],p[-1])


class CopperRuleEvidence(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.probes = json.loads(EVIDENCE.read_text())['probes']

    def test_all_52_inputs_match_measured_hashes(self):
        self.assertEqual(len(self.probes), 52)
        for case in cases():
            record = self.probes[case['name']]
            self.assertEqual(record['version'], '10.0.8')
            self.assertEqual(hashlib.sha256(render(case).encode()).hexdigest(), record['source_sha256'])
            self.assertTrue(record['top_wires'])
            self.assertEqual('rings' in record, retained(case['name']))

    def test_pad_chords_survive_below_graphic_threshold(self):
        for bump in ('0.001', '0.0029', '0.0031', '0.005'):
            for kind in ('pad', 'graphic'):
                record = self.probes[f'chord-{bump}-{kind}']
                self.assertEqual(len(record['rings'][0]['points']), 5)
                edges = record['top_wires'][0]['edges']
                expected = 4 if kind == 'graphic' and float(bump) < 0.003 else 5
                self.assertEqual(len(edges), expected)
                self.assertTrue(all(e['kind'] == 'Line' for e in edges))

    def test_skipping_chords_still_cannot_fit_ring_circles(self):
        for width, count in (('0.2', 703), ('0.3', 741), ('0.4', 741)):
            record = self.probes[f'ring-w{width}-d0']
            points = record['rings'][1]['points']
            candidates = [c[2] for i in range(len(points))
                          for n in range(4, len(points) + 1)
                          if (c := arc([points[(i+k) % len(points)] for k in range(n)]))]
            self.assertEqual(len(candidates), count)
            fitted = next(e for w in record['top_wires'] for e in w['edges']
                          if e['kind'] == 'Circle' and e['sweep_rad'] < 6.283)
            if width == '0.2':
                self.assertLess(min(abs(r - fitted['radius_mm']) for r in candidates), 0.0001)
            else:
                self.assertGreater(min(candidates) - fitted['radius_mm'], 0.2)

    def test_drill_is_not_the_cause_of_wrong_outer_ring(self):
        for width in ('0.2', '0.3', '0.4'):
            def outer(name):
                return next(w['edges'] for w in self.probes[name]['top_wires']
                            if any(e['kind'] == 'Line' for e in w['edges']))
            self.assertEqual(outer(f'ring-w{width}-d0'), outer(f'ring-w{width}-d0.3'))
        base, shifted = outer('ring-w0.3-d0'), outer('custom-offset-drill')
        for a, b in zip(base, shifted):
            self.assertEqual(a['kind'], b['kind'])
            for key in ('start', 'end', 'center'):
                if key in a:
                    self.assertAlmostEqual(a[key][0] + 1.2, b[key][0], places=8)
                    self.assertAlmostEqual(a[key][1], b[key][1], places=8)
            if 'radius_mm' in a:
                self.assertAlmostEqual(a['radius_mm'], b['radius_mm'], places=8)

    def test_fitted_ring_holes_cross_outer_circles(self):
        # Independent containment check on retained KiCad 10.0.8 measurements.
        # The centered drill changes neither circle: we must not turn these
        # crossing wires into a target for a valid annular copper face.
        for width, expected in (('0.3', 0.235440), ('0.4', 0.132825)):
            for suffix in ('d0', 'd0.3'):
                record = self.probes[f'ring-w{width}-{suffix}']
                outer = next(e for w in record['top_wires'] for e in w['edges']
                             if e['kind'] == 'Circle' and e['sweep_rad'] < 6.283)
                hole = next(e for w in record['top_wires'] for e in w['edges']
                            if e['kind'] == 'Circle' and 1.0 < e['radius_mm'] < 1.06)
                excess = (math.dist(outer['center'], hole['center'])
                          + hole['radius_mm'] - outer['radius_mm'])
                self.assertAlmostEqual(excess, expected, delta=0.000001)

    def test_united_zone_polygon_does_not_describe_separate_pad_sheet(self):
        for suffix in ('d0', 'd0.3'):
            record = self.probes[f'zone-solid-{suffix}']
            self.assertEqual([len(r['points']) for r in record['rings']], [12])
            pad = next(w for w in record['top_wires'] if w['component'] == 'pad')
            self.assertAlmostEqual(pad['edges'][0]['radius_mm'], 1.349999, places=6)
            self.assertEqual(len(pad['edges']), 1)

    def test_size_sweep_counts_and_shape_edges(self):
        for shape, counts, kinds in (
            ('circle', (16, 24, 40, 48), ['Circle']),
            ('oval', (20, 28, 44, 52), ['Circle'] * 2 + ['Line'] * 2),
            ('roundrect', (20, 20, 32, 40), ['Circle'] * 4 + ['Line'] * 4),
            ('rect', (4, 4, 4, 4), ['Line'] * 4),
        ):
            for size, count in zip(('0.5', '1', '2.7', '4.3'), counts):
                for drill in ('d0', 'd0.3'):
                    record = self.probes[f'{shape}-{size}-{drill}']
                    self.assertEqual(record['raw_counts'][0][2], count)
                    self.assertEqual(sorted(e['kind'] for e in record['top_wires'][0]['edges']), sorted(kinds))


if __name__ == '__main__':
    unittest.main()
