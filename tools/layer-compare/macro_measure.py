"""We measure literal outline vertices in our CC0 Gerber exports.

This deliberately accepts only literal dark outlines, not macro expressions.
"""
import math
import re


def outlines(text):
    """Return (macro name, closed point list) for literal outline primitives."""
    result = []
    for name, body in re.findall(r'%AM([^*]+)\*(.*?)%', text, re.S):
        # KiCad passes the rotation as $1; one value used by every aperture of
        # the macro is substituted, anything else is refused.
        uses = set(re.findall(r'%ADD\d+' + re.escape(name) + r',([^*]*)\*%', text))
        if '$1' in body:
            if len(uses) != 1:
                raise ValueError('macro parameter used with several values')
            body = body.replace('$1', uses.pop())
        for primitive in body.replace('\n', '').split('*'):
            fields = primitive.strip().split(',')
            if fields[0] != '4':
                continue
            values = [float(v) for v in fields[1:]]
            if values[0] != 1 or values[-1] != 0:
                raise ValueError('expected dark unrotated literal outline')
            count = int(values[1])
            xy = values[2:-1]
            if count != values[1] or len(xy) != 2 * (count + 1):
                raise ValueError('outline count mismatch')
            points = list(zip(xy[::2], xy[1::2]))
            if points[0] != points[-1]:
                raise ValueError('outline is not closed')
            result.append((name, points))
    return result


def radial_edges(points, radius, tolerance=0.00001):
    """Measure unique circle samples and chords, excluding bridges and anchors.

    The center is the aperture origin. Signed midpoint sag is positive for an
    inscribed edge and negative if its midpoint lies outside the exact circle.
    Vertex excess identifies circumscribed samples separately from chord sag.
    """
    selected = {p for p in points if abs(math.hypot(*p) - radius) <= tolerance}
    edges = [(a, b) for a, b in zip(points, points[1:])
             if a in selected and b in selected and a != b]
    if not edges:
        raise ValueError('no chords at requested radius')
    radii = [math.hypot(*p) for p in selected]
    midpoints = [math.hypot((a[0]+b[0])/2, (a[1]+b[1])/2) for a,b in edges]
    return dict(vertices=len(selected), chords=len(edges),
                vertex_radius_min=min(radii), vertex_radius_max=max(radii),
                chord_midpoint_radius_min=min(midpoints),
                chord_midpoint_radius_max=max(midpoints),
                max_chord_sag=max(radii)-min(midpoints))


def signed_area(points):
    """Shoelace area also cancels a ring outline's doubled bridge."""
    return sum(a[0]*b[1]-b[0]*a[1] for a,b in zip(points,points[1:]))/2
