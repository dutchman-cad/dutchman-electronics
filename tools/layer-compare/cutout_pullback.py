"""We measure the round cutout in our own Altium X2 plane exports.

The first region is the cutout, followed by its circular-pen edge strokes.
We reject other layouts rather than infer a circle from unrelated artwork.
"""
import math
import re


def measure(text):
    """We return millimeter measurements of the observed 32-sided cutout."""
    if '%FSLAX45Y45*%' not in text or '%MOMM*%' not in text:
        raise ValueError('expected millimeter 4.5 coordinates')
    region = text.split('G36*', 1)[1].split('G37*', 1)[0]
    if 'G02' in region or 'G03' in region:
        raise ValueError('expected straight cutout edges')
    x = y = 0.0
    points = []
    for xs, ys, _ in re.findall(r'(?:X(-?\d+))?(?:Y(-?\d+))?D0([12])\*', region):
        if xs:
            x = int(xs) / 100000
        if ys:
            y = int(ys) / 100000
        if (x, y) not in points:
            points.append((x, y))
    if len(points) != 34:
        raise ValueError('expected 32 corners and two collinear quadrant points')
    center = (46.5, 5.5)
    radii = [math.dist(p, center) for p in points]
    distances = []
    for a, b in zip(points, points[1:] + points[:1]):
        dx, dy = b[0] - a[0], b[1] - a[1]
        distances.append(abs(dx * (a[1] - center[1]) - dy * (a[0] - center[0]))
                         / math.hypot(dx, dy))
    if max(abs(d - 1.5) for d in distances) > 0.00001:
        raise ValueError('cutout edges do not circumscribe the recorded circle')
    pen = re.search(r'%ADD39C,([\d.]+)\*%', text)
    if pen is None or float(pen[1]) != 1.016:
        raise ValueError('expected the recorded 1.016 mm pull-back pen')
    return dict(center_mm=center, sides=32, recorded_vertices=len(points),
                nominal_radius_mm=1.5, pullback_mm=float(pen[1]) / 2,
                apothem_min_mm=min(distances), apothem_max_mm=max(distances),
                vertex_radius_max_mm=max(radii),
                grown_radius_max_mm=max(radii) + float(pen[1]) / 2,
                exact_grown_radius_mm=2.008,
                radial_excess_mm=max(radii) - 1.5)
