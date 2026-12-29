"""We prove bounded refill differences beside a zone's own tracks and vias.

We use the acceptance check's existing board facts and polygon geometry. We read no new format
fields and use no third-party geometry library.
"""

import math
from collections import defaultdict


OWN_NET_REFILL_NOTE = ("Where Altium left gaps around tracks and vias of this pour's own net, "
                       "KiCad fills them when it fills the zone again")
# Bounds on the proof's edges, edge pairs, and strip crossings. A limit keeps the result wrong.
MOST_EDGES = 200_000
MOST_WORK = 5_000_000
ROUNDING = 1e-9
# What the chords of two different outlines of one arc differ by, in millimeters.
CHORDS = 0.005
SMALLEST_PIECE = 0.002
NANOMETER = 0.000001
MATCH_GRID = 2
# Far beyond board dimensions; keep the arithmetic of hostile coordinates finite.
MOST_MM = 1_000_000


class Limit(ValueError):
    """We cannot prove containment within the work bound."""


def capsule(start, end, radius):
    """An inscribed polygon within `radius` of a segment, as closed edges.

    The round ends stay inside their circles. This deliberately rejects a thin rim rather
    than authorizing copper beyond the stated reach.
    """
    if (not math.isfinite(radius) or not 0 < radius <= MOST_MM
            or not all(math.isfinite(v) and abs(v) <= MOST_MM
                       for point in (start, end) for v in point)):
        return []
    angle = math.atan2(end[1] - start[1], end[0] - start[0])
    # Aim for a sag of 0.0002 mm, within a fixed bound on the number of edges.
    count = max(16, min(4096, math.ceil(math.pi / math.sqrt(0.0004 / radius))))
    points = [(center[0] + radius * math.cos(a), center[1] + radius * math.sin(a))
              for center, base in ((end, angle - math.pi / 2),
                                   (start, angle + math.pi / 2))
              for a in (base + math.pi * i / count for i in range(count + 1))]
    return list(zip(points, points[1:] + points[:1]))


def arc_error(start, middle, end, chords):
    """The largest sag between these chords and their three-point circular arc."""
    ux, uy = middle[0] - start[0], middle[1] - start[1]
    vx, vy = end[0] - start[0], end[1] - start[1]
    cross = abs(ux * vy - uy * vx)
    if not cross:
        return 0.0
    radius = math.dist(start, middle) * math.dist(middle, end) * math.dist(start, end) / (2 * cross)
    if not math.isfinite(radius) or not radius:
        return math.inf
    half_square = max(((math.dist(a, b) / 2) ** 2 for a, b in chords), default=0.0)
    return half_square / (radius + math.sqrt(max(0, radius * radius - half_square)))


def with_holes(contours):
    """One outer contour followed by holes, with consistent nonzero winding."""
    result = []
    for i, chords in enumerate(contours):
        area = sum(a[0] * b[1] - b[0] * a[1] for a, b in chords)
        if (area >= 0) != (i == 0):
            chords = [(b, a) for a, b in reversed(chords)]
        result.extend(chords)
    return result


def edges_of(groups):
    """Nonhorizontal edges, tagged by collection, with consistent winding for each outline."""
    edges, count = [], 0
    for group, outlines in enumerate(groups):
        for chords in outlines:
            count += len(chords)
            if count > MOST_EDGES:
                raise Limit('too many edges')
            for a, b in chords:
                if not all(math.isfinite(v) and abs(v) <= MOST_MM
                           for point in (a, b) for v in point):
                    raise Limit('coordinates outside the geometry bound')
            area = sum(a[0] * b[1] - b[0] * a[1] for a, b in chords)
            turn = 1 if area >= 0 else -1
            for a, b in chords:
                if a[1] == b[1]:
                    continue
                low, high = sorted((a, b), key=lambda p: p[1])
                slope = (high[0] - low[0]) / (high[1] - low[1])
                if not math.isfinite(slope):
                    raise Limit('nonfinite slope')
                edges.append((low[1], high[1], low[0], slope, group,
                              turn if b[1] > a[1] else -turn))
    return sorted(edges)


def edge_x(edge, y):
    return edge[2] + (y - edge[0]) * edge[3]


def levels_of(edges):
    """Strip boundaries at every endpoint and crossing, so edge order is fixed in a strip."""
    levels = {y for edge in edges for y in edge[:2]}
    active, work = [], 0
    for edge in edges:
        active = [other for other in active if other[1] > edge[0]]
        work += len(active)
        if work > MOST_WORK:
            raise Limit('too many edge pairs')
        for other in active:
            slope = edge[3] - other[3]
            if slope == 0:
                continue
            bottom, top = edge[0], min(edge[1], other[1])
            y = bottom - (edge_x(edge, bottom) - edge_x(other, bottom)) / slope
            if bottom < y < top:
                levels.add(y)
        active.append(edge)
    return sorted(levels)


class Work:
    """One budget shared by indexing and subdivision in an edge proof."""

    def __init__(self):
        self.left = MOST_WORK

    def take(self, count=1):
        self.left -= count
        if self.left < 0:
            raise Limit('too much edge proof work')


def allowances(zone):
    """How far lost and added copper may reach from an edge, from the zone's own settings.

    KiCad rounds the corners of a fill with half the minimum width as the radius: the tip of a
    square corner lies (sqrt(2) - 1) radii from the new edge. It rounds a gap around a square
    corner of another net with the clearance as the radius, where Altium keeps the gap square:
    the middle of that arc lies (1 - 1/sqrt(2)) radii from both sides of the square gap.
    An unknown setting allows only the difference between chords.
    """
    def known(name):
        value = zone.get(name)
        return value if value is not None and math.isfinite(value) and 0 < value <= MOST_MM else 0.0
    return (CHORDS + (math.sqrt(2) - 1) * known('min_width') / 2,
            CHORDS + (1 - math.sqrt(0.5)) * known('clearance'))


def segment_square(point, segment):
    a, dx, dy, inverse = segment
    px, py = point[0] - a[0], point[1] - a[1]
    t = max(0.0, min(1.0, (px * dx + py * dy) * inverse))
    return (px - t * dx) ** 2 + (py - t * dy) ** 2


class Near:
    """We prove whole convex strip pieces lie within `edge` of one segment.

    The grid only finds candidates. Acceptance needs all four corners within the same
    segment's capsule, which is convex. Subdivision never authorizes an unproven piece.
    """

    CELL = 0.5

    def __init__(self, outlines, work, edge):
        self.edge = edge
        self.grid = defaultdict(list)
        self.work = work
        for chords in outlines:
            for a, b in chords:
                dx, dy = b[0] - a[0], b[1] - a[1]
                square = dx * dx + dy * dy
                segment = (a, dx, dy, 1 / square if square else 0.0)
                count = max(1, math.ceil(math.sqrt(square) / self.CELL))
                work.take(count)
                seen = set()
                for i in range(count):
                    p = (a[0] + dx * i / count, a[1] + dy * i / count)
                    q = (a[0] + dx * (i + 1) / count, a[1] + dy * (i + 1) / count)
                    xs = range(math.floor((min(p[0], q[0]) - edge) / self.CELL),
                               math.floor((max(p[0], q[0]) + edge) / self.CELL) + 1)
                    ys = range(math.floor((min(p[1], q[1]) - edge) / self.CELL),
                               math.floor((max(p[1], q[1]) + edge) / self.CELL) + 1)
                    for x in xs:
                        for y in ys:
                            work.take()
                            seen.add((x, y))
                for cell in seen:
                    self.grid[cell].append(segment)

    def candidates(self, point):
        return self.grid.get((math.floor(point[0] / self.CELL),
                              math.floor(point[1] / self.CELL)), ())

    def covers(self, piece):
        pending = [piece]
        while pending:
            self.work.take()
            x0, x1, X0, X1, low, high = pending.pop()
            corners = ((x0, low), (x1, low), (X0, high), (X1, high))
            center = ((x0 + x1 + X0 + X1) / 4, (low + high) / 2)
            proven = False
            for segment in self.candidates(center):
                self.work.take()
                if all(segment_square(c, segment) <= self.edge * self.edge for c in corners):
                    proven = True
                    break
            if proven:
                continue
            # An uncovered corner disproves containment; it never proves acceptance.
            for corner in corners:
                candidates = self.candidates(corner)
                self.work.take(len(candidates))
                if not any(segment_square(corner, s) <= self.edge * self.edge for s in candidates):
                    return False
            width = max(x1 - x0, X1 - X0)
            height = high - low
            if max(width, height) <= SMALLEST_PIECE:
                return False
            if width >= height:
                a, b = (x0 + x1) / 2, (X0 + X1) / 2
                pending.extend(((x0, a, X0, b, low, high), (a, x1, b, X1, low, high)))
            else:
                a, b, mid = (x0 + X0) / 2, (x1 + X1) / 2, (low + high) / 2
                pending.extend(((x0, x1, a, b, low, mid), (a, b, X0, X1, mid, high)))
        return True


def addition_only(saved, again, boundary, reaches, own=(), allowed=(CHORDS, CHORDS)):
    """Return (problem, changed) for five unions of closed outlines.

    We prove lost fill remains in the refill or own-net pad/via copper, or within
    `allowed[0]` of their edges. Additions need the reach, or lie within `allowed[1]` of reach
    or saved-fill edges. Outside the zone outline only KiCad's whole nanometers are forgiven.
    """
    try:
        edges = edges_of((saved, again, boundary, reaches, own))
        levels = levels_of(edges)
        work = Work()
        lost_edges = added_edges = None
        active, taken, changed = [], 0, False
        for bottom, top in zip(levels, levels[1:]):
            while taken < len(edges) and edges[taken][0] <= bottom:
                active.append(edges[taken])
                taken += 1
            active = [edge for edge in active if edge[1] > bottom]
            work.take(len(active))
            middle = (bottom + top) / 2
            crossings = sorted(((edge_x(edge, middle), edge) for edge in active),
                               key=lambda c: c[0])
            winding, previous = [0] * 5, None
            for x, edge in crossings:
                if previous is not None and x - previous[0] > ROUNDING:
                    old, new, within, reach, present = (v != 0 for v in winding)
                    if old != new:
                        changed = True
                        piece = (edge_x(previous[1], bottom), edge_x(edge, bottom),
                                 edge_x(previous[1], top), edge_x(edge, top), bottom, top)
                        if old and not new and not present:
                            if lost_edges is None:
                                lost_edges = Near([*again, *own], work, allowed[0])
                            if not lost_edges.covers(piece):
                                return 'the refill loses saved copper', True
                        if new and not old:
                            if not within and min(x - previous[0], top - bottom) > NANOMETER:
                                return 'the refill adds copper outside the zone outline', True
                            if not reach:
                                if added_edges is None:
                                    added_edges = Near([*reaches, *saved], work, allowed[1])
                                if not added_edges.covers(piece):
                                    return 'the refill adds copper beyond its own-net tracks and vias', True
                winding[edge[4]] += edge[5]
                previous = x, edge
        return None, changed
    except Limit as error:
        return f'not measured, {error}', True


def refill_reaches(written, layer, net, zone, geometry):
    """Inscribed bounds around this zone's own tracks and vias, on this layer only.

    A track gets half its width plus clearance. A via gets half its layer's diameter plus
    the thermal gap; with no known gap we authorize only the via's disc. Pads authorize none.
    """
    clearance = zone.get('clearance')
    gap = (zone.get('thermal') or {}).get('gap') or 0.0
    if (clearance is None or not math.isfinite(clearance) or clearance < 0
            or not math.isfinite(gap) or gap < 0):
        return []
    reaches, count = [], 0

    def add(a, b, radius):
        nonlocal count
        chords = capsule(a, b, radius)
        count += len(chords)
        if count <= geometry.MOST_FILL_EDGES and chords:
            reaches.append(chords)

    tracks = geometry.children(written, 'segment') + geometry.children(written, 'arc')
    vias = geometry.children(written, 'via')
    if len(tracks) + len(vias) > geometry.MOST_FILL_EDGES:
        return []
    for track in tracks:
        if geometry.value(track, 'net', '') != net or geometry.value(track, 'layer') != layer:
            continue
        radius = float(geometry.value(track, 'width', 0)) / 2 + clearance
        start, end = (geometry.xy(geometry.children(track, name)[0]) for name in ('start', 'end'))
        middle = geometry.xy(geometry.children(track, 'mid')[0]) if track[0] == 'arc' else start
        if not all(math.isfinite(v) and abs(v) <= MOST_MM
                   for point in (start, middle, end) for v in point):
            continue
        outline = geometry.Outline()
        if track[0] == 'arc':
            geometry.arc_through(outline, start, middle, end)
            # Every capsule remains within reach of the curve, even on its concave side.
            radius -= arc_error(start, middle, end, outline.chords)
        else:
            outline.line(start, end)
        for a, b in outline.chords:
            add(a, b, radius)
            if count > geometry.MOST_FILL_EDGES:
                return []
    for at, radius in via_discs(written, layer, net, geometry):
        add(at, at, radius + gap)
        if count > geometry.MOST_FILL_EDGES:
            return []
    return reaches


def grid(number):
    if not math.isfinite(number) or abs(number) > MOST_MM:
        raise Limit('coordinates outside the geometry bound')
    return round(number / NANOMETER)


def contour_identity(chords):
    if len(chords) > MOST_EDGES:
        raise Limit('too many edges')
    return tuple(sorted(tuple(sorted(tuple(grid(v) for v in p) for p in (a, b)))
                        for a, b in chords))


def zone_identity(zone, geometry):
    """Edges and priority on the nanometer grid, independent of start and direction."""
    contours = tuple(sorted(contour_identity(geometry.file_outline(p).chords)
                            for p in geometry.children(zone, 'polygon')))
    layers = tuple(sorted(word for name in ('layer', 'layers')
                          for entry in geometry.children(zone, name) for word in entry[1:]))
    return (geometry.value(zone, 'net', ''), layers,
            grid(float(geometry.value(zone, 'priority', 0))), contours)


def fill_identity(zone, layer, geometry):
    """Saved edges on the nanometer grid, ignoring polygon order, start, and direction."""
    return tuple(sorted(contour_identity(f['outline'].chords)
                        for f in geometry.zone_fills(['kicad_pcb', zone]) if f['layer'] == layer))


def outlines_agree(old, new, work):
    """One-to-one contour matches, preserving every corner and edge at rounding boundaries."""
    if len(old) != len(new):
        return False
    work.take(sum(len(c) for c in old) + sum(len(c) for c in new))

    def agrees(a, b):
        if len(a) != len(b):
            return False
        if not a:
            return True
        a = [p for p, _ in a]
        b = [p for p, _ in b]

        def near(p, q):
            return all(abs(v - w) <= MATCH_GRID * NANOMETER + 1e-12 for v, w in zip(p, q))

        for start, point in enumerate(b):
            work.take()
            if near(a[0], point):
                for direction in (1, -1):
                    work.take(len(a))
                    if all(near(p, b[(start + direction * i) % len(b)])
                           for i, p in enumerate(a)):
                        return True
        return False

    used = set()
    for a in old:
        matches = []
        for i, b in enumerate(new):
            work.take()
            if agrees(a, b):
                matches.append(i)
        if len(matches) != 1 or matches[0] in used:
            return False
        used.add(matches[0])
    return True


def match_zones(old, new, geometry):
    """Each old zone must have exactly one new match, including across a grid boundary."""
    if len(old) != len(new) or len(old) * len(new) > 100_000:
        return None
    identities = [zone_identity(z, geometry) for z in new]
    work, used, paired = Work(), set(), []
    for zone in old:
        key = zone_identity(zone, geometry)
        outlines = [geometry.file_outline(p).chords for p in geometry.children(zone, 'polygon')]
        matches = []
        for i, candidate in enumerate(new):
            work.take()
            if key[:3] == identities[i][:3] and outlines_agree(outlines, [
                    geometry.file_outline(p).chords for p in geometry.children(candidate, 'polygon')], work):
                matches.append(i)
        if len(matches) != 1 or matches[0] in used:
            return None
        used.add(matches[0])
        paired.append((zone, new[matches[0]]))
    return paired


def own_copper(written, layer, net, geometry):
    """Only pads we already outline, and vias on this layer. We subtract no drill."""
    outlines, count = [], 0
    stack = geometry.copper_layers(written)
    work = Work()
    for part in geometry.children(written, 'footprint'):
        _, _, place = geometry.part_frame(part)
        for pad in geometry.children(part, 'pad'):
            work.take()
            if geometry.value(pad, 'net', '') != net:
                continue
            try:
                read = geometry.file_pad(pad, stack, place)
            except geometry.ParseError:
                # An unknown shape cannot authorize any loss.
                continue
            for outline in read['copper'].get(layer, []):
                count += len(outline.chords)
                if count > MOST_EDGES:
                    raise Limit('too many pad edges')
                outlines.append(outline.chords)
    for at, radius in via_discs(written, layer, net, geometry):
        chords = capsule(at, at, radius)
        count += len(chords)
        if count > MOST_EDGES:
            raise Limit('too many pad/via edges')
        outlines.append(chords)
    return outlines


def via_discs(written, layer, net, geometry):
    """The same layer span and diameter for present copper and for via reach."""
    stack = geometry.copper_layers(written)
    vias = geometry.children(written, 'via')
    if len(vias) > MOST_EDGES:
        raise Limit('too many vias')
    for via in vias:
        if geometry.value(via, 'net', '') != net:
            continue
        ends = [word for entry in geometry.children(via, 'layers') for word in entry[1:]]
        span = (stack[stack.index(ends[0]):stack.index(ends[-1]) + 1]
                if ends and ends[0] in stack and ends[-1] in stack else ends)
        if layer not in span:
            continue
        sizes = {entry[1]: float(geometry.value(entry, 'size', 0))
                 for padstack in geometry.children(via, 'padstack')
                 for entry in geometry.children(padstack, 'layer')}
        radius = sizes.get(layer, float(geometry.value(via, 'size', 0))) / 2
        yield geometry.xy(geometry.children(via, 'at')[0]), radius


def measured_additions(board_id, board, notes, written, refilled, geometry):
    """Per-net results of the bounded refill proof, matched to the exact noted neutral zones."""
    paths = {path for note in notes if note.get('message') == OWN_NET_REFILL_NOTE
             for path in note.get('paths', [])}
    if not paths:
        return {}
    groups = {}
    for zone_id, zone in board.get('zones', {}).items():
        if 'fill' not in zone:
            continue
        net = geometry.net_name(board, zone.get('net'))
        if not net:
            continue
        for layer in zone.get('layers', []):
            groups.setdefault((geometry.copper_name(board, layer), net), []).append((zone_id, zone))
    results = {}
    never = geometry.never_filled(written)
    before = [z for z in geometry.children(geometry.without_zones(written, never), 'zone')
              if not geometry.children(z, 'keepout')]
    after = [z for z in geometry.children(geometry.without_zones(refilled, never), 'zone')
             if not geometry.children(z, 'keepout')]
    for (layer, net), zones in groups.items():
        if not any(f'/boards/{board_id}/zones/{zone_id}' in paths for zone_id, _ in zones):
            continue
        old = [z for z in before if (net, layer) in geometry.zone_layers(['kicad_pcb', z])]
        new = [z for z in after if (net, layer) in geometry.zone_layers(['kicad_pcb', z])]
        named, problem, changed, names = {}, None, False, []
        # A note creates no new requirement when all saved fills stay exactly the same.
        if sorted((zone_identity(z, geometry), fill_identity(z, layer, geometry)) for z in old) == sorted(
                (zone_identity(z, geometry), fill_identity(z, layer, geometry)) for z in new):
            results[layer, net] = ([], None, False)
            continue
        # Ambiguous outlines or identities never authorize a change of another zone.
        if len(old) * len(zones) > 100_000:
            results[layer, net] = ([], 'not measured, too many zones', True)
            continue
        for zone_id, zone in zones:
            outlines = [geometry.neutral_outline(r) for r in zone.get('boundary', [])]
            if not outlines or None in outlines:
                continue
            want = [chord for o in outlines for chord in o.chords]
            matches = []
            for z in old:
                got = [chord for p in geometry.children(z, 'polygon')
                       for chord in geometry.file_outline(p).chords]
                tolerance = geometry.TOLERANCE + geometry.CHORD_PAIR
                if (got and grid(float(geometry.value(z, 'priority', 0))) == grid(zone.get('priority') or 0)
                        and geometry.off_edges(want, got, tolerance) is None
                        and geometry.off_edges(got, want, tolerance) is None):
                    matches.append(z)
            if len(matches) == 1:
                key = zone_identity(matches[0], geometry)
                named.setdefault(key, []).append((zone_id, zone))
        paired = match_zones(old, new, geometry)
        keys = [zone_identity(z, geometry) for z in old]
        if len(set(keys)) != len(keys) or paired is None:
            results[layer, net] = ([], 'a zone is missing, extra, or ambiguous', True)
            continue
        own = own_copper(written, layer, net, geometry)
        for z, filled_zone in paired:
            saved = [f['outline'].chords for f in geometry.zone_fills(['kicad_pcb', z])
                     if f['layer'] == layer]
            again = [f['outline'].chords for f in geometry.zone_fills(['kicad_pcb', filled_zone])
                     if f['layer'] == layer]
            if saved == again or outlines_agree(saved, again, Work()):
                continue
            match = named.get(zone_identity(z, geometry), [])
            if len(match) == 1 and f'/boards/{board_id}/zones/{match[0][0]}' not in paths:
                match = []
            # The matched refill outline is the written outline on KiCad's integer grid.
            # Using its rounded corners avoids subnanometer strips outside the old floats.
            boundary = [with_holes([geometry.file_outline(p).chords
                                    for p in geometry.children(filled_zone, 'polygon')])]
            reaches = (refill_reaches(written, layer, net, match[0][1], geometry)
                       if len(match) == 1 else [])
            other, differs = addition_only(saved, again, boundary, reaches, own,
                                           allowances(match[0][1]) if len(match) == 1
                                           else (CHORDS, CHORDS))
            changed |= differs
            if differs and len(match) != 1:
                other = 'no cause-specific note names this exact zone'
            if other:
                problem = other
                break
            if differs:
                names.append(match[0][0])
        results[layer, net] = (names, problem, changed)
    return results


def own_net_additions(board_id, board, notes, written, refilled, geometry):
    """An exhausted proof never grants permission to change copper."""
    try:
        return measured_additions(board_id, board, notes, written, refilled, geometry)
    except Limit as error:
        return {(layer, net): ([], f'not measured, {error}', True)
                for net, layer in geometry.zone_layers(written)}
