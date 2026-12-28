#!/usr/bin/env python3
"""Compare our written Circuit JSON with the boards it came from. Uses only the standard library.

  circuit_json_acceptance.py OUT_DIR DIR... [--known FILE] [--jobs N]

Each DIR holds NAME.circuit.json for each board, with its source and the notes of writing it:
NAME.source.json and NAME.notes.json, as the example `board_to_targets` of
crates/dutchman-electronics writes them through the `convert` command, or NAME.neutral.json and
NAME.report.json for a document written by hand. We read the elements straight from the file, by
position and never by their IDs, and share no code with the writer. OUT_DIR gets
circuit-json-acceptance.json and circuit-json-acceptance.md.
docs/neutral-format/circuit-json-acceptance.md explains each cell.

Exit code: 0 when nothing is wrong but the known differences, 1 when there is another one or a
known one is gone, 2 when the check itself broke.
"""
import argparse
from concurrent.futures import ProcessPoolExecutor
import hashlib
import json
import math
import os
from pathlib import Path, PurePosixPath
import re
import sys

from kicad_acceptance import (AREA_TOLERANCE, KICAD_EM_PER_SIZE, PAD_NET, ParseError, Shape,
                              TOLERANCE, TooMuchCopper, at_parts, cell_text, copper_groups,
                              evidence_of, find_shorts, kicad_text_size, near, neutral_holes,
                              neutral_openings, neutral_pads, open_count, pads, pair, placed,
                              rename_nets, segment_distance, short_text, source_connections,
                              source_nodes, the_board, turned, where, with_spot)

COLUMNS = ('nets', 'drills', 'pads', 'areas', 'outline', 'tracks', 'silkscreen', 'drawings',
           'paste', 'parts', 'mask', 'connections', 'shorts', 'keepouts', 'models',
           'references')
# The layers whose drawings are not silkscreen, and the elements that hold them.
SHEETS = ('courtyard', 'fabrication', 'mechanical')
ELEMENTS = {'courtyard': 'pcb_courtyard_', 'fabrication': 'pcb_fabrication_note_',
            'mechanical': 'pcb_note_'}
KNOWN = Path(__file__).with_name('circuit-json-known.json')
WORDS = ('right', 'noted', 'wrong', 'nothing to compare')
# An arc becomes chords this close to it, millimeters.
SAGITTA = 0.0001
# What two ways of drawing one arc as chords may add to a distance, millimeters.
CHORDS = 2 * SAGITTA
# Millimeters: a hole this much longer than wide is a slot, and a smaller pad has no copper.
NOTHING = 1e-6
# Where two edges cross, we cut a strip until the crossing holds less than this, in mm2.
CROSSING = 1e-6
# Bytes: the writer leaves out a footprint name longer than this.
NAME_BYTES = 256


# --- Shapes ---------------------------------------------------------------------------------
#
# A shape is a box or a drawing. A box has a center, a width, a height, a corner radius, and a
# turn, so it is also a circle, a slot, or an oval. A drawing is a list of closed contours, and a
# contour is a list of corners.

def box(x, y, width, height, radius=0.0, turn=0.0):
    return {'x': x, 'y': y, 'w': width, 'h': height, 'r': radius, 'turn': turn}


def circle(x, y, diameter):
    return box(x, y, diameter, diameter, diameter / 2)


def pill(x, y, width, height, turn=0.0):
    return box(x, y, width, height, min(width, height) / 2, turn)


def steps(radius, degrees):
    """How many chords an arc needs."""
    if radius <= SAGITTA:
        return 1
    return max(1, math.ceil(math.radians(abs(degrees)) / (2 * math.acos(1 - SAGITTA / radius))))


def arc(x, y, radius, start, sweep):
    """The corners of an arc, both ends included; angles in degrees."""
    count = steps(radius, sweep)
    return [(x + radius * math.cos(math.radians(start + sweep * i / count)),
             y + radius * math.sin(math.radians(start + sweep * i / count)))
            for i in range(count + 1)]


def drawing(shape):
    """The contours of any shape."""
    if isinstance(shape, list):
        return shape
    x, y, r = shape['w'] / 2, shape['h'] / 2, shape['r']
    corners = []
    for cx, cy, start in ((x - r, y - r, 0), (r - x, y - r, 90), (r - x, r - y, 180),
                          (x - r, r - y, 270)):
        corners += arc(cx, cy, r, start, 90) if r > NOTHING else [(cx, cy)]
    at = [turned(a, b, shape['turn']) for a, b in corners]
    return [[(a + shape['x'], b + shape['y']) for a, b in at]]


def bounds(contours):
    xs = [x for c in contours for x, _ in c]
    ys = [y for c in contours for _, y in c]
    return min(xs), min(ys), max(xs), max(ys)


def center(shape):
    if isinstance(shape, dict):
        return shape['x'], shape['y']
    x0, y0, x1, y1 = bounds(shape)
    return (x0 + x1) / 2, (y0 + y1) / 2


def off_edge(corners, contours, tolerance):
    """The corners that lie on no edge of the contours."""
    edges = [(a, b) for c in contours for a, b in zip(c, c[1:] + c[:1])]
    left, last = [], 0
    for x, y in corners:
        # The corners of two drawings of one contour follow each other, so we go on from the
        # edge of the last corner, and look both ways.
        for step in range(len(edges)):
            offset = (step + 1) // 2 * (1 if step % 2 else -1)
            i = (last + offset) % len(edges)
            (ax, ay), (bx, by) = edges[i]
            dx, dy = bx - ax, by - ay
            length = dx * dx + dy * dy
            t = 0.0 if length == 0 else max(0.0, min(1.0, ((x - ax) * dx + (y - ay) * dy) / length))
            if math.hypot(x - ax - t * dx, y - ay - t * dy) <= tolerance:
                last = i
                break
        else:
            left.append((x, y))
    return left


def inside(point, contour):
    x, y = point
    winding = 0
    for (ax, ay), (bx, by) in zip(contour, contour[1:] + contour[:1]):
        if (ay <= y) != (by <= y) and ax + (y - ay) * (bx - ax) / (by - ay) > x:
            winding += 1 if by > ay else -1
    return winding != 0


def same_box(a, b):
    if not (near(a['x'], b['x']) and near(a['y'], b['y'])):
        return False
    for quarter in range(4):
        width, height = (a['h'], a['w']) if quarter % 2 else (a['w'], a['h'])
        turn = (a['turn'] + 90 * quarter - b['turn'] + 180) % 360 - 180
        # A turn moves the farthest point of the edge the most; a circle has none that moves.
        reach = math.hypot(width / 2 - a['r'], height / 2 - a['r'])
        if (near(width, b['w']) and near(height, b['h']) and near(a['r'], b['r'])
                and near(math.radians(abs(turn)) * reach, 0)):
            return True
    return False


def same_shape(source, written):
    """Whether two shapes have the same edge. Contours of the source may overlap."""
    if isinstance(source, dict) and isinstance(written, dict):
        return same_box(source, written)
    source, written = drawing(source), drawing(written)
    tolerance = TOLERANCE + CHORDS
    hidden = [p for p in off_edge([p for c in source for p in c], written, tolerance)
              if len(source) == 1 or not any(inside(p, c) for c in written)]
    if hidden or off_edge([p for c in written for p in c], source, tolerance):
        return False
    if len(source) == 1:
        return True
    # The edges agree, so only a gap that is filled, or a piece that is missing, can differ.
    left = uncovered([[c] for c in source + written], len(source))
    return all(area <= length_of([c]) * tolerance + CROSSING
               for c, area in zip(source + written, left))


def describe(shape):
    if isinstance(shape, list):
        x0, y0, x1, y1 = bounds(shape)
        return f'a drawn shape of {x1 - x0:.3f} x {y1 - y0:.3f} mm'
    w, h, r = shape['w'], shape['h'], shape['r']
    if near(w, h) and near(2 * r, w):
        return f'a circle of {w:.3f} mm'
    kind = 'an oval' if near(2 * r, min(w, h)) else 'a rectangle'
    corner = f' with corners of {r:.3f} mm' if r > NOTHING and kind == 'a rectangle' else ''
    turn = f' at {round(shape["turn"] % 180, 3):g} degrees' if shape['turn'] % 180 else ''
    return f'{kind} of {w:.3f} x {h:.3f} mm{corner}{turn}'


# --- Areas ----------------------------------------------------------------------------------

def length_of(contours):
    return sum(math.dist(a, b) for c in contours for a, b in zip(c, c[1:] + c[:1]))


def uncovered(areas, first):
    """Each area is an outer contour followed by its holes, which may overlap. Areas from `first`
    on are the written ones. For each area, we return how much of it (mm2) no area of the other
    kind covers.

    We cut the plane into strips at every corner. No edge starts or ends inside a strip, so the
    middle of a strip gives its exact area, unless edges cross in it: then we cut it again.
    """
    edges = []
    for owner, contours in enumerate(areas):
        for part, contour in enumerate(contours):
            for (ax, ay), (bx, by) in zip(contour, contour[1:] + contour[:1]):
                if ay != by:
                    low, high = ((ax, ay), (bx, by)) if ay < by else ((bx, by), (ax, ay))
                    slope = (high[0] - low[0]) / (high[1] - low[1])
                    edges.append((low[1], high[1], low[0], slope, owner, part,
                                  1 if by > ay else -1))
    edges.sort()
    levels = sorted({y for e in edges for y in e[:2]})
    missing = [0.0] * len(areas)

    def strip(y0, y1, active, cuts):
        middle = (y0 + y1) / 2
        if cuts:
            most, swap = -math.inf, 0.0
            for _, x in sorted((x + (y0 - low) * k, x + (y1 - low) * k)
                               for low, _, x, k, *_ in active):
                most = max(most, x)
                swap = max(swap, most - x)
            if swap * (y1 - y0) > CROSSING:
                strip(y0, middle, active, cuts - 1)
                strip(middle, y1, active, cuts - 1)
                return
        across = sorted((x + (middle - low) * k, owner, part, way)
                        for low, _, x, k, owner, part, way in active)
        winding, holes, on = {}, {}, (set(), set())
        for i, (x, owner, part, way) in enumerate(across[:-1]):
            old = winding.get((owner, part), 0)
            winding[owner, part] = old + way
            if part and (old == 0) != (old + way == 0):
                holes[owner] = holes.get(owner, 0) + (1 if old == 0 else -1)
            kind = on[owner >= first]
            if winding.get((owner, 0), 0) and not holes.get(owner, 0):
                kind.add(owner)
            else:
                kind.discard(owner)
            if bool(on[0]) != bool(on[1]):
                for area in on[0] or on[1]:
                    missing[area] += (across[i + 1][0] - x) * (y1 - y0)

    active, coming = [], 0
    for y0, y1 in zip(levels, levels[1:]):
        active = [e for e in active if e[1] > y0]
        while coming < len(edges) and edges[coming][0] <= y0:
            active.append(edges[coming])
            coming += 1
        strip(y0, y1, active, 30)
    return missing


def area_of(contours):
    return uncovered([contours], 1)[0]


# --- The source: a board as our reader read it ----------------------------------------------

def variant(value):
    """The name and the fields of a Rust enum in JSON."""
    if isinstance(value, str):
        return value, {}
    [(name, fields)] = value.items()
    return name, fields


def xy(point):
    return point['x'], point['y']


def sweep_of(s):
    """The turn of an arc of the source board in degrees, negative when clockwise."""
    way = -1 if s['clockwise'] else 1
    sweep = (way * (s['end_deg'] - s['start_deg'])) % 360
    return way * (360.0 if sweep < 1e-9 else sweep)


def segment_points(kind, s):
    """The corners of one segment of a contour, both ends included."""
    if kind == 'Line':
        return [xy(s['from']), xy(s['to'])]
    return arc(*xy(s['center']), s['radius'], s['start_deg'], sweep_of(s))


def contour_of(contour):
    """The corners of a contour of the source board."""
    points = []
    for segment in contour['segments']:
        part = segment_points(*variant(segment))
        points += part[1:] if points and math.dist(points[-1], part[0]) <= NOTHING else part
    if len(points) > 1 and math.dist(points[0], points[-1]) <= NOTHING:
        points.pop()
    return points


def drawn(contours):
    """The contours that hold an area; None when there is none."""
    return [c for c in map(contour_of, contours) if len(c) > 2] or None


def pad_shape(shape, x, y, width, height, turn):
    """A plain pad's copper; None when its size is zero."""
    kind, fields = variant(shape)
    if min(width, height) <= NOTHING:
        return None
    if kind in ('Round', 'Oval'):
        return pill(x, y, width, height, turn)
    if kind == 'Rectangle':
        return box(x, y, width, height, 0.0, turn)
    if kind == 'RoundedRectangle':
        return box(x, y, width, height, fields['radius_ratio'] * min(width, height), turn)
    raise ParseError(f'unknown pad shape {kind}')


def hole_shape(hole, x, y, turn):
    kind, h = variant(hole)
    if kind == 'Round':
        return circle(x, y, h['diameter'])
    if kind == 'Square':
        return box(x, y, h['side'], h['side'], 0.0, turn + h['rotation_deg'])
    if kind == 'Slot':
        return pill(x, y, max(h['length'], h['width']), h['width'], turn + h['rotation_deg'])
    raise ParseError(f'unknown hole {kind}')


def layer_order(layers):
    """The copper layers from the top down, as indexes. A layer with neither a side nor a place in
    the stack stands for all copper."""
    order = [(('Top', None, 'Bottom').index(layer['side']),
              layer['position']['depth'] if layer['position'] else 0.0, i)
             for i, layer in enumerate(layers) if layer['kind'] in ('Copper', 'Plane')
             and (layer['side'] or layer['position'])]
    return [i for _, _, i in sorted(order)]


def layer_names(order):
    """Circuit JSON's names for layers in this order."""
    return {layer: 'top' if i == 0 else 'bottom' if i + 1 == len(order) else f'inner{i}'
            for i, layer in enumerate(order)}


def full_circle(arcs):
    """The circle of arcs that go round once, each (center, radius, turn, corners), as (x, y,
    radius); None when they are not one circle."""
    if not all(arcs):
        return None
    middle, size, _, (last, *_) = arcs[0]
    for at, radius, _, points in arcs:
        if max(math.dist(at, middle), abs(radius - size), math.dist(last, points[0])) > NOTHING:
            return None
        last = points[-1]
    once = abs(abs(sum(turn for _, _, turn, _ in arcs)) - 360) <= NOTHING
    return (*middle, size) if once else None


def as_drawn(kind, g):
    """A drawing or track as what it draws: a line without a length is a dot, a filled circle as
    wide as its pen."""
    if kind not in ('Line', 'Track') or g['from'] != g['to'] or not g['width']:
        return kind, g
    halves = [{'Arc': {'center': g['from'], 'radius': g['width'] / 2, 'start_deg': start,
                       'end_deg': start + 180.0, 'clockwise': False}} for start in (0.0, 180.0)]
    rest = {name: said for name, said in g.items() if name not in ('from', 'to', 'width')}
    return 'Area', {**rest, 'contour': {'segments': halves}, 'holes': []}


def source_copper(graphics, layers, names):
    """The drawings on copper, which are on no net: each piece of a line or arc as a track, and
    each filled shape as an area."""
    tracks, areas = [], []
    for i, graphic in enumerate(graphics):
        kind, g = as_drawn(*variant(graphic))
        if layers[g['layer']]['kind'] not in ('Copper', 'Plane'):
            continue
        item = {'key': f'/graphics/{i}', 'layer': names.get(g['layer']), 'net': None,
                'known': True}
        if kind == 'Area':
            contours = [contour_of(g['contour']), *filter(None, map(contour_of, g['holes']))]
            if len(contours[0]) > 2:
                areas.append({**item, 'contours': contours})
            continue
        if kind == 'Path':
            pieces = [variant(segment) for segment in g['contour']['segments']]
        elif kind in ('Line', 'Arc'):
            pieces = [(kind, {'clockwise': False, **g})]
        else:
            raise ParseError(f'unknown drawing {kind}')
        tracks += [{**item, 'points': segment_points(name, piece), 'width': g['width']}
                   for name, piece in pieces
                   if g['width'] > 0 and (name == 'Arc' or piece['from'] != piece['to'])]
    return tracks, areas


def source_silk(graphics, layers):
    """The drawings of the silkscreen: each has an area, or lines that may be one circle. A line has
    the fields that the neutral document gives it."""
    drawings = []
    for i, graphic in enumerate(graphics):
        kind, g = as_drawn(*variant(graphic))
        layer = layers[g['layer']]
        if layer['kind'] != 'Silkscreen':
            continue
        item = {'key': f'/graphics/{i}', 'side': (layer['side'] or 'no side').lower(),
                'group': ('drawing', g['layer']), 'lines': [], 'circle': None, 'area': None,
                'width': g.get('width'),
                'part': g.get('owner') or ''}
        drawings.append(item)
        if kind == 'Area':
            item['area'] = [contour_of(g['contour']), *map(contour_of, g['holes'])]
            continue
        if kind == 'Path':
            pieces = [variant(segment) for segment in g['contour']['segments']]
            # A piece without a length draws nothing that the piece beside it does not draw.
            pieces = [p for p in pieces if p[0] == 'Arc' or p[1]['from'] != p[1]['to']] or pieces
        elif kind in ('Line', 'Arc'):
            pieces = [(kind, {'clockwise': False, **g})]
        else:
            raise ParseError(f'unknown drawing {kind}')
        item['circle'] = full_circle([
            name == 'Arc' and (xy(a['center']), a['radius'], sweep_of(a), segment_points(name, a))
            for name, a in pieces])
        field = 0
        for name, piece in pieces:
            # An arc past half a turn is two in the document.
            count = 2 if name == 'Arc' and abs(sweep_of(piece)) > 180 else 1
            item['lines'].append({
                'points': segment_points(name, piece),
                'fields': [f'/geometry/path/{field + k}' for k in range(count)]})
            field += count
    return drawings


def sheet_of(layer):
    """The kind and side of a layer of crates/board-model whose drawings are courtyard,
    fabrication, or mechanical drawings, or None for any other layer."""
    if layer['kind'] != 'Other':
        return None
    side = (layer['side'] or 'none').lower()
    kind = {'Courtyard': 'courtyard', 'Assembly': 'fabrication'}.get(
        str(layer.get('purpose')), 'mechanical')
    return (kind if side in ('top', 'bottom') else 'mechanical'), side


def source_drawings(graphics, layers):
    """The courtyard, fabrication, and mechanical drawings, each as the pieces of its edge."""
    drawings = []
    for i, graphic in enumerate(graphics):
        kind, g = as_drawn(*variant(graphic))
        sheet = sheet_of(layers[g['layer']])
        if not sheet:
            continue
        if kind == 'Area':
            field = '/geometry/region/outer'
            pieces = [variant(segment) for contour in (g['contour'], *g['holes'])
                      for segment in contour['segments']]
        else:
            field = '/geometry/path'
            if kind == 'Path':
                pieces = [variant(segment) for segment in g['contour']['segments']]
            elif kind in ('Line', 'Arc'):
                pieces = [(kind, {'clockwise': False, **g})]
            else:
                raise ParseError(f'unknown drawing {kind}')
        lines, at = [], 0
        for name, piece in pieces:
            # An arc past half a turn is two in the document.
            count = 2 if name == 'Arc' and abs(sweep_of(piece)) > 180 else 1
            lines.append({'points': segment_points(name, piece),
                          'fields': [f'{field}/{at + k}' for k in range(count)]})
            at += count
        circle_of = full_circle([
            name == 'Arc' and (xy(a['center']), a['radius'], sweep_of(a), segment_points(name, a))
            for name, a in pieces])
        drawings.append({'key': f'/graphics/{i}', 'group': ('drawing', g['layer']),
                         'layer': sheet,
                         'filled': kind == 'Area', 'width': g.get('width'), 'circle': circle_of,
                         'lines': lines, 'part': g.get('owner') or '',
                         'name': note_name(sheet, layers[g['layer']])})
    return drawings


def note_name(sheet, layer):
    """The `name` that an element for a mechanical drawing or text states: that of its layer. No
    other element of a drawing layer has one."""
    return (layer.get('name') or None) if sheet[0] == 'mechanical' else None


def offset(contour, margin):
    """The polygon whose edges lie `margin` outside those of this one, or inside when it is
    negative, with mitered corners: (True, its corners), (True, None) when nothing is left, or
    (False, None) when we cannot work it out."""
    ring = [p for i, p in enumerate(contour) if math.dist(p, contour[i - 1]) > NOTHING]
    if len(ring) < 3:
        return False, None
    x0, y0, x1, y1 = bounds([ring])
    if min(x1 - x0, y1 - y0) + 2 * margin <= NOTHING:
        return True, None

    def signed(points):
        return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(points, points[1:] + points[:1])) / 2

    def way(a, b):
        length = math.dist(a, b)
        return (b[0] - a[0]) / length, (b[1] - a[1]) / length

    def bend(i):
        u, v = way(ring[i - 1], ring[i]), way(ring[i], ring[(i + 1) % len(ring)])
        return u, v, u[0] * v[1] - u[1] * v[0]

    if signed(ring) < 0:
        ring.reverse()
    # A corner in the middle of a straight side is no corner.
    ring = [p for i, p in enumerate(ring) if abs(bend(i)[2]) > 1e-9]
    if len(ring) < 3:
        return False, None
    edges = list(zip(ring, ring[1:] + ring[:1]))
    if margin < 0 and all(bend(i)[2] > 0 for i in range(len(ring))):
        # A convex pad that shrinks: cut off what lies too close to each edge.
        left = ring
        for a, b in edges:
            dx, dy = way(a, b)
            far = [(p[0] - a[0]) * dy - (p[1] - a[1]) * dx - margin for p in left]
            kept = []
            for i, p in enumerate(left):
                q, d, e = left[(i + 1) % len(left)], far[i], far[(i + 1) % len(left)]
                if d <= 0:
                    kept.append(p)
                if d * e < 0:
                    t = d / (d - e)
                    kept.append((p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t))
            left = kept
        if len(left) < 3 or signed(left) <= 1e-9:
            return True, None
        return True, left
    moved = []
    for i, (x, y) in enumerate(ring):
        u, v, _ = bend(i)
        spread = 1 + u[0] * v[0] + u[1] * v[1]
        if spread < 1e-6:
            return False, None
        moved.append((x + margin * (u[1] + v[1]) / spread, y - margin * (u[0] + v[0]) / spread))
    ends = moved[1:] + moved[:1]
    for (a, b), c, d in zip(edges, moved, ends):
        if (d[0] - c[0]) * (b[0] - a[0]) + (d[1] - c[1]) * (b[1] - a[1]) <= 0:
            return False, None

    def side(p, q, r):
        return (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])

    sides = list(zip(moved, ends))
    for i, (a, b) in enumerate(sides):
        for j, (c, d) in enumerate(sides[i + 2:], i + 2):
            if (not (i == 0 and j == len(sides) - 1)
                    and side(c, d, a) * side(c, d, b) <= 0 and side(a, b, c) * side(a, b, d) <= 0
                    and all(max(a[k], b[k]) >= min(c[k], d[k])
                            and max(c[k], d[k]) >= min(a[k], b[k]) for k in (0, 1))):
                return False, None
    return (True, moved) if signed(moved) > 1e-9 else (False, None)


def grown(shape, margin):
    """Paste that reaches this far past a pad, as (whether we know its shape, its shape). A
    rounded corner's radius changes by the margin, and a sharp corner stays sharp."""
    if isinstance(shape, list):
        if margin == 0:
            return True, shape
        if len(shape) == 1:
            known, moved = offset(shape[0], margin)
            if known:
                return True, None if moved is None else [moved]
        return False, shape
    width, height = shape['w'] + 2 * margin, shape['h'] + 2 * margin
    if min(width, height) <= NOTHING:
        return True, None
    radius = max(0.0, shape['r'] + margin) if shape['r'] > NOTHING else 0.0
    return True, {**shape, 'w': width, 'h': height, 'r': radius}


def source_drawn_paste(graphics, layers):
    """The paste that is drawn on the paste layers: each filled shape, and each single straight
    line, which is a pill. No shape of `pcb_solder_paste` holds another drawing, or one on a
    layer without a side, so those have the reason in `unheld` and need a note."""
    pastes = []
    for i, graphic in enumerate(graphics):
        kind, g = variant(graphic)
        layer = layers[g['layer']]
        side = (layer['side'] or 'no side').lower()
        if layer['kind'] != 'Paste':
            continue
        item = {'key': f'/graphics/{i}', 'layer': side, 'shape': None, 'known': True, 'id': None,
                'group': ('drawing', g['layer'])}
        if kind == 'Area':
            item['shape'] = [contour_of(g['contour']), *map(contour_of, g['holes'])]
            at = center(item['shape'][:1])
        else:
            pieces = ([variant(segment) for segment in g['contour']['segments']]
                      if kind == 'Path' else [(kind, {'clockwise': False, **g})])
            at = segment_points(*pieces[0])[0] if pieces else (0.0, 0.0)
            if len(pieces) != 1 or pieces[0][0] != 'Line' or not g['width'] > 0:
                item['unheld'] = f'{len(pieces)} line(s) or arc(s), {wide(g["width"])}'
            else:
                (x0, y0), (x1, y1) = xy(pieces[0][1]['from']), xy(pieces[0][1]['to'])
                item['shape'] = pill((x0 + x1) / 2, (y0 + y1) / 2,
                                     math.dist((x0, y0), (x1, y1)) + g['width'], g['width'],
                                     math.degrees(math.atan2(y1 - y0, x1 - x0)))
        if side == 'no side':
            item['unheld'] = 'a drawing on a layer without a side'
        pastes.append({**item, 'label': f'drawing {i} at {where(*at)}'})
    return pastes


def source_paste(pasted, holed, lands):
    """The paste of each pad whose paste the source knows: `pasted` for pads without a hole, and
    `holed` for the top and the bottom of pads with one. `shape` is None for a pad without any."""
    pastes = []
    faces = [(i, None, paste) for i, paste in pasted.items()]
    faces += [(i, face, paste) for i, both in holed.items()
              for face, paste in zip(('top', 'bottom'), both) if paste is not None]
    for i, face, paste in faces:
        kind, margin = variant(paste)
        land = lands.get(f'/copper/{i}')
        if land is None:
            continue
        for layer, shape in land['copper'].items():
            if face not in (None, layer):
                continue
            if kind == 'Scaled':
                # Our Circuit JSON writer does not write a margin by ratio, and must note it.
                pastes.append({'key': land['key'], 'label': land['label'], 'layer': layer,
                               'shape': None, 'known': False, 'id': land['ids'].get(layer),
                               'ratio': True})
                continue
            known, shape = (True, None) if kind == 'Off' else grown(shape, margin)
            pastes.append({'key': land['key'], 'label': land['label'], 'layer': layer,
                           'shape': shape, 'known': known, 'id': land['ids'].get(layer)})
    return pastes


# The em per Altium height of a font whose file the board does not give, and how far above the
# bottom of a TrueType text its baseline lies, in KiCad's sizes: both from
# docs/neutral-format/adapters.md.
EM_PER_HEIGHT = 0.819
BASELINE_ABOVE_BOTTOM = 0.17


def em_per_height(data):
    """Units per em divided by the Windows cell (`usWinAscent` plus `usWinDescent`), read from
    the tables of a TrueType file or the first face of a collection. None when it states none."""
    def number(at, size):
        word = data[at:at + size]
        if at < 0 or len(word) != size:
            raise ValueError('past the end of the font')
        return int.from_bytes(word, 'big')

    try:
        start = number(12, 4) if data[:4] == b'ttcf' else 0
        tables = {bytes(data[at:at + 4]): number(at + 8, 4) for at in
                  (start + 12 + 16 * i for i in range(number(start + 4, 2)))}
        units = number(tables[b'head'] + 18, 2)
        cell = number(tables[b'OS/2'] + 74, 2) + number(tables[b'OS/2'] + 76, 2)
    except (KeyError, ValueError):
        return None
    return units / cell if cell and 0.25 <= units / cell <= 4.0 else None


def source_look(text):
    """The turn, mirroring, knockout, and anchor of a text of a source board, as Circuit JSON
    names them: those of them that the board states."""
    look = {}
    for field, name in (('rotation_deg', 'turn'), ('mirrored', 'mirror'), ('knockout', 'knockout')):
        if field in text:
            look[name] = text[field]
    if 'anchor' in text:
        across = text['anchor'].get('horizontal', 'Center').lower()
        up = text['anchor'].get('vertical', 'Center')
        up = {'Baseline': 'bottom', 'Middle': 'center'}.get(up, up.lower())
        look['anchor'] = 'center' if up == across == 'center' else f'{up}_{across}'
    return look


def neutral_look(text):
    """The same as `source_look`, for a text of a neutral document."""
    return {'turn': text.get('rotation', 0.0), 'mirror': bool(text.get('mirror')),
            'knockout': bool(text.get('knockout')),
            'anchor': text.get('anchor', 'center').replace('middle_', 'center_')}


def written_look(e):
    """The same as `source_look`, for what a text element states. A field that the element does
    not have is None."""
    mirror = e.get('is_mirrored', e.get('is_mirrored_from_top_view'))
    return {'turn': e.get('ccw_rotation'), 'mirror': mirror, 'knockout': e.get('is_knockout'),
            'anchor': e.get('anchor_alignment')}


def look_differences(text, read):
    """The field and the words of each difference in how two texts stand. A field that the file
    does not state is its default: no turn, no mirroring, and no knockout."""
    found = []
    if 'turn' in text and abs((text['turn'] - (read['turn'] or 0.0) + 180) % 360 - 180) > 0.01:
        found.append(('/rotation', f'turned {read["turn"] or 0:g}, expected {text["turn"]:g} '
                                   'degrees'))
    for field, path, word in (('mirror', '/mirror', 'mirrored'),
                              ('knockout', '/knockout', 'knockout')):
        if field in text and bool(read[field]) != text[field]:
            found.append((path, f'{"" if read[field] else "not "}{word}, expected '
                                f'{"" if text[field] else "not "}{word}'))
    if 'anchor' in text and (read['anchor'] or 'center') != text['anchor']:
        found.append(('/anchor', f'anchored {read["anchor"]}, expected {text["anchor"]}'))
    return found


def compare_look(cell, text, read, label, notes):
    for path, words in look_differences(text, read):
        cell.differ(notes.on(text['key'], path) or notes.spare((text.get('group'), path)),
                    f'{label}: {words}')


def tscircuit_letters():
    """The lowest point of each letter of Circuit JSON's font in its unit box (y down), and the
    pen and the line the capitals stand on, from the tables of the reader's alphabet."""
    source = (Path(__file__).resolve().parent.parent
              / 'crates/tscircuit-json/src/alphabet.rs').read_text(encoding='utf-8')
    numbers = {name: float(re.search(rf'const {name}: f64 = ([0-9.]+);', source)[1])
               for name in ('STROKE_WIDTH_RATIO', 'BASELINE', 'CAP_TOP', 'ADVANCE_RATIO',
                            'LINE_HEIGHT_RATIO')}
    lowest, across = {}, {}
    for letter, path in re.findall(r"""\(\s*'(\\.|[^'\\])',\s*"([^"]*)",?\s*\)""", source):
        lows = [float(y) for y in re.findall(r'[ML]\s*\S+\s+([0-9.+-]+)', path)]
        if lows:
            lowest[letter[-1]] = max(lows)
            wide = [float(x) for x in re.findall(r'[ML]\s*([0-9.+-]+)\s', path)]
            across[letter[-1]] = (min(wide), max(wide))
    return lowest, across, numbers


TSCIRCUIT_LOWEST, TSCIRCUIT_ACROSS, TSCIRCUIT = tscircuit_letters()
# How much longer than the source's a text may be before its letters are lowered.
LENGTH_TOLERANCE = 0.095


def circuit_length(content):
    """The length of the pen lines of the longest line in Circuit JSON's font, in font sizes.
    None for a letter the font lacks, or for no length."""
    longest = 0.0
    for line in content.split('\n'):
        edges = []
        for i, c in enumerate(line.replace('\r', '')):
            if c in TSCIRCUIT_ACROSS:
                edges += [i * TSCIRCUIT['ADVANCE_RATIO'] + x for x in TSCIRCUIT_ACROSS[c]]
            elif not c.isspace():
                return None
        if edges:
            longest = max(longest, max(edges) - min(edges))
    return longest or None


def letter_size(today, truetype, letters, content):
    """The font size for a source text whose letters measure `letters`
    (docs/neutral-format/adapters.md, "How large a text is in Circuit JSON")."""
    pen = TSCIRCUIT['STROKE_WIDTH_RATIO'] if truetype else 0.0
    capital = TSCIRCUIT['BASELINE'] - TSCIRCUIT['CAP_TOP'] + pen
    sizes = [letters['capital'] / capital]
    share = circuit_length(content)
    if letters.get('length') and share:
        sizes.append(letters['length'] * (1 + LENGTH_TOLERANCE) / (share + pen))
    if letters.get('block'):
        below = content.count('\n') * TSCIRCUIT['LINE_HEIGHT_RATIO']
        sizes.append(letters['block'] / (capital + below))
    return max(today, min(sizes))


def anchor_from_line(text, content, sheet):
    """Where the `bottom_left` anchor lies from the position of a source text that is placed by
    the left end of the line its letters stand on, in font sizes and in the text's own frame (y
    up). None when the file keeps the place another way (docs/neutral-format/adapters.md,
    "Where a text stands in Circuit JSON")."""
    lowest = TSCIRCUIT_LOWEST
    pen, baseline = TSCIRCUIT['STROKE_WIDTH_RATIO'], TSCIRCUIT['BASELINE']
    anchor = text.get('anchor')
    if not anchor:
        return None
    if (anchor['vertical'], anchor.get('horizontal', 'Left')) != ('Baseline', 'Left'):
        return None
    if ('frame' in text or text.get('wrap_width') is not None
            or text.get('line_pitch') is not None or text.get('knockout')):
        return None
    kind = sheet[0] if sheet else None
    if (kind == 'courtyard' or (kind == 'fabrication' and text.get('mirrored'))
            or (kind == 'mechanical' and text['rotation_deg'])):
        return None
    if (not content or content[0].isspace() or '\n' in content or '\r' in content
            or '\\n' in content):
        return None
    if any(c not in lowest and not c.isspace() for c in content):
        return None
    lows = [lowest[c] for c in content if c in lowest]
    if not lows:
        return None
    below = max(lows) - baseline
    if isinstance(text.get('font'), dict) and 'TrueType' in text['font']:
        return 0.0, -below
    return -pen / 2, -below - pen / 2


def placed_text(text, fonts, sheet=None):
    """The height and place that the written file should give a text of a source board, on a
    drawing layer of the kind and side `sheet` or on silkscreen or copper.

    A text whose letters the source board measures (`letters`: Altium and KiCad) is as large as
    `letter_size` says. Without that, a TrueType text has another height than the source's: a
    source that states a line pitch is KiCad, whose size we keep, and else the source states the
    height of the font's cell and we write KiCad's size. A
    text placed by the line its letters stand on has its anchor where the letters of Circuit
    JSON's font stand on that line. Else a one-line TrueType text placed by its baseline moves
    down to its bottom."""
    at, height = xy(text['at']), text['height']
    font = (text.get('font') or {}).get('TrueType') if isinstance(text.get('font'), dict) else None
    truetype = bool(font and font['name'].strip() and text.get('line_pitch') is None)
    if truetype:
        wanted = (font['name'].lower(), font['bold'], font['italic'])
        data = next((bytes(f['data']) for f in fonts
                     if (f['family'].lower(), f['bold'], f['italic']) == wanted), b'')
        height = height * (em_per_height(data) or EM_PER_HEIGHT) / KICAD_EM_PER_SIZE
    size = height
    if 'letters' in text:
        kind = isinstance(text.get('font'), dict) and 'TrueType' in text['font']
        height = letter_size(height, kind, text['letters'], framed_content(text))
    offset = anchor_from_line(text, framed_content(text), sheet)
    if offset:
        x, y = offset[0] * height, offset[1] * height
    elif (truetype and '\n' not in text['content']
          and text.get('anchor', {}).get('vertical') == 'Baseline'):
        # The adapter put it by its bottom before the size for Circuit JSON was chosen.
        x, y = 0.0, -size * BASELINE_ABOVE_BOTTOM
    else:
        x, y = 0.0, 0.0
    if x or y:
        x = -x if text.get('mirrored') else x
        turn = math.radians(text['rotation_deg'])
        at = (at[0] + x * math.cos(turn) - y * math.sin(turn),
              at[1] + x * math.sin(turn) + y * math.cos(turn))
    return {'at': at, 'height': round(height, 6)}


def framed_content(text):
    """The letters of a source text as the file should hold them: those of a framed text in the
    lines that its frame breaks them into."""
    return '\n'.join(text['frame']['lines']) if 'frame' in text else text['content']


def source_board(source):
    """What the Circuit JSON should hold, from a board of crates/board-model."""
    board, stated = source['board'], source['nets_stated']
    fonts = source.get('fonts', [])
    layers, order = board['layers'], layer_order(board['layers'])
    names = layer_names(order)
    # A board with one outer copper layer has only the layer of that side.
    names.update({i: layers[i]['side'].lower() for i in order if layers[i]['side']})
    planes = {i for i in order if layers[i]['kind'] == 'Plane'}
    sides = {}
    for part in board.get('components', []):
        sides.setdefault(part['designator'], part['side'])
    lands, holes, areas, texts = [], [], [], []
    tracks = []
    # The unplated holes of one face of the board that wait for their other half, by part, number,
    # place, and hole: a reader may give such a pad once for each face.
    halves = {}
    for i, item in enumerate(board['copper']):
        kind, c = variant(item)
        key = f'/copper/{i}'
        net = {'net': c['net'], 'known': stated or c['net'] is not None}
        if kind == 'Track' and as_drawn(kind, c)[0] == 'Area':
            areas.append({'key': key, 'layer': names.get(c['layer']),
                          'contours': [contour_of(as_drawn(kind, c)[1]['contour'])], **net})
        elif kind in ('Track', 'TrackArc'):
            points = ([xy(c['from']), xy(c['to'])] if kind == 'Track' else
                      arc(*xy(c['center']), c['radius'], c['start_deg'],
                          (c['end_deg'] - c['start_deg']) % 360 or 360))
            tracks.append({'key': key, 'points': points, 'layer': names.get(c['layer']),
                           'width': c['width'], **net})
        elif kind == 'Region':
            contours = [contour_of(c['contour']), *filter(None, map(contour_of, c['holes']))]
            if len(contours[0]) > 2:
                areas.append({'key': key, 'layer': names.get(c['layer']), 'contours': contours,
                              **net})
        elif kind == 'Via':
            x, y = xy(c['at'])
            span = order
            if c['layers']:
                ends = sorted(order.index(end) for end in c['layers'] if end in order)
                # A via that ends on a layer outside the stack has no span we could compare.
                span = order[ends[0]:ends[1] + 1] if len(ends) == 2 else []
            copper = {names[layer]: circle(x, y, c['diameter'])
                      for layer in span if layer not in planes}
            label = f'via at {where(x, y)}'
            lands.append({'key': key, 'label': label, 'via': True, 'ref': None, 'pin': None,
                          'copper': copper, 'hole': circle(x, y, c['drill']), 'at': (x, y),
                          'drilled': True, 'ids': {}, **net})
            holes.append({'key': key, 'shape': circle(x, y, c['drill']), 'plated': True,
                          'span': (names[span[0]], names[span[-1]]) if span else None})
        elif kind in ('Pad', 'PolygonPad'):
            land = source_pad(c, kind == 'Pad', layers, order, names, planes)
            label = f'pad {c["owner"] or "of no part"} {c.get("number") or "without a number"}'
            hole = land['hole']
            # The document turns the layers of a part on the bottom side over.
            below = sides.get(c['owner']) == 'Bottom'
            ids = {names[i]: f'layer-{own}'
                   for i, own in zip(order, order[::-1] if below else order)}
            twin = None
            face = layers[c['layer']]['side']
            if hole and not c['plated'] and face:
                waiting = halves.setdefault(
                    (c['owner'], c.get('number'), xy(c['at']), repr(hole)), [])
                other = next((w for w in waiting if w[0] != face), None)
                if other:
                    waiting.remove(other)
                    twin = other[1]
            if land['copper'] or c['plated']:
                lands.append({'key': key, 'label': f'{label} at {where(*xy(c["at"]))}',
                              'via': False, 'ref': c['owner'] or None, 'below': below,
                              'pin': c.get('number'), 'ids': ids,
                              'drilled': bool(hole and c['plated']), 'twin': twin, **land, **net})
            if hole:
                holes.append({'key': key, 'shape': hole, 'plated': c['plated'],
                              'span': (names[order[0]], names[order[-1]]) if order else None})
                # The two halves of a pad have one hole: one element may stand for both.
                if twin:
                    holes[-1]['second'] = True
                elif face and not c['plated']:
                    waiting.append((face, key))
    for i, text in enumerate(board['texts']):
        if layers[text['layer']]['kind'] in ('Copper', 'Plane') and text['content'].strip():
            texts.append({'key': f'/texts/{i}', 'text': framed_content(text), 'at': xy(text['at']),
                          'layer': names.get(text['layer']), **source_look(text),
                          **placed_text(text, fonts)})
    loose_tracks, loose_areas = source_copper(board.get('graphics', []), layers, names)
    tracks += loose_tracks
    areas += loose_areas
    outline = board['outline']
    drawing_texts = [
        {'key': f'/boards/board/texts/text-{i}', 'group': ('text', t['layer']), 'layer': sheet,
         'text': framed_content(t), **placed_text(t, fonts, sheet), **source_look(t),
         'name': note_name(sheet, layers[t['layer']]),
         'part': '' if t.get('component') is None else
         board['components'][t['component']]['designator']}
        for i, t in enumerate(board['texts'])
        for sheet in [sheet_of(layers[t['layer']])]
        if sheet and t['content'].strip()]
    return {'parts': source_parts(board),
            'drawings': source_drawings(board.get('graphics', []), layers),
            'drawing_texts': drawing_texts,
            'silk': source_silk(board.get('graphics', []), layers),
            # A text without letters draws nothing.
            'silk_texts': [{'key': f'/boards/board/texts/text-{i}', 'text': framed_content(t),
                            'group': ('text', t['layer']), **placed_text(t, fonts),
                            **source_look(t),
                            'part': '' if t.get('component') is None else
                            board['components'][t['component']]['designator'],
                            'side': (layers[t['layer']]['side'] or 'no side').lower()}
                           for i, t in enumerate(board['texts'])
                           if layers[t['layer']]['kind'] == 'Silkscreen' and t['content'].strip()],
            'paste': source_paste(board.get('pad_paste', {}), board.get('hole_paste', {}),
                                  {pad['key']: pad for pad in lands})
            + source_drawn_paste(board.get('graphics', []), layers),
            'tracks': tracks, 'lands': lands, 'holes': holes, 'areas': areas, 'texts': texts,
            'outline': contour_of(outline['outer']),
            'cutouts': [{'key': f'/boards/board/boundary/holes/{i}', 'contour': contour_of(c)}
                        for i, c in enumerate(outline['cutouts'])],
            'thickness': board['thickness'], 'layers': len(order), 'board': '/boards/board'}


def source_parts(board):
    """Each part with its value, footprint name, and kind, or None for a board that lists none."""
    if 'components' not in board:
        return None
    return [{'key': f'/boards/board/components/component-{i}', 'ref': c.get('designator', ''),
             'at': xy(c['at']) if c.get('at') else None, 'side': c.get('side', '').lower(),
             'fitted': c.get('fitted'), 'turn': c.get('rotation_deg'),
             'value': c.get('comment') or None, 'footprint': c.get('footprint') or None,
             'part number': stated_part_number(c.get('properties') or {}),
             'library': c.get('footprint_library'), 'kind': c.get('source_kind') or None}
            for i, c in enumerate(board['components'])] + [
        # The 3D bodies of no part are on parts that only hold them, 64 on each.
        {'key': f'/boards/board/components/free-component-{i}', 'ref': f'free-bodies-{i}',
         'at': (0.0, 0.0), 'side': 'top', 'value': None, 'footprint': None, 'part number': None,
         'kind': None, 'holds bodies': True}
        for i in range(math.ceil(len(board.get('free_models') or []) / 64))]


def fits(shape, hole):
    """Whether a circle or an oval lies inside a round hole or a slot with the same center."""
    def is_round(b):
        return b['r'] and abs(2 * b['r'] - min(b['w'], b['h'])) <= NOTHING
    if not (is_round(shape) and is_round(hole)):
        return False
    if shape['w'] == shape['h']:
        return shape['w'] <= min(hole['w'], hole['h']) + NOTHING
    # We compare an oval only when it lies along or across the slot.
    turn = (shape['turn'] - hole['turn']) % 180
    width, height = (hole['h'], hole['w']) if near(turn, 90) else (hole['w'], hole['h'])
    return (any(near(turn, straight) for straight in (0, 90, 180))
            and shape['w'] <= width + NOTHING and shape['h'] <= height + NOTHING)


def source_pad(c, plain, layers, order, names, planes):
    """The copper of a pad by layer, its hole, and its place."""
    x, y = xy(c['at'])
    turn = c['rotation_deg'] if plain else 0.0
    hole = hole_shape(c['hole'], x, y, turn) if c['hole'] else None
    everywhere = not (layers[c['layer']]['side'] or layers[c['layer']]['position'])
    own = {}
    for layer, contours in c['inner']:
        own.setdefault(layer, contours)
    copper = {}
    for layer in order if everywhere else [c['layer']]:
        if layer in own:
            shape = drawn(own[layer])
        elif layer in planes and hole and everywhere:
            # The plane is the copper there. A pad with a hole, plated or not, has no ring.
            shape = None
        elif plain:
            size = c['shape'], c['size_x'], c['size_y']
            if everywhere and layers[layer]['side'] == 'Bottom' and c['bottom']:
                size = c['bottom']
            shape = pad_shape(size[0], x, y, size[1], size[2], turn)
        else:
            below = everywhere and layers[layer]['side'] == 'Bottom' and c['bottom'] is not None
            shape = drawn(c['bottom'] if below else c['shapes'])
        # A hole without a wall takes all copper that lies inside it.
        gone = hole and not c['plated'] and isinstance(shape, dict) and fits(shape, hole)
        if shape and not gone and layer in names:
            copper[names[layer]] = shape
    # No plated pad of Circuit JSON has a square hole, and a `pcb_hole` rectangle has no turn.
    unsayable = False
    if c['hole']:
        kind, h = variant(c['hole'])
        unsayable = kind == 'Square' and (c['plated'] or not upright(turn + h['rotation_deg']))
    return {'copper': copper, 'hole': hole, 'at': (x, y), 'unsayable': unsayable,
            'planes': {names[layer] for layer in planes if layer in names}}


def upright(degrees):
    """Whether an angle is a whole number of quarter turns."""
    return min(degrees % 90, 90 - degrees % 90) <= NOTHING


def no_element_for(drills):
    """Whether Circuit JSON has no element for the holes of a neutral pad with copper: it takes
    unplated through holes, or one plated through hole."""
    def through(drill):
        return drill['span']['type'] == 'through' and not drill.get('backdrill')
    unplated = all(d['plating'] == 'unplated' and through(d) for d in drills)
    plated = len(drills) == 1 and drills[0]['plating'] == 'plated' and through(drills[0])
    return bool(drills) and not (unplated or plated)


# --- The source: a neutral document written by hand -----------------------------------------

def use_points(use):
    """The corners of one line, arc, or circle of a path, both ends included."""
    curve = use['curve']
    if use.get('interval') is not None:
        raise ParseError('a trimmed curve')
    if curve['type'] == 'line':
        points = [xy(curve['start']), xy(curve['end'])]
    elif curve['type'] == 'arc':
        points = arc(*xy(curve['center']), curve['radius'], curve['start_angle'], curve['sweep'])
    elif curve['type'] == 'circle':
        points = arc(*xy(curve['center']), curve['radius'], 0.0, 360.0)
    else:
        raise ParseError(f'unknown curve {curve["type"]}')
    return points[::-1] if use.get('reversed') else points


def curve_points(uses):
    """The corners of a closed path of lines, arcs, and circles."""
    return [point for use in uses for point in use_points(use)[:-1]]


def part_of(board, item):
    """The designator of the part that a drawing or text of the document belongs to."""
    owner = item.get('owner') or {}
    if owner.get('kind') != 'component':
        return ''
    return board['components'][owner['id']]['designator']


def neutral_silk(board, root, silk):
    """The silkscreen drawings of a document, as `source_silk` gives them. `silk` has the side of
    each silkscreen layer."""
    drawings = []
    for graphic_id, g in board.get('graphics', {}).items():
        if g['layer'] not in silk:
            continue
        form, stroke, filled = g['geometry'], g.get('stroke'), g.get('filled')
        field = '/geometry/path' if form['type'] == 'path' else '/geometry/region/outer'
        uses = form['path'] if form['type'] == 'path' else form['region']['outer']
        holes = [] if form['type'] == 'path' else form['region'].get('holes', [])
        if bool(stroke) == bool(filled) or filled and form['type'] == 'path' or stroke and holes:
            raise ParseError('a silkscreen drawing that is neither only lines nor only an area')
        item = {'key': f'{root}/graphics/{graphic_id}', 'side': silk[g['layer']], 'lines': [],
                'group': ('drawing', g['layer']),
                'circle': None, 'area': None, 'width': None,
                'part': part_of(board, g)}
        drawings.append(item)
        if filled:
            item['area'] = [curve_points(uses), *map(curve_points, holes)]
            continue
        item['width'] = stroke['width']
        item['lines'] = [{'points': use_points(use), 'fields': [f'{field}/{i}']}
                         for i, use in enumerate(uses)]
        item['circle'] = full_circle([
            c['type'] != 'line' and (xy(c['center']), c['radius'],
                                     c.get('sweep', 360.0) * (-1 if use.get('reversed') else 1),
                                     line['points'])
            for use, c, line in zip(uses, (use['curve'] for use in uses), item['lines'])])
    return drawings


def neutral_drawings(board, root):
    """The courtyard, fabrication, and mechanical drawings and texts of a document, as
    `source_drawings` gives the drawings."""
    sheets = {i: (layer['kind'], layer['side']) for i, layer in board['layers'].items()
              if layer['kind'] in SHEETS}
    drawings = []
    for graphic_id, g in board.get('graphics', {}).items():
        if g['layer'] not in sheets:
            continue
        form, stroke = g['geometry'], g.get('stroke')
        area = form['type'] != 'path'
        field = '/geometry/region/outer' if area else '/geometry/path'
        uses = form['region']['outer'] if area else form['path']
        holes = form['region'].get('holes', []) if area else []
        lines = [{'points': use_points(use), 'fields': [f'{field}/{i}']}
                 for i, use in enumerate([*uses, *(u for hole in holes for u in hole)])]
        circle_of = full_circle([
            c['type'] != 'line' and (xy(c['center']), c['radius'],
                                     c.get('sweep', 360.0) * (-1 if use.get('reversed') else 1),
                                     line['points'])
            for use, c, line in zip(uses, (use['curve'] for use in uses), lines)])
        drawings.append({'key': f'{root}/graphics/{graphic_id}', 'group': ('drawing', g['layer']),
                         'layer': sheets[g['layer']], 'filled': area and bool(g.get('filled')),
                         'width': stroke['width'] if stroke else None, 'circle': circle_of,
                         'lines': lines, 'part': part_of(board, g),
                         'name': note_name(sheets[g['layer']], board['layers'][g['layer']])})
    texts = [{'key': f'{root}/texts/{i}', 'group': ('text', text['layer']),
              'layer': sheets[text['layer']],
              'text': text['text'], 'at': xy(text['position']), 'height': kicad_text_size(text),
              'name': note_name(sheets[text['layer']], board['layers'][text['layer']]),
              'part': part_of(board, text), **neutral_look(text)}
             for i, text in board.get('texts', {}).items() if text['layer'] in sheets]
    return drawings, texts


def neutral_shape(shape, at, to_board):
    """A shape of a padstack. `at` is its place and turn on the board."""
    x, y, turn = at
    kind = shape['type']
    if kind == 'circle':
        return circle(x, y, shape['diameter'])
    if kind == 'oval':
        return pill(x, y, shape['width'], shape['height'], turn)
    if kind in ('rectangle', 'rounded_rectangle'):
        w, h = shape['width'], shape['height']
        if shape.get('corners') is not None:
            raise ParseError('corners of their own')
        ratio = shape.get('corner_radius_ratio') or 0.0
        return box(x, y, w, h, shape.get('corner_radius') or ratio * min(w, h), turn)
    if kind == 'polygon':
        return [[to_board(*xy(p)) for p in shape['points']]]
    raise ParseError(f'unknown shape {kind}')


def holds_no_part(component):
    """Whether a component of a neutral document is no part: it only holds pads of no part."""
    return component.get('attributes', {}).get('holds') == 'pads_of_no_part'


def stated_part_number(properties):
    """The part number that the Circuit JSON writer takes from a part's properties."""
    names = ('manufacturer_part_number', 'MANUFACTURER_PART_NUMBER', 'MPN')
    return next((properties[name] for name in names if properties.get(name)), None)


def neutral_source(document):
    """What the Circuit JSON should hold, from a neutral document that is itself the source."""
    board_id, board = the_board(document)
    root = f'/boards/{board_id}'
    copper = {i: layer['side'] for i, layer in board['layers'].items()
              if layer['kind'] == 'copper'}
    order = [s['layer'] for s in board['stackup'].get('strata', []) if s.get('layer') in copper]
    if not order and set(copper.values()) <= {'top', 'bottom'}:
        # Without sheets, the sides order two layers.
        order = sorted(copper, key=lambda i: copper[i] == 'bottom')
    names = layer_names(order)
    ids = {name: layer for layer, name in names.items()}

    def net(reference):
        state = (reference or {}).get('state', 'unknown')
        name = board['nets'][reference['id']]['net_name'] if state == 'net' else None
        return {'net': name, 'known': state != 'unknown'}

    def stack(padstack, at, to_board):
        return {names[layer]: neutral_shape(shape['shape'], at, to_board)
                for layer, shape in padstack['layers'].items()
                if layer in names and shape['state'] == 'shape'}

    tracks = []
    for route_id, route in board.get('routes', {}).items():
        if route['width']['type'] != 'fixed':
            raise ParseError('nonconstant route width')
        for use in route['path']:
            c = use['curve']
            if use.get('interval') is not None:
                raise ParseError('trimmed route curve')
            if c['type'] == 'line':
                points = [xy(c['start']), xy(c['end'])]
            elif c['type'] == 'arc':
                points = arc(*xy(c['center']), c['radius'], c['start_angle'], c['sweep'])
            else:
                raise ParseError('unsupported route curve')
            tracks.append({'key': f'{root}/routes/{route_id}', 'points': points,
                           'layer': names.get(route['layer']), 'width': route['width']['width'],
                           **net(route.get('net'))})

    lands, areas = [], []
    for key, component, pad_id, pad in pads(board_id, board):
        place = component['placement']
        if place['side'] != 'top' or place.get('mirror'):
            raise ParseError('a part that is not on the top side')

        def to_board(x, y, place=place, pad=pad):
            x, y = turned(x, y, pad.get('rotation', 0.0))
            return placed(place, x + pad['position']['x'], y + pad['position']['y'])
        at = to_board(0.0, 0.0)
        turn = place.get('rotation', 0.0) + pad.get('rotation', 0.0)
        shapes = stack(pad['padstack'], (*at, turn), to_board)
        plated = any(d['plating'] == 'plated' for d in pad.get('drills', []))
        lands.append({'key': key, 'via': False,
                      'label': f'pad {component["designator"]} {pad_id} at {where(*at)}',
                      'ref': None if holds_no_part(component) else component['designator'],
                      'pin': pad.get('number'), 'copper': shapes,
                      'hole': bool(pad.get('drills')), 'drilled': plated, 'at': at, 'ids': ids,
                      'unsayable': no_element_for(pad.get('drills', [])),
                      'planes': {names[i] for i in copper if i in names
                                 and board['layers'][i].get('polarity') == 'negative'},
                      **net(component.get('pad_nets', {}).get(pad_id))})
    ends = {}
    for via_id, via in board.get('vias', {}).items():
        key, at = f'{root}/vias/{via_id}', xy(via['position'])
        span = via.get('span')
        ends[key] = (names[span['start']], names[span['end']]) if span else None
        lands.append({'key': key, 'label': f'via at {where(*at)}', 'via': True, 'ref': None,
                      'pin': None, 'copper': stack(via['padstack'], (*at, 0.0), None),
                      'hole': True, 'drilled': True, 'at': at, 'ids': ids, **net(via.get('net'))})
    holes = []
    for hole in neutral_holes(board_id, board):
        if hole['type'] not in ('round', 'slot'):
            raise ParseError(f'a {hole["type"]} hole')
        (ax, ay), (bx, by), width = hole['start'], hole['end'], hole['diameter']
        shape = pill(*hole['at'], math.dist((ax, ay), (bx, by)) + width, width,
                     math.degrees(math.atan2(by - ay, bx - ax)))
        owner = hole['path'].rsplit('/drills/', 1)[0]
        key = hole['path'] if owner == root else owner
        holes.append({'key': key, 'shape': shape, 'plated': hole['plating'] == 'plated',
                      'span': ends.get(key) or (names[order[0]], names[order[-1]])})

    def region(key, layer, area, reference):
        contours = [curve_points(area['outer']), *map(curve_points, area.get('holes', []))]
        areas.append({'key': key, 'layer': names.get(layer), 'contours': contours,
                      **net(reference)})
    for region_id, item in board.get('copper_regions', {}).items():
        for area in item['regions']:
            region(f'{root}/copper_regions/{region_id}', item['layer'], area, item.get('net'))
    for zone_id, zone in board.get('zones', {}).items():
        fill = zone.get('fill') or {}
        if fill.get('validity') != 'current':
            raise ParseError('a zone without a current fill')
        for layer, regions in fill['regions'].items():
            for area in regions:
                region(f'{root}/zones/{zone_id}', layer, area, zone.get('net'))
    # Drawings on copper are on no net: strokes are tracks, and filled shapes are areas.
    for graphic_id, g in board.get('graphics', {}).items():
        if g['layer'] not in copper:
            continue
        key, form = f'{root}/graphics/{graphic_id}', g['geometry']
        stroke, none = g.get('stroke'), {'state': 'unconnected'}
        if form['type'] == 'area' and g.get('filled'):
            region(key, g['layer'], form['region'], none)
        if stroke:
            uses = (form['path'] if form['type'] == 'path' else
                    [use for c in (form['region']['outer'], *form['region'].get('holes', []))
                     for use in c])
            tracks += [{'key': key, 'points': use_points(use), 'layer': names.get(g['layer']),
                        'width': stroke['width'], **net(none)} for use in uses]
    silk = {i: layer['side'] for i, layer in board['layers'].items()
            if layer['kind'] == 'silkscreen'}
    if any(board['layers'][layer]['kind'] == 'paste'
           for *_, pad in pads(board_id, board)
           for layer in (*pad['padstack']['layers'], *pad['padstack'].get('margins', {}))):
        raise ParseError('solder paste in a document written by hand')
    silk_texts = [{'key': f'{root}/texts/{i}', 'text': text['text'], 'at': xy(text['position']),
                   'part': part_of(board, text), 'side': silk[text['layer']],
                   'group': ('text', text['layer']), 'height': kicad_text_size(text),
                   **neutral_look(text)}
                  for i, text in board.get('texts', {}).items() if text['layer'] in silk]
    texts = [{'key': f'{root}/texts/{i}', 'text': text['text'], 'at': xy(text['position']),
              'layer': names[text['layer']], 'height': kicad_text_size(text),
              **neutral_look(text)}
             for i, text in board.get('texts', {}).items() if text['layer'] in names]
    [outline] = board['boundary']
    parts = [{'key': f'{root}/components/{i}', 'ref': c['designator'],
              'at': xy(c['placement']['position']), 'side': c['placement']['side'],
              'fitted': c.get('fitted'), 'turn': c['placement'].get('rotation', 0.0),
              'value': c.get('value'),
              'part number': stated_part_number(c.get('properties', {})),
              'footprint': board['footprints'].get(c['footprint'], {}).get('name') or None,
              'library': board['footprints'].get(c['footprint'], {}).get('attributes',
                                                                        {}).get('library'),
              'kind': c.get('properties', {}).get('source_kind')}
             for i, c in board.get('components', {}).items() if not holds_no_part(c)]
    drawings, drawing_texts = neutral_drawings(board, root)
    return {'parts': parts, 'silk': neutral_silk(board, root, silk), 'silk_texts': silk_texts,
            'drawings': drawings, 'drawing_texts': drawing_texts, 'paste': [],
            'tracks': tracks, 'lands': lands, 'holes': holes, 'areas': areas, 'texts': texts,
            'outline': curve_points(outline['outer']),
            'cutouts': [{'key': f'{root}/boundary/holes/{i}', 'contour': curve_points(c)}
                        for i, c in enumerate(outline.get('holes', []))],
            'thickness': board['stackup'].get('nominal_thickness'), 'layers': len(order),
            'board': root}


# --- The written file -----------------------------------------------------------------------

def bulged(ring):
    """The corners of a ring. A bulge is the tangent of a quarter of the turn of the edge that
    starts there, positive when counterclockwise (docs/neutral-format/tscircuit-writer.md)."""
    vertices, points = ring['vertices'], []
    for a, b in zip(vertices, vertices[1:] + vertices[:1]):
        (ax, ay), (bx, by), bulge = xy(a), xy(b), a.get('bulge', 0.0)
        chord = math.dist((ax, ay), (bx, by))
        if not bulge or chord == 0:
            points.append((ax, ay))
            continue
        # The center lies on the middle line of the chord.
        rise = chord * (1 - bulge * bulge) / (4 * bulge)
        x = (ax + bx) / 2 - (by - ay) / chord * rise
        y = (ay + by) / 2 + (bx - ax) / chord * rise
        start = math.degrees(math.atan2(ay - y, ax - x))
        points += arc(x, y, math.hypot(ax - x, ay - y), start,
                      math.degrees(4 * math.atan(bulge)))[:-1]
    return points


def turn_of(contour):
    """The signed area of a contour: positive when it runs counterclockwise."""
    return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(contour, contour[1:] + contour[:1])) / 2


def written_hole(e):
    """The hole of an element, unplated or in a plated pad."""
    x, y = e['x'], e['y']
    if e.get('hole_offset_x') or e.get('hole_offset_y'):
        raise ParseError('a hole beside the center of its pad')
    # A plated hole of the shapes `circle` and `pill` has no hole shape of its own.
    kind = e.get('hole_shape') or {'circle': 'circle', 'pill': 'pill_with_pad'}.get(e.get('shape'))
    if kind == 'circle':
        return circle(x, y, e['hole_diameter'])
    if kind == 'pill':
        turn = e['ccw_rotation'] if e.get('shape') == 'hole_with_polygon_pad' else 0.0
        return pill(x, y, e['hole_width'], e['hole_height'], turn)
    if kind == 'pill_with_pad':
        return pill(x, y, e['hole_width'], e['hole_height'], e['ccw_rotation'])
    if kind == 'rotated_pill':
        # The hole of a polygon pad has no turn of its own. It turns with the whole pad.
        own = e['type'] == 'pcb_plated_hole' and e['shape'] != 'hole_with_polygon_pad'
        turn = e['hole_ccw_rotation'] if own else e['ccw_rotation']
        return pill(x, y, e['hole_width'], e['hole_height'], turn)
    if kind == 'rect':
        return box(x, y, e['hole_width'], e['hole_height'])
    raise ParseError(f'unknown hole shape {kind}')


def written_copper(e):
    """The copper of a pad element."""
    shape = e['shape']
    if e['type'] == 'pcb_smtpad':
        if shape == 'polygon':
            return [[xy(p) for p in e['points']]]
        x, y = e['x'], e['y']
        if shape == 'circle':
            return circle(x, y, 2 * e['radius'])
        if shape in ('rotated_rect', 'rotated_pill'):
            radius = e['radius'] if shape == 'rotated_pill' else e.get('corner_radius') or 0.0
            return box(x, y, e['width'], e['height'], radius, e['ccw_rotation'])
    else:
        x, y = e['x'], e['y']
        if shape == 'circle':
            return circle(x, y, e['outer_diameter'])
        if shape == 'pill':
            return pill(x, y, e['outer_width'], e['outer_height'], e['ccw_rotation'])
        if shape in ('circular_hole_with_rect_pad', 'rotated_pill_hole_with_rect_pad'):
            return box(x, y, e['rect_pad_width'], e['rect_pad_height'],
                       e.get('rect_border_radius') or 0.0, e.get('rect_ccw_rotation') or 0.0)
        if shape == 'hole_with_polygon_pad':
            at = [turned(p['x'], p['y'], e['ccw_rotation']) for p in e['pad_outline']]
            return [[(x + a, y + b) for a, b in at]]
    raise ParseError(f'unknown shape {shape} of {e["type"]}')


def written_paste(e):
    """The shape of a `pcb_solder_paste`."""
    shape = e['shape']
    if shape == 'polygon':
        return [[xy(p) for p in ring] for ring in (e['points'], *e.get('holes', []))]
    if shape == 'circle':
        return circle(e['x'], e['y'], 2 * e['radius'])
    turn = e['ccw_rotation'] if shape.startswith('rotated_') else 0.0
    if shape in ('rect', 'rotated_rect'):
        return box(e['x'], e['y'], e['width'], e['height'], e.get('corner_radius') or 0.0, turn)
    if shape in ('pill', 'rotated_pill', 'oval'):
        return pill(e['x'], e['y'], e['width'], e['height'], turn)
    raise ParseError(f'unknown shape {shape} of pcb_solder_paste')


def written_silk(elements):
    """The silkscreen of the file: edges, circles, filled shapes, and texts. Each filled shape or
    outline becomes what it draws, so it does not matter which element drew it."""
    edges, circles, areas, texts = [], [], [], []
    names = {e['source_component_id']: e.get('name', '') for e in elements
             if e['type'] == 'source_component'}
    parts = {e['pcb_component_id']: names.get(e.get('source_component_id'), '')
             for e in elements if e['type'] == 'pcb_component'}
    for e in elements:
        kind = e['type'].removeprefix('pcb_silkscreen_')
        if kind == e['type']:
            continue
        side = e['layer']
        part = parts.get(e.get('pcb_component_id'), e.get('pcb_component_id') or '')
        if kind == 'line':
            edges.append(((e['x1'], e['y1']), (e['x2'], e['y2']), side, e['stroke_width'],
                          (part, False), False))
        elif kind == 'path':
            route = [xy(p) for p in e['route']]
            edges += [(a, b, side, e['stroke_width'], (part, False), False)
                      for a, b in zip(route, route[1:])]
        elif kind == 'circle':
            ring = circle(*xy(e['center']), 2 * e['radius'])
            if e.get('is_filled'):
                areas.append({'part': part, 'side': side, 'shape': ring})
            else:
                circles.append({'part': part, 'side': side, 'width': e['stroke_width'],
                                'circle': (*xy(e['center']), e['radius'])})
        elif kind == 'rect':
            shape = box(*xy(e['center']), e['width'], e['height'], e.get('corner_radius') or 0.0,
                        e.get('ccw_rotation') or 0.0)
            # Without the field, the definition fills it.
            filled = e.get('is_filled', True)
            if filled:
                areas.append({'part': part, 'side': side, 'shape': shape})
            if e.get('has_stroke', not filled):
                [ring] = drawing(shape)
                dashed = bool(e.get('is_stroke_dashed'))
                edges += [(a, b, side, e['stroke_width'], (part, False), dashed)
                          for a, b in zip(ring, ring[1:] + ring[:1])]
        elif kind == 'text':
            texts.append({'part': part, 'side': side, 'text': e['text'], **written_look(e),
                          'at': xy(e['anchor_position']), 'height': e['font_size']})
        else:
            raise ParseError(f'unknown element pcb_silkscreen_{kind}')
    return edges, circles, areas, texts


def written_drawings(elements):
    """The courtyard, fabrication, and mechanical drawings of the file: edges, each with its
    layer, its width or None, its part and fill, whether it is dashed, and its name; courtyard
    circles; and texts."""
    edges, circles, texts = [], [], []
    names = {e['source_component_id']: e.get('name', '') for e in elements
             if e['type'] == 'source_component'}
    parts = {e['pcb_component_id']: names.get(e.get('source_component_id'), '')
             for e in elements if e['type'] == 'pcb_component'}
    for e in elements:
        sheet = next((s for s, start in ELEMENTS.items() if e['type'].startswith(start)), None)
        if not sheet:
            continue
        kind = e['type'].removeprefix(ELEMENTS[sheet])
        layer = (sheet, e['layer'])
        part = parts.get(e.get('pcb_component_id'), e.get('pcb_component_id') or '')
        if kind == 'text':
            texts.append({'layer': layer, 'part': part, 'text': e['text'], **written_look(e),
                          'at': xy(e['anchor_position']), 'height': e['font_size'],
                          'name': e.get('name') or None})
            continue
        width = None
        if sheet != 'courtyard' and e.get('has_stroke', True):
            width = e['stroke_width']
        filled = bool(e.get('is_filled', False))
        if kind == 'circle':
            circles.append({'layer': layer, 'part': part,
                            'circle': (*xy(e['center']), e['radius'])})
            continue
        if kind == 'line':
            ring = [(e['x1'], e['y1']), (e['x2'], e['y2'])]
        elif kind == 'path':
            ring = [xy(p) for p in e['route']]
        elif kind == 'rect':
            [ring] = drawing(box(*xy(e['center']), e['width'], e['height'],
                                 e.get('corner_radius') or 0.0, e.get('ccw_rotation') or 0.0))
            ring = ring + ring[:1]
        elif kind in ('outline', 'polygon') and sheet == 'courtyard':
            ring = [xy(p) for p in e['outline' if kind == 'outline' else 'points']]
            filled = kind == 'polygon'
            # A reader may close an outline, and a polygon is closed.
            if len(ring) > 2 and math.dist(ring[0], ring[-1]) > NOTHING:
                ring = ring + ring[:1]
        else:
            raise ParseError(f'unknown element {e["type"]}')
        dashed = bool(e.get('is_dashed') or e.get('is_stroke_dashed'))
        edges += [(a, b, layer, width, (part, filled), dashed, e.get('name') or None)
                  for a, b in zip(ring, ring[1:])]
    return edges, circles, texts


def pour_contours(e):
    """The contours of a written pour, and whether a ring turns against the definitions."""
    if e['shape'] == 'polygon':
        return [[xy(p) for p in e['points']]], False
    if e['shape'] != 'brep':
        raise ParseError(f'unknown pour shape {e["shape"]}')
    rings = e['brep_shape']
    contours = [bulged(rings['outer_ring']), *map(bulged, rings['inner_rings'])]
    # The definitions ask for a clockwise outer ring and counterclockwise inner rings.
    return contours, turn_of(contours[0]) > 0 or any(turn_of(c) < 0 for c in contours[1:])


def written_board(elements):
    """The same lists as those of the source, from the elements of a Circuit JSON file."""
    by_type = {}
    for e in elements:
        by_type.setdefault(e['type'], []).append(e)

    def by_id(kind):
        # `compare_references` says when two elements have one ID. We compare both.
        found = {}
        for e in by_type.get(kind, []):
            found.setdefault(e.get(f'{kind}_id'), e)
        return found

    def every(kind):
        return by_type.get(kind, [])
    nets, ports = by_id('source_net'), by_id('pcb_port')
    parts, components = by_id('source_component'), by_id('pcb_component')
    traces, on_port = by_id('source_trace'), {}
    for trace in every('source_trace'):
        for port in trace['connected_source_port_ids']:
            on_port.setdefault(port, set()).update(trace['connected_source_net_ids'])

    def on(net_ids):
        """The net of an element. Two nets are never one, not even when they share a name."""
        return {'net': nets[next(iter(net_ids))]['source_net_id'] if len(net_ids) == 1 else None,
                'names': sorted(nets[n]['name'] for n in net_ids)}

    lands, holes = [], []
    for kind in ('pcb_smtpad', 'pcb_plated_hole'):
        for e in every(kind):
            port = e.get('pcb_port_id')
            net_ids = on_port.get(ports[port]['source_port_id'], set()) if port else set()
            shape, drilled = written_copper(e), kind == 'pcb_plated_hole'
            part = components.get(e.get('pcb_component_id'))
            part = parts.get(part.get('source_component_id'), {}).get('name') if part else None
            lands.append({'via': False, 'drilled': drilled, 'shape': shape, 'ref': part or None,
                          'layers': e['layers'] if drilled else [e['layer']], 'port': port,
                          'pin': (e.get('port_hints') or [None])[0], **on(net_ids)})
            if drilled:
                holes.append({'shape': written_hole(e), 'plated': True, 'span': None})
    for e in every('pcb_via'):
        net_ids = {e['source_net_id']} if e.get('source_net_id') else set()
        if e.get('source_trace_id'):
            net_ids |= set(traces[e['source_trace_id']]['connected_source_net_ids'])
        lands.append({'via': True, 'drilled': True, 'layers': e['layers'], 'ref': None,
                      'shape': circle(e['x'], e['y'], e['outer_diameter']), 'pin': None,
                      **on(net_ids)})
        span = (None if e.get('through_hole', True)
                else (e['topmost_drill_layer'], e['bottommost_drill_layer']))
        ends = e.get('from_layer'), e.get('to_layer')
        if any(end is not None and end != stated for end, stated in zip(ends,
                                                                      span or ('top', 'bottom'))):
            raise ParseError(f'a via from {ends[0]} to {ends[1]} that is drilled otherwise')
        holes.append({'shape': circle(e['x'], e['y'], e['hole_diameter']), 'plated': True,
                      'span': span})
    for e in every('pcb_hole'):
        holes.append({'shape': written_hole(e), 'plated': False, 'span': None})

    areas = []
    for e in every('pcb_copper_pour'):
        contours, backward = pour_contours(e)
        areas.append({'layer': e['layer'], 'contours': contours, 'backward': backward,
                      **on({e['source_net_id']} if e.get('source_net_id') else set())})
    boards, cutouts = by_type.get('pcb_board', []), []
    if len(boards) > 1:
        raise ParseError(f'{len(boards)} boards')
    for e in every('pcb_cutout'):
        if e['shape'] == 'circle':
            cutouts.append(drawing(circle(*xy(e['center']), 2 * e['radius']))[0])
        elif e['shape'] == 'polygon':
            cutouts.append([xy(p) for p in e['points']])
        else:
            raise ParseError(f'unknown cutout shape {e["shape"]}')
    texts = [{'text': e['text'], 'layer': e['layer'], 'at': xy(e['anchor_position']),
              'height': e.get('font_size'), **written_look(e)}
             for e in by_type.get('pcb_copper_text', [])]
    return {'lands': lands, 'holes': holes, 'areas': areas, 'cutouts': cutouts, 'texts': texts,
            'board': boards[0] if boards else None, 'parts': written_parts(elements)}


def written_parts(elements):
    """What the file says of each placed part."""
    sources = {e['source_component_id']: e for e in elements
               if e['type'] == 'source_component'}
    generated = {e.get('pcb_component_id'): e['footprinter_string'] for e in elements
                 if e['type'] == 'cad_component' and e.get('footprinter_string') is not None}
    parts = []
    for e in elements:
        if e['type'] != 'pcb_component':
            continue
        source = sources.get(e.get('source_component_id'), {})
        ftype = source.get('ftype', 'simple_chip')
        field = {'simple_resistor': 'resistance', 'simple_capacitor': 'capacitance',
                 'simple_inductor': 'inductance'}.get(ftype)
        parts.append({'ref': source.get('name', ''),
                      'at': xy(e['center']) if e.get('center') else None, 'side': e.get('layer'),
                      'size': (e.get('width'), e.get('height')),
                      'fitted': None if e.get('do_not_place') is None else not e['do_not_place'],
                      'turn': e.get('rotation'),
                      'kind': None if ftype == 'simple_chip' else ftype,
                      'number': source.get(field) if field else None,
                      'typed': source.get(f'display_{field}') if field else None,
                      'value': source.get('display_value'),
                      'part number': source.get('manufacturer_part_number'),
                      'footprint': ((e.get('metadata') or {}).get('kicad_footprint')
                                    or {}).get('footprintName'),
                      'generated': generated.get(e.get('pcb_component_id'))})
    return parts


# --- The notes ------------------------------------------------------------------------------

# The IDs our adapter gives the pieces of copper and the texts of a source board.
ADAPTED = (
    # The adapter's own notes have the number of a part in the source.
    (re.compile(r'/components/(\d+)(/.*)?'), '/boards/board/components/component-{}{}'),
    # Both where the pad is, in its footprint, and at the part that uses it.
    (re.compile(r'/boards/board/(?:components|footprints)/[^/]+/pads/pad-(\d+)(/.*)?'),
     '/copper/{}{}'),
    (re.compile(r'/boards/board/footprints/footprint-(\d+)(/name)'),
     '/boards/board/components/component-{}/footprint{}'),
    (re.compile(r'/boards/board/(?:routes|vias|copper_regions)/copper-(\d+)(/.*)?'), '/copper/{}{}'),
    (re.compile(r'/boards/board/copper_regions/copper-text-(\d+)(/.*)?'), '/texts/{}{}'),
    (re.compile(r'/boards/board/graphics/graphic-(\d+)(/.*)?'), '/graphics/{}{}'),
    # An area that crosses itself becomes one drawing for each part.
    (re.compile(r'/boards/board/graphics/graphic-(\d+)-part-(\d+)'), '/graphics/{}/parts/{}'),
    # The document has a list of outlines, and the source one outline.
    (re.compile(r'/boards/board/boundary/0/holes/(\d+)(/.*)?'), '/boards/board/boundary/holes/{}{}'),
)


class Notes:
    """What the notes say, by the path of an object of the source and of its fields.

    A note on an object explains only that the object is missing, and a note on a field only a
    difference in that field.
    """

    def __init__(self, notes, adapted, counted=()):
        self.paths, self.dropped, self.bounds = set(), set(), {}
        # The paths of losses as the neutral document has them, for the columns that compare with
        # it.
        self.document = set()
        # Notes that stand for more objects than the paths they list, and what they still may
        # excuse in each layer.
        self.counted = [(count, [self.source_path(p, adapted) for p in paths])
                        for count, paths in counted]
        self.spares = {}
        # The same counts with the paths as they are, for the columns that compare with the
        # neutral document.
        self.counted_document = list(counted)
        for code, path, *bound in notes:
            if code in ('target.feature_dropped', 'target.intent_flattened'):
                self.document.add(path)
            path = self.source_path(path, adapted)
            self.paths.add(path)
            if code == 'target.feature_dropped':
                self.dropped.add(path)
            if code == 'geometry.approximated' and bound and bound[0] is not None:
                self.bounds[path] = max(bound[0], self.bounds.get(path, 0))
        # What each path starts with, up to each of its slashes.
        self.above, self.above_dropped = (
            {path[:i + 1] for path in paths for i, c in enumerate(path) if c == '/'}
            for paths in (self.paths, self.dropped))

    @staticmethod
    def source_path(path, adapted):
        """The path of a note as the path of an object of the source."""
        pad = PAD_NET.fullmatch(path)
        if pad:
            path = f'{pad[1]}/pads/{pad[2]}/net'
        for pattern, form in ADAPTED if adapted else ():
            match = pattern.fullmatch(path)
            if match:
                path = form.format(match[1], match[2] or '')
        return path

    def budget(self, layers):
        """`layers` has the kind and the layer of each object by its path. A counted note excuses,
        beside the objects it lists, as many of that kind on its layer as its count is above their
        number. One on a field excuses the same difference of that many of them, and none that is
        missing."""
        self.spares = {}
        for count, paths in self.counted:
            layer = next((layers[own] for own in (p.partition('/parts/')[0] for p in paths)
                          if own in layers), None)
            if layer is None:
                split = [p.rpartition('/') for p in paths]
                layer = next(((layers[key], f'/{field}') for key, _, field in split
                              if key in layers), None)
            if layer is not None:
                self.spares[layer] = self.spares.get(layer, 0) + count - len(paths)

    def spare(self, layer):
        """Whether a counted note still excuses one missing object of this layer, or one object
        with this difference for a pair of a layer and a field, and uses it."""
        if self.spares.get(layer, 0) <= 0:
            return False
        self.spares[layer] -= 1
        return True

    def left_out(self, key, *fields):
        """The same as `on`, only for notes that say that something is left out. A note that says
        that an arc became chords may stand at the same path, but it explains nothing missing."""
        return self.names(self.dropped, self.above_dropped, key, fields)

    def on(self, key, *fields):
        """Whether a note names one of these fields of an object, or itself for ''. A field that
        ends in / stands for everything below it."""
        return self.names(self.paths, self.above, key, fields)

    @staticmethod
    def names(paths, above, key, fields):
        return any(key + field in paths or field.endswith('/') and key + field in above
                   for field in fields)


# --- Comparing ------------------------------------------------------------------------------

class Filed:
    """Items filed by one point of each, so that a question about a place looks only at the items
    there. An item without a point is never found, and one that is taken is not found again."""

    def __init__(self, items, place, size=1.0):
        self.items, self.size = list(items), size
        self.points = [place(item) for item in self.items]
        self.cells, self.taken = {}, set()
        for i, point in enumerate(self.points):
            if point is not None:
                self.cells.setdefault(self.cell(*point), []).append(i)

    def cell(self, x, y):
        return math.floor(x / self.size), math.floor(y / self.size)

    def within(self, x0, y0, x1, y1):
        """The numbers of the items whose point lies in a box, in the order they came in."""
        # A little more, so that rounding drops none at the rim.
        x0, y0, x1, y1 = x0 - 1e-9, y0 - 1e-9, x1 + 1e-9, y1 + 1e-9
        (left, bottom), (right, top) = self.cell(x0, y0), self.cell(x1, y1)
        if (right - left + 1) * (top - bottom + 1) > len(self.items):
            near_it = range(len(self.items))
        else:
            near_it = sorted(i for column in range(left, right + 1)
                             for row in range(bottom, top + 1)
                             for i in self.cells.get((column, row), ()))
        return [i for i in near_it if i not in self.taken and self.points[i] is not None
                and x0 <= self.points[i][0] <= x1 and y0 <= self.points[i][1] <= y1]

    def at(self, point, reach=TOLERANCE):
        """The numbers of the items whose point is this one, to the tolerance."""
        x, y = point
        return self.within(x - reach, y - reach, x + reach, y + reach)

    def take(self, numbers):
        self.taken.update(numbers)

    def rest(self):
        return [item for i, item in enumerate(self.items) if i not in self.taken]


class Cell:
    """One comparison: how much we compared, what is wrong, and what a note explains."""

    def __init__(self, compared=0):
        self.compared = compared
        self.wrong = []
        self.noted = []

    def differ(self, noted, text):
        (self.noted if noted else self.wrong).append(text)

    def result(self):
        word = ('wrong' if self.wrong else 'noted' if self.noted else
                'right' if self.compared else 'nothing to compare')
        return {'result': word, 'compared': self.compared, 'wrong': self.wrong,
                'noted': self.noted}


def faces(land):
    """A pad without a plated hole is one element for each layer; every other land is one element.
    An unplated hole is an element of its own."""
    if land['drilled'] or land['via']:
        return [(land, None)]
    return [(land, layer) for layer in land['copper']]


def join_pieces(source, written):
    """The elements of one pad on one layer as one drawing. They are one only when together they
    are the copper of the source, with its part, its number, and its net on each of them."""
    written = Filed(written, lambda e: None if e['drilled'] or not isinstance(e['shape'], list)
                    else center(e['shape']))
    joined = []
    for land, layer in (f for land in source for f in faces(land)):
        shape = land['copper'].get(layer)
        if not isinstance(shape, list) or len(shape) < 2:
            continue
        x0, y0, x1, y1 = bounds(shape)
        numbers = []
        for i in written.within(x0, y0, x1, y1):
            e = written.items[i]
            if (e['layers'] == [layer]
                    # A pad of no part has no part in the file either.
                    and land['ref'] == e['ref'] and e['pin'] == land['pin']
                    and [land['net']] == (e['names'] or [None])):
                a0, b0, a1, b1 = bounds(e['shape'])
                port = written.items[numbers[0]]['port'] if numbers else e['port']
                if (min(a0 - x0, b0 - y0, x1 - a1, y1 - b1) >= -TOLERANCE - CHORDS
                        and e['port'] == port):
                    numbers.append(i)
        pieces = [written.items[i] for i in numbers]
        whole = [c for e in pieces for c in e['shape']]
        if len(pieces) > 1 and same_shape(shape, whole):
            written.take(numbers)
            joined.append({**pieces[0], 'shape': whole, 'pieces': len(pieces)})
    return written.rest() + joined


def holds(outer, inner):
    """Whether all of the edge of `inner` lies on or inside `outer`, a shape without dents."""
    outer = drawing(outer)
    edge = [p for c in drawing(inner) for p in c]
    return all(any(inside(p, c) for c in outer)
               for p in off_edge(edge, outer, TOLERANCE + CHORDS))


def stack_pads(source, written):
    """A plated pad with more copper on some layers than on others is a plated hole with the
    shape that all have, and a surface pad over it on each of those layers. They are one only
    where the surface pad is the copper of the source, holds the shape of the hole's element, and
    has its part, number, port, and net. A pad that is missing leaves the layer with that shape."""
    written = Filed(written, lambda e: center(e['shape']))
    for land in source:
        if land['via'] or not land['drilled'] or not land['copper']:
            continue
        for i in written.at(center(next(iter(land['copper'].values())))):
            hole = written.items[i]
            # A hole that has its surface pads belongs to another pad at this place.
            if (not hole['drilled'] or hole['via'] or hole['pin'] != land['pin']
                    or land['ref'] not in (None, hole['ref']) or 'over' in hole):
                continue
            over = {}
            for layer, shape in land['copper'].items():
                if layer not in hole['layers'] or same_shape(shape, hole['shape']):
                    continue
                for j in written.at(center(shape), 2 * TOLERANCE + CHORDS):
                    e = written.items[j]
                    if (not e['drilled'] and e['layers'] == [layer]
                            and (e['ref'], e['pin'], e['port'], e['names'])
                            == (hole['ref'], hole['pin'], hole['port'], hole['names'])
                            and same_shape(shape, e['shape'])
                            and holds(e['shape'], hole['shape'])):
                        over[layer] = j
                        break
            if over:
                written.items[i] = {**hole, 'over': {layer: written.items[j]['shape']
                                                     for layer, j in over.items()}}
                written.take(over.values())
                break
    return written.rest()


def pair_lands(source, written):
    """Pairs of ((land, layer or None), element), and what is left on both sides."""
    written = join_pieces(source, stack_pads(source, list(written)))

    def score(a, b):
        land, layer = a
        shapes = land['copper'].values() if layer is None else [land['copper'][layer]]
        like = sum((16 * (land['via'] == b['via'] and (layer is None) == b['drilled']),
                    8 * (layer is None or b['layers'] == [layer]),
                    4 * (land['ref'] == b['ref']),
                    2 * (land['pin'] == b['pin'] and [land['net']] == (b['names'] or [None])),
                    any(same_shape(s, b['shape']) for s in shapes)))
        # Stacked blind vias differ in their layers only.
        return 2 * like + (sorted(land['copper']) == sorted(b['layers']))

    def position(item):
        if isinstance(item, dict):
            return center(item['shape'])
        land, layer = item
        # An element without a position of its own is placed by its shape.
        shapes = list(land['copper'].values()) if layer is None else [land['copper'][layer]]
        return center(shapes[0]) if shapes else land['at']
    return pair([f for land in source for f in faces(land)], written, position, TOLERANCE, score)


def named(number):
    """A pad number in a report: an empty one is stated, a missing one is not."""
    return {None: 'missing', '': 'empty'}.get(number, number)


def land_label(land, layer):
    return f'{land["label"]} on {listed(land["copper"] if layer is None else [layer])}'


def element_text(e):
    """A pad or via of the file that the source does not have."""
    kind = 'via' if e['via'] else f'pad {e.get("ref") or "of no part"} {named(e.get("pin"))}'
    return (f'{kind} at {where(*center(e["shape"]))} on {listed(e["layers"])}, '
            f'{describe(e["shape"])}, on net {" and ".join(e["names"]) or "none"}')


def compare_nets(pairs, missing, extra, notes):
    cell = Cell(len(pairs) + len(missing))
    known = {}
    for (land, layer), e in pairs:
        key, label, names = land['key'], land_label(land, layer), ' and '.join(e['names'])
        if land['ref'] != e['ref']:
            cell.differ(notes.on(key, '/owner'), f'{label}: part {e["ref"] or "without a name"}, '
                                                 f'expected {land["ref"] or "no part"}')
        if land['pin'] != e['pin']:
            cell.differ(notes.on(key, '/number'), f'{label}: number {named(e["pin"])}, '
                                                  f'expected {named(land["pin"])}')
        if not land['known']:
            # A note on a pad that was given once for each face names the first of the two.
            twin = land.get('twin')
            noted = notes.on(key, '/net') or bool(twin) and notes.on(twin, '/net')
            cell.differ(noted, f'{label}: unknown net became {names or "no net"}')
        elif [land['net']] != (e['names'] or [None]):
            cell.differ(notes.on(key, '/net'),
                        f'{label}: net {names or "missing"}, expected {land["net"] or "none"}')
        elif known.setdefault(land['net'], e['net']) != e['net']:
            # Equal names are not enough: the pads and vias must share one net.
            cell.wrong.append(f'{label}: a second net named {names}, expected the first one')
    for land, layer in missing:
        cell.differ(gone(land, layer, notes), f'{land_label(land, layer)} is missing, expected on '
                                              f'net {land["net"] or "none"}')
    cell.wrong += [f'{element_text(e)}, is extra' for e in extra]
    return cell


def gone(land, layer, notes):
    """Whether a note says that a land, or its copper on one layer, is left out. Of a pad, a note
    excuses that only for copper that Circuit JSON cannot hold: around a hole that no element has,
    on a plane layer, which is drawn as gaps, or on an inner layer of a part on the bottom, where
    the source does not say which layer it ends up on. The note must name that layer, except for
    such an inner one. A mask, paste, number, or other field that is left out never takes the
    copper."""
    inner = land.get('below') and (layer or '').startswith('inner')
    plane = layer in land.get('planes', ())
    if not (land['via'] or land.get('unsayable') or inner or plane):
        return False
    if layer is None:
        return notes.left_out(land['key'], '')
    own = None if inner else land.get('ids', {}).get(layer)
    at = f'/padstack/layers/{own}' if own else '/padstack/layers'
    return notes.left_out(land['key'], '', f'{at}/', *((at,) if own else ()))


def covered(shape, net, layer, areas):
    """Whether one area of the net on the layer holds all of the shape, to the tolerance. A ring
    listed on a layer where the source has none is right only then: it adds no copper."""
    if net is None:
        return False
    at = center(shape)
    rings = []
    for contour in drawing(shape):
        ring = []
        for x, y in contour:
            far = math.dist((x, y), at)
            keep = 1 - TOLERANCE / far if far > TOLERANCE else 1
            ring.append((at[0] + (x - at[0]) * keep, at[1] + (y - at[1]) * keep))
        rings.append(ring)

    def cuts(contour, ring):
        x0, y0, x1, y1 = bounds([ring])
        sides = list(zip(ring, ring[1:] + ring[:1]))
        for a, b in zip(contour, contour[1:] + contour[:1]):
            if (max(a[0], b[0]) < x0 or min(a[0], b[0]) > x1
                    or max(a[1], b[1]) < y0 or min(a[1], b[1]) > y1):
                continue
            if inside(a, ring) or any(crosses(a, b, c, d) for c, d in sides):
                return True
        return False

    def holds_all(area, ring):
        # A plane has thousands of holes: only one whose box meets the ring's needs a look.
        outer, *holes = area['contours']
        if 'boxes' not in area:
            area['boxes'] = [bounds([h]) for h in holes]
        x0, y0, x1, y1 = bounds([ring])
        near_ring = (h for h, (a0, b0, a1, b1) in zip(holes, area['boxes'])
                     if a0 <= x1 and a1 >= x0 and b0 <= y1 and b1 >= y0)
        return (inside(ring[0], outer) and not cuts(outer, ring)
                and not any(inside(ring[0], h) or cuts(h, ring) for h in near_ring))

    return any(all(holds_all(a, r) for r in rings)
               for a in areas if a['layer'] == layer and a['net'] == net)


def crosses(a, b, c, d):
    """Whether two segments cross, each through the inside of the other."""
    def side(o, p, q):
        return (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    return side(a, b, c) * side(a, b, d) < 0 and side(c, d, a) * side(c, d, b) < 0


def compare_pads(pairs, missing, extra, notes, areas=()):
    """The copper of pads and vias, layer by layer."""
    cell = Cell(len(pairs) + len(missing))
    poured = {}
    for area in areas:
        poured.setdefault((area['layer'], area['net']), []).append(area)
    for (land, layer), e in pairs:
        label = land_label(land, layer)
        copper = land['copper'] if layer is None else {layer: land['copper'][layer]}
        if 'pieces' in e:
            cell.differ(notes.on(land['key'], '/padstack/layers'),
                        f'{label}: {e["pieces"]} pads for its separate pieces')
        # A layer without a ring may be listed where the element's shape on it adds no copper.
        drawn_on = [n for n in e['layers']
                    if layer is not None or n in copper
                    or not covered(e['shape'], land['net'], n, poured.get((n, land['net']), ()))]
        if sorted(copper) != sorted(drawn_on):
            # The note says that a layer is listed too much, never that one is left out.
            more = layer is None and set(copper) < set(drawn_on)
            cell.differ(more and notes.on(land['key'], '/padstack/layers'),
                        f'{land["label"]}: on {listed(e["layers"])}, expected {listed(copper)}')
        # Without a ring on any layer, the copper of a via ends at its hole.
        shapes = copper or ({'': land['hole']} if isinstance(land['hole'], dict) else {})
        differ = {}
        for name, shape in shapes.items():
            got = e.get('over', {}).get(name, e['shape'])
            if not same_shape(shape, got):
                # A plated pad has one shape on all layers, so another one needs a note at each
                # layer that has it. A note at one layer explains no other layer.
                own = land['ids'].get(name)
                said = bool(land['drilled'] and not land['via'] and own is not None
                            and notes.on(land['key'], f'/padstack/layers/{own}'))
                text = f'{describe(got)}, expected {describe(shape)}'
                differ.setdefault((said, text), []).append(name)
        for (said, text), names in differ.items():
            on = f' on {listed(names)}' if any(names) else ''
            cell.differ(said, f'{land["label"]}{on}: {text}')
    for land, layer in missing:
        copper = land['copper'].values() if layer is None else [land['copper'][layer]]
        cell.differ(gone(land, layer, notes),
                    f'{land_label(land, layer)} is missing: '
                    f'{describe(next(iter(copper))) if copper else "only its hole"}')
    cell.wrong += [f'{element_text(e)}, is extra' for e in extra]
    return cell


def listed(layers):
    return ', '.join(sorted(layers)) or 'no layer'


def compare_drills(source, written, notes):
    cell = Cell(len(source))

    def wall(hole):
        return 'plated' if hole['plated'] else 'unplated'

    def alike(a, b):
        # A hole without a span goes through the whole board.
        same_span = not a['span'] or a['span'] == (b['span'] or ('top', 'bottom'))
        return (8 * (a['plated'] == b['plated']) + 4 * same_shape(a['shape'], b['shape'])
                + 2 * same_span + (not notes.left_out(a['key'], '')))

    def place(h):
        return center(h['shape'])

    def through(hole):
        first, last = hole['span'] or ('top', 'bottom')
        return f'from {first} to {last}'

    # The second half of a pad takes only an element that no other hole takes, and is not missing
    # without one.
    pairs, missing, extra = pair([h for h in source if not h.get('second')], written, place,
                                 TOLERANCE, alike)
    halves, _, extra = pair([h for h in source if h.get('second')], extra, place, TOLERANCE,
                            alike)
    for hole, e in pairs + halves:
        at = where(*center(hole['shape']))
        if hole['plated'] != e['plated'] or not same_shape(hole['shape'], e['shape']):
            cell.wrong.append(f'hole at {at} {through(e)}: {wall(e)}, {describe(e["shape"])}, '
                              f'expected {wall(hole)}, {describe(hole["shape"])}')
        if hole['span'] and hole['span'] != (e['span'] or ('top', 'bottom')):
            cell.differ(notes.on(hole['key'], '/span'),
                        f'hole at {at}: {through(e)}, expected {through(hole)}')
    for hole in missing:
        cell.differ(notes.left_out(hole['key'], ''),
                    f'{wall(hole)} hole at {where(*center(hole["shape"]))} {through(hole)} is '
                    f'missing: {describe(hole["shape"])}')
    cell.wrong += [f'{wall(e)} hole at {where(*center(e["shape"]))} {through(e)} is extra: '
                   f'{describe(e["shape"])}' for e in extra]
    return cell


class Rings:
    """The contours of one area, filed so that a question about a point looks only at what is
    near it. A plane has thousands of holes with many corners each. The answers are those of
    `inside` on every contour."""

    # Millimeters: the cells that the holes are filed in.
    CELL = 1.0

    def __init__(self, contours):
        self.contours = contours
        self.boxes = [bounds([c]) for c in contours]
        self.bands = [None] * len(contours)
        self.cells, self.large = {}, []
        for i, (x0, y0, x1, y1) in enumerate(self.boxes[1:], 1):
            columns = range(math.floor((x0 - 2 * NOTHING) / self.CELL),
                            math.floor((x1 + 2 * NOTHING) / self.CELL) + 1)
            rows = range(math.floor((y0 - 2 * NOTHING) / self.CELL),
                         math.floor((y1 + 2 * NOTHING) / self.CELL) + 1)
            if len(columns) * len(rows) > 64:
                self.large.append(i)
                continue
            for column in columns:
                for row in rows:
                    self.cells.setdefault((column, row), []).append(i)

    def holes_at(self, point):
        """The holes whose box holds a point: no other one can."""
        x, y = point
        for i in (*self.large,
                  *self.cells.get((math.floor(x / self.CELL), math.floor(y / self.CELL)), ())):
            if self.boxed(i, point):
                yield i

    def boxed(self, i, point):
        x, y = point
        x0, y0, x1, y1 = self.boxes[i]
        return (x0 - NOTHING <= x <= x1 + NOTHING) and (y0 - NOTHING <= y <= y1 + NOTHING)

    def edges(self, i, low, high):
        """The edges of a contour that may reach into these heights."""
        if self.bands[i] is None:
            contour = self.contours[i]
            sides = list(zip(contour, contour[1:] + contour[:1]))
            _, y0, _, y1 = self.boxes[i]
            count = min(len(sides) // 8 + 1, 1024)
            size = (y1 - y0) / count or 1.0
            bands = [[] for _ in range(count)]
            for side in sides:
                (_, ay), (_, by) = side
                first = min(count - 1, int((min(ay, by) - y0) / size))
                last = min(count - 1, int((max(ay, by) - y0) / size))
                for band in range(first, last + 1):
                    bands[band].append(side)
            self.bands[i] = y0, size, bands
        y0, size, bands = self.bands[i]
        first = max(0, min(len(bands) - 1, int((low - y0) / size)))
        last = max(0, min(len(bands) - 1, int((high - y0) / size)))
        if first == last:
            return bands[first]
        return [side for band in bands[first:last + 1] for side in band]

    def inside(self, i, point):
        """`inside(point, contour i)`."""
        if not self.boxed(i, point):
            return False
        x, y = point
        winding = 0
        for (ax, ay), (bx, by) in self.edges(i, y, y):
            if (ay <= y) != (by <= y) and ax + (y - ay) * (bx - ax) / (by - ay) > x:
                winding += 1 if by > ay else -1
        return winding != 0


def on_copper(point, rings):
    """Whether a point lies in an area: inside its outer contour and in none of its holes."""
    return rings.inside(0, point) and not any(rings.inside(i, point)
                                              for i in rings.holes_at(point))


def buried(corner, rings, own):
    """Whether a corner of contour `own` of an area lies in a gap that another of its contours
    leaves: inside another hole, or for a hole outside the outline. Holes may cross each other
    and the outline, so such a corner is no corner of the copper."""
    y = corner[1]

    def clear(i):
        return all(segment_distance(corner, a, b) > NOTHING
                   for a, b in rings.edges(i, y - 2 * NOTHING, y + 2 * NOTHING))

    if own != 0 and not rings.inside(0, corner) and clear(0):
        return True
    return any(i != own and rings.inside(i, corner) and clear(i) for i in rings.holes_at(corner))


def lost_corner(areas, others, tolerance):
    """A corner of the edge of what `areas` cover together that lies on no edge of `others`, or
    None. An area sum cannot see it: on a plane, the sum may differ by more than a whole clearance
    hole, since every edge may move by the tolerance."""
    edges = [(a, b) for area in others for c in area['contours']
             for a, b in zip(c, c[1:] + c[:1])]
    index = Shape(edges, filled=True) if edges else None
    rings = [Rings(area['contours']) for area in areas]
    for i, area in enumerate(areas):
        for k_contour, contour in enumerate(area['contours']):
            for k, (x, y) in enumerate(contour):
                if index and any(segment_distance((x, y), a, b) <= tolerance
                                 for a, b in index.near_chords(x - tolerance, y - tolerance,
                                                               x + tolerance, y + tolerance)):
                    continue
                if buried((x, y), rings[i], k_contour):
                    continue
                # A corner inside the area, or inside another one, is no edge of the copper.
                around = [(x + 2 * tolerance * math.cos(math.tau * k / 16),
                           y + 2 * tolerance * math.sin(math.tau * k / 16)) for k in range(16)]
                covered_here = [on_copper(q, rings[i]) for q in around]
                if not any(covered_here):
                    continue
                for j, other in enumerate(rings):
                    if j != i and not all(covered_here):
                        covered_here = [was or on_copper(q, other)
                                        for was, q in zip(covered_here, around)]
                if not all(covered_here):
                    return x, y
    return None


def compare_areas(source, written, texts, written_texts, notes):
    """The copper areas of each net on each layer, as the area that only one of the two covers."""
    cell = Cell(len(source) + len(texts))
    groups, lettered = {}, {text['layer'] for text in texts}
    for kind, items in enumerate((source, written)):
        for item in items:
            name = item['net'] if kind == 0 else ' and '.join(item['names']) or None
            groups.setdefault((item['layer'], name), ([], []))[kind].append(item)
    # The nets with one name must be one net here too.
    ids = {}
    for item in written:
        ids.setdefault(item['names'][0] if item['names'] else None, set()).add(item['net'])
    cell.wrong += [f'{len(nets)} nets are named {name}' for name, nets in ids.items()
                   if len(nets) > 1]
    letters = []
    for (layer, name), (mine, theirs) in sorted(groups.items(), key=str):
        # The letters of texts have no area of their own in the source.
        copies = twice_drawn(mine, theirs) if name or layer not in lettered else ()
        for area, times, wanted in copies:
            x0, y0, x1, y1 = bounds(area['contours'])
            cell.wrong.append(f'area on {layer} on {name or "no net"} at '
                              f'{where((x0 + x1) / 2, (y0 + y1) / 2)}: drawn {times} times, '
                              f'expected {wanted}')
        left = uncovered([a['contours'] for a in mine + theirs], len(mine))
        # An area that a note drops or approximates is judged by its size alone.
        whole_areas = [a for a, lost_area in zip(mine, left)
                       if lost_area <= length_of(a['contours']) * TOLERANCE + CROSSING
                       and not notes.on(a['key'], '')]
        kept = [a for a in mine if not notes.left_out(a['key'], '')]
        named_theirs = [a for a in theirs if a['names']] if texts else theirs
        for had, has, word in ((whole_areas, theirs, 'missing'), (named_theirs, mine, 'extra')):
            if word == 'extra' and len(kept) != len(mine):
                continue
            corner = lost_corner(had, has, TOLERANCE + CHORDS)
            if corner:
                cell.wrong.append(f'area on {layer} on {name or "no net"}: the edge at '
                                  f'{where(*corner)} is {word}')
        for i, (item, area) in enumerate(zip(mine + theirs, left)):
            # Every edge may move by the tolerance.
            slack = length_of(item['contours']) * TOLERANCE + CROSSING
            x0, y0, x1, y1 = bounds(item['contours'])
            what = f'area on {layer} on {name or "no net"} at {where((x0 + x1) / 2, (y0 + y1) / 2)}'
            if i < len(mine):
                if area > slack:
                    whole = area_of(item['contours'])
                    # An edge that moves by the noted bound takes no more area than this.
                    bound = notes.bounds.get(item['key'])
                    cell.differ(notes.left_out(item['key'], '')
                                or bound is not None
                                and area <= length_of(item['contours']) * (bound + TOLERANCE)
                                + CROSSING,
                                f'{what}: {area:.3f} of {whole:.3f} mm2 missing')
                elif not item['known']:
                    # An area of a zone has the note of the zone, whose fill it is.
                    zones = item.get('zones', [])
                    cell.differ(notes.on(item['key'], '/net')
                                or zones and all(notes.on(zone, '/net') for zone in zones),
                                f'{what}: unknown net became no net')
                continue
            if item['backward']:
                cell.wrong.append(f'{what}: a ring runs the wrong way')
            if area > slack:
                letters.append((layer, item, area, f'{what}: {area:.3f} mm2 extra'))
    became, room = set(), {}
    said = {}
    for i, t in enumerate(texts):
        if notes.on(t['key'], ''):
            said.setdefault(t['layer'], []).append((i, t, (len(t['text']) + 2) * t['height'] * 1.5))
    for layer, item, area, what in letters:
        # Letters lie around the anchor of their text, no farther than their number allows. We
        # look at every corner only when the first one is near.
        far = [(max(math.dist(corner, t['at']) for corner in item['contours'][0]) / reach, i)
               for i, t, reach in said.get(layer, ())
               if math.dist(item['contours'][0][0], t['at']) <= reach]
        near_one = min(far)[1] if not item['names'] and far and min(far)[0] <= 1 else None
        if near_one is not None:
            # A letter fills no more than a square of the text's height; a knockout text is a
            # box of twice that around its letters.
            t = texts[near_one]
            most = (len(t['text']) + 2) * t['height'] ** 2 * (4 if t.get('knockout') else 1)
            room[near_one] = room.get(near_one, most) - area
        if near_one is not None and room[near_one] >= 0:
            became.add(near_one)
        else:
            cell.wrong.append(what)
    pairs, missing, extra = pair([{**t, 'number': i} for i, t in enumerate(texts)], written_texts,
                                 lambda t: t['at'], TOLERANCE, text_score('layer', notes))
    for text, read in pairs:
        label = text_label(text, 'layer')
        if (text['text'], text['layer']) != (read['text'], read['layer']):
            if text['number'] in became:
                missing.append(text)
                extra.append(read)
            else:
                cell.wrong.append(f'{label}: {read["text"]!r} on {read["layer"]}')
            continue
        compare_look(cell, text, read, label, notes)
        if not same_height(text, read):
            cell.differ(notes.on(text['key'], '/size'), f'{label}: {height_text(read["height"])}, '
                                                        f'expected {height_text(text["height"])}')
    for text in missing:
        label = text_label(text, 'layer')
        if text['number'] in became:
            cell.noted.append(f'{label} became areas')
        else:
            cell.differ(notes.left_out(text['key'], ''), f'{label} is missing')
    cell.wrong += [f'{text_label(text, "layer")} is extra' for text in extra]
    return cell


def twice_drawn(mine, theirs):
    """Each area that the file draws more often than the source does, as (the area, how often it
    is there, how often it should be). What two equal areas cover together shows no such copy."""
    copies = {}
    for area in theirs:
        corners = sorted((round(x, 4), round(y, 4)) for c in area['contours'] for x, y in c)
        copies.setdefault(tuple(corners), []).append(area)
    boxes = None
    for same in copies.values():
        if len(same) < 2:
            continue
        boxes = boxes or [bounds(area['contours']) for area in mine]
        own = bounds(same[0]['contours'])
        there = sum(all(near(a, b, TOLERANCE + CHORDS) for a, b in zip(own, other))
                    for other in boxes)
        if len(same) > max(there, 1):
            yield same[0], len(same), max(there, 1)


def layer_text(layer):
    """A layer in a report: its name, or the kind and side of a drawing layer."""
    if not isinstance(layer, tuple):
        return str(layer)
    kind, side = layer
    return (f'the {side} {kind} layer' if side in ('top', 'bottom')
            else f'the {kind} layer without a side')


def wide(width):
    return 'without a width' if width is None else f'{round(width, 4):g} mm wide'


def before_and_after(changes):
    """The words of what differs, from pairs of what the file has and what the source has."""
    return (f'{", ".join(got for got, _ in changes)}, '
            f'expected {", ".join(want for _, want in changes)}')


def pen_changes(line, edge):
    """What differs between a line of the source and an edge of the file at the same place."""
    changes = []
    if edge[2] != line['layer']:
        changes.append((f'on {layer_text(edge[2])}', f'on {layer_text(line["layer"])}'))
    got, want = edge[3], line['width']
    # A courtyard has no pen in the file.
    pen = not any(isinstance(layer, tuple) and layer[0] == 'courtyard'
                  for layer in (edge[2], line['layer']))
    if pen and (got != want if None in (got, want) else not near(got, want)):
        changes.append((wide(got), wide(want)))
    if 'net' in line and edge[4] != ([line['net']] if line['net'] else []):
        changes.append((f'on net {" and ".join(edge[4]) or "none"}',
                        f'on net {line["net"] or "none"}'))
    return changes


def match_in_turn(lines, edges, tests, matched=None):
    """`match_edges` under each of these tests in turn: the lines that one test leaves go on to
    the next with the edges it leaves. So of two lines at one place, each gets the edges that are
    most like it."""
    states, left = ['missing'] * len(lines), list(range(len(edges)))
    for test in tests:
        todo = [n for n, state in enumerate(states) if state != 'whole']
        if not todo or not left:
            break
        found, rest = match_edges([{**lines[n], 'number': n} for n in todo],
                                  [edges[i] for i in left], test, matched)
        for line, state in found:
            states[line['number']] = state
        left = [left[k] for k in rest]
    return list(zip(lines, states)), left


def match_loosely(found, edges, left):
    """Matches the lines that are not whole with the edges that are left by their place alone, on
    any layer and with any width. Returns the numbers of the edges by the number of the line, and
    the edges that are still left."""
    own = {}
    lines = [{**line, 'layer': None, 'number': n} for n, (line, state) in enumerate(found)
             if state != 'whole']
    if not lines or not left:
        return own, left
    _, rest = match_edges(lines, [(*edges[i][:2], None, i) for i in left],
                          lambda edge, line: True,
                          lambda line, edge: own.setdefault(line['number'], []).append(edge[3]))
    return own, [left[k] for k in rest]


def loose_text(line, edges):
    """How edges at the place of a line differ from it, or None when they draw it as it is."""
    changes = next(filter(None, (pen_changes(line, edge) for edge in edges)), None)
    return before_and_after(changes) if changes else None


def draw_lines(source, lines, edges, same):
    """Which edges draw each object of the source. `lines` has the lines of the objects, each
    with the number of its object as `of`. Returns, by that number, a dictionary of the `edges`
    that draw it, its `lost` lines, whether all of these are `missing` as a whole, and the
    `changes` of the lines that are there with another layer or width; and the edges left."""
    own = {}

    def alike(edge, line):
        item = source[line['of']]
        return same(edge, line) and edge[4] == (item['part'], bool(item.get('filled')))

    found, left = match_in_turn(lines, edges, (alike, same),
                                lambda line, edge: own.setdefault(line['of'], []).append(edge))
    loose, left = match_loosely(found, edges, left)
    objects = {}
    for n, (line, state) in enumerate(found):
        drawn_as = objects.setdefault(line['of'], {
            'edges': own.get(line['of'], []), 'lost': [], 'missing': True, 'changes': []})
        if n in loose:
            there = [edges[i] for i in loose[n]]
            text = loose_text(line, there)
            if text is None:
                drawn_as['edges'] += there
            elif text not in drawn_as['changes']:
                drawn_as['changes'].append(text)
        elif state != 'whole':
            drawn_as['lost'].append(line)
            drawn_as['missing'] &= state == 'missing'
    return sorted(objects.items()), left


def compare_strokes(cell, item, edges, label, notes):
    """The part, the style, and the width of an object that its edges draw."""
    for part in sorted({edge[4][0] for edge in edges}):
        compare_part(cell, item, {'part': part}, label, notes)
    style, dashed = item.get('style'), {bool(edge[5]) for edge in edges}
    if style is not None and 'courtyard' not in item.get('layer', ()):
        if True in dashed and style != 'dashed':
            cell.wrong.append(f'{label}: dashed, expected {style.replace("_", " ")} lines')
        elif style != 'solid' and dashed != {True}:
            cell.differ(notes.left_out(item['key'], '/stroke/style'),
                        f'{label}: solid, expected {style.replace("_", " ")} lines')
    if 'name' in item:
        cell.wrong += [f'{label}: named {name!r}, expected {item["name"]!r}'
                       for name in sorted({edge[6] for edge in edges} - {item['name']}, key=str)]
    if item.get('widened'):
        bound = notes.bounds.get(item['key'])
        cell.differ(bound is not None and near(bound, item['width']),
                    f'{label}: {wide(item["width"])}, and the source states a width of zero')


def add_strokes(source, document):
    """Gives each drawing of the source the style of its line, which NAME.source.json does not
    hold (`Appearance::line_styles` of crates/board-model is not written to JSON), and a drawing
    with a width of zero the width that the document gives it."""
    board_id, board = the_board(document)
    drawings = board.get('graphics', {})
    for item in (*source['silk'], *source['drawings'], *source.get('tracks', [])):
        start, _, own = item['key'].rpartition('/')
        if start == '/graphics':
            own = f'graphic-{own}'
        elif start != f'/boards/{board_id}/graphics':
            continue
        stroke = drawings.get(own, {}).get('stroke')
        if stroke:
            item['style'] = stroke.get('style') or 'solid'
            if item['width'] == 0 and stroke['width'] > 0:
                item.update(width=stroke['width'], widened=True)


def match_edges(lines, edges, same, matched=None):
    """Finds the edges that draw each line, and uses every edge once. A line has its corners in
    `points` and its layer in `layer`; an edge is (start, end, layer, width, names), and `same` says
    whether its width and names are those of a line. `matched` is called with each line that is
    whole and each of its edges. Returns pairs of (line, state), where the state
    is 'whole', 'part', or 'missing', and the indexes of the edges that are left.

    We compare open paths: closing them would conceal a missing end segment. Both
    vertices and chord midpoints must follow the source within 0.001 mm plus the
    source sampling sagitta. Duplicate edges retain separate identities. A line no longer
    than the tolerance starts and ends at any corner next to it, so those go first, each with
    the edge nearest to it, and every other line takes the longest edge that follows it. Of edges
    that are equally long, such as the chords of two arcs that meet, it takes the nearest one.
    """
    buckets = {}

    def bucket(point):
        return tuple(math.floor(v / TOLERANCE) for v in point)

    for index, (start, end, layer, *_) in enumerate(edges):
        for point in (start, end):
            buckets.setdefault((layer, *bucket(point)), set()).add(index)
    left = set(range(len(edges)))

    def candidates(point, layer):
        x, y = bucket(point)
        return set().union(*(buckets.get((layer, x + dx, y + dy), set())
                             for dx in (-1, 0, 1) for dy in (-1, 0, 1))) & left

    def distances(point, points):
        for a, b in zip(points, points[1:]):
            dx, dy = b[0] - a[0], b[1] - a[1]
            size = dx * dx + dy * dy
            t = 0 if not size else max(0, min(1, ((point[0] - a[0]) * dx
                                                  + (point[1] - a[1]) * dy) / size))
            yield math.dist(point, (a[0] + t * dx, a[1] + t * dy))

    def follows(point, points):
        return any(d <= TOLERANCE + SAGITTA for d in distances(point, points))

    def length(points):
        return sum(math.dist(a, b) for a, b in zip(points, points[1:]))

    def order(i, points, short):
        a, b = edges[i][:2]
        if not short:
            return -round(math.dist(a, b) / SAGITTA)
        ends = points[0], points[-1]
        return min(math.dist(a, ends[0]) + math.dist(b, ends[1]),
                   math.dist(b, ends[0]) + math.dist(a, ends[1]))

    found = []
    for short, line in sorted(((length(line['points']) <= TOLERANCE, line) for line in lines),
                              key=lambda pair: not pair[0]):
        points = line['points']
        current, used, previous = points[0], set(), None
        while True:
            # Another line with the same corners has the edge we came on too, and it leads back. We
            # take such an edge only when nothing leads on.
            steps, best, back = [], None, None
            for rank, i in sorted((order(i, points, short), i)
                                  for i in candidates(current, line['layer']) - used):
                if steps and rank != best:
                    break
                a, b = edges[i][:2]
                if math.dist(a, current) > TOLERANCE:
                    a, b = b, a
                middle = ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
                if (math.dist(a, current) <= TOLERANCE and same(edges[i], line)
                        and follows(b, points) and follows(middle, points)):
                    if previous and math.dist(b, previous) <= TOLERANCE:
                        back = back or (i, a, b)
                        continue
                    steps.append((i, a, b))
                    best = rank
            if not steps and back:
                steps = [back]
            if not steps:
                break
            previous = current
            i, _, current = steps[0] if len(steps) == 1 else min(
                steps, key=lambda step: math.dist(step[1], current)
                + min(distances(step[2], points)))
            used.add(i)
            if math.dist(current, points[-1]) <= TOLERANCE:
                break
        whole = used and math.dist(current, points[-1]) <= TOLERANCE
        if whole:
            left -= used
            if matched:
                for i in sorted(used):
                    matched(line, edges[i])
        found.append((line, 'whole' if whole else 'part' if used else 'missing'))
    return found, sorted(left)


def compare_tracks(source, elements, notes):
    """The wire edges of the traces, also at via transitions, against the tracks."""
    nets = {e['source_net_id']: e['name'] for e in elements if e['type'] == 'source_net'}
    links = {e['source_trace_id']: e['connected_source_net_ids'] for e in elements
             if e['type'] == 'source_trace'}
    edges = []
    cell = Cell(len(source))
    for e in elements:
        if e['type'] != 'pcb_trace':
            continue
        names = sorted(nets[n] for n in links.get(e.get('source_trace_id'), []))
        route = e['route']
        for i, (a, b) in enumerate(zip(route, route[1:]), 1):
            if a['route_type'] == 'wire':
                layer, width = a['layer'], a['width']
                end_layer = b.get('layer', b.get('from_layer'))
            elif a['route_type'] == 'via' and b['route_type'] == 'wire':
                layer, width, end_layer = a['to_layer'], b['width'], b['layer']
            else:
                raise ParseError('unsupported trace route point')
            if layer != end_layer:
                raise ParseError('wire changes layer without a via')
            # The last point of a run draws nothing, and a reader may still take its width.
            last = i + 1 == len(route) or route[i + 1]['route_type'] == 'via'
            if b['route_type'] == 'wire' and last and not near(b['width'], width):
                cell.wrong.append(f'a track on {layer} ends {b["width"]:g} mm wide at '
                                  f'{where(*xy(b))}, expected {width:g} mm')
            edges.append((xy(a), xy(b), layer, width, names))

    def same(edge, track):
        return near(edge[3], track['width']) and edge[4] == ([track['net']] if track['net'] else [])

    def track_text(start, end, layer, width, net):
        return (f'track on {layer} from {where(*start)} to {where(*end)}, {wide(width)}, on net '
                f'{net or "none"}')

    # Of lines that the same edges draw, one that a note says is left out takes an edge last.
    found, left = match_edges(sorted(source, key=lambda t: notes.left_out(t['key'], '')),
                              edges, same)
    loose, left = match_loosely(found, edges, left)
    styled = set()
    for n, (track, state) in enumerate(found):
        points = track['points']
        label = track_text(points[0], points[-1], track['layer'], track['width'], track['net'])
        differs = n in loose and loose_text(track, [edges[i] for i in loose[n]])
        if differs:
            cell.wrong.append(f'{label}: {differs}')
        elif state != 'whole' and n not in loose:
            cell.differ(state == 'missing' and notes.left_out(track['key'], ''),
                        f'{label} is missing' if state == 'missing' else
                        f'{label}: only a part of it is there')
        else:
            if not track['known']:
                cell.differ(notes.on(track['key'], '/net'),
                            f'{label}: unknown net became no net')
            style = track.get('style', 'solid')
            if style != 'solid' and track['key'] not in styled:
                styled.add(track['key'])
                cell.differ(notes.left_out(track['key'], '/stroke/style'),
                            f'{label}: solid, expected {style.replace("_", " ")} lines')
    for start, end, layer, width, names in (edges[i] for i in left):
        cell.wrong.append(f'{track_text(start, end, layer, width, " and ".join(names))} is extra')
    return cell


def lies_in(shape, area):
    """Whether a drawn shape lies inside an area: no corner and no more than a sliver outside."""
    outside = off_edge([p for c in shape for p in c], area, TOLERANCE + CHORDS)
    return (all(inside(p, area[0]) and not any(inside(p, hole) for hole in area[1:])
                for p in outside)
            and uncovered([area, shape], 1)[1] <= length_of(shape) * TOLERANCE + CROSSING)


def one_of_each(parts):
    """The drawings without their copies. A source may draw one area twice, and each of the two
    takes one copy of each drawing."""
    return list({repr(part['shape']): part for part in parts}.values())


def as_close_as(area, shapes, bound):
    """The drawings that draw an area within the bound of its note: they reach no further than the
    bound past its edge, and what differs from it is at most the bound times the length of its
    edge. None when they do not."""
    x0, y0, x1, y1 = bounds(area)
    reach = bound + TOLERANCE
    parts = []
    for shape in shapes:
        corners = [p for c in drawing(shape['shape']) for p in c]
        if (all(x0 - reach <= x <= x1 + reach and y0 - reach <= y <= y1 + reach
                for x, y in corners)
                and all(inside(p, area[0]) and not any(inside(p, hole) for hole in area[1:])
                        for p in off_edge(corners, area, reach))):
            parts.append(shape)
    parts = one_of_each(parts)
    if not parts:
        return None
    differs = sum(uncovered([area, *([c] for part in parts for c in drawing(part['shape']))], 1))
    return parts if differs <= bound * length_of(area) + CROSSING else None


class Leftovers:
    """The written areas that no source area has taken yet, filed by their place. A board may
    have thousands of them, and a source area can be drawn only by those inside its box."""

    # Millimeters: the cells that the areas are filed in.
    CELL = 1.0

    def __init__(self, areas):
        self.areas, self.cells = {}, {}
        for i, area in enumerate(areas):
            box = bounds(drawing(area['shape']))
            self.areas[i] = area, box
            self.cells.setdefault((area['side'], *self.cell(box[0], box[1])), []).append(i)
        self.index = {id(area): i for i, (area, _) in self.areas.items()}

    def cell(self, x, y):
        return math.floor(x / self.CELL), math.floor(y / self.CELL)

    def within(self, side, contours, reach):
        """The areas of a side whose box is inside the box of these contours, grown by `reach`,
        in the order they came in."""
        x0, y0, x1, y1 = bounds(contours)
        # A little more than the reach, so that rounding drops none at the rim.
        x0, y0, x1, y1 = x0 - reach - 1e-9, y0 - reach - 1e-9, x1 + reach + 1e-9, y1 + reach + 1e-9
        left, bottom = self.cell(x0, y0)
        right, top = self.cell(x1, y1)
        found = []
        if (right - left + 1) * (top - bottom + 1) > len(self.areas):
            candidates = self.areas
        else:
            candidates = sorted(i for column in range(left, right + 1)
                                for row in range(bottom, top + 1)
                                for i in self.cells.get((side, column, row), ()))
        for i in candidates:
            if i not in self.areas:
                continue
            area, (a0, b0, a1, b1) = self.areas[i]
            if area['side'] == side and a0 >= x0 and b0 >= y0 and a1 <= x1 and b1 <= y1:
                found.append(area)
        return found

    def take(self, parts):
        for part in parts:
            self.areas.pop(self.index[id(part)], None)

    def has(self, part):
        """Whether an area is still left."""
        return self.index.get(id(part)) in self.areas

    def rest(self):
        return [area for area, _ in self.areas.values()]


def same_part(item, read):
    """Whether both belong to the same part. A drawing of a board belongs to none."""
    return item['part'] == read['part']


def compare_part(cell, item, read, label, notes):
    if not same_part(item, read):
        cell.differ(notes.on(item['key'], '/owner'),
                    f'{label}: in {read["part"] or "no part"}, '
                    f'expected {item["part"] or "no part"}')


def height_text(height):
    return 'without a height' if height is None else f'{round(height, 4):g} mm high'


def same_height(text, read):
    """Whether two texts are equally high. A source that does not say has nothing to compare."""
    return 'height' not in text or (read['height'] is not None
                                    and near(text['height'], read['height']))


def text_label(text, field):
    return f'text {text["text"]!r} on {layer_text(text[field])} at {where(*text["at"])}'


def text_score(field, notes):
    """How much a text of the file is like one of the source at the same place: first by its
    words, then its layer, its height, its part, and how it stands. A text that a note says is
    left out comes last."""
    def score(text, read):
        return (128 * (text['text'] == read['text']) + 64 * (text[field] == read[field])
                + 32 * same_height(text, read)
                + 16 * (text.get('part', '') == read.get('part', ''))
                + 2 * (4 - len(look_differences(text, read)))
                + (not notes.left_out(text['key'], '')))
    return score


def compare_texts(cell, texts, written, field, notes):
    """The texts of the silkscreen or of the drawing layers, each with the one at its place that
    is most like it. `field` holds the layer of a text."""
    pairs, missing, extra = pair(texts, written, lambda t: t['at'], TOLERANCE,
                                 text_score(field, notes))
    for text, read in pairs:
        label = text_label(text, field)
        changes = []
        if text['text'] != read['text']:
            changes.append((repr(read['text']), repr(text['text'])))
        if text[field] != read[field]:
            changes.append((f'on {layer_text(read[field])}', f'on {layer_text(text[field])}'))
        if not same_height(text, read):
            changes.append((height_text(read['height']), height_text(text['height'])))
        if text.get('name') != read.get('name'):
            changes.append((f'named {read.get("name")!r}', f'named {text.get("name")!r}'))
        if changes:
            cell.wrong.append(f'{label}: {before_and_after(changes)}')
        compare_part(cell, text, read, label, notes)
        compare_look(cell, text, read, label, notes)
        if notes.left_out(text['key'], ''):
            cell.wrong.append(f'{label} is there, but a note says that it is left out')
    for text in missing:
        cell.differ(notes.left_out(text['key'], '') or notes.spare(text.get('group')),
                    f'{text_label(text, field)} is missing, {height_text(text["height"])}')
    cell.wrong += [f'{text_label(text, field)} is extra, {height_text(text["height"])}'
                   for text in extra]


def compare_silk(source, texts, elements, notes):
    """The silkscreen, object by object. A drawing that is there must not have a note that says
    that it is left out: such a note is as wrong as a missing one."""
    edges, circles, areas, written_texts = written_silk(elements)
    cell = Cell(len(source) + len(texts))
    # A drawing without a width gets one, and the note on that drawing says how wide it is.
    source = [{**item, 'width': notes.bounds[item['key']], 'widened': True}
              if (item.get('width') == 0 or item.get('widened')) and not item['area']
              and item['key'] in notes.bounds else item for item in source]

    def label_of(item):
        kind, at = (('area', center(item['area'][:1])) if item['area'] else
                    ('circle', item['circle'][:2]) if item['circle'] else
                    ('line', item['lines'][0]['points'][0]))
        return f'{kind} on {item["side"]} at {where(*at)}'

    def there(item, label):
        if notes.left_out(item['key'], ''):
            cell.wrong.append(f'{label} is there, but a note says that it is left out')

    def like(same):
        """The score of a pair at one place."""
        return lambda a, b: (4 * same(a, b) + 2 * same_part(a, b)
                             + (not notes.left_out(a['key'], '')))

    def same_circle(a, b):
        return (a['side'] == b['side'] and near(a['circle'][2], b['circle'][2])
                and near(a['width'], b['width']))

    def same_area(a, b):
        return (a['side'] == b['side'] and len(a['area']) == 1
                and same_shape(a['area'], b['shape']))

    def ring_text(c):
        return (f'on {c["side"]} with a radius of {round(c["circle"][2], 4):g} mm, '
                f'{wide(c["width"])}')

    def area_text(side, shape):
        return f'on {side}, {describe(shape)}'

    # A circle may also be drawn as chords. Then it is compared as a line below. `others` has the
    # circle of the file that is at the place of one of the source and differs from it.
    whole, others = [], {}
    pairs, _, extra = pair([d for d in source if d['circle']], circles,
                           lambda d: d['circle'][:2], TOLERANCE, like(same_circle))
    for item, read in pairs:
        if same_circle(item, read):
            whole.append(item)
            compare_strokes(cell, item, [(None, None, read['side'], read['width'],
                                          (read['part'], False), False)], label_of(item), notes)
        else:
            others[item['key']] = read
    done = {item['key'] for item in whole}
    lines = [{**line, 'layer': item['side'], 'width': item['width'], 'of': i}
             for i, item in enumerate(source) if item['key'] not in done for line in item['lines']]
    objects, left = draw_lines(source, lines, edges,
                               lambda edge, line: near(edge[3], line['width']))
    for i, found in objects:
        item, label = source[i], label_of(source[i])
        cell.wrong += [f'{label}: {text}' for text in found['changes']]
        if not found['edges'] and not found['changes']:
            if item['key'] in others:
                read = others.pop(item['key'])
                cell.wrong.append(f'{label}: {ring_text(read)}, expected {ring_text(item)}')
                continue
            cell.differ(found['missing'] and (notes.left_out(item['key'], '')
                                              or notes.spare(item.get('group'))),
                        f'{label} is missing, {wide(item["width"])}' if found['missing'] else
                        f'{label}: only a part of it is there')
            continue
        if found['edges']:
            compare_strokes(cell, item, found['edges'], label, notes)
        if not found['changes']:
            whole.append(item)
        for line in found['lost']:
            cell.differ(all(notes.left_out(item['key'], field) for field in line['fields']),
                        f'{label}: its piece from {where(*line["points"][0])} to '
                        f'{where(*line["points"][-1])} is missing')
    cell.wrong += [f'circle at {where(*c["circle"][:2])} {ring_text(c)} is extra'
                   for c in (*extra, *others.values())]
    for start, end, side, width, *_ in (edges[i] for i in left):
        cell.wrong.append(f'line on {side} from {where(*start)} to {where(*end)}, {wide(width)}, '
                          'is extra')

    others = {}
    pairs, missing, extra = pair(
        [d for d in source if d['area']], areas,
        lambda a: center(a['area'][:1] if 'area' in a else a['shape']), TOLERANCE,
        like(same_area))
    for item, read in pairs:
        if same_area(item, read):
            compare_part(cell, item, read, label_of(item), notes)
            whole.append(item)
        else:
            missing.append(item)
            extra.append(read)
            others[item['key']] = read
    left_over = Leftovers(extra)
    for item in missing:
        # An area that a note says is approximated may differ by that much, and no more.
        bound = notes.bounds.get(item['key'])
        near_it = bound and as_close_as(
            item['area'], left_over.within(item['side'], item['area'], bound + TOLERANCE), bound)
        if near_it:
            left_over.take(near_it)
            for part in near_it:
                compare_part(cell, item, part, label_of(item), notes)
            whole.append(item)
            continue
        # The document may give an area as several drawings, and some of them may be written.
        parts = one_of_each(area for area in left_over.within(item['side'], item['area'],
                                                              TOLERANCE + CHORDS)
                            if lies_in(drawing(area['shape']), item['area']))
        if parts:
            left_over.take(parts)
            shapes = [c for part in parts for c in drawing(part['shape'])]
            bare = uncovered([item['area'], *([c] for c in shapes)], 1)[0]
            # One drawing with no hole cannot stand for an area with holes unless it covers
            # exactly what the holes leave.
            if ((len(parts) > 1 or len(item['area']) > 1)
                    and bare <= length_of(item['area']) * TOLERANCE + CROSSING
                    and not off_edge([p for c in item['area'] for p in c], shapes,
                                     TOLERANCE + CHORDS)):
                for part in parts:
                    compare_part(cell, item, part, label_of(item), notes)
                whole.append(item)
                continue
        noted = notes.left_out(item['key'], '', *(('/parts/',) if parts else ()))
        if parts:
            [first, *others_there] = parts
            text = (f'only {len(parts)} pieces of it are there' if others_there else
                    area_text(first['side'], first['shape']))
            cell.differ(noted or notes.spare(item.get('group')),
                        f'{label_of(item)}: {text}, expected '
                        f'{area_text(item["side"], item["area"])}')
        elif not noted and left_over.has(others.get(item['key'])):
            read = others[item['key']]
            left_over.take([read])
            cell.wrong.append(f'{label_of(item)}: {area_text(read["side"], read["shape"])}, '
                              f'expected {area_text(item["side"], item["area"])}')
        else:
            cell.differ(noted or notes.spare(item.get('group')),
                        f'{label_of(item)} is missing: {describe(item["area"])}')
    cell.wrong += [f'area on {a["side"]} at {where(*center(a["shape"]))} is extra: '
                   f'{describe(a["shape"])}' for a in left_over.rest()]
    for item in whole:
        there(item, label_of(item))
    compare_texts(cell, texts, written_texts, 'side', notes)
    return cell


def compare_drawings(source, texts, elements, notes, document=None, raw=None):
    """The courtyard, fabrication, and mechanical drawings and texts, by the kind and side of
    their layer, their shape, and their place. A courtyard has no width, so a note must say that
    its pen is left out. With the document, also the drawings and texts that no element holds."""
    edges, circles, written_texts = written_drawings(elements)
    cell = Cell(len(source) + len(texts))

    def label_of(item):
        return (f'drawing on {layer_text(item["layer"])} at '
                f'{where(*item["lines"][0]["points"][0])}')

    def present(item, filled):
        label = label_of(item)
        if filled != item['filled']:
            cell.differ(not filled and notes.left_out(item['key'], '/filled'),
                        f'{label}: {"filled" if filled else "not filled"}, expected '
                        f'{"filled" if item["filled"] else "not filled"}')
        if item['layer'][0] == 'courtyard' and item['width'] is not None:
            cell.differ(notes.left_out(item['key'], '/stroke')
                        or notes.spare((item.get('group'), '/stroke')),
                        f'{label}: without a width, expected {wide(item["width"])}')
        if notes.left_out(item['key'], ''):
            cell.wrong.append(f'{label} is there, but a note says that it is left out')

    def same_circle(a, b):
        return a['layer'] == b['layer'] and near(a['circle'][2], b['circle'][2])

    def ring_text(c):
        return f'on {c["layer"][1]} with a radius of {round(c["circle"][2], 4):g} mm'

    pairs, _, extra = pair(
        [d for d in source if d['circle'] and d['layer'][0] == 'courtyard'], circles,
        lambda d: d['circle'][:2], TOLERANCE,
        lambda a, b: 4 * same_circle(a, b) + 2 * same_part(a, b)
        + (not notes.left_out(a['key'], '')))
    done, others = set(), {}
    for a, b in pairs:
        if same_circle(a, b):
            done.add(a['key'])
            compare_part(cell, a, b, label_of(a), notes)
            present(a, False)
        else:
            others[a['key']] = b

    lines = [{**line, 'layer': item['layer'], 'width': item['width'], 'of': i}
             for i, item in enumerate(source) if item['key'] not in done for line in item['lines']]

    def same(edge, line):
        if line['layer'][0] == 'courtyard':
            return True
        if edge[3] is None or line['width'] is None:
            return edge[3] == line['width']
        return near(edge[3], line['width'])

    objects, left = draw_lines(source, lines, edges, same)
    for i, found in objects:
        item, label = source[i], label_of(source[i])
        cell.wrong += [f'{label}: {text}' for text in found['changes']]
        if not found['edges'] and not found['changes']:
            if item['key'] in others:
                read = others.pop(item['key'])
                cell.wrong.append(f'{label}: a circle {ring_text(read)}, expected one '
                                  f'{ring_text(item)}')
                continue
            cell.differ(found['missing'] and (notes.left_out(item['key'], '', '/parts/')
                                              or notes.spare(item.get('group'))),
                        f'{label} is missing, {wide(item["width"])}' if found['missing'] else
                        f'{label}: only a part of it is there')
            continue
        if found['edges']:
            compare_strokes(cell, item, found['edges'], label, notes)
        if not found['changes']:
            present(item, any(edge[4][1] for edge in found['edges']))
        for line in found['lost']:
            cell.differ(all(notes.left_out(item['key'], field) for field in line['fields']),
                        f'{label}: its piece from {where(*line["points"][0])} to '
                        f'{where(*line["points"][-1])} is missing')
    cell.wrong += [f'courtyard circle at {where(*c["circle"][:2])} {ring_text(c)} is extra'
                   for c in (*extra, *others.values())]
    for start, end, layer, width, *_ in (edges[i] for i in left):
        cell.wrong.append(f'line on {layer_text(layer)} from {where(*start)} to {where(*end)}, '
                          f'{wide(width)}, is extra')

    compare_texts(cell, texts, written_texts, 'layer', notes)
    if document:
        compare_unheld(cell, document, notes)
        if raw:
            compare_carried(cell, raw['board'], the_board(document)[1], notes)
    return cell


# The kinds of layers whose drawings and whose texts are in the columns `areas`, `tracks`,
# `silkscreen`, `drawings`, `paste`, and `mask`.
HELD = {'graphics': ('copper', 'silkscreen', 'solder_mask', 'paste', *SHEETS),
        'texts': ('copper', 'silkscreen', 'solder_mask', *SHEETS)}


def said_of(paths, notes):
    """How many of these objects of the document the notes name or count."""
    own = set(paths)
    return (sum(path in notes.document for path in own)
            + sum(count - len(listed_ones) for count, listed_ones in notes.counted_document
                  if not own.isdisjoint(listed_ones)))


def spot_in_document(item):
    """Where a drawing or a text of the document is, or None."""
    if item.get('position'):
        return xy(item['position'])
    form = item.get('geometry') or {}
    for use in form.get('path') or (form.get('region') or {}).get('outer') or []:
        point = use['curve'].get('start') or use['curve'].get('center')
        if point:
            return xy(point)
    return None


def compare_unheld(cell, document, notes):
    """The drawings and texts on a layer for which Circuit JSON has no element, such as a text on
    a paste layer. The notes must name or count each one."""
    board_id, board = the_board(document)
    for kind, held in HELD.items():
        layers = {}
        for key, item in board.get(kind, {}).items():
            if board['layers'].get(item['layer'], {}).get('kind') not in held:
                layers.setdefault(item['layer'], {})[f'/boards/{board_id}/{kind}/{key}'] = item
        for layer, items in layers.items():
            cell.compared += len(items)
            said = said_of(items, notes)
            called = board['layers'].get(layer, {})
            silent = next((item for path, item in items.items() if path not in notes.document),
                          next(iter(items.values())))
            spot = spot_in_document(silent)
            cell.differ(said == len(items),
                        f'{len(items)} {"drawing(s)" if kind == "graphics" else "text(s)"} on the '
                        f'{called.get("kind", "unknown")} layer {called.get("name") or layer}, one '
                        f'at {where(*spot) if spot else "an unknown place"}: not in the file, and '
                        f'the notes name or count {said}')


def compare_carried(cell, raw, board, notes):
    """The drawings and texts of the source board that this check reads from the document alone:
    each is in the document, or a note names it."""
    layers = raw['layers']
    for i, graphic in enumerate(raw.get('graphics', [])):
        kind, g = variant(graphic)
        layer = layers[g['layer']]
        if layer['kind'] in ('SolderMask', 'Outline') and f'graphic-{i}' not in board.get(
                'graphics', {}):
            spots = ([contour_of(g['contour'])] if 'contour' in g else
                     [[xy(g.get('from') or g['center'])]])
            cell.differ(notes.left_out(f'/graphics/{i}', '', '/parts/')
                        or notes.left_out(f'/boards/board/graphics/graphic-{i}', ''),
                        f'drawing {i} on the layer {layer.get("name") or g["layer"]} at '
                        f'{where(*center(spots))}: not in the document')
    for i, text in enumerate(raw.get('texts', [])):
        layer = layers[text['layer']]
        if (layer['kind'] in ('SolderMask', 'Outline', 'Paste') and text['content'].strip()
                and f'text-{i}' not in board.get('texts', {})):
            cell.differ(notes.left_out(f'/texts/{i}', '')
                        or notes.left_out(f'/boards/board/texts/text-{i}', ''),
                        f'text {text["content"]!r} on the layer '
                        f'{layer.get("name") or text["layer"]} at {where(*xy(text["at"]))}: not in '
                        'the document')
    for i, opening in enumerate(raw.get('mask_openings') or []):
        if f'mask-opening-{i}' not in board.get('graphics', {}):
            cell.differ(notes.left_out(f'/boards/board/graphics/mask-opening-{i}', ''),
                        f'opening of the solder mask at '
                        f'{where(*center([contour_of(opening["contour"])]))}: not in the '
                        'document')


def compare_paste(source, elements, notes):
    """The paste of each pad whose paste the source knows, and the drawings on a paste layer."""
    written = Filed([{'layer': e['layer'], 'shape': written_paste(e)} for e in elements
                     if e['type'] == 'pcb_solder_paste'], lambda e: center(e['shape']))
    cell = Cell(len(source))
    wanted = []
    for paste in source:
        label = f'paste of {paste["label"]} on {paste["layer"]}'
        if paste.get('ratio'):
            # A pad that is left out, or one of its layers, takes its paste with it.
            own = f'/padstack/layers/{paste["id"]}' if paste['id'] else '/padstack/layers/'
            cell.differ(notes.on(paste['key'], '/padstack') or notes.left_out(paste['key'], '', own),
                        f'{label}: paste by ratio is not written')
            continue
        if paste.get('unheld'):
            cell.differ(notes.left_out(paste['key'], '') or notes.spare(paste['group']),
                        f'{label} is missing: {paste["unheld"]}')
            continue
        if paste['shape'] is None:
            continue
        # A pad whose copper lies in pieces may have one element for each of them. They come first,
        # so that the piece in its middle is not taken for the whole pad. When one element has the
        # whole shape, nothing else is a piece of it: what else lies inside is other paste.
        if (isinstance(paste['shape'], list) and paste['known']
                and not notes.left_out(paste['key'], '/padstack')
                and not any(written.items[i]['layer'] == paste['layer']
                            and same_shape(paste['shape'], written.items[i]['shape'])
                            for i in written.at(center(paste['shape'])))):
            x0, y0, x1, y1 = bounds(paste['shape'])
            slack = TOLERANCE + CHORDS
            pieces = []
            for i in written.within(x0, y0, x1, y1):
                e = written.items[i]
                a0, b0, a1, b1 = bounds(drawing(e['shape']))
                if (e['layer'] == paste['layer']
                        and min(a0 - x0, b0 - y0, x1 - a1, y1 - b1) >= -slack):
                    pieces.append(i)
            whole = [c for i in pieces for c in drawing(written.items[i]['shape'])]
            if len(pieces) > 1 and same_shape(paste['shape'], whole):
                written.take(pieces)
                continue
        wanted.append(paste)

    def said(paste):
        # Without its copper, the pad has nothing to put paste on.
        own = (f'/padstack/layers/{paste["id"]}',) if paste['id'] else ()
        return notes.left_out(paste['key'], '', '/padstack', *own)
    pairs, missing, extra = pair(wanted, written.rest(), lambda p: center(p['shape']), TOLERANCE,
                                 lambda a, b: 4 * (a['layer'] == b['layer'])
                                 + 2 * same_shape(a['shape'], b['shape']) + (not said(a)))
    for a, b in pairs:
        label = f'paste of {a["label"]} on {a["layer"]}'
        if a['layer'] != b['layer']:
            cell.wrong.append(f'{label}: on {b["layer"]}, expected {a["layer"]}')
        if not a['known']:
            cell.wrong.append(f'{label}: {describe(b["shape"])}, but nothing says its shape')
        elif not same_shape(a['shape'], b['shape']):
            cell.wrong.append(f'{label}: {describe(b["shape"])}, expected {describe(a["shape"])}')
        elif notes.left_out(a['key'], '/padstack'):
            cell.wrong.append(f'{label} is there, but a note says that it is left out')
    for paste in missing:
        cell.differ(said(paste) or notes.spare(paste.get('group')),
                    f'paste of {paste["label"]} on {paste["layer"]} is missing: '
                    f'{describe(paste["shape"])}')
    cell.wrong += [f'paste on {p["layer"]} at {where(*center(p["shape"]))} is extra: '
                   f'{describe(p["shape"])}' for p in extra]
    return cell


def compare_outline(source, written, notes):
    board, outline, root = written['board'], source['outline'], source['board']
    cell = Cell(bool(outline) + len(source['cutouts']))
    if outline and board is None:
        cell.differ(notes.on(root, '/boundary'), 'the board is missing')
        return cell
    if board is None:
        return cell
    if not outline:
        cell.wrong.append('the board is extra')
        return cell
    edge = [xy(p) for p in board['outline']]
    if board['shape'] != 'polygon' or not same_shape([outline], [edge]):
        cell.wrong.append(f'the outline is {describe([edge])}, expected {describe([outline])}')
    x0, y0, x1, y1 = bounds([outline])
    for name, value, expected in (('width', board['width'], x1 - x0),
                                  ('height', board['height'], y1 - y0),
                                  ('center X', board['center']['x'], (x0 + x1) / 2),
                                  ('center Y', board['center']['y'], (y0 + y1) / 2)):
        if not near(value, expected, TOLERANCE + CHORDS):
            cell.wrong.append(f'{name} {value:.3f} mm, expected {expected:.3f} mm')
    if source['thickness'] is None or not near(board['thickness'], source['thickness']):
        thickness = source['thickness']
        cell.differ(notes.on(root, '/stackup/nominal_thickness'),
                    f'thickness {board["thickness"]:.3f} mm, expected '
                    + ('an unknown one' if thickness is None else f'{thickness:.3f} mm'))
    if board['num_layers'] != source['layers']:
        cell.wrong.append(f'{board["num_layers"]} copper layers, expected {source["layers"]}')
    pairs, missing, extra = pair(
        source['cutouts'], written['cutouts'],
        lambda c: center([c['contour']] if isinstance(c, dict) else [c]), TOLERANCE + CHORDS,
        lambda a, b: 2 * same_shape([a['contour']], [b]) + (not notes.left_out(a['key'], '')))
    for cutout, read in pairs:
        if not same_shape([cutout['contour']], [read]):
            cell.wrong.append(f'cutout at {where(*center([cutout["contour"]]))}: '
                              f'{describe([read])}, expected {describe([cutout["contour"]])}')
    for cutout in missing:
        cell.differ(notes.left_out(cutout['key'], ''), f'cutout at '
                    f'{where(*center([cutout["contour"]]))} is missing: '
                    f'{describe([cutout["contour"]])}')
    cell.wrong += [f'cutout at {where(*center([c]))} is extra: {describe([c])}' for c in extra]
    return cell


# --- What the board element says beside its outline -----------------------------------------

# What a rule of the document is about, in words. Others go by their own name.
RULES = {'track_width': 'track widths', 'edge_clearance': 'the distance from copper to the edge',
         'clearance': 'clearance', 'hole_size': 'hole sizes', 'via': 'via sizes',
         'differential_pair': 'differential pairs', 'length': 'track lengths'}
# The fields of a sheet of the stack. `pcb_board.ts` has a field only for a material.
SHEET_FIELDS = ('dielectric_type', 'dielectric_constant', 'loss_tangent', 'thickness',
                'copper_weight_oz', 'finish')


def color_text(color):
    """A color as `solder_mask_color` and `silkscreen_color` have it, which are plain texts:
    #rrggbb, #rrggbbaa for one that shows what is below it, or else the word of the source."""
    if color.get('rgba') is None:
        word = color.get('source')
        return word if word and word.strip() else None
    steps_of = [math.floor(min(max(v, 0.0), 1.0) * 255 + 0.5) for v in color['rgba']]
    if steps_of[3] == 255:
        steps_of.pop()
    return '#' + ''.join(f'{v:02x}' for v in steps_of)


def board_material(material):
    """The name of a material in `material` of `pcb_board.ts`, line 59, or None."""
    plain = re.sub('[-_ ]', '', material).lower()
    return plain if plain in ('fr4', 'fr1', 'flex') else None


def compare_settings(cell, document, elements, notes):
    """The colors, the material, the plugged vias, the sheets of the stack, and the design rules.
    The board element holds one color for both sides, one material, and one track width. The notes
    must name everything else that the document states."""
    board_id, board = the_board(document)
    root = f'/boards/{board_id}'
    element = next((e for e in elements if e['type'] == 'pcb_board'), {})

    def lost(paths, text):
        """Something the file does not hold, at these paths of the document."""
        cell.differ(said_of(paths, notes) >= len(set(paths)), text)

    look = board.get('appearance') or {}
    for field, name, what in (('solder_mask', 'solder_mask_color', 'solder mask'),
                              ('silkscreen', 'silkscreen_color', 'silkscreen')):
        stated = {side: color_text(color) for side, color in (look.get(field) or {}).items()}
        stated = {side: text for side, text in stated.items() if text is not None}
        value = element.get(name)
        cell.compared += len(stated)
        for side, text in stated.items():
            if value != text:
                lost([f'{root}/appearance/{field}/{side}'],
                     f'the color of the {what} on side {side} is {value or "not in the file"}, '
                     f'expected {text}')
        if value is not None and value not in stated.values():
            cell.wrong.append(f'the color of the {what} is {value}, which the board does not state')
    for field, what in (('surface_finish', 'surface finish'),
                        ('board_edge', "color of the board's edge")):
        if any(v is not None for v in (look.get(field) or {}).values()):
            cell.compared += 1
            lost([f'{root}/appearance/{field}'], f'the {what} is not in the file')

    value, materials = element.get('material'), []
    for i, sheet in enumerate((board.get('stackup') or {}).get('strata') or []):
        at = f'{root}/stackup/strata/{i}'
        kind = (board.get('layers') or {}).get(sheet.get('layer'), {}).get('kind')
        called = f'sheet {i + 1} of the stack'
        material = sheet.get('material')
        if material is not None and not (kind == 'copper' and material.lower() == 'copper'):
            cell.compared += 1
            own = board_material(material) if kind in (None, 'dielectric') else None
            materials.append(own)
            if own is None or own != value:
                lost([f'{at}/material'], f'the material of {called} is {material!r}, and the file '
                     f'has {value or "none"}')
        stated = [field for field in SHEET_FIELDS if sheet.get(field) is not None]
        cell.compared += len(stated)
        silent = [field for field in stated if f'{at}/{field}' not in notes.document]
        if stated:
            lost([f'{at}/{field}' for field in stated],
                 f'{called}: ' + ', '.join(f'{field.replace("_", " ")} {sheet[field]}'
                                           for field in silent or stated) + ' not in the file')
    if value is not None and value not in materials:
        cell.wrong.append(f'the material of the board is {value}, which no sheet of its stack '
                          'states')

    vias = board.get('vias') or {}
    filled = {f'{root}/vias/{key}': via for key, via in vias.items() if via.get('fill')}
    all_plugged = bool(vias) and all(via.get('fill') == 'plugged' for via in vias.values())
    cell.compared += len(filled)
    if element.get('default_via_plugged'):
        if not all_plugged:
            open_one = next((via for via in vias.values() if via.get('fill') != 'plugged'), None)
            cell.wrong.append('the file says that every via is plugged, and ' + (
                f'the one at {where(*xy(open_one["position"]))} is not' if open_one else
                'the board has none'))
    elif filled:
        # A note on a whole via stands for its filling too.
        fills = [f'{at}/fill' for at in filled if at not in notes.document]
        silent = next((via for at, via in filled.items()
                       if at not in notes.document and f'{at}/fill' not in notes.document),
                      next(iter(filled.values())))
        lost(fills, f'{len(filled)} via(s) are filled, one at {where(*xy(silent["position"]))} is '
             f'{silent["fill"]}: not in the file')

    width, left, holders = element.get('default_nominal_trace_width'), {}, 0
    for key, rule in (board.get('rules') or {}).items():
        cell.compared += 1
        limit, at = rule['constraint'], f'{root}/rules/{key}'
        preferred = limit.get('preferred') if limit['type'] == 'track_width' else None
        if (width is None or preferred is None or not near(width, preferred)
                or {'type': 'all'} not in rule['scope'] or at in notes.document):
            left.setdefault(limit['type'], {})[at] = limit
            continue
        holders += 1
        for field in ('min', 'max'):
            if limit.get(field) is not None:
                lost([f'{at}/constraint/{field}'], f'the rule {rule.get("name") or key} for track '
                     f'widths: {field} {limit[field]:.3f} mm not in the file')
    for kind, rules in left.items():
        silent = next((at for at in rules if at not in notes.document), next(iter(rules)))
        numbers = ', '.join(f'{field} {value:.3f} mm' for field, value in rules[silent].items()
                            if isinstance(value, (int, float)) and not isinstance(value, bool))
        name = silent.rpartition('/')[2]
        lost(rules, f'{len(rules)} rule(s) for {RULES.get(kind, kind)}, one is {name}'
             + (f' ({numbers})' if numbers else '') + ': not in the file')
    if width is not None and holders != 1:
        cell.wrong.append(f'the usual track width is {width:.3f} mm, and '
                          + (f'{holders} rules state it' if holders else
                             'no rule for all tracks states it alone'))
    for field, what in (('netclasses', 'net class(es)'),
                        ('differential_pairs', 'differential pair(s)')):
        if board.get(field):
            cell.compared += len(board[field])
            # One note stands for the whole list.
            lost([f'{root}/{field}'], f'{len(board[field])} {what}, one is '
                 f'{next(iter(board[field]))}: not in the file')


# --- Solder mask ----------------------------------------------------------------------------

def mask_fields(e, face, board):
    """The margin by which the fields of an element open the mask on one face, or None when they
    cover it."""
    if e['type'] == 'pcb_via':
        side = 'top' if face == 'F' else 'bottom'
        tented = e.get(f'tented_on_{side}', e.get('is_tented'))
        if tented is None:
            tented = (board or {}).get(f'default_via_tented_on_{side}', False)
        return None if tented else 0.0
    if any(e.get(f'soldermask_margin_{side}') is not None
           for side in ('left', 'top', 'right', 'bottom')):
        raise ParseError('a mask margin for each side')
    if e.get('is_covered_with_solder_mask'):
        return e.get('soldermask_margin')
    return 0.0


def mask_faces(elements):
    """Each element that says something about the mask, on each face that it is on."""
    board = next((e for e in elements if e['type'] == 'pcb_board'), None)
    found = []
    for e in elements:
        kind = e['type']
        if kind == 'pcb_via':
            every = e.get('through_hole', True)
            faces = [f for f, side, end in (('F', 'top', 'topmost_drill_layer'),
                                            ('B', 'bottom', 'bottommost_drill_layer'))
                     if every or e.get(end) == side]
            shape = circle(e['x'], e['y'], e['outer_diameter'])
        elif kind == 'pcb_smtpad':
            faces = {'top': ['F'], 'bottom': ['B']}.get(e['layer'], [])
            shape = written_copper(e)
        elif kind == 'pcb_plated_hole':
            faces, shape = ['F', 'B'], written_copper(e)
        elif kind == 'pcb_hole':
            faces, shape = ['F', 'B'], written_hole(e)
        else:
            continue
        contours = drawing(shape)
        found += [{'face': face, 'via': kind == 'pcb_via', 'hole': kind == 'pcb_hole',
                   'contours': contours,
                   'at': center(contours), 'margin': mask_fields(e, face, board)}
                  for face in faces]
    return found


def opened(parts):
    """The bounds of the openings of these elements and the range of their area. The definitions
    give a margin and do not say whether it rounds a sharp corner, so the range allows both."""
    boxes, low, high = [], 0.0, 0.0
    for part in parts:
        margin, contours = part['margin'], part['contours']
        x0, y0, x1, y1 = bounds(contours)
        if min(x1 - x0, y1 - y0) + 2 * margin <= NOTHING:
            continue
        boxes.append((x0 - margin, y0 - margin, x1 + margin, y1 + margin))
        area = area_of(contours)
        if margin:
            area += length_of(contours) * margin
        low += area
        high += area + (8 if margin < 0 else 4) * margin * margin
    if not boxes:
        return None
    return ((min(b[0] for b in boxes), min(b[1] for b in boxes), max(b[2] for b in boxes),
             max(b[3] for b in boxes)), low, high)


def mask_noted(item, path, paths, sized=True):
    """Whether a note names what the source says of this opening. `sized` says that the file and
    the source agree that there is an opening, or that there is none. A note on the margins of a
    padstack explains only another size."""
    field = item['field'].removesuffix('/absolute').removesuffix('/ratio')
    named = {path, field, field.rsplit('/', 1)[0], *item['paths']}
    if not sized and field.split('/')[-2] == 'margins':
        named = {path, field, *item['paths']}
    return not named.isdisjoint(paths)


def bare_pours(board, elements, root):
    """The drawn openings that a pour with no mask over it says, by path: a filled area without a
    stroke, whose outline and holes are those of the pour, on the pour's side. Also the pours with
    no mask over them that no opening asks for."""
    bare = Filed([(e['layer'], pour_contours(e)[0]) for e in elements
                  if e['type'] == 'pcb_copper_pour' and e.get('covered_with_solder_mask') is False],
                 lambda pour: center(pour[1][:1]))
    said, asked = set(), set()
    if not bare.items:
        return said, []
    for key, g in board.get('graphics', {}).items():
        layer = board['layers'][g['layer']]
        form = g.get('geometry', {})
        if (layer['kind'] != 'solder_mask' or form.get('type') != 'area'
                or not g.get('filled') or g.get('stroke')):
            continue
        source = [curve_points(form['region']['outer']),
                  *map(curve_points, form['region'].get('holes', []))]
        for i in bare.at(center(source[:1]), TOLERANCE + CHORDS):
            side, contours = bare.items[i]
            if side != layer['side'] or len(contours) != len(source):
                continue
            if all(any(same_shape([a], [b]) for b in contours) for a in source):
                said.add(f'{root}/graphics/{key}')
                asked.add(i)
    return said, [pour for i, pour in enumerate(bare.items) if i not in asked]


def compare_mask(document, elements, notes):
    """The solder mask opening over each pad and via, on each face of which the source says
    something."""
    board_id, board = the_board(document)
    items = [item for item in neutral_openings(board_id, board)[0]
             if item['layer'].endswith('.Mask')]
    spots = {pad['path']: pad['spot'] for pad in with_spot(neutral_pads(board_id, board))}
    for via_id, via in board.get('vias', {}).items():
        spots[f'/boards/{board_id}/vias/{via_id}'] = xy(via['position'])
    # The openings that one pad draws on one face are one comparison.
    groups = {}
    for item in items:
        path = item['field'].split('/padstack/')[0]
        groups.setdefault((path, item['layer']), []).append(item)

    # A drawing or a text on a mask layer is an opening, for which there is no element: the notes
    # must name or count each one.
    drawn = {}
    for kind in ('graphics', 'texts'):
        for key, item in board.get(kind, {}).items():
            if board['layers'][item['layer']]['kind'] == 'solder_mask':
                path = f'/boards/{board_id}/{kind}/{key}'
                drawn.setdefault((item['layer'], kind), {})[path] = item
    written = {}
    for part in mask_faces(elements):
        written.setdefault((part['face'], part['via']), []).append(part)
    written = {key: Filed(parts, lambda p: p['at']) for key, parts in written.items()}
    nothing = Filed((), None)
    cell = Cell(len(groups))

    def choices(path, layer, group):
        """The elements that may open the mask for one pad: each one at its place, or else all of
        the pieces inside its opening."""
        filed, spot = written.get((layer[0], '/vias/' in path), nothing), spots[path]
        here = [[i] for i in filed.at(spot) if math.dist(filed.points[i], spot) <= TOLERANCE]
        wanted = [i['want'] for i in group if not i['closed'] and i['want']]
        if not here and wanted:
            # A pad in pieces has an element for each of them, away from its middle.
            x0, y0 = (min(w['bounds'][k] for w in wanted) for k in (0, 1))
            x1, y1 = (max(w['bounds'][k] for w in wanted) for k in (2, 3))
            pieces = filed.within(x0, y0, x1, y1)
            here = [pieces] if pieces else []
        return filed, here

    # Pads may lie on top of each other. So first each pad takes an element that fits it, and
    # the pads that have none take from what is left. No pad takes an element again.
    rest = []
    for (path, layer), group in groups.items():
        filed, here = choices(path, layer, group)
        fits_it = next((numbers for numbers in here if mask_difference(
            group, [filed.items[i] for i in numbers]) is None), None)
        if fits_it is None:
            rest.append((path, layer, group))
        else:
            filed.take(fits_it)
    for path, layer, group in rest:
        filed, here = choices(path, layer, group)
        side = 'top' if layer[0] == 'F' else 'bottom'
        label = f'mask of {group[0]["label"]} at {where(*spots[path])} on {side}'
        noted = any(mask_noted(i, path, notes.document) for i in group)
        if not here:
            if not all(i['closed'] for i in group):
                cell.differ(noted, f'{label}: no element, expected open')
            continue
        filed.take(here[0])
        text = mask_difference(group, [filed.items[i] for i in here[0]])
        if text is None:
            continue
        if text in ('open, expected covered', 'covered, expected open'):
            noted = any(mask_noted(i, path, notes.document, False) for i in group)
        cell.differ(noted, f'{label}: {text}')
    opened_by_pour, extra = bare_pours(board, elements, f'/boards/{board_id}')
    cell.wrong += [f'bare pour on {side} at {where(*center(contours))} has no opening in the source'
                   for side, contours in extra]
    for (layer, kind), found in drawn.items():
        cell.compared += len(found)
        found = {path: item for path, item in found.items() if path not in opened_by_pour}
        if not found:
            continue
        said = said_of(found, notes)
        silent = next((item for path, item in found.items() if path not in notes.document), None)
        spot = silent and spot_in_document(silent)
        cell.differ(said == len(found),
                    f'{len(found)} opening(s) of {kind} on {layer}'
                    f'{f", one at {where(*spot)}" if spot else ""}: no element opens the mask, '
                    f'and the notes name or count {said}')
    return cell


def mask_difference(group, parts):
    """How the opening of these elements differs from what the items of one pad and face ask for,
    or None."""
    got = opened([p for p in parts if p['margin'] is not None])
    wanted = [i['want'] for i in group if not i['closed'] and i['want']]
    problem = next((i['problem'] for i in group if i['problem']), None)
    # Over a hole there is nothing to cover, so an opening that ends inside it is the hole.
    if len(parts) == 1 and parts[0]['hole'] and parts[0]['margin'] == 0 and not problem:
        x0, y0, x1, y1 = bounds(parts[0]['contours'])
        tented = any(i['closed'] and '/tenting/' in i['field'] for i in group)
        if not tented and all(w['bounds'][0] >= x0 - TOLERANCE and w['bounds'][1] >= y0 - TOLERANCE
                              and w['bounds'][2] <= x1 + TOLERANCE
                              and w['bounds'][3] <= y1 + TOLERANCE for w in wanted):
            return None
    if problem:
        return f'a margin where {problem}' if any(p['margin'] for p in parts) else None
    if all(i['closed'] for i in group):
        return 'open, expected covered' if got else None
    if not got:
        return 'covered, expected open'
    box_of, low, high = got
    want = [min(w['bounds'][k] for w in wanted) for k in (0, 1)] \
        + [max(w['bounds'][k] for w in wanted) for k in (2, 3)]
    least, most = (sum(w['area'][k] for w in wanted) for k in (0, 1))
    slack = AREA_TOLERANCE + sum(w['length'] for w in wanted) * TOLERANCE
    if any(w['inside'] for w in wanted):
        fits = (all(box_of[k] >= want[k] - TOLERANCE for k in (0, 1))
                and all(box_of[k] <= want[k] + TOLERANCE for k in (2, 3)))
    else:
        fits = all(near(a, b) for a, b in zip(box_of, want))
    if fits and least - slack <= high and low <= most + slack:
        return None
    return (f'{box_of[2] - box_of[0]:.3f} x {box_of[3] - box_of[1]:.3f} mm open, expected '
            f'{want[2] - want[0]:.3f} x {want[3] - want[1]:.3f} mm')


# --- Connections ----------------------------------------------------------------------------

def copper_shape(shape):
    """A shape of the file as copper that `open_count` can take."""
    if isinstance(shape, dict) and near(2 * shape['r'], min(shape['w'], shape['h']), NOTHING):
        long = max(shape['w'], shape['h']) / 2 - shape['r']
        dx, dy = turned(long, 0.0, shape['turn'] + (90 if shape['h'] > shape['w'] else 0))
        x, y = shape['x'], shape['y']
        return Shape([((x - dx, y - dy), (x + dx, y + dy))], shape['r'])
    return Shape([(a, b) for c in drawing(shape) for a, b in zip(c, c[1:] + c[:1])], filled=True)


def copper_order(elements):
    board = next((e for e in elements if e['type'] == 'pcb_board'), None)
    count = board['num_layers'] if board else 2
    return ['top', *(f'inner{i}' for i in range(1, count - 1)), 'bottom']


def written_nodes(elements, unnamed=False):
    """The copper of the file: (net names, port, node), where a node is (layer, shape) pairs that
    are one piece. `unnamed` keeps the pads without a net too."""
    nets = {e['source_net_id']: e['name'] for e in elements if e['type'] == 'source_net'}
    traces = {e['source_trace_id']: e for e in elements if e['type'] == 'source_trace'}
    ports = {e['pcb_port_id']: e['source_port_id'] for e in elements if e['type'] == 'pcb_port'}
    on_port = {}
    for trace in traces.values():
        for port in trace['connected_source_port_ids']:
            on_port.setdefault(port, set()).update(trace['connected_source_net_ids'])
    order = copper_order(elements)

    def named(ids):
        return sorted({nets[i] for i in ids})

    def of_trace(e):
        trace = traces.get(e.get('source_trace_id'))
        return trace['connected_source_net_ids'] if trace else []

    found = []
    for e in elements:
        kind = e['type']
        if kind in ('pcb_smtpad', 'pcb_plated_hole'):
            port = e.get('pcb_port_id')
            names = named(on_port.get(ports[port], ()) if port else ())
            if not names and not unnamed:
                continue
            copper = copper_shape(written_copper(e))
            if kind == 'pcb_smtpad':
                node = [(e['layer'], copper)]
            else:
                barrel = copper_shape(written_hole(e))
                node = ([(layer, copper) for layer in e['layers']]
                        + [(layer, barrel) for layer in order])
            found.append((names, port, node))
        elif kind == 'pcb_via':
            ids = set(of_trace(e)) | ({e['source_net_id']} if e.get('source_net_id') else set())
            ring = copper_shape(circle(e['x'], e['y'], e['outer_diameter']))
            barrel = copper_shape(circle(e['x'], e['y'], e['hole_diameter']))
            span = order
            if not e.get('through_hole', True):
                first, last = sorted(order.index(e[end]) for end in
                                     ('topmost_drill_layer', 'bottommost_drill_layer'))
                span = order[first:last + 1]
            found.append((named(ids), None, [(layer, ring) for layer in e['layers']]
                          + [(layer, barrel) for layer in span]))
        elif kind == 'pcb_copper_pour':
            if e['shape'] == 'polygon':
                contours = [[xy(p) for p in e['points']]]
            elif e['shape'] == 'brep':
                rings = e['brep_shape']
                contours = [bulged(rings['outer_ring']), *map(bulged, rings['inner_rings'])]
            else:
                raise ParseError(f'unknown pour shape {e["shape"]}')
            chords = [(a, b) for c in contours for a, b in zip(c, c[1:] + c[:1])]
            ids = [e['source_net_id']] if e.get('source_net_id') else []
            found.append((named(ids), None, [(e['layer'], Shape(chords, filled=True))]))
        elif kind == 'pcb_trace':
            names = named(of_trace(e))
            route = e['route']
            for a, b in zip(route, route[1:]):
                if a['route_type'] == 'wire':
                    layer, width = a['layer'], a['width']
                elif a['route_type'] == 'via' and b['route_type'] == 'wire':
                    layer, width = a['to_layer'], b['width']
                else:
                    raise ParseError('unsupported trace route point')
                found.append((names, None, [(layer, Shape([(xy(a), xy(b))], width / 2))]))
            for a in route:
                if a['route_type'] == 'via':
                    point = Shape([(xy(a), xy(a))], a.get('outer_diameter', 0.0) / 2)
                    found.append((names, None, [(a['from_layer'], point),
                                                (a['to_layer'], point)]))
    return found


def opens(found, joined):
    """The connections that each net of the file still needs. The elements of each port in
    `joined` are one piece."""
    nodes = {}
    for names, port, node in found:
        for name in names:
            own = nodes.setdefault(name, {})
            key = ('port', port) if port in joined else ('node', len(own))
            own.setdefault(key, []).extend(node)
    return {name: open_count(list(own.values())) for name, own in nodes.items()}


def source_ports(board_id, board):
    """The pads of the document by place: (path, net name or None, place)."""
    places = []
    for path, component, pad_id, pad in pads(board_id, board):
        placement = component['placement']
        reference = component.get('pad_nets', {}).get(pad_id) or {}
        net = (board['nets'][reference['id']]['net_name']
               if reference.get('state') == 'net' else None)
        for offset in [{}, *(d.get('offset') or {} for d in pad.get('drills', []))]:
            x, y = turned(offset.get('x', 0.0), offset.get('y', 0.0), pad.get('rotation', 0.0))
            places.append((path, net, placed(placement, x + pad['position']['x'],
                                             y + pad['position']['y'])))
    return places


def compare_ports(cell, board_id, board, elements, paths):
    """Every `pcb_port` and `source_port` of a pad is on the net of the pad, and a pad element of
    a pad on a net has a port. `paths` has the notes. Returns the pads of the document at each
    port, by the port's ID."""
    nets = {e['source_net_id']: e['name'] for e in elements if e['type'] == 'source_net'}
    known = {e['source_port_id'] for e in elements if e['type'] == 'source_port'}
    on_port = {}
    for trace in elements:
        if trace['type'] == 'source_trace':
            for port in trace['connected_source_port_ids']:
                on_port.setdefault(port, set()).update(trace['connected_source_net_ids'])

    def cell_of(point):
        return math.floor(point[0] / TOLERANCE), math.floor(point[1] / TOLERANCE)

    grid = {}
    for place in source_ports(board_id, board):
        grid.setdefault(cell_of(place[2]), []).append(place)
    def at(point):
        x, y = cell_of(point)
        return [p for i in (-1, 0, 1) for j in (-1, 0, 1) for p in grid.get((x + i, y + j), ())
                if math.dist(p[2], point) <= TOLERANCE]

    for e in elements:
        if e['type'] in ('pcb_smtpad', 'pcb_plated_hole') and not e.get('pcb_port_id'):
            point = center(drawing(written_copper(e)))
            here = at(point)
            if here and all(net is not None and f'{path}/net' not in paths
                            for path, net, _ in here):
                cell.wrong.append(f'pad at {where(*point)}: no port, on net {here[0][1]}')
    found, used = {}, set()
    for port in elements:
        if port['type'] != 'pcb_port':
            continue
        label = f'port{spot_of(port)}'
        source = port['source_port_id']
        used.add(source)
        names = sorted({nets[i] for i in on_port.get(source, ())})
        if source not in known:
            cell.wrong.append(f'{label}: no source_port')
        here = at(xy(port))
        found[port['pcb_port_id']] = [path for path, net, _ in here if [net] == names]
        if not here:
            cell.wrong.append(f'{label}: no pad is there')
        if len(names) != 1:
            cell.wrong.append(f'{label}: on {len(names)} nets')
        elif here and not found[port['pcb_port_id']]:
            wanted = ' or '.join(sorted({net or 'no net' for _, net, _ in here}))
            cell.wrong.append(f'{label}: on net {names[0]}, expected {wanted}')
    cell.wrong += [f'source_port {port} has no pcb_port' for port in sorted(known - used)]
    return found


def unheld_copper(board_id, board, paths):
    """The document without the copper that Circuit JSON cannot hold and that a note names, or
    None when there is none. No plated pad of `pcb_plated_hole.ts` has a square hole, a list of
    holes, or a span, and `pcb_hole.ts` has no copper."""
    def unheld(drills):
        square = any(d['plating'] == 'plated' and d['profile']['type'] == 'square'
                     for d in drills)
        return square or no_element_for(drills)

    gone = {path for path, _, _, pad in pads(board_id, board)
            if path in paths and unheld(pad.get('drills', []))}
    if not gone:
        return None
    components = {
        i: {**c, 'pad_nets': {pad: net for pad, net in c.get('pad_nets', {}).items()
                              if f'/boards/{board_id}/components/{i}/pads/{pad}' not in gone}}
        for i, c in board.get('components', {}).items()}
    return {**board, 'components': components}


def compare_connections(document, elements, notes):
    """The open connections of each net in the source and in the file, by the copper that touches,
    and the nets of the ports."""
    board_id, board = the_board(document)
    wanted = source_connections(board_id, board, kicad=False)
    cell = Cell(len(wanted))
    at_port = compare_ports(cell, board_id, board, elements, notes.document)
    found = written_nodes(elements)
    got = opens(found, ())
    differ = [name for name in sorted(set(wanted) | set(got))
              if wanted.get(name, 0) != got.get(name, 0)]
    if not differ:
        return cell
    # What Circuit JSON cannot say: a pad in several pieces (an element of `pcb_smtpad.ts` has one
    # outline), and the pads of `unheld_copper`.
    pieces = {port for port, paths in at_port.items()
              if any(f'{path}/padstack/layers' in notes.document for path in paths)}
    held = unheld_copper(board_id, board, notes.document)
    without = source_connections(board_id, held, kicad=False) if held else wanted
    joined = opens(found, pieces) if pieces else got
    ours = None
    for name in differ:
        want = wanted.get(name, 0)
        excused = joined.get(name, 0) == without.get(name, 0)
        text = f'net {name}: {got.get(name, 0)} open, {want} in the source'
        if got.get(name, 0) > want:
            text += lone_text([node for names, _, node in found if name in names], 'apart')
        else:
            ours = ours or source_nodes(board_id, board, front_only=False, parts_join=True)
            text += lone_text(ours.get(name, []), 'apart in the source')
        cell.differ(excused, text)
    return cell


def lone_text(nodes, word):
    """Where up to three of the smaller groups of touching copper of a net are."""
    groups = sorted(copper_groups(nodes), key=len)[:-1][:3]
    places = []
    for group in groups:
        layer, shape = nodes[group[0]][0]
        x0, y0, x1, y1 = shape.box
        inner = re.fullmatch(r'In(\d+)\.Cu', layer)
        layer = {'F.Cu': 'top', 'B.Cu': 'bottom'}.get(layer, f'inner{inner[1]}' if inner else layer)
        places.append(f'{where((x0 + x1) / 2, (y0 + y1) / 2)} on {layer}')
    return f'; {word} at {" and ".join(places)}' if places else ''


# --- Shorts ---------------------------------------------------------------------------------

def compare_shorts(raw, document, elements, renamed):
    """Copper of two nets that touches in the file: its areas, tracks, pads, and vias. A short is
    noted only where the source's own copper of both nets is, and wrong otherwise. No note
    explains one. Copper texts are not looked at."""
    board_id, board = the_board(document)
    order = copper_order(elements)
    kicad = {name: 'F.Cu' if name == 'top' else 'B.Cu' if name == 'bottom'
             else f'In{name.removeprefix("inner")}.Cu' for name in order}
    back = {value: name for name, value in kicad.items()}
    items = [{'uuid': i, 'net': names[0] if names else '', 'zone': False,
              'shapes': [(kicad.get(layer, layer), shape) for layer, shape in node]}
             for i, (names, _, node) in enumerate(written_nodes(elements, unnamed=True))]
    cell = Cell(len(items))
    evidence = evidence_of(raw, board_id, board, list(kicad.values()), renamed)
    try:
        found = find_shorts(items, evidence, renamed)
    except TooMuchCopper:
        cell.wrong.append('not measured: too much copper to compare')
        return cell
    for (nets, layer, place), (excused, _) in sorted(found.items()):
        (cell.noted if excused else cell.wrong).append(
            short_text(nets, back.get(layer, layer), place))
    return cell


# --- Keepouts -------------------------------------------------------------------------------

def keepout_flags(item):
    """`allow_traces` and `allow_placements` of a keepout of the document, or None when the
    fields of `pcb_keepout.ts` cannot hold its rules: it always keeps out vias and poured
    copper, and parts only with their pads."""
    affects = set(item['affects'])
    if (item['restriction'] != 'prohibit' or not {'via', 'pour'} <= affects
            or ('pad' in affects) != ('component' in affects)):
        return None
    return 'track' not in affects, 'component' not in affects


def keepout_names(board):
    """Circuit JSON's name of each copper layer of a document that has one."""
    copper = {i: layer.get('side') for i, layer in board['layers'].items()
              if layer['kind'] == 'copper'}
    strata = (board.get('stackup') or {}).get('strata', [])
    names = layer_names([s['layer'] for s in strata if s.get('layer') in copper])
    names = {i: name for i, name in names.items()
             if name in ('top', 'bottom', *(f'inner{n}' for n in range(1, 9)))}
    names.update({i: side for i, side in copper.items() if side in ('top', 'bottom')})
    return copper, names


def keepout_contour(e):
    """The area of a `pcb_keepout`, or None for a shape that states none."""
    if e['shape'] == 'rect':
        return drawing(box(*xy(e['center']), e['width'], e['height']))[0]
    if e['shape'] == 'circle':
        return drawing(circle(*xy(e['center']), 2 * e['radius']))[0]
    return None


def compare_keepouts(document, elements, notes, raw=None):
    """Each keepout of the document is in the file with its areas, layers, and rules, or a note
    says that it is not. A keepout that the file adds, or one with other rules, is wrong. With
    the source board, each of its keepouts is in the document, or a note names it."""
    cell = Cell()
    if document is None:
        return cell
    board_id, board = the_board(document)
    copper, names = keepout_names(board)

    def rules(flags):
        return (f'{"allows" if flags[0] else "keeps out"} tracks, '
                f'{"allows" if flags[1] else "keeps out"} parts')

    def said(e):
        """The rules and the layers of an element."""
        return ((bool(e.get('allow_traces')), bool(e.get('allow_placements'))), set(e['layers']),
                not e.get('warning_only') and not e.get('excluded_pcb_component_ids'))

    written = [e for e in elements if e['type'] == 'pcb_keepout']
    contours = [keepout_contour(e) for e in written]
    filed = Filed(range(len(written)), lambda i: center([contours[i]]) if contours[i] else None)
    wanted = []
    for keepout_id, item in board.get('keepouts', {}).items():
        ids = item.get('layers') or list(copper)
        for region in item['regions']:
            try:
                outer = curve_points(region['outer'])
            except ParseError:
                outer = None
            layers = {names[i] for i in ids if i in names}
            at = f' at {where(*center([outer]))}' if outer else ''
            wanted.append({
                'key': f'/boards/{board_id}/keepouts/{keepout_id}', 'flags': keepout_flags(item),
                'layers': layers, 'unnamed': any(i not in names for i in ids),
                'area': None if region.get('holes') else outer,
                'label': f'keepout {keepout_id}{at} on {listed(layers)}'})
    cell.compared += len(wanted)
    # Keepouts may share one area. So first each takes the element with its layers and rules.
    for exactly in (True, False):
        left = []
        for item in wanted:
            read = None
            if item['area'] and item['flags'] is not None:
                read = next((i for i in filed.at(center([item['area']]), TOLERANCE + CHORDS)
                             if (not exactly or said(written[i])
                                 == (item['flags'], item['layers'], True))
                             and same_shape([item['area']], [contours[i]])), None)
            if read is None:
                left.append(item)
                continue
            filed.take([read])
            flags, layers, plain = said(written[read])
            if flags != item['flags'] or not plain:
                more = '' if plain else ', with a warning alone or for some parts only'
                cell.wrong.append(f'{item["label"]}: {rules(flags)}{more}, expected '
                                  f'{rules(item["flags"])}')
            if layers != item['layers']:
                cell.wrong.append(f'{item["label"]}: on {listed(layers)}, expected '
                                  f'{listed(item["layers"])}')
            elif item['unnamed']:
                cell.differ(notes.on(item['key'], '/layers'),
                            f'{item["label"]}: not on all of its layers')
        wanted = left
    for item in wanted:
        cell.differ(notes.left_out(item['key'], ''), f'{item["label"]} is missing')
    for i in filed.rest():
        at = where(*center([contours[i]])) if contours[i] else 'an unknown place'
        flags, layers, _ = said(written[i])
        cell.wrong.append(f'keepout at {at} on {listed(layers)} is not in the source: '
                          f'{rules(flags)}')
    for i, keepout in enumerate(raw['board'].get('keepouts') or [] if raw else []):
        if f'keepout-{i}' not in board.get('keepouts', {}):
            cell.differ(notes.left_out(f'/keepouts/{i}', '')
                        or notes.left_out(f'/boards/board/keepouts/keepout-{i}', ''),
                        f'keepout {i} at {where(*center([contour_of(keepout["contour"])]))}: not '
                        'in the document')
    return cell


# --- 3D models ------------------------------------------------------------------------------

# The points of a model file by which we compare where it stands: its origin, and 10 mm along
# each of its axes. Three axes say its turn and its scale.
MODEL_POINTS = ((0.0, 0.0, 0.0), (10.0, 0.0, 0.0), (0.0, 10.0, 0.0), (0.0, 0.0, 10.0))
# The fields that link a file of another kind than STEP. Our writer writes STEP files alone.
OTHER_MODELS = ('model_obj_url', 'model_stl_url', 'model_3mf_url', 'model_gltf_url',
                'model_glb_url', 'model_wrl_url', 'model_asset', 'model_jscad')


def wanted_stand(component, model, half):
    """Where the document puts `MODEL_POINTS`: through the model's transform into the frame of
    the part, and with the part onto its face of the board, `half` the thickness from the
    middle. The frame of a part on the bottom is turned over about its X axis."""
    matrix, place = model['transform']['matrix'], component['placement']
    face = -1.0 if place['side'] == 'bottom' else 1.0
    found = []
    for point in MODEL_POINTS:
        x, y, z = (sum(m * v for m, v in zip(matrix[4 * row:4 * row + 3], point))
                   + matrix[4 * row + 3] for row in range(3))
        found.append((*placed(place, x, y), face * (half + z)))
    return found


def written_stand(e):
    """Where a `cad_component` puts `MODEL_POINTS`: a point v of the file lands at position +
    Rx Ry Rz (scale v - model_origin_position), so the turn about Z comes first
    (docs/neutral-format/tscircuit-writer.md, "3D models")."""
    def xyz(field):
        said = e.get(field) or {}
        return [said.get(axis, 0.0) for axis in 'xyz']
    position, turns, origin = map(xyz, ('position', 'rotation', 'model_origin_position'))
    scale = e.get('model_unit_to_mm_scale_factor', 1.0)
    found = []
    for point in MODEL_POINTS:
        x, y, z = (scale * v - o for v, o in zip(point, origin))
        x, y = turned(x, y, turns[2])
        z, x = turned(z, x, turns[1])
        y, z = turned(y, z, turns[0])
        found.append((x + position[0], y + position[1], z + position[2]))
    return found


def stand_text(points):
    """The place, the turns about X, Y, and Z, and the scale of a model, for a report. The turns
    are the angles of Rx Ry Rz, whose columns are the model's axes on the board."""
    origin, *ends = points
    sizes = [math.dist(origin, end) for end in ends]
    x, y, z = ([(e - o) / (size or 1.0) for e, o in zip(end, origin)]
               for end, size in zip(ends, sizes))
    level = math.hypot(x[0], y[0])
    if level > 1e-9:
        turns = math.atan2(-z[1], z[2]), math.atan2(z[0], level), math.atan2(-y[0], x[0])
    else:
        # Turned a quarter about Y, X and Z turn about one line.
        turns = math.atan2(y[2], y[1]), math.atan2(z[0], level), 0.0
    degrees = (round(math.degrees(t), 3) + 0.0 for t in turns)
    turns = ', '.join(f'{180.0 if t == -180 else t:g}' for t in degrees)
    scales = sorted({round(size / 10, 6) for size in sizes})
    scale = '' if scales == [1.0] else f' scaled {" and ".join(f"{s:g}" for s in scales)}'
    return f'{where3(origin)} turned ({turns}) degrees{scale}'


def where3(point):
    return f'({", ".join(f"{round(v, 3) + 0.0:g}" for v in point)})'


def same_stand(a, b):
    return all(math.dist(p, q) <= TOLERANCE for p, q in zip(a, b))


def linked_file(url, folder, digests):
    """The digest of the file that a `model_step_url` links, and what is wrong with the link.
    The link must lead from the folder of the Circuit JSON file to one inside it."""
    path = PurePosixPath(str(url))
    if path.is_absolute() or '..' in path.parts or ':' in str(url) or '\\' in str(url):
        return None, f'the link {url!r} does not lead into the folder of the file'
    if folder is None:
        return None, None
    if url not in digests:
        file = Path(folder).joinpath(*path.parts)
        digests[url] = hashlib.sha256(file.read_bytes()).hexdigest() if file.is_file() else None
    return digests[url], None if digests[url] else f'no file {url!r} beside the Circuit JSON file'


def compare_model_counts(cell, raw, board, notes):
    """Each 3D model of the source board is in the document, or a note names it. A body that is
    only a shape has its note at the part, or at its opacity when nobody can see it. The opacity
    of a file is a loss of its own: that model is in the document."""
    raw, components = raw['board'], board.get('components', {})

    def judge(label, models, there, key, field):
        gone = len(models) - there
        if gone <= 0:
            return
        named = 0
        for i, model in enumerate(models):
            shape = variant(model.get('source', 'none'))[0] in ('Extruded', 'Sphere')
            named += notes.on(key, f'{field}/{i}') or (
                shape and notes.on(key, '', f'{field}/{i}/opacity'))
        cell.differ(named >= gone, f'{label}: {gone} of its {len(models)} 3D models did not get '
                                   'into the document')

    for i, part in enumerate(raw.get('components', [])):
        models = part.get('models') or []
        key = f'/boards/board/components/component-{i}'
        at = f' at {where(*xy(part["at"]))}' if part.get('at') else ''
        label = (f'part {part.get("designator") or "without a designator"}{at} on '
                 f'{str(part.get("side")).lower()}')
        held = components.get(f'component-{i}')
        if part.get('models_hidden'):
            if models:
                cell.differ(notes.on(key, ''), f'{label}: its {len(models)} 3D models are hidden')
        elif models and held is not None:
            judge(label, models, len(held.get('models', [])), key, '/models')
    free = raw.get('free_models') or []
    held = sum(len(c.get('models', [])) for i, c in components.items()
               if i.startswith('free-component-'))
    judge('the bodies of no part', free, held, '', '/free_models')


def compare_models(document, elements, notes, raw=None, folder=None):
    """Each 3D model of the document's parts has a `cad_component` that puts the same file in the
    same place, with the same turn and scale, on the same part, or a note at that model says that
    it is left out. A body that tscircuit draws from a footprint name stands at its part."""
    board_id, board = the_board(document)
    cell = Cell()
    if raw:
        compare_model_counts(cell, raw, board, notes)
    sheet = next((e for e in elements if e['type'] == 'pcb_board'), {})
    thickness = sheet.get('thickness') or (board.get('stackup') or {}).get('nominal_thickness')
    half = (thickness or 0.0) / 2
    names = {e.get('source_component_id'): e.get('name', '') for e in elements
             if e['type'] == 'source_component'}
    parts = {e.get('pcb_component_id'): e for e in elements if e['type'] == 'pcb_component'}
    resources, digests = document.get('resources', {}), {}

    wanted = []
    for component_id, component in board.get('components', {}).items():
        path = f'/boards/{board_id}/components/{component_id}'
        for i, model in enumerate(component.get('models', [])):
            stand = wanted_stand(component, model, half)
            wanted.append({
                'part': component['designator'], 'side': component['placement']['side'],
                'stand': stand,
                'digest': resources.get(model['resource'], {}).get('sha256'),
                'label': f'3D model {i + 1} of part '
                         f'{component["designator"] or "without a designator"} on '
                         f'{component["placement"]["side"]}',
                'named': f'{path}/models/{i}' in notes.document,
                'left out': not {path, f'{path}/models', f'{path}/models/{i}'}.isdisjoint(
                    notes.document)})
    cell.compared += len(wanted)

    written = []
    for e in elements:
        if e['type'] != 'cad_component':
            continue
        part = parts.get(e.get('pcb_component_id'))
        called = names.get((part or e).get('source_component_id'), '')
        side = (part or {}).get('layer')
        label = f'3D model of part {called or "without a designator"} on {side or "no side"}'
        other = [field for field in OTHER_MODELS if e.get(field) is not None]
        if other:
            cell.wrong.append(f'{label} at {where3(written_stand(e)[0])}: links a file in '
                              f'{", ".join(other)}, expected only STEP files')
        if e.get('model_step_url') is None:
            if e.get('footprinter_string') is not None:
                cell.compared += 1
                compare_generated(cell, e, part, half, called)
            elif not other:
                cell.wrong.append(f'{label} at {where3(written_stand(e)[0])}: has no model')
            continue
        digest, problem = linked_file(e['model_step_url'], folder, digests)
        if problem:
            cell.wrong.append(f'{label} at {where3(written_stand(e)[0])}: {problem}')
        written.append({'part': called, 'side': side, 'stand': written_stand(e), 'digest': digest,
                        'label': label})

    def same_file(a, b):
        return None in (a['digest'], b['digest']) or a['digest'] == b['digest']

    pairs, missing, extra = pair(
        wanted, written, lambda m: m['stand'][0][:2], TOLERANCE,
        lambda a, b: 8 * same_stand(a['stand'], b['stand']) + 4 * same_file(a, b)
        + 2 * ((a['part'], a['side']) == (b['part'], b['side'])) + (not a['left out']))
    # A model that is not at its place is looked for among the others of its part.
    away = {}
    for model in extra:
        away.setdefault((model['part'], model['side']), []).append(model)
    lost = []
    for model in missing:
        own = [] if model['left out'] else away.get((model['part'], model['side']), [])
        moved = next((m for m in own if same_file(model, m)), None)
        if moved is None:
            lost.append(model)
        else:
            pairs.append((model, moved))
            own.remove(moved)
    for a, b in pairs:
        if not same_stand(a['stand'], b['stand']):
            cell.wrong.append(f'{a["label"]}: at {stand_text(b["stand"])}, expected '
                              f'{stand_text(a["stand"])}')
        at = where3(a['stand'][0])
        if not same_file(a, b):
            cell.wrong.append(f'{a["label"]} at {at}: its file has the digest {b["digest"][:12]}, '
                              f'expected {a["digest"][:12]}')
        if (a['part'], a['side']) != (b['part'], b['side']):
            cell.wrong.append(f'{a["label"]} at {at}: on part '
                              f'{b["part"] or "without a designator"} on {b["side"]}')
        if a['named']:
            cell.wrong.append(f'{a["label"]} at {at} is there, but a note says that it is left out')
    for model in lost:
        cell.differ(model['left out'],
                    f'{model["label"]} at {where3(model["stand"][0])} is missing')
    for models in away.values():
        cell.wrong += [f'{m["label"]} at {where3(m["stand"][0])} is extra' for m in models]
    return cell


def compare_generated(cell, e, part, half, called):
    """The place and the turn of a body that tscircuit draws from a footprint name: those of its
    part, half the board's thickness from the middle, and half a turn about Y on the bottom
    (docs/neutral-format/tscircuit-writer.md, "Values and footprint names")."""
    label = f'generated body of part {called or "without a designator"}'
    if part is None:
        cell.wrong.append(f'{label}: on no part of the file')
        return
    below = part.get('layer') == 'bottom'
    x, y = xy(part['center'])
    want = {'position': {'x': x, 'y': y, 'z': -half if below else half},
            'rotation': {'x': 0.0, 'y': 180.0 if below else 0.0, 'z': part.get('rotation') or 0.0}}
    got = written_stand(e)
    if not same_stand(got, written_stand(want)):
        cell.wrong.append(f'{label} on {part.get("layer")}: at {stand_text(got)}, expected '
                          f'{stand_text(written_stand(want))}')


# --- References inside the file -------------------------------------------------------------

# The elements that others name. Their definitions either ask for an ID, or make one up that
# nothing else in the file can name.
NAMED = ('source_component', 'source_port', 'source_net', 'source_trace', 'pcb_component',
         'pcb_port')
# A field that names an element, or a list of them, of the kind in the group.
REFERENCE = re.compile(r'(?:start_|end_|connected_|excluded_|member_)?((?:source|pcb)_[a-z_]+?)_ids?')


def spot_of(e):
    """Where an element is, as ` at (x, y) on layer`, or an empty text for one without a place."""
    ends = e.get('route') or e.get('points') or e.get('outline') or [None]
    if e.get('brep_shape'):
        ends = e['brep_shape']['outer_ring']['vertices'] or [None]
    place = next((p for p in (e.get('center'), e.get('anchor_position'), e.get('position'), ends[0])
                  if p), None)
    if 'x' in e and 'y' in e:
        place = e
    elif 'x1' in e and 'y1' in e:
        place = {'x': e['x1'], 'y': e['y1']}
    layers = e.get('layers') or [e.get('layer') or (place or {}).get('layer')]
    at = f' at {where(*xy(place))}' if place and 'x' in place and 'y' in place else ''
    return at + (f' on {", ".join(map(str, layers))}' if layers[0] else '')


def element_name(e):
    """What an element is, for a report: its type, its ID or name, and its place."""
    own, name = e.get(f'{e["type"]}_id'), e.get('name')
    called = (name or own) if e['type'] == 'source_component' else (own or name)
    return e['type'] + (f' {called}' if called else '') + spot_of(e)


def references_of(e):
    """Each reference of an element: the field, the kind of element it names, and its ID. A
    drawing or text of the board has an empty part, as its definition asks for the field."""
    for item in (e, *(p for p in e.get('route') or () if isinstance(p, dict))):
        for field, value in item.items():
            match = REFERENCE.fullmatch(field)
            if not match or value is None or item is e and field == f'{e["type"]}_id':
                continue
            if value == '' and field == 'pcb_component_id' and e['type'] not in (
                    'pcb_smtpad', 'pcb_plated_hole', 'pcb_hole', 'pcb_port', 'cad_component'):
                continue
            for name in value if isinstance(value, list) else [value]:
                yield field, match[1], name


def compare_references(elements):
    """Whether every ID that an element names is there, whether no two elements of a kind share
    one, and whether the parts, ports, nets, and traces that belong together agree. This looks
    at the file alone, so no note explains anything here."""
    cell = Cell()
    by_type, by_id = {}, {}
    for e in elements:
        by_type.setdefault(e['type'], []).append(e)
        own = e.get(f'{e["type"]}_id')
        if own:
            by_id.setdefault((e['type'], own), []).append(e)
        elif e['type'] in NAMED:
            cell.wrong.append(f'{element_name(e)}: no {e["type"]}_id')
    for (kind, own), same in by_id.items():
        if len(same) > 1:
            places = ' and'.join(spot_of(e) or ' somewhere' for e in same[:3])
            cell.wrong.append(f'{len(same)} elements have the {kind}_id {own}:{places}')

    def the(kind, name):
        """The element of a kind with this ID; an empty one when there is none."""
        return by_id.get((kind, name), [{}])[0]

    def called(component):
        """The name of the part of a `pcb_component_id`, for a report."""
        source = the('pcb_component', component).get('source_component_id')
        return the('source_component', source).get('name') or component or 'none'

    for e in elements:
        for field, kind, name in references_of(e):
            cell.compared += 1
            if (kind, name) not in by_id:
                cell.wrong.append(f'{element_name(e)}: {field} is {name!r}, and no {kind} has '
                                  'that ID')

    # The pads of each port. A pad in pieces has several elements with one port.
    at_port = {}
    for e in (*by_type.get('pcb_smtpad', ()), *by_type.get('pcb_plated_hole', ())):
        if e.get('pcb_port_id'):
            at_port.setdefault(e['pcb_port_id'], []).append(e)
    sides = {}
    for port in by_type.get('pcb_port', ()):
        label = element_name(port)
        source = the('source_port', port.get('source_port_id'))
        sides.setdefault(port.get('source_port_id'), []).append(port)
        pads_here = at_port.get(port.get('pcb_port_id'), [])
        if not pads_here:
            cell.wrong.append(f'{label}: no pad names it')
        for e in pads_here:
            if port.get('pcb_component_id') not in (None, e.get('pcb_component_id')):
                cell.wrong.append(f'{element_name(e)}: on part {called(e.get("pcb_component_id"))}, '
                                  f'and its port on part {called(port["pcb_component_id"])}')
            number = (e.get('port_hints') or [None])[0]
            if (number and number.strip()
                    and source.get('name') not in (None, number)):
                cell.wrong.append(f'{element_name(e)}: number {number}, and its port is named '
                                  f'{source["name"]}')
        layers = {n for e in pads_here for n in e.get('layers') or [e.get('layer')]}
        if pads_here and port.get('layers') and set(port['layers']) != layers:
            cell.wrong.append(f'{label}: its pad is on {listed(layers)}')
        part = the('pcb_component', port.get('pcb_component_id')).get('source_component_id')
        if None not in (part, source.get('source_component_id')) \
                and part != source['source_component_id']:
            cell.wrong.append(
                f'{label}: on part {called(port["pcb_component_id"])}, and its source_port on part '
                f'{the("source_component", source["source_component_id"]).get("name") or "none"}')
    for name, ports in sides.items():
        if len(ports) > 1:
            cell.wrong.append(f'{len(ports)} pcb_port elements have the source_port {name}:'
                              + ' and'.join(map(spot_of, ports[:3])))

    placed_parts = {}
    for e in by_type.get('pcb_component', ()):
        placed_parts.setdefault(e.get('source_component_id'), []).append(e)
    for e in by_type.get('source_component', ()):
        own = placed_parts.get(e.get('source_component_id'), [])
        if len(own) != 1:
            places = ' and'.join(map(spot_of, own[:3]))
            cell.wrong.append(f'{element_name(e)}: placed {len(own)} times, expected once'
                              + (f':{places}' if own else ''))
    for e in by_type.get('cad_component', ()):
        part = the('pcb_component', e.get('pcb_component_id')).get('source_component_id')
        if None not in (part, e.get('source_component_id')) and part != e['source_component_id']:
            cell.wrong.append(f'{element_name(e)}: its pcb_component and its source_component '
                              'are two parts')
    for e in by_type.get('source_trace', ()):
        for field, what in (('connected_source_port_ids', 'port'),
                            ('connected_source_net_ids', 'net')):
            names = e.get(field) or []
            seen = set()
            for name in names:
                if name in seen:
                    cell.wrong.append(f'{element_name(e)}: lists the {what} {name} twice')
                seen.add(name)
            if what == 'net' and len(seen) != 1:
                cell.wrong.append(f'{element_name(e)}: on {len(seen)} nets, expected 1')
    return cell


def mended(elements):
    """The elements without the references that lead nowhere, so that the other columns can
    still be compared: a pad whose port is not there has none, and a port on a net that is not
    there is on none."""
    known = {(e['type'], e.get(f'{e["type"]}_id')) for e in elements}
    found = []
    for e in elements:
        changes = {}
        if e['type'] in NAMED and f'{e["type"]}_id' not in e:
            changes[f'{e["type"]}_id'] = None
        for field, value in e.items():
            match = REFERENCE.fullmatch(field)
            if not match or not value or field == f'{e["type"]}_id' or field == 'source_port_id':
                continue
            if isinstance(value, list):
                kept = [name for name in value if (match[1], name) in known]
                if len(kept) != len(value):
                    changes[field] = kept
            elif (match[1], value) not in known:
                changes[field] = None
        found.append({**e, **changes} if changes else e)
    return found


# --- Running --------------------------------------------------------------------------------

def load(path):
    return json.loads(path.read_text(encoding='utf-8'))


# The unit and the prefixes, as powers of ten, of each typed part.
QUANTITIES = {
    'simple_inductor': ('H', {'p': -12, 'n': -9, 'u': -6, '\u00b5': -6, '\u03bc': -6, 'm': -3}),
    'simple_resistor': ('(?:\u03a9|\u2126|ohm)?', {'m': -3, 'k': 3, 'M': 6, 'G': 9}),
    'simple_capacitor': ('F', {'p': -12, 'n': -9, 'u': -6, '\u00b5': -6, '\u03bc': -6, 'm': -3}),
}


# The kinds of control that a file may say of a part whose source states no kind, with the words of
# which the part's library, footprint, or value must have one.
CONTROL_WORDS = {
    'simple_push_button': {'button', 'pushbutton', 'pushswitch', 'tact', 'tactile', 'tactswitch'},
    'simple_switch': {'switch', 'sw'},
}


def names_control(part, kind):
    """Whether the source's own words for a part name this kind of control."""
    text = ' '.join(str(part.get(field) or '') for field in ('library', 'footprint', 'value'))
    return bool(set(re.findall('[a-z]+', text.lower())) & CONTROL_WORDS.get(kind, set()))


def stated(kind, text):
    """The number a whole value text states for this kind of part, or None."""
    if kind not in QUANTITIES or text is None:
        return None
    unit, prefixes = QUANTITIES[kind]
    match = re.fullmatch(rf'([0-9]+(?:\.[0-9]+)?)([{"".join(prefixes)}]?){unit}', text)
    return float(f'{match[1]}e{prefixes.get(match[2], 0)}') if match else None


def compare_parts(source, written, notes):
    """The name, side, value, footprint name, and kind of each part. Of parts at one place, each
    takes the one of the file that is most like it."""
    cell = Cell()
    if source is None:
        return cell

    def label_of(part, ref):
        at = f' at {where(*part["at"])}' if part['at'] else ''
        return f'part {ref or "without a designator"} on {part["side"]}{at}'

    # The parts that only hold bodies are there only when a body is. The column `models` has the
    # bodies.
    holders = {(part['ref'], part['side'], part['at']) for part in source
               if part.get('holds bodies')}
    left, held = [], 0
    for read in written:
        holder = read['ref'], read['side'], read['at']
        if holder in holders:
            holders.remove(holder)
            held += 1
        else:
            left.append(read)
    parts = [part for part in source if not part.get('holds bodies')]
    cell.compared += len(parts) + held

    def turned_from(part, read):
        return (part.get('turn') is not None
                and abs((part['turn'] - (read['turn'] or 0.0) + 180) % 360 - 180) > 0.01)

    def score(part, read):
        return (64 * (part['side'] == read['side']) + 32 * (part['ref'] == read['ref'])
                + 8 * (part['footprint'] == read['footprint'])
                + 4 * (part['value'] == read['value']) + 2 * (not turned_from(part, read))
                + (not notes.left_out(part['key'], '')))
    pairs, missing, extra = pair([p for p in parts if p['at']], [p for p in left if p['at']],
                                 lambda p: p['at'], TOLERANCE, score)
    for part in (*missing, *(p for p in parts if not p['at'])):
        cell.differ(notes.left_out(part['key'], ''), f'{label_of(part, part["ref"])} is missing')
    for read in (*extra, *(p for p in left if not p['at'])):
        cell.wrong.append(f'{label_of(read, read["ref"])} is not in the source')
    for part, read in pairs:
        key, label = part['key'], label_of(part, part['ref'])
        if read['side'] != part['side']:
            cell.wrong.append(f'{label}: on {read["side"]}, expected {part["side"]}')
        if read['ref'] != part['ref']:
            # A note explains a name that is left out, never another name.
            cell.differ(not read['ref'] and notes.left_out(key, '/designator'),
                        f'{label}: named {read["ref"]!r}, expected {part["ref"]!r}')
        for name, field, path in (('value', 'value', '/value'),
                                  ('footprint', 'footprint name', '/footprint/name'),
                                  ('part number', 'manufacturer part number',
                                   '/properties/manufacturer_part_number')):
            if read[name] != part[name]:
                excused = read[name] is None and notes.left_out(key, path, '')
                # A footprint name has a field, so only one too long for it may be noted.
                if name == 'footprint' and excused:
                    excused = len(part[name].encode()) > NAME_BYTES
                cell.differ(excused,
                            f'{label}: {field} {read[name]!r}, expected {part[name]!r}')
        if part.get('fitted') is not None and read['fitted'] != part['fitted']:
            cell.differ(read['fitted'] is None and notes.left_out(key, '/fitted'),
                        f'{label}: fitted {read["fitted"]}, expected {part["fitted"]}')
        if turned_from(part, read):
            cell.differ(notes.on(key, '/placement/rotation', '/rotation_deg'),
                        f'{label}: turned {read["turn"] or 0:g}, expected {part["turn"]:g} degrees')
        if any(read['size']):
            width, height = (value or 0 for value in read['size'])
            cell.wrong.append(f'{label}: a size of {width:g} x {height:g} mm, and the source '
                              'states none')
        if read['generated'] is not None and read['generated'] != part['footprint']:
            cell.differ(False, f'{label}: generates a body from {read["generated"]!r}, '
                               f'expected {part["footprint"]!r}')
        if read['kind'] in CONTROL_WORDS:
            # A control has no number and no text of its own beside its value.
            if read['kind'] != part['kind'] and (part['kind'] is not None
                                                 or not names_control(part, read['kind'])):
                cell.differ(False, f'{label}: {read["kind"]}, expected {part["kind"]}')
        elif read['kind'] is not None:
            number = stated(read['kind'], read['typed'])
            if read['kind'] != part['kind']:
                cell.differ(False, f'{label}: {read["kind"]}, expected {part["kind"]}')
            elif number is None or read['number'] is None or not math.isclose(
                    read['number'], number, rel_tol=1e-12):
                cell.differ(False, f'{label}: {read["number"]!r} for the value {read["typed"]!r}')
            if read['typed'] != read['value']:
                cell.differ(False, f'{label}: displays {read["typed"]!r} and {read["value"]!r}')
    return cell


def renamed_source(source, changes):
    """The copper of a source board under the new names of its nets. A source knows a net by its
    name, so only the one net without a name can be told apart."""
    nameless = [new for old, new in changes if not old]
    if len(nameless) != 1:
        return
    for kind in ('tracks', 'lands', 'areas', 'texts'):
        for item in source[kind]:
            if item.get('net') == '':
                item['net'] = nameless[0]


def with_dropped_names(source, elements, notes):
    """The elements, with the source's name on each part that has none because a note says that its
    name is left out, as for the second of two parts of one name. A drawing of such a part belongs
    to a part, not to none. The part is the one of the source at the same place."""
    names = {}
    placed = {}
    parts = Filed(source or (), lambda p: p['at'])
    for e in elements:
        if e['type'] == 'pcb_component':
            placed.setdefault(e.get('source_component_id'), []).append(e)
    for e in elements:
        if e['type'] != 'source_component' or e.get('name'):
            continue
        own = placed.get(e['source_component_id'], [])
        if len(own) != 1 or not own[0].get('center'):
            continue
        at, side = xy(own[0]['center']), own[0].get('layer')
        here = [parts.items[i] for i in parts.at(at) if parts.items[i]['side'] == side]
        if len(here) == 1 and notes.left_out(here[0]['key'], '/designator'):
            names[e['source_component_id']] = here[0]['ref']
    return [{**e, 'name': names[e['source_component_id']]}
            if e['type'] == 'source_component' and e['source_component_id'] in names else e
            for e in elements]


def compare(source, elements, notes, misnamed=()):
    """The cells of one board: its source, the elements of its file, and the notes."""
    references = compare_references(elements)
    if references.wrong:
        elements = mended(elements)
    written = written_board(elements)
    lands = pair_lands(source['lands'], written['lands'])
    document = source.get('document')
    if document:
        add_strokes(source, document)
    notes.budget({item['key']: item['group']
                  for name in ('silk', 'silk_texts', 'drawings', 'drawing_texts', 'paste')
                  for item in source[name] if 'group' in item})
    named = with_dropped_names(source.get('parts'), elements, notes)
    cells = {
        'nets': compare_nets(*lands, notes),
        'drills': compare_drills(source['holes'], written['holes'], notes),
        'pads': compare_pads(*lands, notes, source['areas']),
        'areas': compare_areas(source['areas'], written['areas'], source['texts'],
                               written['texts'], notes),
        'outline': compare_outline(source, written, notes),
        'tracks': compare_tracks(source.get('tracks', []), elements, notes),
        'silkscreen': compare_silk(source['silk'], source['silk_texts'], named, notes),
        'drawings': compare_drawings(source['drawings'], source['drawing_texts'], named,
                                     notes, document, source.get('raw')),
        'paste': compare_paste(source['paste'], elements, notes),
        'parts': compare_parts(source.get('parts'), written['parts'], notes),
    }
    if document:
        compare_settings(cells['outline'], document, elements, notes)
    cells['nets'].wrong += misnamed
    for name, column in (('mask', compare_mask), ('connections', compare_connections)):
        cells[name] = column(document, elements, notes) if document else Cell()
    cells['keepouts'] = compare_keepouts(document, elements, notes, source.get('raw'))
    cells['shorts'] = (compare_shorts(source.get('raw'), document, elements,
                                      source.get('renamed', {})) if document else Cell())
    cells['models'] = (compare_models(document, elements, notes, source.get('raw'),
                                      source.get('folder')) if document else Cell())
    cells['references'] = references
    return {name: cell.result() for name, cell in cells.items()}


def mark_zones(areas, document):
    """Gives each copper area of the source the paths of the zones of the document whose saved fill
    has it, by its corners: the notes of a zone's copper stand at the zone."""
    def corner(point):
        return round(point[0], 4), round(point[1], 4)
    fills = {}
    for board_id, board in document.get('boards', {}).items():
        for zone_id, zone in board.get('zones', {}).items():
            for regions in ((zone.get('fill') or {}).get('regions') or {}).values():
                for region in regions:
                    curves = [use['curve'] for use in region['outer']]
                    if all(curve['type'] == 'line' for curve in curves):
                        corners = frozenset(corner(xy(c['start'])) for c in curves)
                        fills.setdefault(corners, set()).add(
                            f'/boards/{board_id}/zones/{zone_id}')
    for area in areas:
        area['zones'] = sorted(fills.get(frozenset(map(corner, area['contours'][0])), ()))


def adapted_notes(notes):
    """The notes of NAME.notes.json, from reading and adapting the source and from writing."""
    return Notes([(note['code'], path, note.get('error_bound'))
                  for stage in ('document', 'circuit_json')
                  for note in notes[stage] for path in note['paths']], True,
                 counted(notes['circuit_json'], 'paths'))


def counted(notes, paths):
    """The count and paths of each note of a loss that lists fewer paths than it counts."""
    return [(note['count'], note[paths]) for note in notes
            if note['code'] == 'target.feature_dropped'
            and note.get('count', 1) > len(note[paths])]


def check_board(path):
    """The row of one Circuit JSON file. The files beside it hold its source and its notes."""
    name = path.name.removesuffix('.circuit.json')
    row = {'board': f'{path.parent.name}/{name}', 'cells': {}}

    def beside(ending):
        return path.with_name(f'{name}.{ending}.json')
    try:
        misnamed = []
        if beside('source').exists():
            raw = load(beside('source'))
            source = {**source_board(raw), 'raw': raw}
            stated = load(beside('notes'))
            if beside('neutral').exists():
                source['document'] = load(beside('neutral'))
                changes, misnamed = rename_nets(*the_board(source['document']),
                                                stated['circuit_json'])
                stated = {stage: at_parts(own, the_board(source['document'])[1])
                          for stage, own in stated.items()}
                renamed_source(source, changes)
                source['renamed'] = {new: old for old, new in changes}
                mark_zones(source['areas'], source['document'])
            notes = adapted_notes(stated)
        else:
            document = load(beside('neutral'))
            report = load(beside('report'))['notes']
            changes, misnamed = rename_nets(*the_board(document), report)
            report = at_parts(report, the_board(document)[1])
            source = {**neutral_source(document), 'document': document,
                      'renamed': {new: old for old, new in changes}}
            notes = Notes([(note['code'], path, note.get('error_bound'))
                           for note in report for path in note['field_paths']], False,
                          counted(report, 'field_paths'))
        source['folder'] = path.parent
        row['cells'] = compare(source, load(path), notes, misnamed)
    except Exception as error:  # Report every other board before we fail.
        row['error'] = f'{type(error).__name__}: {error}'
    return row


def judge(rows, known):
    """Splits off the known differences. Returns the new ones and the known ones that are gone."""
    listed_ones = {(k['board'], k['column'], k['difference']) for k in known}
    found = {(row['board'], column, text) for row in rows
             for column, cell in row['cells'].items() for text in cell['wrong']}
    for row in rows:
        for column, cell in row['cells'].items():
            cell['known'] = [t for t in cell['wrong']
                             if (row['board'], column, t) in listed_ones]
    return sorted(found - listed_ones), sorted(listed_ones - found)


def markdown(rows, new, lost):
    checked = [row['cells'] for row in rows if row['cells']]
    lines = [f'# Our Circuit JSON against its source ({len(rows)} boards)', '',
             '| Result | ' + ' | '.join(COLUMNS) + ' |', '|---' * (len(COLUMNS) + 1) + '|']
    for word in WORDS:
        counts = [str(sum(cells[c]['result'] == word for cells in checked)) for c in COLUMNS]
        lines.append(f'| {word} | ' + ' | '.join(counts) + ' |')
    for title, entries in (('New differences', new), ('Known differences that are gone', lost)):
        if entries:
            lines += ['', f'## {title}', '', '| Board | Column | Difference |', '|---|---|---|']
            lines += ['| ' + ' | '.join(map(cell_text, entry)) + ' |' for entry in entries]
    lines += ['', '| Board | ' + ' | '.join(COLUMNS) + ' |', '|---' * (len(COLUMNS) + 1) + '|']
    for row in rows:
        if not row['cells']:
            texts = [f'the check broke: {row["error"]}'] + [''] * (len(COLUMNS) - 1)
        else:
            texts = [shown(row['cells'][c]) for c in COLUMNS]
        lines.append('| ' + ' | '.join(map(cell_text, [row['board'], *texts])) + ' |')
    return '\n'.join(lines) + '\n'


def shown(cell):
    """The result with its first three differences; the JSON file has all of them."""
    word, items = cell['result'], cell['wrong'] or cell['noted']
    if word == 'wrong' and len(cell['known']) == len(items):
        word = 'wrong, all known'
    more = f'; and {len(items) - 3} more' if len(items) > 3 else ''
    return f'{word}: {"; ".join(items[:3])}{more}' if items else word


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('out', type=Path)
    parser.add_argument('boards', type=Path, nargs='+')
    parser.add_argument('--known', type=Path, default=KNOWN)
    parser.add_argument('--jobs', type=int, default=os.cpu_count() or 1)
    args = parser.parse_args()
    files = [path for folder in args.boards for path in sorted(folder.glob('*.circuit.json'))]
    if not files or any(not list(folder.glob('*.circuit.json')) for folder in args.boards):
        print('a folder without a Circuit JSON file', file=sys.stderr)
        return 2
    if args.jobs > 1:
        with ProcessPoolExecutor(args.jobs) as pool:
            rows = list(pool.map(check_board, files))
    else:
        rows = [check_board(path) for path in files]
    new, lost = judge(rows, load(args.known))
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / 'circuit-json-acceptance.json').write_text(
        json.dumps({'boards': rows, 'new': new, 'gone': lost}, indent=2, ensure_ascii=False)
        + '\n', encoding='utf-8')
    text = markdown(rows, new, lost)
    (args.out / 'circuit-json-acceptance.md').write_text(text, encoding='utf-8')
    print(text)
    for row in rows:
        if 'error' in row:
            print(f'{row["board"]}: the check broke: {row["error"]}', file=sys.stderr)
    for board, column, difference in new:
        print(f'{board}: {column}: {difference}', file=sys.stderr)
    for board, column, difference in lost:
        print(f'{board}: {column}: no longer there, so take it off the list: {difference}',
              file=sys.stderr)
    if any('error' in row for row in rows):
        return 2
    return int(bool(new or lost))


if __name__ == '__main__':
    sys.exit(main())
