"""We measure the slot/via meeting in our CC0 all-features X2 planes."""
import math

import gerber_planar


def circle_intersections(center, radius, other, other_radius):
    """We solve the two circle equations, before either circle becomes chords."""
    distance = math.dist(center, other)
    if not abs(radius - other_radius) < distance < radius + other_radius:
        raise ValueError('expected two circle intersections')
    along = (radius * radius - other_radius * other_radius + distance * distance) / (2 * distance)
    across = math.sqrt(radius * radius - along * along)
    dx, dy = ((other[i] - center[i]) / distance for i in (0, 1))
    return [(center[0] + along * dx - sign * across * dy,
             center[1] + along * dy + sign * across * dx) for sign in (-1, 1)]


def measure(text):
    """We retain the actual flashed boundaries and their local intersections."""
    from shapely.geometry import Point
    record = {}
    gerber_planar.read_layer(text, record)
    slot = [shape for at, _, shape in record['flashes'] if at == (34.1, 6.7)]
    via = [shape for at, _, shape in record['flashes'] if at == (34.0, 5.0)]
    if len(slot) != 1 or len(via) != 1:
        raise ValueError('expected one slot and one neighboring via flash')
    intersection = slot[0].boundary.intersection(via[0].boundary)
    points = [list(point.coords[0]) for point in intersection.geoms]
    center = (34.1 - 0.4 / math.sqrt(2), 6.7 - 0.4 / math.sqrt(2))
    witness = (34.063882, 5.651708)
    return dict(slot_end_center_mm=center, slot_end_radius_mm=0.808,
                via_center_mm=(34.0, 5.0),
                flash_intersections_mm=sorted(points),
                ideal_isolated_intersections_mm=circle_intersections(center, .808, (34, 5), .658),
                old_package_slot_sag_mm=.808 - math.dist(witness, center),
                old_package_via_sag_mm=.658 - math.dist(witness, (34, 5)),
                nearby_flashes=[dict(center_mm=at, function=function, bounds_mm=shape.bounds)
                                for at, function, shape in record['flashes']
                                if shape.distance(Point(34.1, 6.7)) < 1.2])
