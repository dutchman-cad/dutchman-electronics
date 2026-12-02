"""Analyze recorded CC0 capsule unions without a geometry library or KiCad source.

Run from any directory: python3 fixtures/kicad/stroke_union_exact.py
Use --test for small independent arithmetic checks, or --search for the
bounded parameter sweep. This is a diagnostic,
not the production renderer or a claim about KiCad's intersection algorithm.
"""
import json
import math
import itertools
from functools import lru_cache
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
    # Strict ray-cast interior also supports intermediate, nonconvex unions.
    hit = False
    for a, b in edges(ring):
        direction = sub(b, a)
        delta = sub(point, a)
        if cross(direction, delta) == 0 and all(
                min(a[k], b[k]) <= point[k] <= max(a[k], b[k]) for k in (0, 1)):
            return False
        if (a[1] > point[1]) != (b[1] > point[1]):
            x = a[0] + Fraction((point[1] - a[1]) * direction[0], direction[1])
            if x > point[0]:
                hit = not hit
    return hit


def boundary_vertices(rings):
    """Split polygon edges at exact intersections and retain exposed pieces.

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



def load_dot():
    root = Path(__file__).resolve().parents[2]
    caps = json.loads((root / 'crates/dutchman-electronics/tests/kicad-caps-nm.json').read_text())
    ref = json.loads(Path(__file__).with_name('stroke_union_dot.json').read_text())
    return caps, {tuple(p) for p in ref['ring']}


def ordered(vertices):
    # All five capsules contain the dot center. Their union is star-shaped,
    # so polar ordering reconstructs this diagnostic's boundary, even after
    # tiny grid perturbations. This is not a general-purpose polygon solver.
    center = tuple(sum(p[k] for p in vertices) / len(vertices) for k in (0, 1))
    return sorted(vertices, key=lambda p: math.atan2(p[1] - center[1], p[0] - center[0]))


def clean(ring, merge=None, collinear=None):
    ring = list(dict.fromkeys(ring))
    changed = True
    while changed and len(ring) > 3:
        changed = False
        for i, p in enumerate(ring):
            a, b = ring[i - 1], ring[(i + 1) % len(ring)]
            near = merge is not None and sum(x*x for x in sub(p, a)) <= merge*merge
            ab, ap = sub(b, a), sub(p, a)
            length2 = sum(x*x for x in ab)
            dot = sum(x*y for x, y in zip(ap, ab))
            flat = (collinear is not None and length2 and 0 <= dot <= length2
                    and cross(ab, ap)**2 <= collinear*collinear*length2)
            if near or flat:
                ring.pop(i)
                changed = True
                break
    return ring


def capsule(cap, steps, stage):
    a, b = sorted((cap['a'], cap['b']))
    dx, dy = sub(b, a)
    length = math.hypot(dx, dy)
    angle = math.atan2(dy, dx)
    radius = cap['w'] / 2
    if stage == 'canonical':
        length = round(length)
    # Half-step samples plus the four exact tangent vertices.
    local = [(length, -radius)]
    local += [(length + radius*math.cos(-math.pi/2 + (i+0.5)*2*math.pi/steps),
               radius*math.sin(-math.pi/2 + (i+0.5)*2*math.pi/steps)) for i in range(steps//2)]
    local += [(length, radius), (0, radius)]
    local += [(radius*math.cos(math.pi/2 + (i+0.5)*2*math.pi/steps),
               radius*math.sin(math.pi/2 + (i+0.5)*2*math.pi/steps)) for i in range(steps//2)]
    local += [(0, -radius)]
    if stage == 'canonical':
        # Round offsets before adding the integer canonical center.
        local = [(round(x - length) + length if i <= steps//2+1 else round(x), round(y))
                 for i, (x, y) in enumerate(local)]
    out = []
    for x, y in local:
        u, v = x*math.cos(angle)-y*math.sin(angle), x*math.sin(angle)+y*math.cos(angle)
        if stage == 'canonical':
            u, v = round(u), round(v)
        out.append((Fraction(a[0] + u), Fraction(a[1] + v)))
    return out


def target_possible(ring, reference):
    # Cleanup only deletes vertices. Neither a short ring nor a ring missing
    # any target coordinate can become the exact 36-vertex target.
    points = set(ring)
    return len(points) >= len(reference) and reference <= points


def search():
    caps, reference = load_dot()
    tolerances = [None, 0, Fraction(1, 2), 1, 2, 5, 10]
    rounders = {'floor': math.floor, 'zero': int, 'nearest': nearest}
    modes = list(itertools.product(('floor', 'zero'), repeat=2)) + [('nearest', 'nearest')]
    best = None
    exact = []
    tested = 0
    count36 = 0
    best36 = None
    most_shared = None
    unique = set()
    groups = {}
    pruned_cleanup_settings = 0
    pruned_cap_variants = []
    duplicate_cap_variants = []
    sequential_inputs = set()

    @lru_cache(maxsize=4096)
    def cleaned_variants(ring):
        nonlocal pruned_cleanup_settings
        if not target_possible(ring, reference):
            pruned_cleanup_settings += len(tolerances)**2
            # Retain two inexpensive diagnostic comparisons even when the
            # entire final-cleanup grid is ruled out by the exact target.
            return [(None, None, ring), (None, 0, clean(ring, collinear=0))]
        return [(merge, flat, clean(ring, merge, flat))
                for merge, flat in itertools.product(tolerances, repeat=2)]

    def record(ring, config):
        nonlocal best, tested, count36, best36, most_shared
        tested += 1
        result = frozenset(ring)
        unique.add(result)
        shared = len(result & reference)
        error = len(result ^ reference)
        candidate = dict(config, vertices=len(result), shared=shared, difference=error)
        if most_shared is None or shared > most_shared['shared']:
            most_shared = candidate
        if len(result) == 36:
            count36 += 1
            if best36 is None or error < best36['difference']:
                best36 = dict(candidate, missing=sorted(reference-result), extra=sorted(result-reference))
        key = config['family']
        if key not in groups or error < groups[key]['difference']:
            groups[key] = candidate
        if best is None or error < best['difference']:
            best = dict(candidate, missing=sorted(reference-result), extra=sorted(result-reference))
        if result == reference:
            exact.append(candidate)

    @lru_cache(maxsize=16384)
    def union_cached(rings):
        return boundary_vertices(rings)

    # Compare the frozen caps with reconstructed variants before interpreting
    # any union result. A cap-count change is a hypothesis, not an observation.
    cap_checks = []
    variants = [('recorded', [[tuple(p) for p in c['points']] for c in caps])]
    for n in (8, 12, 16, 20, 24, 32):
        for stage in ('canonical', 'board'):
            rings = [capsule(c, n, stage) for c in caps]
            cap_checks.append(dict(steps=n, stage=stage,
                shared=[len({tuple(nearest(x) for x in p) for p in r} &
                            {tuple(p) for p in c['points']}) for r, c in zip(rings, caps)]))
            variants.append((f'{stage}-{n}', rings))

    for name, raw in variants:
        # Quantize vertices before union, or retain the sampled floating
        # values as exact binary rationals until after the union.
        for timing in ('before', 'after'):
            for mode in modes:
                for frame in ('world', 'anchor'):
                    origin = (0, 0) if frame == 'world' else tuple(caps[0]['a'])
                    def snap(p):
                        return tuple(rounders[m](Fraction(v-o))+o for v, o, m in zip(p, origin, mode))
                    rings = [[snap(p) for p in r] for r in raw] if timing == 'before' else raw
                    base = ordered({snap(p) for p in union_cached(tuple(tuple(r) for r in rings))})
                    for merge, flat, cleaned in cleaned_variants(tuple(base)):
                        record(cleaned, dict(family='batch', caps=name,
                            timing=timing, rounding=mode, frame=frame,
                            merge_nm=str(merge), collinear_nm=str(flat)))
        # All 120 left-fold orders of inputs consistent with the frozen caps. Snap every
        # intermediate crossing, preserving collinear points unless requested.
        print(f'completed batch {name}: {tested} configurations, best difference {best["difference"]}', file=sys.stderr, flush=True)
        signature = tuple(frozenset(r) for r in raw)
        observed = tuple(frozenset(tuple(p) for p in c['points']) for c in caps)
        if signature != observed:
            pruned_cap_variants.append(name)
            continue
        if signature in sequential_inputs:
            duplicate_cap_variants.append(name)
            continue
        sequential_inputs.add(signature)
        for mode in modes:
            for frame in ('world', 'anchor'):
                origin = (0, 0) if frame == 'world' else tuple(caps[0]['a'])
                def snap(p):
                    return tuple(rounders[m](Fraction(v-o))+o for v, o, m in zip(p, origin, mode))
                for intermediate in (None, 0, Fraction(1, 2), 1, 2, 5, 10):
                    cache = {}
                    def fold(order):
                        if order not in cache:
                            if len(order) == 1:
                                cache[order] = raw[order[0]]
                            else:
                                vertices = union_cached((tuple(fold(order[:-1])), tuple(raw[order[-1]])))
                                cache[order] = clean(ordered({snap(p) for p in vertices}),
                                                     intermediate, intermediate)
                        return cache[order]
                    for order in itertools.permutations(range(5)):
                        ring = fold(order)
                        for merge, flat, cleaned in cleaned_variants(tuple(ring)):
                            record(cleaned, dict(family='sequential',
                                caps=name, rounding=mode, frame=frame, order=order,
                                intermediate_nm=str(intermediate), merge_nm=str(merge),
                                collinear_nm=str(flat)))
                print(f'completed sequential {mode} {frame}: {tested} configurations, best difference {best["difference"]}', file=sys.stderr, flush=True)
    return dict(configurations=tested, unique_vertex_sets=len(unique), cap_checks=cap_checks,
                best=best, best_by_family=groups, most_shared=most_shared,
                count36_configurations=count36, best36=best36, exact_matches=exact,
                pruned_cleanup_settings=pruned_cleanup_settings,
                pruned_cap_variants=pruned_cap_variants,
                duplicate_cap_variants=duplicate_cap_variants,
                scope='Target-pruned batch variants; sequential orders of measured-cap-compatible inputs; no KiCad source' )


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

    def test_nonconvex_intermediate_union(self):
        ring = [(0, 0), (4, 0), (4, 1), (1, 1), (1, 4), (0, 4)]
        self.assertTrue(inside((Fraction(1, 2), 3), ring))
        self.assertFalse(inside((3, 3), ring))
        self.assertFalse(inside((1, 3), ring))
        self.assertTrue(inside((Fraction(1, 2), 3), ring[::-1]))

    def test_cleanup_distance_and_collinearity(self):
        ring = [(0, 0), (1, 0), (5, 0), (10, 0), (10, 10), (0, 10)]
        self.assertEqual(len(clean(ring)), 6)
        self.assertEqual(len(clean(ring, collinear=0)), 4)
        self.assertEqual(len(clean(ring, merge=1)), 5)
        bent = [(0, 0), (5, 1), (10, 0), (10, 10), (0, 10)]
        self.assertEqual(len(clean(bent, collinear=Fraction(1, 2))), 5)
        self.assertEqual(len(clean(bent, collinear=1)), 4)

    def test_canonical_caps_recover_observations(self):
        caps, _ = load_dot()
        for cap in caps:
            self.assertEqual(set(capsule(cap, 16, 'canonical')),
                             {tuple(p) for p in cap['points']})

    def test_signed_per_coordinate_grid(self):
        value = (Fraction(-3, 2), Fraction(3, 2))
        self.assertEqual(tuple(map(math.floor, value)), (-2, 1))
        self.assertEqual(tuple(map(int, value)), (-1, 1))
        self.assertEqual(tuple(map(nearest, value)), (-2, 2))

    def test_sequential_exact_union_without_snapping(self):
        caps, _ = load_dot()
        rings = [[tuple(p) for p in c['points']] for c in caps]
        result = rings[0]
        for ring in rings[1:]:
            result = ordered(boundary_vertices([result, ring]))
        self.assertEqual(set(result), boundary_vertices(rings))

    def test_exact_collinearity_erases_observed_one_nm_pair(self):
        caps, reference = load_dot()
        raw = boundary_vertices([[tuple(p) for p in c['points']] for c in caps])
        snapped = ordered({tuple(map(int, p)) for p in raw})
        result = set(clean(snapped, collinear=0))
        self.assertIn((131459358, 184781607), reference)
        self.assertNotIn((131459358, 184781607), result)
        self.assertEqual((len(result), len(result & reference)), (35, 33))

    def test_target_pruning_is_necessary_for_delete_only_cleanup(self):
        reference = {(0, 0), (1, 0), (1, 1), (0, 1)}
        self.assertFalse(target_possible([(0, 0), (1, 0), (1, 1)], reference))
        self.assertFalse(target_possible([(0, 0), (1, 0), (1, 1), (2, 2)], reference))
        self.assertTrue(target_possible(list(reference) + [(2, 2)], reference))
        self.assertTrue(target_possible(reference, reference))

    def test_recorded_capsule_counterexample(self):
        result = measured()
        self.assertEqual((result['exact_vertices'], result['reference_vertices']), (39, 36))
        self.assertEqual((result['nearest']['shared'], result['truncate']['shared']), (28, 34))
        self.assertEqual(result['truncate']['missing'],
                         [(131283768, 184560180), (131595933, 184560180)])


if __name__ == '__main__':
    if sys.argv[1:] == ['--test']:
        unittest.main(argv=[sys.argv[0]])
    elif sys.argv[1:] == ['--search']:
        print(json.dumps(search(), indent=2))
    elif sys.argv[1:]:
        raise SystemExit('Usage: stroke_union_exact.py [--test|--search]')
    else:
        print(json.dumps(measured(), indent=2))
