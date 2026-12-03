"""Projected circular-edge counts for stacked KiCad copper overlays."""
from collections import Counter
import math


def arc_key(ring, arc):
    """Ignore winding and vertex numbering, but retain the actual arc interval.

    Six decimal places compare coordinates on a 0.000001 mm grid.
    Full circles have no seam; partial arcs retain endpoints and a midpoint
    to distinguish complementary arcs on the same supporting circle.
    """
    center, radius = arc['center'], arc['radius']
    circle = tuple(round(v, 6) for v in (*center, radius))
    start, end = arc['from'], arc['to']
    if start == end:
        return circle + ('full',)
    a, b = ring[start], ring[end]
    angle = math.atan2(a[1]-center[1], a[0]-center[0])
    stop = math.atan2(b[1]-center[1], b[0]-center[0])
    sweep = (stop-angle) % math.tau if arc['ccw'] else -((angle-stop) % math.tau)
    mid = (center[0]+radius*math.cos(angle+sweep/2),
           center[1]+radius*math.sin(angle+sweep/2))
    endpoints = sorted(tuple(round(v, 6) for v in p) for p in (a, b))
    return circle + ('arc', *endpoints, tuple(round(v, 6) for v in mid))


def copper_rim_counts(overlays):
    """Return projected and raw counts; repeated edges at one height survive.

    We take the maximum multiplicity at any one plane, rather than adding
    matching edges at touching base and raised pad planes. Layers/sides are grouped
    by the caller, and surface finish must already have been excluded.
    """
    planes = {}
    raw = 0
    for overlay in overlays:
        z, t = overlay['z'], overlay.get('thickness') or 0.0
        interval = (z-t, z) if overlay.get('side') == 'bottom' else (z, z+t)
        plane = planes.setdefault((z, *interval), Counter())
        for area in overlay['areas']:
            rings = [area['outer']] + area['holes']
            annotations = [area.get('outer_arcs', [])] + area.get('holes_arcs', [])
            for ring, arcs in zip(rings, annotations):
                for arc in arcs:
                    plane[arc_key(ring, arc)] += 1
                    raw += 1
    edges = {}
    for (z, lo, hi), plane in planes.items():
        for key, count in plane.items():
            heights = edges.setdefault(key, {})
            old_lo, old_hi, old_count = heights.get(z, (lo, hi, 0))
            heights[z] = (min(lo, old_lo), max(hi, old_hi), count+old_count)
    projected = 0
    for heights in edges.values():
        end, multiplicity = -math.inf, 0
        for lo, hi, count in sorted(heights.values()):
            if lo > end + 0.000001:
                projected += multiplicity
                multiplicity = 0
            multiplicity = max(multiplicity, count)
            end = max(end, hi)
        projected += multiplicity
    return projected, raw
