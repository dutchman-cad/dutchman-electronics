"""Circular-edge identity checks without optional geometry dependencies."""
import math
import unittest

from rims import arc_key, copper_rim_counts


def area(radius=1, center=(0, 0), start=0, end=0, ccw=True):
    ring = [[center[0]+radius*math.cos(i*math.tau/16),
             center[1]+radius*math.sin(i*math.tau/16)] for i in range(16)]
    return dict(outer=ring, holes=[], outer_arcs=[dict(
        center=center, radius=radius, **{'from': start, 'to': end}, ccw=ccw)])


def overlay(z, *areas):
    return dict(z=z, thickness=.035, areas=list(areas))


class RimTests(unittest.TestCase):
    def test_base_and_cap_on_both_sides(self):
        for side, heights in [('top', (1.51, 1.545)), ('bottom', (0, -.035))]:
            a = area()
            a['holes'] = [area(.375)['outer']]
            a['holes_arcs'] = [area(.375)['outer_arcs']]
            base, cap = [overlay(z, a) for z in heights]
            cap['thickness'] = .005
            base['side'] = cap['side'] = side
            self.assertEqual(copper_rim_counts([base, cap]), (2, 4))

    def test_distinct_centers_radii_and_intervals_survive(self):
        shapes = [area(), area(1.00001), area(center=(.00001, 0)),
                  area(start=0, end=8), area(start=8, end=0)]
        self.assertEqual(copper_rim_counts([overlay(0, *shapes), overlay(.035, *shapes)]), (5, 10))

    def test_same_height_multiplicity_survives(self):
        self.assertEqual(copper_rim_counts([overlay(0, area(), area()),
                                           overlay(.035, area())]), (2, 3))
        self.assertEqual(copper_rim_counts([overlay(0, area()), overlay(0, area())]), (2, 2))

    def test_same_height_with_different_thickness_survives(self):
        a, b = overlay(0, area()), overlay(0, area())
        b['thickness'] = .005
        self.assertEqual(copper_rim_counts([a, b]), (2, 2))

    def test_reversed_winding_and_full_circle_seam(self):
        a, b = area(start=1, end=5), area(start=5, end=1, ccw=False)
        self.assertEqual(arc_key(a['outer'], a['outer_arcs'][0]),
                         arc_key(b['outer'], b['outer_arcs'][0]))
        self.assertEqual(copper_rim_counts([overlay(0, area()),
                                           overlay(.035, area(start=5, end=5))]), (1, 2))

    def test_separated_heights_remain_distinct(self):
        self.assertEqual(copper_rim_counts([overlay(0, area()),
                                           overlay(.1, area())]), (2, 2))

    def test_polylines_are_not_promoted_to_arcs(self):
        a = area()
        del a['outer_arcs']
        self.assertEqual(copper_rim_counts([overlay(0, a)]), (0, 0))
