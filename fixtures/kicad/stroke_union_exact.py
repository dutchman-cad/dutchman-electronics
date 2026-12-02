"""Analyze recorded CC0 capsule unions without a geometry library or KiCad source.

Run from any directory: python3 fixtures/kicad/stroke_union_exact.py
Use --test for small independent arithmetic checks. This is a diagnostic,
not the production renderer or a claim about KiCad's intersection algorithm.
"""
import json
import sys
import unittest
from fractions import Fraction
from pathlib import Path


def sub(a, b):
    return a[0] - b[0], a[1] - b[1]


def cross(a, b):
    return a[0] * b[1] - a[1] * b[0]


def at(a, direction, t):
    return a[0] + direction[0] * t, a[1] + direction[1] * t


def edges(ring):
    return zip(ring, ring[1:] + ring[:1])


def inside(point, ring):
    # Strict interior of a convex polygon, independent of its winding.
    signs = [cross(sub(b, a), sub(point, a)) for a, b in edges(ring)]
    return all(s > 0 for s in signs) or all(s < 0 for s in signs)


def boundary_vertices(rings):
    """Split convex input edges at exact intersections and retain exposed pieces.

    Keep collinear split points. We compare sets rather than ordered rings;
    this does not model writer seam selection or integer sweep operations.
    Inputs must overlap in area or be disjoint; shared opposing boundary
    edges of merely touching polygons are outside this diagnostic's scope.
    """
    out = set()
    for i, ring in enumerate(rings):
        for a, b in edges(ring):
            direction = sub(b, a)
            if direction == (0, 0):
                continue
            splits = {Fraction(0), Fraction(1)}
            for j, other in enumerate(rings):
                if i == j:
                    continue
                for c, end in edges(other):
                    v = sub(end, c)
                    denominator = cross(direction, v)
                    if denominator:
                        t = Fraction(cross(sub(c, a), v), denominator)
                        u = Fraction(cross(sub(c, a), direction), denominator)
                        if 0 <= t <= 1 and 0 <= u <= 1:
                            splits.add(t)
                    elif cross(sub(c, a), direction) == 0:
                        axis = 0 if direction[0] else 1
                        for p in (c, end):
                            t = Fraction(p[axis] - a[axis], direction[axis])
                            if 0 <= t <= 1:
                                splits.add(t)
            ordered = sorted(splits)
            for lo, hi in zip(ordered, ordered[1:]):
                midpoint = at(a, direction, (lo + hi) / 2)
                if not any(inside(midpoint, s) for j, s in enumerate(rings) if i != j):
                    out.update((at(a, direction, lo), at(a, direction, hi)))
    return out


def nearest(value):
    """Nearest integer, ties away from zero (no floating conversion)."""
    if value < 0:
        return -nearest(-value)
    return (value.numerator * 2 + value.denominator) // (2 * value.denominator)


def compare(vertices, reference, rounding):
    result = {tuple(rounding(x) for x in p) for p in vertices}
    return dict(vertices=len(result), shared=len(result & reference),
                missing=sorted(reference - result), extra=sorted(result - reference))


def measured():
    root = Path(__file__).resolve().parents[2]
    caps = json.loads((root / 'crates/dutchman-electronics/tests/kicad-caps-nm.json').read_text())
    observation = json.loads(Path(__file__).with_name('stroke_union_dot.json').read_text())
    rings = [[tuple(p) for p in cap['points']] for cap in caps]
    if len(rings) != 5 or any(len(r) != 20 for r in rings):
        raise ValueError('Expected the five recorded 20-vertex dot capsules')
    reference = {tuple(p) for p in observation['ring']}
    vertices = boundary_vertices(rings)
    return dict(exact_vertices=len(vertices), reference_vertices=len(reference),
                nearest=compare(vertices, reference, nearest),
                truncate=compare(vertices, reference, int))


class ArithmeticTests(unittest.TestCase):
    def test_rounding_signed_ties(self):
        self.assertEqual([nearest(Fraction(n, 2)) for n in (-3, -1, 1, 3)], [-2, -1, 1, 2])

    def test_containment_and_winding(self):
        outer = [(0, 0), (10, 0), (10, 10), (0, 10)]
        inner = [(2, 2), (4, 2), (4, 4), (2, 4)]
        self.assertEqual(boundary_vertices([outer, inner[::-1]]), set(outer))

    def test_fractional_crossings(self):
        horizontal = [(0, 0), (4, 0), (4, 1), (0, 1)]
        triangle = [(1, -1), (4, 3), (1, 3)]
        result = boundary_vertices([horizontal, triangle])
        self.assertIn((Fraction(7, 4), Fraction(0)), result)
        self.assertIn((Fraction(5, 2), Fraction(1)), result)
        self.assertEqual(len(result), 11)
        self.assertEqual(result, boundary_vertices([triangle[::-1], horizontal[::-1]]))

    def test_recorded_capsule_counterexample(self):
        result = measured()
        self.assertEqual((result['exact_vertices'], result['reference_vertices']), (39, 36))
        self.assertEqual((result['nearest']['shared'], result['truncate']['shared']), (28, 34))
        self.assertEqual(result['truncate']['missing'],
                         [(131283768, 184560180), (131595933, 184560180)])


if __name__ == '__main__':
    if sys.argv[1:] == ['--test']:
        unittest.main(argv=[sys.argv[0]])
    elif sys.argv[1:]:
        raise SystemExit('Usage: stroke_union_exact.py [--test]')
    else:
        print(json.dumps(measured(), indent=2))
