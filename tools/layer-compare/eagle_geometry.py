"""Neutral reader geometry, independent of package overlay drawing limits.

Curves use 1024 segments per circle; no registration or coordinate fitting.
Text is excluded explicitly because font drawing is outside this measurement.
"""
import math
from collections import defaultdict


def xy(p):
    return p['x'], p['y']


def points(contour):
    out = []
    for segment in contour['segments']:
        kind, s = next(iter(segment.items()))
        if kind == 'Line':
            run = [xy(s['from']), xy(s['to'])]
        else:
            start, end = s['start_deg'], s['end_deg']
            sweep = ((start-end) if s['clockwise'] else (end-start)) % 360 or 360
            sweep *= -1 if s['clockwise'] else 1
            n = max(1, math.ceil(abs(sweep) / 360 * 1024))
            x, y = xy(s['center'])
            run = [(x+s['radius']*math.cos(math.radians(start+sweep*i/n)),
                    y+s['radius']*math.sin(math.radians(start+sweep*i/n))) for i in range(n+1)]
        out.extend(run if not out else run[1:])
    return out


def area(contour, holes=()):
    from shapely.geometry import Polygon
    return Polygon(points(contour), [points(h) for h in holes])


def pad(s):
    from shapely.geometry import Point, box
    from shapely import affinity
    w, h = s['size_x'], s['size_y']
    shape = s['shape']
    radius = 0
    if shape == 'Round':
        geom = affinity.scale(Point(0, 0).buffer(1, quad_segs=256), w/2, h/2)
    else:
        if shape == 'Oval':
            radius = min(w, h)/2
        elif isinstance(shape, dict):
            radius = min(w, h)*shape['RoundedRectangle']['radius_ratio']
        geom = box(-w/2+radius, -h/2+radius, w/2-radius, h/2-radius)
        if radius:
            # Degenerate center rectangles are lines or points.
            from shapely.geometry import LineString
            geom = LineString([(-w/2+radius, -h/2+radius), (w/2-radius, h/2-radius)]) if min(w, h) == 2*radius else geom
            geom = geom.buffer(radius, quad_segs=256)
    return affinity.translate(affinity.rotate(geom, s['rotation_deg'], origin=(0, 0)), *xy(s['at']))


def hole_geometry(hole, at, rotation=0):
    from shapely.geometry import Point, LineString, box
    from shapely import affinity
    kind, h = next(iter(hole.items()))
    angle = rotation + h.get('rotation_deg', 0)
    if kind == 'Round':
        geom = Point(0, 0).buffer(h['diameter']/2, quad_segs=256)
    elif kind == 'Square':
        r = h['side']/2
        geom = box(-r, -r, r, r)
    else:
        r = h['width']/2
        d = max(0, (h['length']-h['width'])/2)
        geom = LineString([(-d, 0), (d, 0)]).buffer(r, quad_segs=256)
    return affinity.translate(affinity.rotate(geom, angle, origin=(0, 0)), *xy(at))


def layers(outcome, domain):
    from shapely.geometry import Point, LineString, GeometryCollection
    from shapely.ops import unary_union
    board = outcome['board']
    stack = [i for i, l in enumerate(board['layers']) if l['kind'] in ('Copper', 'Plane') and l['side'] is not None]
    inner = [i for i, l in enumerate(board['layers']) if l['kind'] in ('Copper', 'Plane') and l['side'] is None and l['position'] is not None]
    stack = [i for i in stack if board['layers'][i]['side'] == 'Top'] + inner + [i for i in stack if board['layers'][i]['side'] == 'Bottom']
    keys = {i: ('copper', str(n+1), 0) for n, i in enumerate(stack)}
    piles = defaultdict(list)
    for key in keys.values():
        piles[key] = []
    for side in ('Top', 'Bottom'):
        piles[('mask', side.lower(), 0)] = []
    for item in board['copper']:
        kind, s = next(iter(item.items()))
        if kind == 'Track':
            geom = LineString([xy(s['from']), xy(s['to'])]).buffer(s['width']/2, quad_segs=256)
        elif kind == 'TrackArc':
            contour = dict(segments=[dict(Arc=dict(center=s['center'], radius=s['radius'], start_deg=s['start_deg'], end_deg=s['end_deg'], clockwise=False))])
            geom = LineString(points(contour)).buffer(s['width']/2, quad_segs=256)
        elif kind == 'Region':
            geom = area(s['contour'], s['holes'])
        elif kind == 'Pad':
            geom = pad(s)
        elif kind == 'PolygonPad':
            geom = unary_union([area(c) for c in s['shapes']])
        elif kind == 'Via':
            geom = Point(*xy(s['at'])).buffer(s['diameter']/2, quad_segs=256)
        else:
            raise ValueError('unhandled copper kind '+kind)
        targets = [s['layer']] if 'layer' in s else stack
        if kind == 'Via' and s['layers']:
            targets = [i for i in stack if s['layers'][0] <= i <= s['layers'][1]]
        if kind in ('Pad', 'PolygonPad') and s['hole']:
            targets = stack
        if kind in ('Pad', 'PolygonPad') and s['hole'] and s.get('plated') is False:
            # An unplated hole carries no copper; the reader models it as a pad the size
            # of the hole, which the package drill then removes. Keep its mask and drill.
            targets = []
        for i in targets:
            if i in keys:
                g = geom
                if kind in ('Pad', 'PolygonPad'):
                    overrides = dict(s['inner'])
                    if i in overrides:
                        g = unary_union([area(c) for c in overrides[i]])
                    elif board['layers'][i]['side'] == 'Bottom' and s['bottom'] is not None:
                        if kind == 'Pad':
                            shape, w, h = s['bottom']
                            g = pad(dict(s, shape=shape, size_x=w, size_y=h))
                        else:
                            g = unary_union([area(c) for c in s['bottom']])
                piles[keys[i]].append(g)
        if kind in ('Pad', 'PolygonPad', 'Via'):
            sides = targets or stack
            for n, side in enumerate(('Top', 'Bottom')):
                face = next((i for i in sides if board['layers'][i]['side'] == side), None)
                if face is None or s['tented'][n] is True or (kind == 'Via' and s['tented'][n] is None):
                    continue
                expansion = s['mask_expansion'][n]
                expansion = (board['solder_mask_expansion'] if board['solder_mask_expansion'] is not None else .1) if expansion is None else expansion
                piles[('mask', side.lower(), 0)].append(geom.buffer(expansion, quad_segs=256))
    drills = []
    for item in board['copper']:
        kind, s = next(iter(item.items()))
        hole = dict(Round=dict(diameter=s['drill'])) if kind == 'Via' else s.get('hole')
        if hole:
            drills.append(hole_geometry(hole, s['at'], s.get('rotation_deg', 0)))
    # Expose holes separately; never infer hole counts from connected copper.
    piles[('holes', 'all', 0)] = drills
    for opening in board['mask_openings']:
        piles[('mask', opening['side'].lower(), 0)].append(area(opening['contour'], opening['holes']))
    for item in board['graphics']:
        kind, s = next(iter(item.items()))
        if s['layer'] not in keys:
            continue
        if kind == 'Area':
            geom = area(s['contour'], s['holes'])
        elif kind == 'Line':
            geom = LineString([xy(s['from']), xy(s['to'])]).buffer(s['width']/2, quad_segs=256)
        elif kind == 'Path':
            geom = LineString(points(s['contour'])).buffer(s['width']/2, quad_segs=256)
        elif kind == 'Arc':
            contour = dict(segments=[dict(Arc=dict(center=s['center'], radius=s['radius'], start_deg=s['start_deg'], end_deg=s['end_deg'], clockwise=False))])
            geom = LineString(points(contour)).buffer(s['width']/2, quad_segs=256)
        else:
            raise ValueError('unhandled graphic '+kind)
        piles[keys[s['layer']]].append(geom)
    excluded = dict(texts=len(board['texts']))
    return {key: dict(geom=unary_union(parts).intersection(domain)) for key, parts in piles.items()}, excluded
