#!/usr/bin/env python3
"""Check our written KiCad boards with KiCad itself. Uses only the standard library.

  kicad_acceptance.py CONVERTED_DIR OUT_DIR [--kicad-cli kicad-cli] [--kicad-python python3]
                      [--jobs N]

CONVERTED_DIR holds NAME.kicad_pcb, NAME.neutral.json, NAME.notes.json, and NAME.source.json
for each board, with the project file and 3D models beside them, as the example
`board_to_targets` of crates/dutchman-electronics writes them through the `convert` command. We
run kicad-cli on every board, ask KiCad's Python module what it joins and where it draws each
text, and compare what both say with the neutral document. The texts are compared with the
source board too, and the parts' 3D models with those of the source. OUT_DIR gets kicad-acceptance.json and kicad-acceptance.md.
docs/neutral-format/kicad-acceptance.md explains each cell.

Exit code: 0 when KiCad loaded every board (wrong cells are results, not failures), 1 when it
could not load one, 2 when the check itself broke.
"""
import argparse
import collections
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import threading
from types import SimpleNamespace

from kicad_refill import OWN_NET_REFILL_NOTE, addition_only, own_net_additions

COLUMNS = ('loads', 'nets', 'stackup', 'outline', 'drills', 'tracks', 'vias', 'pads', 'mask',
           'paste', 'zones', 'refill', 'texts', 'drawings', 'parts', 'connections', 'shorts',
           'settings', 'notes')
# Drill files and the job file, millimeters.
TOLERANCE = 0.001
# Filled copper, square millimeters, and how far KiCad moves an edge when it saves a board:
# one step of its grid, in millimeters.
AREA_TOLERANCE = 0.001
GRID = 0.000001
# The share of a saved fill that filling again in KiCad may add or take away.
REFILL_SHARE = 0.001
# The minimum width of zones, and the largest distance of a chord from its arc, in millimeters,
# with which we fill again to see why a saved fill lost copper. See `compare_refill`.
PROBE = 0.001
# Where we ask whether a refill lost only narrow copper, we lay both fills on a grid of points
# this far apart, and forgive an edge that lies up to `REFILL_EDGE` from the other fill's edge:
# KiCad draws round clearances as chords. In millimeters. See `beyond_narrow`.
REFILL_GRID = 0.005
REFILL_EDGE = 0.01
# The most grid points along one side, so that the check ends.
MOST_GRID_POINTS = 100_000
# The most edges of one layer and net whose union we work out, so that the check ends.
MOST_FILL_EDGES = 200_000
# One step of the netlist's coordinates, 0.0001 inch, in millimeters.
NETLIST_STEP = 0.00254
NO_NET = 'N/C'
COMMAND_TIMEOUT = 300
# Rounding of decimal numbers in binary must not fail a comparison at exactly the tolerance.
ROUNDING = 1e-9
# Asks KiCad's own Python module for the connections each net still needs. KiCad's report stops at
# 499 of them, so we count the groups of joined items.
COUNT = '''
import collections, json, sys
import pcbnew
board = pcbnew.LoadBoard(sys.argv[1])
board.BuildConnectivity()
data = board.GetConnectivity()
data.RecalculateRatsnest()
items = [pad for part in board.GetFootprints() for pad in part.Pads()]
items += list(board.GetTracks()) + list(board.Zones())
items += [drawing for drawing in board.GetDrawings()
          if drawing.IsOnCopperLayer() and hasattr(drawing, 'GetNetname')]
seen, groups = set(), collections.Counter()
for item in items:
    net = item.GetNetname()
    if net and item.m_Uuid.AsString() not in seen:
        joined = [item, *data.GetConnectedItems(item)]
        seen.update(other.m_Uuid.AsString() for other in joined)
        # KiCad asks for no connection to zone copper that touches nothing but zones.
        if not all(isinstance(other, pcbnew.ZONE) for other in joined):
            groups[net] += 1
print('OPEN', json.dumps({'total': data.GetUnconnectedCount(False),
                          'nets': {net: count - 1 for net, count in groups.items()}}))
'''
# Asks KiCad's own Python module where it draws the letters of each text: the box of their ink in
# the text's own frame, unturned and unmirrored, from the text's position, in mm with Y up.
INK = '''
import json, sys
import pcbnew
board = pcbnew.LoadBoard(sys.argv[1])
items = list(board.GetDrawings())
for part in board.GetFootprints():
    items += list(part.GraphicalItems()) + list(part.GetFields())
found = []
for item in items:
    if item.GetClass() not in ('PCB_TEXT', 'PCB_FIELD') or not item.GetText().strip():
        continue
    spot = item.GetPosition()
    item.SetTextAngle(pcbnew.EDA_ANGLE(0, pcbnew.DEGREES_T))
    item.SetMirrored(False)
    box = item.GetEffectiveTextShape().BBox()
    found.append({'text': item.GetText(), 'at': [spot.x / 1e6, -spot.y / 1e6],
                  'left': (box.GetLeft() - spot.x) / 1e6,
                  'right': (box.GetRight() - spot.x) / 1e6,
                  'top': (spot.y - box.GetTop()) / 1e6,
                  'bottom': (spot.y - box.GetBottom()) / 1e6})
print('INK', json.dumps(found))
'''
# How far KiCad's stroke letters may lie from the source's start: the residual of the measured
# rules by which the command places them (docs/kicad-text-metrics.md), 0.0019 mm.
STROKE_PLACE_TOLERANCE = 0.002
# The same for the outlines of a TrueType font: the command moves a centered text of several lines
# by the middle of what its lines need, so the ink of the block can lie 0.0012 mm off on our
# boards.
TRUETYPE_PLACE_TOLERANCE = 0.003
# The letters that stand on the baseline and reach the height of a capital. KiCad 10.0.9 draws a 4
# higher than the others, by 1/21 of the text height.
CAPITALS = frozenset('ABCDEFGHIKLMNOPRSTUVWXYZ012356789 ')
# A length this close to the edge of a hole or ring counts as on it, as KiCad 10.0.9 has it.
HOLE_TOUCH = 0.0005
# The mask and paste layers we have KiCad plot, by its names.
OPENING_LAYERS = ('F.Mask', 'B.Mask', 'F.Paste', 'B.Paste')
# KiCad plots some openings as polygons whose corners follow an arc; an edge is this far off at most.
CHORD = 0.005
# A flash or region this small opens nothing: one step of KiCad's grid is 0.000001 mm.
NOTHING = 0.00001
# The farthest a chord may lie from its arc where we ask what touches what, millimeters.
CHORD_ERROR = 0.0002
# The em of a TrueType font in multiples of the size KiCad gives a text in it, as
# docs/neutral-format/kicad-writer.md states it. The document's size of such a text is the em.
KICAD_EM_PER_SIZE = 1.4 * 358.0 / 358.25


class ParseError(ValueError):
    """KiCad printed something this script does not know. We stop instead of guessing."""


class KiCadError(RuntimeError):
    """kicad-cli refused a board."""


# --- What KiCad prints ----------------------------------------------------------------------

def net_key(name):
    """A net name as the netlist can carry it: upper case, and `?` for what it cannot print."""
    return ''.join(c if '!' <= c <= '~' else '?' for c in name.upper())


# The columns we read. Each was checked against exports of our own boards (see the doc).
RECORD = re.compile(
    r'(?P<code>[03][0-9]7)(?P<net>.{14}) {3}(?P<ref>.{6})(?P<dash>[- ])(?P<pin>.{4})'
    r'.{7}(?P<access>.{3})X(?P<x>[+-][0-9]{6})Y(?P<y>[+-][0-9]{6})')
ALIAS = re.compile(r'P  NNAME(\S+)\s+(.*\S)\s*')


def parse_ipcd356(text):
    """The pads and vias of a netlist: net (None for no net), ref, pin (None when the record
    cannot say), x, and y (mm, Y up)."""
    points, aliases = [], {}
    units = ended = False
    for number, line in enumerate(text.splitlines(), 1):
        if line.startswith('P'):
            alias = ALIAS.fullmatch(line)
            if alias:
                aliases[alias[1]] = alias[2]
            elif line.startswith('P  UNITS'):
                if line.split() != ['P', 'UNITS', 'CUST', '0']:
                    raise ParseError(f'netlist line {number}: unknown units: {line.strip()}')
                units = True
            continue
        if line.startswith('999'):
            ended = True
            break
        record = RECORD.match(line)
        if not record or not units:
            raise ParseError(f'netlist line {number}: unknown record: {line.rstrip()}')
        if record['code'].startswith('0'):
            # A blind or buried via has a second record for its copper, after its hole.
            if not points or record['net'].rstrip() != points[-1]['net']:
                raise ParseError(f'netlist line {number}: continues no record')
            continue
        points.append({
            'net': record['net'].rstrip(),
            'ref': record['ref'].rstrip(),
            # KiCad prints no pin for an unplated hole (367), even when its pad has a number.
            'pin': None if record['code'] == '367' else record['pin'].rstrip(),
            'x': int(record['x']) * NETLIST_STEP,
            'y': int(record['y']) * NETLIST_STEP,
        })
        # A surface pad on both sides is one record. It stands for the pad of each face.
        if record['code'] == '327' and record['access'] == 'A00':
            points.append(dict(points[-1]))
    if not ended:
        raise ParseError('the netlist has no end record')
    for point in points:
        name = point['net']
        point['net'] = None if name == NO_NET else net_key(aliases.get(name, name))
    return points


# KiCad's netlist export keeps only this many characters of a longer net name, its last ones.
NETLIST_NAME = 58


def net_words(node):
    """The name of every `net` entry of a board file that KiCad saved."""
    if not isinstance(node, list):
        return
    if len(node) > 1 and node[0] == 'net':
        yield node[-1]
    for child in node:
        yield from net_words(child)


def whole_names(points, board):
    """Gives each name that the netlist cut back from the board, when one net alone ends so."""
    names = {net_key(name) for name in net_words(board)}
    for point in points:
        net = point['net']
        if net and len(net) == NETLIST_NAME and net not in names:
            ends = [name for name in names if name.endswith(net)]
            if len(ends) == 1:
                point['net'] = ends[0]
    return points


COORDINATES = r'(?:X([+-]?[0-9]*\.?[0-9]+))?(?:Y([+-]?[0-9]*\.?[0-9]+))?'
HIT = re.compile(COORDINATES + '(?:G85' + COORDINATES + ')?')
TOOL = re.compile(r'T([0-9]+)C([0-9]*\.?[0-9]+)')
PLATING = {'Plated': True, 'NonPlated': False, 'MixedPlating': None}


def parse_excellon(text):
    """The holes of a metric drill file with decimal points: plated, diameter, start, end, and
    the numbers of the first and last copper layer (None when the file does not say)."""
    holes, tools = [], {}
    layers = None
    file_plated = tool_plated = tool = None
    metric = body = ended = False
    x = y = None
    for number, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()

        def bad(what):
            return ParseError(f'drill file line {number}: {what}: {line}')

        if line.startswith(';'):
            attribute = re.fullmatch(r';\s*#@!\s*(TF\.FileFunction|TA\.AperFunction),(.*)', line)
            if attribute:
                word, *rest = attribute[2].split(',')
                if word not in PLATING:
                    raise bad('unknown plating')
                if attribute[1].startswith('TF'):
                    file_plated = PLATING[word]
                    if len(rest) < 2 or not (rest[0].isdecimal() and rest[1].isdecimal()):
                        raise bad('unknown layers')
                    layers = int(rest[0]), int(rest[1])
                else:
                    tool_plated = PLATING[word]
        elif line == 'METRIC':
            metric = True
        elif line == '%':
            body = True
        elif line == 'M30':
            ended = True
            break
        elif line in ('', 'M48', 'FMAT,2', 'G90', 'G05'):
            pass
        elif not body and TOOL.fullmatch(line):
            name, diameter = TOOL.fullmatch(line).groups()
            plated = file_plated if tool_plated is None else tool_plated
            tools[int(name)] = (plated, float(diameter))
            tool_plated = None
        elif body and re.fullmatch(r'T[0-9]+', line):
            if int(line[1:]) not in tools and int(line[1:]) != 0:
                raise bad('undefined tool')
            tool = tools.get(int(line[1:]))
        elif body and line[0] in 'XY' and HIT.fullmatch(line):
            if tool is None or not metric:
                raise bad('a hole without a tool or units')
            if tool[0] is None:
                raise bad('a hole of unknown plating')
            hit = HIT.fullmatch(line).groups()
            ends = []
            for i in (0, 2):
                x = x if hit[i] is None else float(hit[i])
                y = y if hit[i + 1] is None else float(hit[i + 1])
                ends.append((x, y))
            if None in ends[0]:
                raise bad('a hole without a position')
            holes.append({'plated': tool[0], 'diameter': tool[1],
                          'start': ends[0], 'end': ends[1], 'layers': layers})
        else:
            raise bad('unknown command')
    if not ended:
        raise ParseError('the drill file has no end')
    return holes


def parse_job(text):
    """The layer count, board thickness, and physical layers of a Gerber job file."""
    job = json.loads(text)
    try:
        general = job['GeneralSpecs']
        layers = [{'type': entry['Type'], 'name': entry.get('Name', ''),
                   'thickness': entry.get('Thickness')} for entry in job['MaterialStackup']]
        return {'copper_layers': general['LayerNumber'],
                'thickness': general.get('BoardThickness'),
                # Legend and paste are printed, not part of the thickness.
                'layers': [entry for entry in layers
                           if entry['type'] in ('Copper', 'Dielectric', 'SolderMask')]}
    except (KeyError, TypeError) as error:
        raise ParseError(f'the job file misses {error}') from error


TOKEN = re.compile(r'\s*(?:([()])|"((?:[^"\\]|\\.)*)"|([^\s()"]+))', re.S)


ESCAPES = {'n': '\n', 'r': '\r', 't': '\t'}


def parse_board(text):
    """A KiCad board as nested lists of strings."""
    stack, pos, text = [[]], 0, text.rstrip()
    while pos < len(text):
        token = TOKEN.match(text, pos)
        if not token:
            raise ParseError(f'board text at character {pos}: unknown token')
        pos = token.end()
        if token[1] == '(':
            stack.append([])
        elif token[1] == ')':
            if len(stack) < 2:
                raise ParseError(f'board text at character {pos}: unopened parenthesis')
            done = stack.pop()
            stack[-1].append(done)
        else:
            stack[-1].append(token[3] if token[2] is None
                             else re.sub(r'\\(.)', lambda e: ESCAPES.get(e[1], e[1]), token[2],
                                         flags=re.S))
    if len(stack) != 1 or len(stack[0]) != 1 or stack[0][0][:1] != ['kicad_pcb']:
        raise ParseError('not one KiCad board')
    return stack[0][0]


def children(node, name):
    return [c for c in node if isinstance(c, list) and c[:1] == [name]]


def zone_layers(board):
    """The net name (empty for none) and layer of each layer of each copper zone. A zone on several
    layers counts once on each. Rule areas hold no copper."""
    found = []
    for zone in children(board, 'zone'):
        if children(zone, 'keepout'):
            continue
        net = children(zone, 'net')
        layers = [word for node in children(zone, 'layer') + children(zone, 'layers')
                  for word in node[1:]]
        found += [(net[0][-1] if net else '', layer) for layer in layers or [None]]
    return found


# --- Filled copper ------------------------------------------------------------------------------

def chord_count(radius, sweep):
    """How many chords keep an arc within `CHORD_ERROR` of its curve, at least 16."""
    if radius <= CHORD_ERROR:
        return 16
    # The angle of a chord that lies `CHORD_ERROR` from its arc, for a small one.
    step = math.sqrt(8 * CHORD_ERROR / radius)
    return max(16, min(4096, math.ceil(abs(sweep) / step)))


class Outline:
    """Closed contours of lines and arcs: their signed area, length, corners, and bounds."""

    def __init__(self):
        self.area = self.length = 0.0
        self.corners = []
        self.edge = []
        # Straight pieces between points of the outline, close enough to say what is inside.
        self.chords = []
        # The center and radius when the outline is one circle of a board file.
        self.circle = None

    def line(self, a, b):
        self.area += (a[0] * b[1] - b[0] * a[1]) / 2
        self.length += math.dist(a, b)
        self.corners += [a, b]
        self.chords.append((a, b))

    def arc(self, center, radius, start, sweep):
        """An arc by its start and sweep in radians; a positive sweep is counterclockwise."""
        def at(angle):
            return (center[0] + radius * math.cos(angle), center[1] + radius * math.sin(angle))
        a, b = at(start), at(start + sweep)
        self.line(a, b)
        count = chord_count(radius, sweep)
        points = [at(start + sweep * i / count) for i in range(count + 1)]
        self.chords[-1:] = zip(points, points[1:])
        self.area += radius * radius * (sweep - math.sin(sweep)) / 2
        self.length += radius * abs(sweep) - math.dist(a, b)
        # The outermost points of the circle that the arc reaches.
        for quarter in range(4):
            angle = quarter * math.pi / 2
            if ((angle - start) * math.copysign(1, sweep)) % (2 * math.pi) <= abs(sweep):
                self.edge.append(at(angle))

    def disc(self, center, radius):
        """A whole circle. It has no corner, wherever its curve starts."""
        x, y = center
        self.circle = center, radius
        self.area += math.pi * radius * radius
        self.length += 2 * math.pi * radius
        self.edge += [(x + radius, y), (x, y + radius), (x - radius, y), (x, y - radius)]
        count = chord_count(radius, 2 * math.pi)
        points = [turned(radius, 0.0, 360 / count * i) for i in range(count + 1)]
        points = [(x + dx, y + dy) for dx, dy in points]
        self.chords += zip(points, points[1:])

    def bounds(self):
        points = self.corners + self.edge
        xs, ys = [p[0] for p in points], [p[1] for p in points]
        return min(xs), min(ys), max(xs), max(ys)


def neutral_outline(region):
    """The outline of a neutral region, or None when a curve is neither a line nor an arc."""
    outline = Outline()
    for used in (used for path in [region['outer'], *region.get('holes', [])] for used in path):
        curve = used['curve']
        a, b = used.get('interval') or (0.0, 1.0)
        if used.get('reversed'):
            a, b = b, a
        if curve['type'] == 'line':
            (x, y), (u, v) = ((curve[end]['x'], curve[end]['y']) for end in ('start', 'end'))
            outline.line(*((x + (u - x) * t, y + (v - y) * t) for t in (a, b)))
        elif curve['type'] in ('arc', 'circle'):
            start = math.radians(curve.get('start_angle', 0.0))
            sweep = math.radians(curve.get('sweep', 360.0))
            outline.arc((curve['center']['x'], curve['center']['y']), curve['radius'],
                        start + sweep * a, sweep * (b - a))
        else:
            return None
    return outline


def xy(node):
    """A point of a board file, with Y up."""
    return float(node[1]), -float(node[2])


def arc_through(outline, a, middle, b):
    """Adds the arc of a board file that runs from a through its middle to b."""
    (ax, ay), (mx, my), (bx, by) = a, middle, b
    # Measured from the start, so that small arcs far from the origin stay exact.
    ux, uy, vx, vy = mx - ax, my - ay, bx - ax, by - ay
    twice = 2 * (ux * vy - uy * vx)
    if twice == 0:
        outline.line(a, b)
        return
    u, v = ux * ux + uy * uy, vx * vx + vy * vy
    center = ax + (vy * u - uy * v) / twice, ay + (ux * v - vx * u) / twice
    start, half, end = (math.atan2(p[1] - center[1], p[0] - center[0]) for p in (a, middle, b))
    sweep = (end - start) % (2 * math.pi)
    if (half - start) % (2 * math.pi) > sweep:
        sweep -= 2 * math.pi
    outline.arc(center, math.dist(a, center), start, sweep)


def file_outline(shape, place=lambda x, y: (x, y)):
    """The outline of a filled polygon or circle of a board file."""
    if shape[0] == 'fp_circle':
        outline = Outline()
        center, edge = (xy(children(shape, name)[0]) for name in ('center', 'end'))
        outline.disc(place(*center), math.dist(center, edge))
        return outline
    if shape[0] == 'gr_circle':
        outline = Outline()
        center, edge = (xy(children(shape, name)[0]) for name in ('center', 'end'))
        outline.arc(place(*center), math.dist(center, edge), 0.0, 2 * math.pi)
        outline.circle = place(*center), math.dist(center, edge)
        return outline
    pieces = []
    for entry in children(shape, 'pts')[0][1:]:
        if entry[0] == 'xy':
            pieces.append((xy(entry),))
        elif entry[0] == 'arc':
            pieces.append(tuple(xy(children(entry, name)[0]) for name in ('start', 'mid', 'end')))
        else:
            raise ParseError(f'unknown entry in a point list: {entry[0]}')
    return closed(pieces, place)


def closed(pieces, place=lambda x, y: (x, y)):
    """The outline of corners (one point) and arcs (start, middle, and end), in order. `place`
    puts each point on the board."""
    outline = Outline()
    pieces = [tuple(place(*point) for point in piece) for piece in pieces]
    for piece, after in zip(pieces, pieces[1:] + pieces[:1]):
        if len(piece) == 3:
            arc_through(outline, *piece)
        if piece[-1] != after[0]:
            outline.line(piece[-1], after[0])
    return outline


def footprint_shapes(board, *kinds):
    """The drawings of these kinds in footprints, each as the board's drawing of that kind, with
    the designator of its part and what puts its points on the board."""
    for part in children(board, 'footprint'):
        reference, _, on_board = part_frame(part)
        for kind in kinds:
            for shape in children(part, f'fp_{kind}'):
                yield ['gr_' + kind, *shape[1:]], reference, on_board


def filled_copper(board):
    """The filled polygons and circles on copper, of the board and of its footprints: layer, net
    name (empty for none), part, and outline."""
    found = []
    shapes = [(shape, '', lambda x, y: (x, y))
              for shape in children(board, 'gr_poly') + children(board, 'gr_circle')]
    for shape, reference, place in [*shapes, *footprint_shapes(board, 'poly', 'circle')]:
        layer, fill = children(shape, 'layer')[0][1], children(shape, 'fill')
        if layer.endswith('.Cu') and fill and fill[0][1] in ('yes', 'solid'):
            net = children(shape, 'net')
            stroke = children(shape, 'stroke')
            found.append({'layer': layer, 'net': net[0][-1] if net else '', 'part': reference,
                          'width': float(value(stroke[0], 'width', 0)) if stroke else 0.0,
                          'locked': is_yes(shape, 'locked'),
                          'style': value(stroke[0], 'type', 'default') if stroke else 'default',
                          'outline': file_outline(shape, place)})
    return found


def zone_fills(board):
    """The saved fill of each copper zone as written: layer, net name (empty for none), and
    outline."""
    found = []
    for zone in children(board, 'zone'):
        if children(zone, 'keepout'):
            continue
        net = children(zone, 'net')
        for shape in children(zone, 'filled_polygon'):
            layer = children(shape, 'layer') or children(zone, 'layer')
            found.append({'layer': layer[0][1], 'net': net[0][-1] if net else '',
                          'width': float(value(zone, 'min_thickness', 0)),
                          'outline': file_outline(shape)})
    return found


def zone_key(zone):
    """What tells a zone apart after KiCad saved the board: net, layers, priority, and outline."""
    net = children(zone, 'net')
    points = sorted((round(x, 4), round(y, 4))
                    for polygon in children(zone, 'polygon')
                    for pts in children(polygon, 'pts')
                    for x, y in (xy(point) for point in pts[1:] if point[0] == 'xy'))
    layers = tuple(layer[1:] for name in ('layer', 'layers') for layer in children(zone, name))
    return (net[0][-1] if net else '', str(layers), float(value(zone, 'priority', 0)),
            tuple(points))


def never_filled(board):
    """The `zone_key` of each copper zone that the file holds without a fill, and does not call
    filled. KiCad fills such a zone for the first time when it fills the board again."""
    return {zone_key(zone) for zone in children(board, 'zone')
            if not children(zone, 'keepout') and not children(zone, 'filled_polygon')
            and not any('yes' in fill[1:] for fill in children(zone, 'fill'))}


def without_zones(board, keys):
    """The board without the zones of these keys."""
    return [item for item in board
            if not (isinstance(item, list) and item[:1] == ['zone'] and zone_key(item) in keys)]


def unfilled_nets(board):
    """The names of the nets of the zones that the document holds without a fill."""
    return {board['nets'][zone['net']['id']]['net_name']
            for zone in board.get('zones', {}).values()
            if 'fill' not in zone and (zone.get('net') or {}).get('state') == 'net'}


# --- Tracks, vias, and pads in a board file -----------------------------------------------------

def value(node, name, default=None):
    """The first entry of a token that stands once in `node`."""
    found = children(node, name)
    return found[0][1] if found and len(found[0]) > 1 else default


def copper_layers(board):
    """The copper layers of a board file, from the top down."""
    return [entry[1] for entry in children(board, 'layers')[0][1:] if entry[1].endswith('.Cu')]


def has_stack(board):
    """Whether a board file states the sheets of its stack."""
    return any(children(setup, 'stackup') for setup in children(board, 'setup'))


def file_tracks(board):
    """Every track and arc, and every line and arc on copper in a footprint: layer, net name
    (empty for none), part (empty for a track), whether it is inside a footprint (one without a
    designator too), width, ends, and middle."""
    found = []
    tracks = [(track, None, lambda x, y: (x, y))
              for track in children(board, 'segment') + children(board, 'arc')]
    for shape, reference, place in footprint_shapes(board, 'line', 'arc'):
        if value(shape, 'layer', '').endswith('.Cu'):
            tracks.append((shape, reference, place))
    for track, reference, place in tracks:
        arc = track[0] in ('arc', 'gr_arc')
        start, end = (place(*xy(children(track, name)[0])) for name in ('start', 'end'))
        half = (place(*xy(children(track, 'mid')[0])) if arc
                else tuple((a + b) / 2 for a, b in zip(start, end)))
        width = (value(children(track, 'stroke')[0], 'width') if track[0].startswith('gr_')
                 else value(track, 'width'))
        found.append({'type': 'arc' if arc else 'track', 'part': reference or '',
                      'inside': reference is not None,
                      'layer': value(track, 'layer'), 'net': value(track, 'net', ''),
                      'width': float(width), 'ends': (start, end), 'middle': half,
                      'locked': is_yes(track, 'locked')})
    return found


def tracks_alone(lines, strokes, routes=()):
    """The tracks of a board file, and those lines of its footprints that are no drawing of the
    document. `lines` holds what the file has, `strokes` the drawings of the document on copper,
    and `routes` its tracks. A line in a footprint can be either, and each belongs to the one that
    it is most like, a drawing first: the zones column compares the lines of drawings, and the
    tracks column all the others. So each line is compared once, an extra one too."""
    def order(line):
        return line['layer'], line['part'], line['width'], line['ends'], line['locked']

    def likeness(item, line):
        ends = any(all(near(a, b) for p, q in zip(item['ends'], way) for a, b in zip(p, q))
                   for way in (line['ends'], line['ends'][::-1]))
        return (16 * (item['layer'] == line['layer']) + 8 * ends + 4 * same_part(item, line)
                + 2 * near(item['width'], line['width']))

    # In one order, so that both columns divide the same lines in the same way.
    inside = sorted((line for line in lines if line['inside']), key=order)
    strokes = [stroke for stroke in strokes if stroke['ends']]
    wanted = strokes + [route for route in routes if route['ends']]
    pairs, _, _ = pair(wanted, inside, lambda item: item['middle'], TOLERANCE, likeness)
    drawings = {id(stroke) for stroke in strokes}
    drawn = {id(line) for item, line in pairs if id(item) in drawings}
    return [line for line in lines if id(line) not in drawn]


def rings(node, layers):
    """The layers of a hole that have a ring. KiCad can leave out those that nothing joins."""
    if value(node, 'remove_unused_layers', 'no') != 'yes':
        return set(layers)
    named = children(node, 'zone_layer_connections')
    kept = set(named[0][1:]) if named else set()
    if value(node, 'keep_end_layers', 'no') == 'yes':
        kept |= {layers[0], layers[-1]}
    return kept


def joining_copper(board):
    """The copper that can join a hole, by layer and net name: tracks, zone fills, and filled
    shapes, each as (kind, outline, half width)."""
    found = {}
    def add(layer, net, kind, outline, half):
        if net and outline.chords:
            found.setdefault((layer, net), []).append((kind, outline, half))
    for track in children(board, 'segment') + children(board, 'arc'):
        line = Outline()
        start, end = xy(children(track, 'start')[0]), xy(children(track, 'end')[0])
        if track[0] == 'arc':
            arc_through(line, start, xy(children(track, 'mid')[0]), end)
        else:
            line.line(start, end)
        add(value(track, 'layer'), value(track, 'net', ''), 'track', line,
            float(value(track, 'width')) / 2)
    for zone in children(board, 'zone'):
        for fill in children(zone, 'filled_polygon'):
            points = [xy(point) for point in children(fill, 'pts')[0][1:] if point[0] == 'xy']
            outline = Outline()
            for a, b in zip(points, points[1:] + points[:1]):
                outline.line(a, b)
            add(value(fill, 'layer'), value(zone, 'net', ''), 'zone', outline, 0.0)
    for shape in [shape for shape in filled_copper(board) if not shape['part']]:
        add(shape['layer'], shape['net'], 'shape', shape['outline'], 0.0)
    return found


def segment_distance(point, a, b):
    dx, dy = b[0] - a[0], b[1] - a[1]
    square = dx * dx + dy * dy
    t = ((point[0] - a[0]) * dx + (point[1] - a[1]) * dy) / square if square else 0.0
    t = max(0.0, min(1.0, t))
    return math.dist(point, (a[0] + t * dx, a[1] + t * dy))


def removed_ring(copper, at, hole, reach):
    """What KiCad does with a ring of radius `reach` around a hole of radius `hole` that it
    removes by connection. Returns whether the ring's copper is there all the same, and whether
    copper of the net touches only the ring, so that nothing joins it."""
    joined = covered = ring_only = False
    for kind, outline, half in copper:
        left, bottom, right, top = outline.bounds()
        margin = reach + half
        if not (left - margin <= at[0] <= right + margin
                and bottom - margin <= at[1] <= top + margin):
            continue
        edge = min(segment_distance(at, a, b) for a, b in outline.chords)
        within = kind != 'track' and inside(outline, at)
        gap = 0.0 if within else edge - half
        reaches = gap <= hole + HOLE_TOUCH
        joined |= reaches and kind != 'shape'
        covered |= edge >= reach - HOLE_TOUCH if within else half - edge >= reach - HOLE_TOUCH
        ring_only |= kind != 'zone' and not reaches and gap < reach - HOLE_TOUCH
    # KiCad keeps a ring that a track or zone joins, and copper on it is then joined too.
    return joined or covered, ring_only and not joined


def uncovered(chord, others):
    """The parts of an edge of filled copper that no edge of a neighbor runs along the other way.
    `others` are the edges that may, each in the direction that keeps its copper on the same side
    as that of `chord`."""
    (ax, ay), (bx, by) = chord
    length = math.dist(*chord)
    if not length:
        return []
    ux, uy = (bx - ax) / length, (by - ay) / length
    spans = []
    for (cx, cy), (dx, dy) in others:
        if (abs((cx - ax) * uy - (cy - ay) * ux) > HOLE_TOUCH
                or abs((dx - ax) * uy - (dy - ay) * ux) > HOLE_TOUCH):
            continue
        start, end = (cx - ax) * ux + (cy - ay) * uy, (dx - ax) * ux + (dy - ay) * uy
        if end < start:
            spans.append((end, start))
    left, at = [], 0.0
    for low, high in sorted(spans):
        if low > at + HOLE_TOUCH:
            left.append((at, min(low, length)))
        at = max(at, high)
        if at >= length:
            break
    if at < length - HOLE_TOUCH:
        left.append((at, length))
    return [((ax + low * ux, ay + low * uy), (ax + high * ux, ay + high * uy))
            for low, high in left if low < high]


def under_plane(copper, hole, outlines):
    """Whether a ring around a hole of radius `hole` lies wholly inside filled copper of its net,
    so that it adds no copper there. `outlines` are those of the ring."""
    def covers(ring):
        left, bottom, right, top = ring.bounds()
        at = (left + right) / 2, (bottom + top) / 2
        # The farthest point of the ring from its middle.
        reach = max(math.dist(at, a) for a, _ in ring.chords)
        probe = at[0] + (hole + reach) / 2, at[1]
        near_by = reach - HOLE_TOUCH

        def clear(a, b):
            # An edge of the copper may run through the drill, which takes that copper away.
            if (min(a[0], b[0]) - at[0] >= near_by or at[0] - max(a[0], b[0]) >= near_by
                    or min(a[1], b[1]) - at[1] >= near_by or at[1] - max(a[1], b[1]) >= near_by):
                return True
            return (segment_distance(at, a, b) >= near_by
                    or max(math.dist(at, a), math.dist(at, b)) <= hole + HOLE_TOUCH)

        for kind, outline, _ in copper:
            if kind == 'track' or not inside(outline, probe):
                continue
            crossing = [chord for chord in outline.chords if not clear(*chord)]
            if crossing:
                # The two sides of a bridge to a hole cover no edge of the copper.
                sides = set(outline.chords)
                crossing = [(a, b) for a, b in crossing if (b, a) not in sides]
            if not crossing:
                return True
        # A large area is written in pieces that share their edges, so a seam may run through the
        # ring. Together the pieces cover it when each edge near it has a neighbor along it.
        near_ring, found = [], False
        for kind, outline, _ in copper:
            if kind == 'track':
                continue
            low_x, low_y, high_x, high_y = outline.bounds()
            if not (low_x <= right and left <= high_x and low_y <= top and bottom <= high_y):
                continue
            found = found or inside(outline, probe)
            near_ring += [chord if outline.area >= 0 else chord[::-1]
                          for chord in outline.chords if not clear(*chord)]
        return found and all(clear(*part) for chord in near_ring
                             for part in uncovered(chord, near_ring))

    return bool(outlines) and all(covers(ring) for ring in outlines)


def file_vias(board):
    """Every via: place, type, first and last layer, its ring on each layer that has one, the
    layers where that ring lies inside plane copper of its net, and the layers where copper of its
    net touches only a ring that KiCad removes."""
    stack, found = copper_layers(board), []
    copper = joining_copper(board)
    for via in children(board, 'via'):
        words = [word for word in via[1:] if isinstance(word, str)]
        if words not in ([], ['blind'], ['buried'], ['micro']):
            raise ParseError(f'unknown via: {" ".join(words)}')
        first, last = children(via, 'layers')[0][1:]
        at = xy(children(via, 'at')[0])
        size, hole = float(value(via, 'size')), float(value(via, 'drill', 0))
        span = stack[stack.index(first):stack.index(last) + 1]
        own = {entry[1]: float(value(entry, 'size'))
               for padstack in children(via, 'padstack') for entry in children(padstack, 'layer')}
        drawn, unjoined = {}, set()
        kept = rings(via, span)
        for layer in span:
            width = own.get(layer, size)
            # Copper as large as the hole is drilled away.
            there = width > hole + HOLE_TOUCH if own else layer in kept
            if not own and not there:
                near_copper = copper.get((layer, value(via, 'net', '')), [])
                there, alone = removed_ring(near_copper, at, hole / 2, size / 2)
                if alone:
                    unjoined.add(layer)
            if there:
                drawn[layer] = width
        discs = {}
        for width in set(drawn.values()):
            discs[width] = Outline()
            discs[width].disc(at, width / 2)
        net = value(via, 'net', '')
        covered = {layer for layer, width in drawn.items()
                   if under_plane(copper.get((layer, net), []), hole / 2, [discs[width]])}
        found.append({'at': at, 'type': words[0] if words else 'through', 'layers': (first, last),
                      'net': net, 'locked': is_yes(via, 'locked'),
                      'copper': {layer: [discs[width]] for layer, width in drawn.items()},
                      'covered': covered, 'unjoined': unjoined})
    return found


def part_frame(part):
    """The designator of a footprint, its turn, and its points on the board."""
    frame = children(part, 'at')[0]
    origin, turn = xy(frame), float(frame[3]) if len(frame) > 3 else 0.0

    def on_board(x, y):
        x, y = turned(x, y, turn)
        return x + origin[0], y + origin[1]

    reference = next((p[2] for p in children(part, 'property') if p[1] == 'Reference'), '')
    return reference, turn, on_board


def is_yes(node, name):
    return any(c[1:] in ([], ['yes']) for c in children(node, name)) or name in node[1:]


def file_font(font):
    """What the font of a text in a board file says beside its height."""
    size, thickness = children(font, 'size')[0], value(font, 'thickness')
    return {'width': float(size[2] if len(size) > 2 else size[1]),
            'thickness': None if thickness is None else float(thickness),
            'bold': is_yes(font, 'bold'), 'italic': is_yes(font, 'italic'),
            'face': value(font, 'face')}


def file_texts(board, own=False):
    """Every text of the board and of its parts, a shown field too: string, layer, place, turn,
    height, and alignment. `own` says that footprints have texts of their own, which we do not
    compare."""
    texts = [(text, text[1], '', lambda x, y: (x, y)) for text in children(board, 'gr_text')]
    for part in children(board, 'footprint'):
        reference, _, on_board = part_frame(part)
        texts += [(text, text[2], reference, on_board)
                  for text in children(part, 'fp_text') + children(part, 'property')
                  # KiCad saves a place for every field.
                  if children(text, 'at') and not is_yes(text, 'hide')]
    found = []
    for text, content, part, place in texts:
        if not content:
            # KiCad gives a part each field that the file leaves out, without words.
            continue
        spot, effects = children(text, 'at')[0], children(text, 'effects')[0]
        # The angle in the file already holds that of the part.
        turn = float(spot[3]) if len(spot) > 3 else 0.0
        if text[0] != 'gr_text' and not is_yes(text, 'unlocked') and 90 < turn % 360 <= 270:
            # KiCad draws such a text upright.
            turn += 180
        found.append({'text': content, 'layer': value(text, 'layer'), 'at': place(*xy(spot)),
                      'turn': turn, 'part': part, 'uncompared': bool(part and own),
                      'locked': is_yes(text, 'locked'),
                      'height': float(value(children(effects, 'font')[0], 'size')),
                      **file_font(children(effects, 'font')[0]),
                      'justify': {word for j in children(effects, 'justify') for word in j[1:]},
                      'knockout': 'knockout' in children(text, 'layer')[0][2:]})
    return found


# KiCad's layers of notes that no side has. A layer of the document with one of these names is
# that layer in the file.
NOTE_LAYERS = ('Dwgs.User', 'Cmts.User', 'Eco1.User', 'Eco2.User', 'Margin',
               *(f'User.{number}' for number in range(1, 46)))
# The layers of the drawings column.
DRAWING_LAYERS = ('.SilkS', '.Mask', '.Fab', '.CrtYd', *NOTE_LAYERS)


def via_openings(board):
    """The filled circles of the board that are a via's own mask opening. KiCad has no margin on a
    via, so we tent the side and draw the opening: a circle without a stroke on the mask layer of
    that side, about the middle of the via."""
    tented = set()
    for via in children(board, 'via'):
        for side in children(via, 'tenting'):
            for word, layer in (('front', 'F.Mask'), ('back', 'B.Mask')):
                if value(side, word) == 'yes':
                    tented.add((layer, *xy(children(via, 'at')[0])))
    found = []
    for shape in children(board, 'gr_circle'):
        layer = value(shape, 'layer', '')
        if (value(shape, 'fill') in ('yes', 'solid')
                and float(value(children(shape, 'stroke')[0], 'width')) == 0
                and (layer, *xy(children(shape, 'center')[0])) in tented):
            found.append(shape)
    return found


def file_drawings(board, own=False, suffixes=('.SilkS', '.Mask'), said=()):
    """The strokes and the filled shapes that the board and its parts have on a layer of
    `suffixes`. A circle that is not filled is two half circles, as in `neutral_drawings`.
    `own` says that footprints have drawings of their own, which we do not compare. `said` has
    the filled areas of the document's drawings."""

    def drawing(circle):
        outline = file_outline(circle, lambda x, y: (x, y))
        return any(area['layer'] == value(circle, 'layer') and area['outline'] is not None
                   and outline_difference(area['outline'], outline) is None for area in said)

    # A via's own opening is no drawing: the mask check compares it at its via. A circle that the
    # document draws there is one.
    openings = [circle for circle in via_openings(board) if not drawing(circle)]
    shapes = [(shape, None, lambda x, y: (x, y)) for shape in board
              if isinstance(shape, list) and shape[0].startswith('gr_') and shape[0] != 'gr_text'
              and shape not in openings]
    for part in children(board, 'footprint'):
        reference, _, on_board = part_frame(part)
        shapes += [(['gr_' + shape[0][3:], *shape[1:]], reference, on_board) for shape in part
                   if isinstance(shape, list) and shape[0].startswith('fp_')
                   and shape[0] != 'fp_text']
    strokes, fills = [], []
    for shape, part, place in shapes:
        layer = value(shape, 'layer', '')
        if not layer.endswith(suffixes):
            continue
        width = float(value(children(shape, 'stroke')[0], 'width'))
        # A shape of a part on the solder mask can be the opening of a pad: see `file_pads`.
        item = {'layer': layer, 'width': width, 'part': part or '',
                # The lines that `file_tracks` reads too. It knows no circle.
                'inside': part is not None and shape[0] in ('gr_line', 'gr_arc'),
                'locked': is_yes(shape, 'locked'),
                'style': value(children(shape, 'stroke')[0], 'type', 'default'),
                'uncompared': bool(part and (own or layer.endswith(('.Mask', '.Paste'))))}
        if shape[0] in ('gr_poly', 'gr_circle') and value(shape, 'fill') in ('yes', 'solid'):
            fills.append({**item, 'outline': file_outline(shape, place)})
            continue
        if shape[0] == 'gr_circle':
            (x, y), edge = (xy(children(shape, name)[0]) for name in ('center', 'end'))
            r = math.dist((x, y), edge)
            x, y = place(x, y)
            if r <= width / 2 + ROUNDING:
                # The pen covers the middle, so KiCad plots a disc.
                item['disc'] = Outline()
                item['disc'].disc((x, y), r + width / 2)
            pieces = [((x + r, y), (x, y + r), (x - r, y)), ((x - r, y), (x, y - r), (x + r, y))]
        elif shape[0] in ('gr_line', 'gr_arc'):
            start, end = (place(*xy(children(shape, name)[0])) for name in ('start', 'end'))
            half = (place(*xy(children(shape, 'mid')[0])) if shape[0] == 'gr_arc'
                    else tuple((a + b) / 2 for a, b in zip(start, end)))
            pieces = [(start, half, end)]
        else:
            raise ParseError(f'a drawing we do not know: {shape[0]}')
        strokes += [{**item, 'type': 'stroke', 'net': '', 'ends': (start, end), 'middle': half}
                    for start, half, end in pieces]
    return strokes, fills


# The corners of a rectangle, counterclockwise: its two signs seen from above, with Y up.
CORNERS = {'bottom_left': (-1, -1), 'bottom_right': (1, -1), 'top_right': (1, 1),
           'top_left': (-1, 1)}


def rectangle(width, height, round_by=None, cut_by=None):
    """The pieces of a rectangle around the origin. The arguments give the radius of each round
    corner and the size of each cut one, by name."""
    pieces = []
    for name, (sx, sy) in CORNERS.items():
        x, y = sx * width / 2, sy * height / 2
        radius, cut = (round_by or {}).get(name, 0.0), (cut_by or {}).get(name, 0.0)
        size = cut or radius
        ends = [(x, y - sy * size), (x - sx * size, y)]
        if sx != sy:
            ends.reverse()
        if size <= ROUNDING:
            pieces.append(((x, y),))
        elif cut:
            pieces += [(ends[0],), (ends[1],)]
        else:
            in_by = radius * (1 - math.sqrt(0.5))
            pieces.append((ends[0], (x - sx * in_by, y - sy * in_by), ends[1]))
    return pieces


def pad_outlines(shape, node, place):
    """The outlines that make up a pad's copper: `shape` is KiCad's word and `node` holds its
    numbers. The measured corners of our test boards are the evidence (see the doc)."""
    width, height = (float(number) for number in children(node, 'size')[0][1:3])
    short = min(width, height)
    if shape == 'circle':
        outline = Outline()
        outline.disc(place(0.0, 0.0), width / 2)
        return [outline]
    if shape == 'rect':
        return [closed(rectangle(width, height), place)]
    if shape == 'oval':
        return [closed(rectangle(width, height, dict.fromkeys(CORNERS, short / 2)), place)]
    if shape == 'roundrect':
        cut = dict.fromkeys(next((c[1:] for c in children(node, 'chamfer')), []),
                            float(value(node, 'chamfer_ratio', 0)) * short)
        radius = dict.fromkeys(CORNERS, float(value(node, 'roundrect_rratio', 0)) * short)
        return [closed(rectangle(width, height, radius, cut), place)]
    if shape == 'trapezoid':
        # The first number makes the left side longer, the second one the bottom side.
        left, bottom = (float(number) / 2 for number in children(node, 'rect_delta')[0][1:3])
        x, y = width / 2, height / 2
        return [closed([((-x - bottom, -y - left),), ((x + bottom, -y + left),),
                        ((x - bottom, y - left),), ((-x + bottom, y + left),)], place)]
    if shape == 'custom':
        outlines = []
        for drawn in children(node, 'primitives')[0][1:]:
            if (drawn[0] != 'gr_poly' or value(drawn, 'fill') != 'yes'
                    or float(value(drawn, 'width', 0))):
                raise ParseError(f'a custom pad with a {drawn[0]} we do not know')
            outlines.append(file_outline(drawn, place))
        # The anchor is copper too.
        anchor = value(children(node, 'options')[0], 'anchor')
        if anchor not in ('circle', 'rect'):
            raise ParseError(f'unknown anchor: {anchor}')
        if anchor == 'circle':
            points = [turned(width / 2, 0.0, 22.5 * i) for i in range(16)]
        else:
            points = [piece[0] for piece in rectangle(width, height)]
        if not any(all(inside(outline, place(*point)) for point in points)
                   for outline in outlines):
            outlines += pad_outlines(anchor, node, place)
        return outlines
    raise ParseError(f'unknown pad shape: {shape}')


def inside(outline, point):
    """Whether a point lies in an outline, by the crossings of a line to its right."""
    x, y = point
    crossings = 0
    for (ax, ay), (bx, by) in outline.chords:
        if (ay > y) != (by > y) and x < ax + (bx - ax) * (y - ay) / (by - ay):
            crossings += 1
    return crossings % 2 == 1


def point_within(outline):
    """A point inside a filled outline: the middle of the widest run of it along a line between
    two of its levels. None for an outline without a height."""
    levels = sorted({y for chord in outline.chords for _, y in chord})
    if len(levels) < 2:
        return None
    # The two levels farthest apart, so that the line is clear of the corners.
    low, high = max(zip(levels, levels[1:]), key=lambda pair: pair[1] - pair[0])
    y = (low + high) / 2
    crossed = sorted(ax + (bx - ax) * (y - ay) / (by - ay)
                     for (ax, ay), (bx, by) in outline.chords if (ay > y) != (by > y))
    runs = list(zip(crossed[::2], crossed[1::2]))
    if not runs:
        return None
    left, right = max(runs, key=lambda run: run[1] - run[0])
    return (left + right) / 2, y


def file_pads(board):
    """Every pad: part, number, place, copper on each layer, and openings on each side."""
    stack, found = copper_layers(board), []
    joining = joining_copper(board)
    general = next((float(value(setup, 'pad_to_mask_clearance', 0))
                    for setup in children(board, 'setup')), 0.0)
    # A pad's own paste margin counts before its footprint's, and that before the board's.
    paste = {name: next((float(value(setup, stated, 0)) for setup in children(board, 'setup')), 0.0)
             for name, stated in (('margin', 'pad_to_paste_clearance'),
                                  ('ratio', 'pad_to_paste_clearance_ratio'))}
    for part in children(board, 'footprint'):
        reference, _, on_board = part_frame(part)
        drawn = {'F.Mask': [], 'B.Mask': []}
        for shape in children(part, 'fp_poly') + children(part, 'fp_circle'):
            if value(shape, 'layer') in drawn and value(shape, 'fill') in ('yes', 'solid'):
                drawn[value(shape, 'layer')].append(file_outline(shape, on_board))
        for pad in children(part, 'pad'):
            read = file_pad(pad, stack, on_board, joining)
            margin = value(pad, 'solder_mask_margin', value(part, 'solder_mask_margin', general))
            read.update(ref=reference, drawn=drawn, mask_margin=float(margin))
            read['paste_margin'] = float(value(pad, 'solder_paste_margin', value(
                part, 'solder_paste_margin', paste['margin'])))
            read['paste_ratio'] = float(value(pad, 'solder_paste_margin_ratio', value(
                part, 'solder_paste_margin_ratio', value(
                    part, 'solder_paste_ratio', paste['ratio']))))
            found.extend(by_face(read) if pad[2] == 'smd' else [read])
    return found


def by_face(read):
    """One surface pad on both faces stands for the pad of each face that the document has: the
    front one with the inner layers, and the back one. Such a pair is still one pad."""
    if not {'F.Cu', 'B.Cu'} <= set(read['copper']):
        return [read]
    front = {**read, 'whole': True,
             'copper': {name: c for name, c in read['copper'].items() if name != 'B.Cu'},
             'open': {name for name in read['open'] if name.startswith('F.')}}
    back = {**read, 'whole': True, 'copper': {'B.Cu': read['copper']['B.Cu']},
            'open': {name for name in read['open'] if name.startswith('B.')}}
    return [front, back]


def file_pad(pad, stack, on_board, joining=None):
    number, kind, shape = pad[1:4]
    spot = children(pad, 'at')[0]
    at = on_board(*xy(spot))
    # The angle in the file already holds that of the part.
    angle = float(spot[3]) if len(spot) > 3 else 0.0
    hole, dx, dy = None, 0.0, 0.0
    for drill in children(pad, 'drill'):
        sizes = [float(word) for word in drill[1:] if isinstance(word, str) and word != 'oval']
        # A pad without a hole has a drill token too, when its copper is set off from it.
        hole = (sizes[0], sizes[-1]) if sizes else None
        for offset in children(drill, 'offset'):
            dx, dy = xy(offset)

    def place(x, y):
        x, y = turned(x + dx, y + dy, angle)
        return x + at[0], y + at[1]

    layers = set()
    for name in children(pad, 'layers')[0][1:]:
        if name == '*.Cu':
            layers.update(stack)
        elif name == 'F&B.Cu':
            # A plated pad has copper on every layer, whichever it names (`k10-pad-layers`).
            layers.update(stack if kind == 'thru_hole' else ('F.Cu', 'B.Cu'))
        elif name in ('*.Mask', '*.Paste'):
            layers.update(side + name[1:] for side in 'FB')
        elif name in stack or name in ('F.Mask', 'B.Mask', 'F.Paste', 'B.Paste'):
            layers.add(name)
        else:
            raise ParseError(f'a pad on an unknown layer: {name}')
    shapes = dict.fromkeys(stack, (shape, pad))
    for own in children(pad, 'padstack'):
        if value(own, 'mode') not in ('front_inner_back', 'custom'):
            raise ParseError(f'unknown pad stack: {value(own, "mode")}')
        for entry in children(own, 'layer'):
            names = stack[1:-1] if entry[1] == 'Inner' else [entry[1]]
            sizes = [float(word) for word in children(entry, 'size')[0][1:3]]
            # Copper as large as the hole is drilled away.
            if value(own, 'mode') == 'custom' and hole and value(entry, 'shape') == 'circle' \
                    and max(sizes) <= min(hole) + HOLE_TOUCH:
                layers.difference_update(names)
            shapes.update(dict.fromkeys(names, (value(entry, 'shape'), entry)))
    copper, drawn, unjoined = {}, {}, set()
    own_layers = [name for name in stack if name in layers]
    kept = rings(pad, own_layers)
    size = tuple(float(word) for word in children(pad, 'size')[0][1:3])
    for layer in own_layers:
        there = not hole or layer in kept
        if not there and joining:
            reach = max(size) / 2 if shape in ('circle', 'oval') else math.hypot(*size) / 2
            near_copper = joining.get((layer, value(pad, 'net', '')), [])
            there, alone = removed_ring(near_copper, at, min(hole) / 2, reach)
            if alone:
                unjoined.add(layer)
        if there:
            word, node = shapes[layer]
            if id(node) not in drawn:
                drawn[id(node)] = pad_outlines(word, node, place)
            copper[layer] = drawn[id(node)]
    covered = set()
    if hole and joining:
        covered = {layer for layer, outlines in copper.items()
                   if under_plane(joining.get((layer, value(pad, 'net', '')), []),
                                  min(hole) / 2, outlines)}
    return {'number': number, 'at': at, 'copper': copper, 'open': layers - set(stack),
            'kind': kind, 'drilled': bool(hole),
            'net': value(pad, 'net', ''), 'locked': is_yes(pad, 'locked'), 'node': pad,
            'covered': covered, 'unjoined': unjoined,
            # An unplated pad as large as its hole is how KiCad says a hole without copper.
            'hole_alone': kind == 'np_thru_hole' and size == hole and not (dx or dy),
            # A round pad no wider than its unplated hole: the drill leaves nothing of it.
            'inside_hole': (kind == 'np_thru_hole' and shape in ('circle', 'oval') and bool(hole)
                            and max(size) <= min(hole) + HOLE_TOUCH and not (dx or dy)
                            and not children(pad, 'padstack')),
            'paste_margin': float(value(pad, 'solder_paste_margin', 0)),
            'paste_ratio': float(value(pad, 'solder_paste_margin_ratio', 0))}


# --- What the neutral document says ---------------------------------------------------------

def the_board(document):
    boards = document['boards']
    if len(boards) != 1:
        raise ParseError(f'{len(boards)} boards in the neutral document, expected 1')
    return next(iter(boards.items()))


def turned(x, y, degrees):
    s, c = math.sin(math.radians(degrees)), math.cos(math.radians(degrees))
    return c * x - s * y, s * x + c * y


def placed(placement, x, y):
    """A footprint-local point on the board: mirror, bottom side, rotation, then position."""
    if placement.get('mirror'):
        x = -x
    if placement['side'] == 'bottom':
        y = -y
    x, y = turned(x, y, placement.get('rotation', 0.0))
    return x + placement['position']['x'], y + placement['position']['y']


def pads(board_id, board):
    """Every placed pad: its path, component, pad ID, and pad."""
    for component_id, component in board.get('components', {}).items():
        footprint = board['footprints'][component['footprint']]
        for pad_id, pad in footprint['pads'].items():
            path = f'/boards/{board_id}/components/{component_id}/pads/{pad_id}'
            yield path, component, pad_id, pad


# A pad, a text, a drawing, or the name of a footprint in the path of a note, and the net of a pad.
IN_FOOTPRINT = re.compile(r'(/boards/[^/]+)/footprints/([^/]+)/((?:pads|texts|graphics)/.+|name)')
PAD_NET = re.compile(r'(/boards/[^/]+/components/[^/]+)/pad_nets/([^/]+)')


def at_parts(notes, board):
    """The notes with their paths at the parts of the board, as `pads` gives them.

    A pad is in its footprint, so a note names it there, and here we compare it at each part that
    uses the footprint. The net of a pad is in the part, and here it is a field of the pad."""
    users = {}
    for component_id, component in board.get('components', {}).items():
        users.setdefault(pointer_step(component['footprint']), []).append(component_id)

    def placed_paths(path):
        if net := PAD_NET.fullmatch(path):
            return [f'{net[1]}/pads/{net[2]}/net']
        if not (inside := IN_FOOTPRINT.fullmatch(path)):
            return [path]
        root, footprint, rest = inside.groups()
        parts = [f'{root}/components/{part}' for part in users.get(footprint, ())]
        if rest == 'name':
            return [path, *(f'{part}/footprint/name' for part in parts)]
        return [f'{part}/{rest}' for part in parts] or [path]

    placed_notes = []
    for note in notes:
        key = 'paths' if 'paths' in note else 'field_paths'
        paths = [new for path in note.get(key, []) for new in placed_paths(path)]
        placed_notes.append({**note, key: paths})
    return placed_notes


def pointer_step(name):
    """An ID as one step of a JSON pointer."""
    return name.replace('~', '~0').replace('/', '~1')


# What a writer's note on renamed nets starts with, and one renaming in it. The names are JSON
# strings, in the order of the note's paths.
RENAMED = ('These nets had no name, or the name of another net, which would lose connections. '
           'They have new names: ')
QUOTED = r'"(?:[^"\\]|\\.)*"'
RENAMING = re.compile(f'(a net with no name|{QUOTED}) is now ({QUOTED})(?:; |$)')


def rename_nets(board_id, board, notes):
    """Gives the nets of the document the new names that the writer's note states, and only
    those. Returns the changes, as old and new names, and what is wrong with the note; a wrong
    note changes nothing."""
    stated = []
    for note in notes:
        message = note.get('message', '')
        if not message.startswith(RENAMED):
            continue
        paths = note.get('paths', note.get('field_paths', []))
        found, at = [], len(RENAMED)
        while at < len(message) and (match := RENAMING.match(message, at)):
            old = '' if match[1] == 'a net with no name' else json.loads(match[1])
            found.append((old, json.loads(match[2])))
            at = match.end()
        if at != len(message) or len(found) != len(paths):
            return [], [f'the note on new net names cannot be read: {message}']
        stated += zip(paths, found)
    nets = board.get('nets', {})
    ids = {'/boards/{}/nets/{}/net_name'.format(*map(pointer_step, (board_id, net_id))): net_id
           for net_id in nets}
    names = [net['net_name'] for net in nets.values()]
    new_names = [new for _, (_, new) in stated]
    renamed = [ids.get(path) for path, _ in stated]
    problems = []
    for net_id, (path, (old, new)) in zip(renamed, stated):
        if net_id is None or nets[net_id]['net_name'] != old:
            problems.append(f'{path}: the note says it was named {old!r}')
        elif old and not any(other not in renamed and net['net_name'] == old
                             for other, net in nets.items()):
            problems.append(f'{path}: renamed, but no other net keeps the name {old!r}')
        if not new or new in names or new_names.count(new) > 1 or renamed.count(net_id) > 1:
            problems.append(f'{path}: the new name {new!r} is not its own')
    if problems:
        return [], problems
    for net_id, (_, (_, new)) in zip(renamed, stated):
        nets[net_id]['net_name'] = new
    return [change for _, change in stated], []


def net_of(board, reference):
    """(state, name) of a net reference; an absent one is unknown."""
    state = (reference or {}).get('state', 'unknown')
    return state, net_key(board['nets'][reference['id']]['net_name']) if state == 'net' else None


def net_name(board, reference):
    """The name of the net of a reference as the document writes it, or None without one."""
    reference = reference or {}
    return (board['nets'][reference['id']]['net_name'] if reference.get('state') == 'net'
            else None)


def compare_net_name(cell, item, read, label, losses):
    """The netlist cannot tell upper case from lower case, or one letter beyond ASCII from
    another, so we look at the file too. `compare_nets` judges every other difference."""
    want, got = item.get('net'), read.get('net', '')
    if want is not None and want != got and net_key(want) == net_key(got):
        cell.differ(losses, f'{item["path"]}/net', f'{label}: net {got}, expected {want}')


def neutral_points(board_id, board, apart=()):
    """What the netlist should say for each pad and via. A pad with copper on both faces and no hole
    becomes two KiCad pads, so it is there twice, and so is an unplated pad that the file holds as
    two (`apart`, by path)."""
    points = []
    for path, component, pad_id, pad in pads(board_id, board):
        x, y = placed(component['placement'], pad['position']['x'], pad['position']['y'])
        state, net = net_of(board, component.get('pad_nets', {}).get(pad_id))
        faces = {board['layers'][layer]['side'] for layer, drawn in pad['padstack']['layers'].items()
                 if drawn['state'] == 'shape'} & {'top', 'bottom'}
        point = {'path': path, 'ref': net_key(component['designator'])[:6],
                 'label': f'{component["designator"]} {pad_id}', 'pin': pad.get('number'),
                 'state': state, 'net': net, 'x': x, 'y': y, 'there': bool(faces or pad['drills'])}
        twice = path in apart or (len(faces) == 2 and not pad['drills'])
        points.extend([point] * (2 if twice else 1))
    for via_id, via in board.get('vias', {}).items():
        state, net = net_of(board, via.get('net'))
        points.append({'path': f'/boards/{board_id}/vias/{via_id}', 'ref': 'VIA',
                       'label': f'via {via_id}', 'pin': None, 'state': state, 'net': net,
                       'x': via['position']['x'], 'y': via['position']['y'], 'there': True})
    return points


def neutral_holes(board_id, board):
    """Every drilled hole on the board, as the two ends of the tool's travel, with the first and
    last copper layer it joins (None when the document does not name them)."""
    found = []

    def layers(span, bottom):
        if span['type'] == 'through':
            return 'F.Cu', 'B.Cu'
        if span['type'] != 'layers':
            return None
        names = [board_layer(board, span[end], bottom) for end in ('start', 'end')]
        return tuple(reversed(names) if bottom else names)

    def add(path, drill, place, bottom=False):
        x, y = drill.get('offset', {}).get('x', 0.0), drill.get('offset', {}).get('y', 0.0)
        profile = drill['profile']
        dx = dy = 0.0
        size = None
        if profile['type'] == 'round':
            size = profile['diameter']
        elif profile['type'] == 'slot':
            size = profile['width']
            dx, dy = turned((profile['length'] - size) / 2, 0.0, profile.get('rotation', 0.0))
        found.append({'path': path, 'type': profile['type'], 'diameter': size,
                      'plating': drill.get('plating', 'unknown'),
                      'layers': layers(drill['span'], bottom),
                      'at': place(x, y), 'start': place(x - dx, y - dy),
                      'end': place(x + dx, y + dy)})

    for path, component, _, pad in pads(board_id, board):
        def on_board(x, y, component=component, pad=pad):
            x, y = turned(x, y, pad.get('rotation', 0.0))
            return placed(component['placement'], x + pad['position']['x'],
                          y + pad['position']['y'])
        for i, drill in enumerate(pad.get('drills', [])):
            add(f'{path}/drills/{i}', drill, on_board,
                component['placement']['side'] == 'bottom')
    for via_id, via in board.get('vias', {}).items():
        def at_via(x, y, via=via):
            return x + via['position']['x'], y + via['position']['y']
        for i, drill in enumerate(via.get('drills', [])):
            add(f'/boards/{board_id}/vias/{via_id}/drills/{i}', drill, at_via)
    for i, drill in enumerate(board.get('drills', [])):
        add(f'/boards/{board_id}/drills/{i}', drill, lambda x, y: (x, y))
    return found


def curve_pieces(used):
    """A curve of the document as corners (one point) and arcs (start, middle, and end) of at most
    180 degrees, or None when it is neither a line nor circular."""
    curve = used['curve']
    a, b = used.get('interval') or (0.0, 1.0)
    if used.get('reversed'):
        a, b = b, a
    if curve['type'] == 'line':
        (x, y), (u, v) = ((curve[end]['x'], curve[end]['y']) for end in ('start', 'end'))
        return [((x + (u - x) * t, y + (v - y) * t),) for t in (a, b)]
    if curve['type'] not in ('arc', 'circle'):
        return None
    start = curve.get('start_angle', 0.0)
    sweep = curve.get('sweep', 360.0)

    def at(t):
        x, y = turned(curve['radius'], 0.0, start + sweep * t)
        return x + curve['center']['x'], y + curve['center']['y']

    parts = 2 if abs(sweep * (b - a)) > 180 + ROUNDING else 1
    stops = [a + (b - a) * i / (2 * parts) for i in range(2 * parts + 1)]
    return [tuple(at(t) for t in stops[i:i + 3]) for i in range(0, 2 * parts, 2)]


def whole_circle(path):
    """The path as one circle when it is arcs that go once around: KiCad has one drawing for it."""
    curves = [used['curve'] for used in path]
    if len(curves) < 2 or any(c['type'] != 'arc' for c in curves):
        return path
    first, around, end = curves[0], 0.0, None
    for used, c in zip(path, curves):
        a, b = used.get('interval') or (0.0, 1.0)
        if used.get('reversed'):
            a, b = b, a
        sweep = c['sweep'] * (b - a)
        start, stop = (turned(c['radius'], 0.0, c['start_angle'] + c['sweep'] * t) for t in (a, b))
        if (math.dist((c['center']['x'], c['center']['y']),
                      (first['center']['x'], first['center']['y'])) > ROUNDING
                or abs(c['radius'] - first['radius']) > ROUNDING or sweep * around < 0
                or end is not None and math.dist(start, end) > ROUNDING):
            return path
        around, end = around + sweep, stop
    if abs(abs(around) - 360) > ROUNDING:
        return path
    return [{'curve': {'type': 'circle', 'center': first['center'], 'radius': first['radius']}}]


def neutral_tracks(board_id, board):
    """What a board file should hold for each curve of each route. An arc of more than 180
    degrees is two arcs there. A route we cannot compare has no ends."""
    found = []
    for route_id, route in board.get('routes', {}).items():
        state = (route.get('net') or {}).get('state', 'unknown')
        track = {'path': f'/boards/{board_id}/routes/{route_id}', 'label': f'track {route_id}',
                 'part': owner_of(board, route),
                 'layer': copper_name(board, route['layer']), 'state': state,
                 'net': board['nets'][route['net']['id']]['net_name'] if state == 'net' else '',
                 'width': route['width'].get('width'), 'locked': route.get('locked')}
        pieces = [curve_pieces(used) for used in route['path']]
        if None in pieces or track['width'] is None:
            found.append({**track, 'ends': None})
            continue
        found += stroke_items(track, pieces)
    return found


def stroke_items(item, pieces):
    """One item for each line and arc of a path."""
    found = []
    for curve in pieces:
        if len(curve[0]) == 1:
            (start,), (end,) = curve
            curve = [(start, tuple((a + b) / 2 for a, b in zip(start, end)), end)]
        found += [{**item, 'ends': (start, end), 'middle': half} for start, half, end in curve]
    return found


def owner_of(board, item):
    """The designator of the part that a text or drawing of the board belongs to."""
    owner = item.get('owner') or {}
    if owner.get('kind') != 'component':
        return ''
    return board['components'][owner['id']]['designator']


def of_part(item):
    """Whether an object of the board is part of a component's footprint."""
    return (item.get('owner') or {}).get('kind') == 'component'


def own_items(board, kind):
    """Whether a footprint has texts or drawings that are not the board's."""
    return any(footprint.get(kind) for footprint in board.get('footprints', {}).values())


def neutral_drawings(board_id, board, suffixes=('.SilkS', '.Mask'), user=None):
    """What a board file should hold for the board's drawings on silkscreen and solder mask, with
    or without a part: the curves of each stroke, and each filled area."""
    strokes, fills = [], []
    for graphic_id, graphic in board.get('graphics', {}).items():
        layer = drawing_layer(board, graphic['layer'], user)
        if not layer or not layer.endswith(suffixes):
            continue
        geometry, width = graphic['geometry'], (graphic.get('stroke') or {}).get('width')
        item = {'path': f'/boards/{board_id}/graphics/{graphic_id}', 'layer': layer, 'net': '',
                'label': f'drawing {graphic_id}', 'state': 'unconnected', 'width': width,
                'part': owner_of(board, graphic), 'locked': graphic.get('locked'),
                'style': (graphic.get('stroke') or {}).get('style') or 'solid'}
        region = geometry.get('region')
        contours = [region['outer'], *region.get('holes', [])] if region else [geometry['path']]
        filled = bool(region and graphic.get('filled'))
        if filled:
            outline = None if region.get('fill_rule') else neutral_outline(region)
            # The stroke around an area with holes is drawn by itself.
            own = 0.0 if region.get('holes') else width or 0.0
            apart = [neutral_outline({'outer': c}) for c in contours] if outline else []
            fills.append({**item, 'width': own, 'outline': outline, 'contours': apart,
                          'holed': bool(region.get('holes'))})
            if width is None or not region.get('holes'):
                continue
        pieces = [curve_pieces(used) for contour in contours for used in whole_circle(contour)]
        if None in pieces or width is None:
            strokes.append({**item, 'ends': None})
            continue
        strokes += stroke_items(item, pieces)
    return strokes, fills


def kicad_text_size(text):
    """The size KiCad should state for a text of the document, which it rounds to a
    nanometer."""
    if (text.get('font') or {}).get('type') == 'true_type':
        return round(text['size'] / KICAD_EM_PER_SIZE, 6)
    return text['size']


def neutral_texts(board_id, board, user=None):
    """What a board file should say about each text of the board, with or without a part. `user`
    is `user_layers` of the file."""
    found = []
    for text_id, text in board.get('texts', {}).items():
        up, _, across = text['anchor'].rpartition('_')
        words = {'top', 'bottom', 'left', 'right'} & {up, across}
        at = text['position']['x'], text['position']['y']
        height = kicad_text_size(text)
        # The width is in the measure of `size`, which KiCad's height may not be.
        wide = text.get('width')
        if wide is not None:
            wide = round(height * wide / text['size'], 6)
        found.append({'path': f'/boards/{board_id}/texts/{text_id}', 'at': at, 'text': text['text'],
                      'label': f'text {text_id} at {where(*at)}', 'height': height, 'wide': wide,
                      'layer': drawing_layer(board, text['layer'], user),
                      'expression': bool(text.get('expression')), 'part': owner_of(board, text),
                      'turn': text.get('rotation', 0.0), 'knockout': bool(text.get('knockout')),
                      'bold': bool(text.get('bold')), 'italic': bool(text.get('italic')),
                      'thickness': text.get('pen_width'), 'locked': text.get('locked'),
                      'face': (font.get('name') if (font := text.get('font') or {}).get('type')
                               == 'true_type' else None),
                      'justify': words | ({'mirror'} if text.get('mirror') else set())})
    return found


def same_measure(record, wanted, shown):
    """Whether a dimension shows the text of the document, but for the decimal sign of its number.
    KiCad 10 writes the number again when it opens a board, with a decimal point where the saved
    text of the source has a decimal comma. Every digit, the unit, and the words around the number
    must be the same. A text that replaces the number is no number, so KiCad does not touch it."""
    if shown == wanted:
        return True
    words = record.get('format') or {}
    if words.get('override_value') is not None:
        return False
    before, after = words.get('prefix') or '', words.get('suffix') or ''
    if not (wanted.startswith(before) and wanted.endswith(after)
            and len(wanted) >= len(before) + len(after)):
        return False
    end = len(wanted) - len(after)
    number = wanted[len(before):end]
    return (re.fullmatch(r'[^0-9.,]*[0-9]+,[0-9]+[^0-9.,]*', number) is not None
            and shown == before + number.replace(',', '.') + wanted[end:])


def compare_dimensions(document, board, board_file, user):
    """The dimensions of the document that the file holds as KiCad dimensions, and what is
    different about them: the board without the lines and texts that draw them, and a cell. A
    dimension that the file does not hold as one leaves its lines and text to be compared."""
    records = ((document.get('extensions') or {}).get('board_neutral.dimensions') or {}).get(
        'value', {}).get('dimensions', [])
    cell, left = Cell(), children(board_file, 'dimension')
    lines, texts = set(), set()
    for record in records:
        ends = [tuple(record[name]) for name in ('from', 'to')]
        layer = drawing_layer(board, record['layer'], user)
        found = next((d for d in left if value(d, 'type') == record['kind']
                      and value(d, 'layer') == layer
                      and all(math.dist(a, xy(b)) <= TOLERANCE for a, b in zip(
                          ends, children(children(d, 'pts')[0], 'xy')))), None)
        if found is None:
            continue
        left = [d for d in left if d is not found]
        cell.compared += 1
        lines.update(record['graphics'])
        label = f'dimension at {where(*ends[0])}'
        drawn = [board['graphics'][i].get('locked') for i in record['graphics']]
        if (bool(drawn) and all(drawn)) != is_yes(found, 'locked'):
            cell.wrong.append(f'{label}: {"" if is_yes(found, "locked") else "not "}locked')
        if record['kind'] in ('aligned', 'orthogonal') and not near(
                float(value(found, 'height')), record['height']):
            cell.wrong.append(f'{label}: height {value(found, "height")}, expected '
                              f'{record["height"]:g} mm')
        if record.get('text'):
            texts.add(record['text'])
            wanted = board['texts'][record['text']]['text']
            shown = [text[1] for text in children(found, 'gr_text')]
            if len(shown) != 1 or not same_measure(record, wanted, shown[0]):
                cell.wrong.append(f'{label}: shows {shown}, expected {wanted!r}')
    for extra in left:
        at = xy(children(children(extra, 'pts')[0], 'xy')[0])
        cell.wrong.append(f'dimension at {where(*at)} is extra')
    rest = {**board, **{kind: {i: item for i, item in board.get(kind, {}).items() if i not in out}
                        for kind, out in (('graphics', lines), ('texts', texts))}}
    return rest, cell


def kept_record(document, name):
    """What the document's extension of this name keeps for a KiCad board."""
    extension = (document.get('extensions') or {}).get(f'board_neutral.{name}') or {}
    return extension.get('value') or {}


def compare_tables(document, board, board_file, user):
    """As `compare_dimensions`, for tables."""
    cell, left = Cell(), children(board_file, 'table')
    lines, texts = set(), set()

    def cells_of(table):
        return children(children(table, 'cells')[0], 'table_cell')
    for record in kept_record(document, 'tables').get('tables', []):
        corner = record['cells'][0]['from']
        layer = drawing_layer(board, record['layer'], user)
        found = next((t for t in left if value(t, 'layer') == layer and math.dist(
            corner, xy(children(cells_of(t)[0], 'start')[0])) <= TOLERANCE), None)
        if found is None:
            continue
        left = [t for t in left if t is not found]
        cell.compared += 1
        lines.update(line['graphic'] for line in record['lines'])
        texts.update(text['id'] for text in record['texts'])
        label = f'table at {where(*corner)}'
        if record['locked'] != is_yes(found, 'locked'):
            cell.wrong.append(f'{label}: {"" if is_yes(found, "locked") else "not "}locked')
        for token, wanted in (('column_widths', record['column_widths']),
                              ('row_heights', record['row_heights'])):
            read = [float(v) for v in children(found, token)[0][1:]]
            if len(read) != len(wanted) or not all(map(near, read, wanted)):
                cell.wrong.append(f'{label}: {token} {read}, expected {wanted}')
        for token, wanted in (
                ('border', (('external', 'outer_border'), ('header', 'header_line'))),
                ('separators', (('rows', 'row_lines'), ('cols', 'column_lines')))):
            style = children(found, token)[0]
            stroke = children(style, 'stroke')[0]
            same = (all(is_yes(style, word) == record[key] for word, key in wanted)
                    and near(float(value(stroke, 'width')), record[token]['width'])
                    and value(stroke, 'type') == record[token]['style'])
            if not same:
                cell.wrong.append(f'{label}: its {token} differ')
        read = [(c[1], [int(v) for v in children(c, 'span')[0][1:]]) for c in cells_of(found)]
        wanted = [(c['text'], c['span']) for c in record['cells']]
        if read != wanted:
            cell.wrong.append(f'{label}: cells {read}, expected {wanted}')
    for extra in left:
        at = xy(children(cells_of(extra)[0], 'start')[0])
        cell.wrong.append(f'table at {where(*at)} is extra')
    rest = {**board, **{kind: {i: item for i, item in board.get(kind, {}).items() if i not in out}
                        for kind, out in (('graphics', lines), ('texts', texts))}}
    return rest, cell


def compare_placed_things(cell, document, board, board_file, user, losses):
    """The pictures and the barcodes that the document keeps, on the board and in its parts, in
    their order."""
    holders = {None: board_file}
    named = {value_of_field(part, 'Reference'): part for part in children(board_file, 'footprint')}
    for part_id, part in board.get('components', {}).items():
        holders[part_id] = named.get(part.get('designator'))
    resources = document.get('resources', {})
    for name, token in (('pictures', 'image'), ('barcodes', 'barcode')):
        left = {}
        for place, record in enumerate(kept_record(document, name).get(name, [])):
            holder = record['part']
            if holder not in left:
                node = holders.get(holder)
                left[holder] = children(node, token) if node else []
            cell.compared += 1
            path = f'/extensions/board_neutral.{name}/value/{name}/{place}'
            label = f'{token} at {where(*record["position"])}'
            if not left[holder]:
                cell.differ(losses, path, f'{label} is missing')
                continue
            read = left[holder].pop(0)
            layer = drawing_layer(board, record['layer'], user)
            if board['layers'][record['layer']]['kind'] == 'outline':
                layer = 'Edge.Cuts'
            wrong = [what for what, same in (
                ('place', math.dist(record['position'], xy(children(read, 'at')[0])) <= TOLERANCE),
                ('layer', value(read, 'layer') == layer),
                ('lock', is_yes(read, 'locked') == record['locked'])) if not same]
            if token == 'image':
                data = ''.join(children(read, 'data')[0][1:])
                if data != resources[record['resource']]['data']['base64']:
                    wrong.append('data')
                if not near(float(value(read, 'scale', 1)), record['scale']):
                    wrong.append('scale')
            else:
                margins = children(read, 'margins')
                margins = [float(v) for v in margins[0][1:]] if margins else None
                said = (value(read, 'text'), value(read, 'type'), value(read, 'ecc_level'),
                        not is_yes(read, 'hide'), is_yes(read, 'knockout'), margins,
                        [float(v) for v in children(read, 'size')[0][1:]])
                if said != tuple(record[key] for key in (
                        'text', 'symbology', 'error_correction', 'show_text', 'knockout',
                        'margins', 'size')):
                    wrong.append('settings')
            if wrong:
                cell.differ(losses, path, f'{label}: another {", ".join(wrong)}')
        extra = sum(map(len, left.values()))
        if extra:
            cell.wrong.append(f'{extra} {token}(s) are extra')


def value_of_field(part, name):
    return next((field[2] for field in children(part, 'property') if field[1] == name), None)


def compare_title_block(cell, document, board_file, losses):
    """The words of the title block beside the title."""
    record = kept_record(document, 'title_block')
    if not record:
        return
    block = next(iter(children(board_file, 'title_block')), [])
    read = {token: value(block, token, '') for token in ('date', 'rev', 'company')}
    read.update((c[1], c[2]) for c in children(block, 'comment') if c[2])
    wanted = {'date': record['date'], 'rev': record['revision'], 'company': record['company'],
              **record['comments']}
    cell.compared += sum(1 for word in wanted.values() if word)
    for key in sorted(set(read) | set(wanted)):
        if read.get(key, '') != wanted.get(key, ''):
            cell.differ(losses, '/extensions/board_neutral.title_block',
                        f'title block {key}: {read.get(key, "")!r}, expected '
                        f'{wanted.get(key, "")!r}')


def compare_variants(cell, document, board, board_file, losses):
    """The description of each variant, and the marks and fields that it sets for a part."""
    listed = {value(v, 'name'): v for all_of in children(board_file, 'variants')
              for v in children(all_of, 'variant')}
    parts = {value_of_field(part, 'Reference'): part for part in children(board_file, 'footprint')}
    for place, record in enumerate(kept_record(document, 'variants').get('variants', [])):
        path = f'/extensions/board_neutral.variants/value/variants/{place}'
        name = board['variants'][record['variant']].get('name') or record['variant']
        cell.compared += 1
        read = value(listed.get(name, []), 'description', '')
        if read != record['description']:
            cell.differ(losses, path, f'variant {name}: description {read!r}, expected '
                                      f'{record["description"]!r}')
        for part in record['parts']:
            designator = board['components'][part['part']].get('designator')
            entry = next((v for v in children(parts.get(designator, []), 'variant')
                          if value(v, 'name') == name), [])
            cell.compared += 1
            fields = {value(f, 'name'): value(f, 'value') for f in children(entry, 'field')}
            wrong = [key for key, wanted in part['fields'].items() if fields.get(key) != wanted]
            wrong += [token for token, key in (
                ('exclude_from_bom', 'exclude_from_bom'),
                ('exclude_from_pos_files', 'exclude_from_position_files'))
                      if part[key] is not None
                      and value(entry, token) != ('yes' if part[key] else 'no')]
            if wrong:
                cell.differ(losses, path, f'variant {name} of {designator}: '
                                          f'{", ".join(wrong)} differ')


def user_layers(board_file, board):
    """The layer of notes of a board file that holds each layer of the document that has no kind
    of its own in KiCad, by layer ID. A layer with the name of one of KiCad's is that layer. The
    others are user layers: KiCad takes a name once, so the second layer of one name has a user
    layer without a name; those come in the order of the document."""
    listed = {str(entry[1]) for table in children(board_file, 'layers') for entry in table[1:]}
    kept = {}
    for layer_id, layer in sorted(board['layers'].items()):
        name = layer.get('name')
        if (name in NOTE_LAYERS and name in listed and name not in kept.values()
                and not drawing_layer(board, layer_id)):
            kept[layer_id] = name
    named, free = {}, []
    for table in children(board_file, 'layers'):
        for entry in table[1:]:
            if str(entry[1]).startswith('User.') and str(entry[1]) not in kept.values():
                if len(entry) > 3:
                    named[entry[3]] = entry[1]
                else:
                    free.append(entry[1])
    found, taken = dict(kept), set()
    for layer_id, layer in sorted(board['layers'].items()):
        if layer_id in kept or drawing_layer(board, layer_id):
            continue
        name = layer.get('name')
        if name in named and name not in taken:
            found[layer_id] = named[name]
            taken.add(name)
        elif name in named and free:
            found[layer_id] = free.pop(0)
    return found


def drawing_layer(board, layer_id, user=None):
    """KiCad's name of the layer of a text or drawing, or None for a kind we do not compare."""
    layer = board['layers'][layer_id]
    if layer['kind'] == 'copper':
        return copper_name(board, layer_id)
    kind = {'silkscreen': 'SilkS', 'solder_mask': 'Mask', 'paste': 'Paste', 'fabrication': 'Fab',
            'courtyard': 'CrtYd'}.get(layer['kind'])
    side = {'top': 'F', 'bottom': 'B'}.get(layer.get('side'))
    if kind and side:
        return f'{side}.{kind}'
    return (user or {}).get(layer_id)


def board_layer(board, layer_id, bottom=False):
    """KiCad's name of a copper layer. A part on the bottom side is described as if it were on
    top, so the layers of its pads change places."""
    name = copper_name(board, layer_id)
    if not bottom or name is None:
        return name
    if name in ('F.Cu', 'B.Cu'):
        return 'B.Cu' if name == 'F.Cu' else 'F.Cu'
    count = sum(1 for s in board['stackup']['strata']
                if s.get('layer') and board['layers'][s['layer']]['kind'] == 'copper')
    return f'In{count - 1 - int(name[2:-3])}.Cu'


def shape_outlines(layer_shape, place):
    """The outlines that make up one shape of a padstack, or None when we cannot compare it."""
    offset, turn = layer_shape.get('offset') or {}, layer_shape.get('rotation', 0.0)
    shape = layer_shape['shape']
    kind = shape['type']

    def on_board(x, y):
        x, y = turned(x, y, turn)
        return place(x + offset.get('x', 0.0), y + offset.get('y', 0.0))

    if kind == 'circle':
        outline = Outline()
        outline.disc(on_board(0.0, 0.0), shape['diameter'] / 2)
        return [outline]
    if kind == 'polygon':
        return [closed([((p['x'], p['y']),) for p in shape['points']], on_board)]
    if kind == 'trapezoid':
        x, top, y = shape['width'] / 2, shape['top_width'] / 2, shape['height'] / 2
        return [closed([((-x, -y),), ((x, -y),), ((top, y),), ((-top, y),)], on_board)]
    if kind == 'custom':
        outlines = []
        for operation in shape['operations']:
            region = operation['region']
            pieces = [curve_pieces(used) for used in region['outer']]
            if (operation['op'] != 'union' or region.get('holes') or region.get('fill_rule')
                    or None in pieces):
                return None
            # A line ends where the next curve starts.
            pieces = [piece for curve in pieces for piece in (curve[:1] if len(curve[0]) == 1
                                                              else curve)]
            if len(pieces) == 1 and region['outer'][0]['curve']['type'] == 'line':
                return None
            outlines.append(closed(pieces, on_board))
        return outlines
    width, height = shape['width'], shape['height']
    short = min(width, height)
    corners = CORNERS if shape.get('corners') is None else shape['corners']
    if kind == 'rectangle':
        pieces = rectangle(width, height)
    elif kind == 'oval':
        pieces = rectangle(width, height, dict.fromkeys(CORNERS, short / 2))
    elif kind == 'rounded_rectangle':
        ratio = shape.get('corner_radius_ratio')
        radius = shape.get('corner_radius') if ratio is None else ratio * short
        if radius is None:
            return None
        pieces = rectangle(width, height, dict.fromkeys(corners, radius))
    elif kind == 'chamfered_rectangle':
        pieces = rectangle(width, height, None, dict.fromkeys(corners, shape['chamfer']))
    else:
        raise ParseError(f'unknown shape in the neutral document: {kind}')
    return [closed(pieces, on_board)]


def stack_copper(board, padstack, place, bottom=False):
    """What a padstack says about each copper layer: `state` (`shape`, `none`, or `unknown` for a
    shape we cannot compare), outlines, and the ID of the layer in the document."""
    copper, drawn = {}, {}
    for layer_id, layer_shape in padstack.get('layers', {}).items():
        layer = board['layers'][layer_id]
        if layer['kind'] != 'copper':
            continue
        name = board_layer(board, layer_id, bottom) or layer_id
        if layer_shape['state'] != 'shape':
            copper[name] = {'id': layer_id, 'state': 'none', 'outlines': []}
            continue
        key = json.dumps(layer_shape, sort_keys=True)
        if key not in drawn:
            drawn[key] = shape_outlines(layer_shape, place)
        copper[name] = {'id': layer_id, 'outlines': drawn[key] or [],
                        'state': 'unknown' if drawn[key] is None else 'shape'}
    return copper


def neutral_vias(board_id, board):
    """What a board file should say about each via."""
    found = []
    for via_id, via in board.get('vias', {}).items():
        x, y = via['position']['x'], via['position']['y']
        span = via.get('span')
        found.append({
            'path': f'/boards/{board_id}/vias/{via_id}', 'at': (x, y), 'type': via['via_type'],
            'label': f'via {via_id} at {where(x, y)}', 'net': net_name(board, via.get('net')),
            'layers': span and tuple(copper_name(board, span[end]) for end in ('start', 'end')),
            'locked': via.get('locked'),
            'copper': stack_copper(board, via['padstack'],
                                   lambda dx, dy, x=x, y=y: (x + dx, y + dy))})
    return found


def opening(board, padstack, kind, side, place):
    """What a padstack states about the solder mask or paste on one of its own sides: None for
    nothing, else the layer ID, whether it is open, the margin around the copper (None when it is
    unknown), and the outlines of an opening of its own shape."""
    for layer_id, layer in board['layers'].items():
        if layer['kind'] != kind or layer.get('side') != side:
            continue
        shape = padstack.get('layers', {}).get(layer_id)
        margin = padstack.get('margins', {}).get(layer_id)
        tented = padstack.get('tenting', {}).get(layer_id)
        if shape is None and margin is None and tented is None:
            continue
        said = {'id': layer_id, 'open': True, 'margin': None, 'ratio': None, 'outlines': None,
                'field': 'margins'}
        if tented:
            said.update(open=False, field='tenting')
        elif shape:
            said.update(open=shape['state'] == 'shape', field='layers')
            if said['open']:
                said['outlines'] = shape_outlines(shape, place) or []
        elif margin:
            said.update(margin=margin.get('absolute'), ratio=margin.get('ratio'))
        return said
    return None


def bore_shape(drill):
    """A round hole or slot as a layer shape, or None for another profile."""
    profile, offset = drill.get('profile') or {}, drill.get('offset') or {}
    if profile.get('type') == 'round':
        shape, turn = {'type': 'circle', 'diameter': profile['diameter']}, 0.0
    elif profile.get('type') == 'slot':
        shape = {'type': 'oval', 'width': profile['length'], 'height': profile['width']}
        turn = profile.get('rotation', 0.0)
    else:
        return None
    return {'state': 'shape', 'shape': shape, 'offset': offset, 'rotation': turn}


def neutral_pads(board_id, board):
    """What a board file should say about each pad, and about each hole of the board itself. A pad
    without a hole and with copper on both faces is two pads there (`split`)."""
    found = []
    for path, component, pad_id, pad in pads(board_id, board):
        placement = component['placement']
        bottom = placement['side'] == 'bottom'

        def place(x, y, placement=placement, pad=pad):
            x, y = turned(x, y, pad.get('rotation', 0.0))
            return placed(placement, x + pad['position']['x'], y + pad['position']['y'])

        at = place(0.0, 0.0)
        copper = stack_copper(board, pad['padstack'], place, bottom)
        shapes = {board_layer(board, layer_id, bottom): (layer_id, layer_shape)
                  for layer_id, layer_shape in pad['padstack'].get('layers', {}).items()
                  if board['layers'][layer_id]['kind'] == 'copper'
                  and layer_shape['state'] == 'shape'}
        faces = [name for name in ('F.Cu', 'B.Cu')
                 if copper.get(name, {}).get('state') in ('shape', 'unknown')]
        drills = pad.get('drills', [])
        split = not drills and len(faces) == 2
        for face in faces if split else [None]:
            own = {name: said for name, said in copper.items()
                   if not split or name == face or (name not in faces and face == faces[0])}
            openings = {}
            for kind, suffix in (('solder_mask', 'Mask'), ('paste', 'Paste')):
                for side in ('top', 'bottom'):
                    name = 'F' if (side == 'top') != bottom else 'B'
                    said = opening(board, pad['padstack'], kind, side, place)
                    # A margin on a side without copper opens nothing.
                    if said and (drills or f'{name}.Cu' in ([face] if split else faces)
                                 or said['outlines'] is not None):
                        openings[f'{name}.{suffix}'] = said
            offset = drills[0].get('offset') or {} if drills else {}
            found.append({'path': path, 'label': f'{component["designator"]} {pad_id}',
                          'ref': component['designator'], 'number': pad.get('number'), 'at': at,
                          'hole': place(offset.get('x', 0.0), offset.get('y', 0.0)),
                          'copper': own, 'openings': openings, 'drilled': bool(drills),
                          'net': net_name(board, component.get('pad_nets', {}).get(pad_id)),
                          'split': split and face == faces[0], 'shapes': shapes, 'place': place,
                          'bare': bool(drills) and drills[0].get('plating') == 'unplated',
                          'pad': pad, 'locked': pad.get('locked'),
                          'bore': bore_shape(drills[0]) if drills else None})
    for i, drill in enumerate(board.get('drills', [])):
        at = drill['offset']['x'], drill['offset']['y']
        found.append({'path': f'/boards/{board_id}/drills/{i}', 'label': f'hole {i}', 'ref': '',
                      'number': '', 'at': at, 'hole': at, 'copper': {}, 'openings': {},
                      'drilled': True, 'split': False, 'shapes': {}, 'bare': True,
                      'bore': bore_shape(drill), 'place': lambda x, y: (x, y)})
    return found


# --- Comparing ------------------------------------------------------------------------------

# Words of the writer's note on a large area that it wrote as several shapes.
IN_PIECES = 'pieces that share their edges'


SEPARATE_ZONES = re.compile(r'written as ([0-9]+) separate zones')
# Words of a reader's note on the zones that lose narrow copper when KiCad fills them again.
REFILL_NOTE = 'KiCad leaves out copper narrower than that when it fills them again'
# What the notes start with that name copper of two nets that touches in the source file itself.
SOURCE_SHORT = re.compile(r'Nets .+ and .+ touch on |Copper without a net joins nets |'
                          r'The source file joins nets ')
# What a note starts with that names copper whose net the source does not state: the writer's note,
# and the one of the command for the pads of a KiCad board.
UNKNOWN_NET = re.compile(r'The original does not say which net this (?:copper|pad) is on')


class Losses:
    """The writer's loss notes, by path.

    A note on a whole collection of a board (`/boards/ID/netclasses`) explains no single
    difference, and neither does one on the whole `padstack` or `drills` of a via. A note on a
    whole object explains that it is missing, and never another value of one of `OWN_FIELDS`.
    """
    OWN_FIELDS = frozenset(('anchor', 'ends', 'fitted', 'knockout', 'layer', 'net', 'number',
                            'locked', 'owner', 'position', 'rotation', 'side', 'size', 'text',
                            'thickness', 'value', 'via_type', 'width'))
    LEFT_OUT = frozenset(('source.unsupported_dropped', 'target.feature_dropped'))
    EVERY_VIA = re.compile(r'/boards/[^/]+/vias/[^/]+/(padstack|drills)')

    def __init__(self, notes):
        # A note on lone copper says how KiCad checks it, and no difference. One on a refill or on
        # a short of the source explains one kind of difference only: see `refill_zones` and
        # `short_nets`. So does one on a net that the source does not state: see `unknown_net`.
        self.paths = {path for note in notes for path in note['paths']
                      if not (LONE_NOTE.match(note.get('message', ''))
                              or IN_PIECES in note.get('message', '')
                              or REFILL_NOTE in note.get('message', '')
                              or note.get('message') == OWN_NET_REFILL_NOTE
                              or SOURCE_SHORT.match(note.get('message', ''))
                              or UNKNOWN_NET.match(note.get('message', ''))
                              or self.EVERY_VIA.fullmatch(path))}
        # The nets that a note says the source does not state.
        self.unknown_nets = {path for note in notes if UNKNOWN_NET.match(note.get('message', ''))
                             for path in note['paths']}
        # Large copper areas that were written as several shapes. That explains no difference of
        # their union.
        self.pieces = {path for note in notes if IN_PIECES in note.get('message', '')
                       for path in note['paths']}
        self.bounds = chorded(notes)
        # How many zones a note says one zone's boundary regions were written as.
        self.zones = {path: int(found[1]) for note in notes
                      if (found := SEPARATE_ZONES.search(note.get('message', '')))
                      for path in note['paths']}
        # The notes that say something is left out: only they explain a thing that is not there.
        self.left_out = {path for note in notes if note.get('code') in self.LEFT_OUT
                         for path in note['paths']}

    def cover_gone(self, path):
        """Whether a note says that the thing at `path` is left out."""
        parts = path.split('/')
        return any('/'.join(parts[:n]) in self.left_out for n in range(5, len(parts) + 1))

    def cover_shape(self, path):
        """Whether a note explains another shape of the copper at `path`: one that says it is
        left out, or one at the piece itself or below. A note on a whole zone or area says how
        it is written, not that its copper may differ."""
        parts = path.split('/')
        return self.cover_gone(path) or any(
            '/'.join(parts[:n]) in self.paths for n in range(6, len(parts) + 1))

    def cover(self, path):
        parts = path.split('/')
        for n in range(5, len(parts) + 1):
            if '/'.join(parts[:n]) not in self.paths:
                continue
            whole = n == 5 or n == 7 and parts[5] == 'pads'
            if n == len(parts) or not (whole and parts[-1] in self.OWN_FIELDS):
                return True
        return False


class Cell:
    """One comparison: how much we compared, what is wrong, and what a loss note explains."""

    def __init__(self, compared=0):
        self.compared = compared
        self.wrong = []
        self.noted = []
        # How many places we could not measure, by the reason.
        self.unmeasured = {}

    def differ(self, losses, path, text):
        (self.noted if losses.cover(path) else self.wrong).append(text)

    def gone(self, losses, path, text):
        """`differ` for a thing that is not in the file at all."""
        (self.noted if losses.cover_gone(path) else self.wrong).append(text)

    def unknown_net(self, losses, path, text):
        """`differ` for copper whose net the document does not know. `path` is that of the net."""
        if path in losses.unknown_nets:
            self.noted.append(text)
        else:
            self.differ(losses, path, text)

    def result(self):
        if self.wrong:
            word, items = 'wrong', self.wrong
        elif self.noted:
            word, items = 'noted', self.noted
        else:
            word, items = 'right', []
        text = word
        if items:
            more = f'; and {len(items) - 3} more' if len(items) > 3 else ''
            text += f': {"; ".join(items[:3])}{more}'
        for reason, count in sorted(self.unmeasured.items()):
            text += f'; {count} not measured: {reason}'
        return {'result': word, 'text': text, 'compared': self.compared,
                'wrong': self.wrong, 'noted': self.noted, 'unmeasured': self.unmeasured}


def near(a, b, tolerance=TOLERANCE):
    return abs(a - b) <= tolerance + ROUNDING


def pair(expected, actual, position, tolerance, score):
    """Pairs items at the same position, the best score first. Returns pairs and both leftovers."""
    size = tolerance * 4
    grid = {}
    for j, item in enumerate(actual):
        x, y = position(item)
        grid.setdefault((math.floor(x / size), math.floor(y / size)), []).append(j)
    options = []
    for i, item in enumerate(expected):
        x, y = position(item)
        cx, cy = math.floor(x / size), math.floor(y / size)
        for key in ((cx + dx, cy + dy) for dx in (-1, 0, 1) for dy in (-1, 0, 1)):
            for j in grid.get(key, []):
                ax, ay = position(actual[j])
                if near(x, ax, tolerance) and near(y, ay, tolerance):
                    options.append((-score(item, actual[j]), i, j))
    left, right, pairs = set(range(len(expected))), set(range(len(actual))), []
    for _, i, j in sorted(options):
        if i in left and j in right:
            left.remove(i)
            right.remove(j)
            pairs.append((expected[i], actual[j]))
    return pairs, [expected[i] for i in sorted(left)], [actual[j] for j in sorted(right)]


def expected_number(number):
    """A source pad number in a report: unknown (None), stated as none (''), or itself."""
    return {None: 'an unknown one', '': 'an empty one'}.get(number, number)


def where(x, y):
    # Adding zero turns -0.0 into 0.0.
    return f'({round(x, 3) + 0.0:g}, {round(y, 3) + 0.0:g})'


def short_nets(board_id, board, notes):
    """For each path that a note on a short of the source itself names, the nets of the other
    copper that the same note names, as `net_key` has them."""
    def net_at(path):
        parts = path.split('/')
        if parts[:3] != ['', 'boards', board_id] or len(parts) not in (5, 7):
            return None
        item = board.get(parts[3], {}).get(parts[4], {})
        if len(parts) == 7:
            return net_of(board, item.get('pad_nets', {}).get(parts[6]))[1]
        return net_of(board, item.get('net'))[1]

    found = {}
    for note in notes:
        if SOURCE_SHORT.match(note.get('message', '')):
            nets = {path: net_at(path) for path in note['paths']}
            for path, own in nets.items():
                found.setdefault(path, set()).update(set(nets.values()) - {own, None})
    return found


def compare_nets(expected, actual, losses, shorted=None):
    """`shorted` is what `short_nets` gives. KiCad gives a via the net of other copper that
    it touches, so that net is noted where a note names both, and any other net is wrong. A net
    that the document does not know is noted where a note names that very pad or via. KiCad gives
    a pad no net of its own accord, so a pad of an unknown net must have none."""
    cell = Cell(len(expected))

    def same(point, record):
        pin = (point['pin'] is None or record['pin'] is None
               or net_key(point['pin'])[:4] == net_key(record['pin']))
        return (point['ref'] == net_key(record['ref']), point['net'] == record['net'], pin)

    def score(point, record):
        # Of two pads at one place, the one with copper or a hole is the one that KiCad has.
        return sum(w * s for w, s in zip((8, 4, 2), same(point, record))) + point['there']

    pairs, missing, extra = pair(expected, actual, lambda p: (p['x'], p['y']), NETLIST_STEP, score)
    for point, record in pairs:
        ref, net, pin = same(point, record)
        label = f'{point["label"]} at {where(point["x"], point["y"])}'
        if not ref:
            cell.differ(losses, point['path'], f'{label}: reference {record["ref"]}')
        if not pin:
            cell.differ(losses, point['path'] + '/number',
                        f'{label}: pin {record["pin"] or "empty"}, expected {point["pin"]}')
        if point['state'] == 'unknown':
            text = f'{label}: unknown net became {record["net"] or "no net"}'
            if record['net'] and point['ref'] != 'VIA':
                cell.wrong.append(text)
            else:
                cell.unknown_net(losses, point['path'] + '/net', text)
        elif not net:
            text = f'{label}: net {record["net"] or "none"}, expected {point["net"] or "none"}'
            if point['ref'] == 'VIA' and record['net'] in (shorted or {}).get(point['path'], ()):
                cell.noted.append(f'{text}; a note says that the two touch in the source')
            else:
                cell.differ(losses, point['path'] + '/net', text)
    for point in missing:
        cell.differ(losses, point['path'],
                    f'{point["label"]} at {where(point["x"], point["y"])} is missing')
    for record in extra:
        cell.wrong.append(f'{record["ref"]} {record["pin"] or ""}'.rstrip()
                          + f' at {where(record["x"], record["y"])} is extra')
    return cell


def to(layers):
    return ' to '.join(str(layer) for layer in layers)


def numbered(holes, stack):
    """The holes of a drill file with the names of their layers. The file counts copper layers
    from 1 at the top."""
    for hole in holes:
        if not all(1 <= number <= len(stack) for number in hole['layers'] or ()):
            raise ParseError(f'a drill file for the copper layers {to(hole["layers"])}')
        yield {**hole, 'layers': tuple(stack[number - 1] for number in hole['layers'] or ())}


def middle(hole):
    return tuple((a + b) / 2 for a, b in zip(hole['start'], hole['end']))


def describe(hole):
    travel = math.dist(hole['start'], hole['end'])
    size = f'{hole["diameter"]:g}'
    if travel > TOLERANCE:
        size += f' x {round(hole["diameter"] + travel, 3):g}'
    plating = hole.get('plating') or ('plated' if hole['plated'] else 'unplated')
    return f'{plating} {size} mm {"slot" if travel > TOLERANCE else "hole"}'


def compare_drills(expected, actual, losses):
    cell = Cell(len(expected))

    def same(hole, drilled):
        ends = [hole['start'], hole['end']]
        travel = any(all(near(a, b) for p, q in zip(ends, order) for a, b in zip(p, q))
                     for order in ((drilled['start'], drilled['end']),
                                   (drilled['end'], drilled['start'])))
        return (hole['diameter'] is not None and near(hole['diameter'], drilled['diameter']),
                hole['plating'] == ('plated' if drilled['plated'] else 'unplated'), travel,
                hole['layers'] == drilled['layers'])

    pairs, missing, extra = pair(expected, actual,
                                 lambda h: h['at'] if 'at' in h else middle(h), TOLERANCE,
                                 lambda h, d: sum(same(h, d)))
    for hole, drilled in pairs:
        *shape, layers = same(hole, drilled)
        if not layers:
            cell.differ(losses, f'{hole["path"]}/span',
                        f'hole at {where(*hole["at"])} from {to(drilled["layers"])}, expected '
                        + (to(hole['layers']) if hole['layers'] else 'an unknown layer'))
        if not all(shape):
            # Only round holes and slots have a tool diameter.
            wanted = (f'{hole["plating"]} {hole["type"]} hole' if hole['diameter'] is None
                      else describe(hole))
            cell.differ(losses, hole['path'],
                        f'{describe(drilled)} at {where(*hole["at"])}, expected {wanted}')
    for hole in missing:
        cell.differ(losses, hole['path'],
                    f'{hole["plating"]} {hole["type"]} hole at {where(*hole["at"])} is missing')
    for drilled in extra:
        cell.wrong.append(f'{describe(drilled)} at {where(*middle(drilled))} is extra')
    return cell


def compared(items):
    return [item for item in items if not item.get('uncompared')]


def same_part(item, read):
    """Whether both belong to the same part. A track of a board belongs to none."""
    return item.get('part', '') == read.get('part', '')


def compare_part(cell, item, read, label, losses):
    if not same_part(item, read):
        cell.differ(losses, f'{item["path"]}/owner', f'{label}: in {read["part"] or "no part"}, '
                                                     f'expected {item["part"] or "no part"}')


def compare_lock(cell, item, read, label, losses):
    """Whether both are locked, or neither is. A lock that is not stated is none."""
    wanted, got = bool(item.get('locked')), bool(read.get('locked'))
    cell.compared += int(wanted or got)
    if wanted != got:
        cell.differ(losses, f'{item["path"]}/locked',
                    f'{label}: {"locked" if got else "not locked"}')


# The document's word for each line style of KiCad. KiCad draws a `default` line of a board solid.
LINE_STYLES = {'default': 'solid', 'solid': 'solid', 'dash': 'dashed', 'dot': 'dotted',
               'dash_dot': 'dash_dot', 'dash_dot_dot': 'dash_dot_dot'}


def compare_style(cell, item, read, label, losses):
    """The style of the line of a drawing. A track has none."""
    if 'style' not in item or 'style' not in read:
        return
    wanted, got = item['style'], LINE_STYLES.get(read['style'], read['style'])
    cell.compared += int(wanted != 'solid' or got != 'solid')
    if wanted != got:
        cell.differ(losses, f'{item["path"]}/stroke/style',
                    f'{label}: a {got} line, expected a {wanted} one')


def compare_tracks(expected, actual, losses, once=False, settings=None):
    """Lines and arcs one by one. The middle tells an arc from a line: KiCad saves an arc that
    leaves its chord by less than a step of its grid as a line. `once` says that KiCad saves two
    equal lines as one. `settings` is the cell that gets the locks and line styles; without one
    they count here."""
    cell = Cell(len(expected))
    settings = settings or cell
    for track in [t for t in expected if t['ends'] is None]:
        cell.differ(losses, track['path'], f'{track["label"]}: a curve or width we cannot compare')

    def same(track, read):
        ends = any(all(near(a, b) for p, q in zip(track['ends'], order) for a, b in zip(p, q))
                   for order in (read['ends'], read['ends'][::-1]))
        return (track['layer'] == read['layer'], ends, near(track['width'], read['width']),
                track['net'] == read['net'])

    pairs, missing, extra = pair([t for t in expected if t['ends']], actual,
                                 lambda t: t['middle'], TOLERANCE,
                                 lambda t, r: sum(w * s for w, s in zip((16, 8, 4, 4), same(t, r)))
                                 + 2 * same_part(t, r))
    for track, read in pairs:
        layer, ends, width, net = same(track, read)
        label, path = f'{track["label"]} at {where(*track["middle"])}', track['path']
        compare_part(cell, track, read, label, losses)
        compare_lock(settings, track, read, label, losses)
        compare_style(settings, track, read, label, losses)
        if not layer:
            cell.differ(losses, f'{path}/layer', f'{label}: on {read["layer"]}, expected '
                        f'{track["layer"] or "a layer outside the stack"}')
        if not ends:
            found_ends, wanted_ends = (to(where(*p) for p in item['ends']) for item in (read, track))
            cell.differ(losses, f'{path}/ends',
                        f'{label}: from {found_ends}, expected {wanted_ends}')
        if not width:
            cell.differ(losses, f'{path}/width', f'{label}: {read["width"]:g} mm wide, expected '
                                                 f'{track["width"]:g} mm')
        if track['state'] == 'unknown':
            cell.unknown_net(losses, f'{path}/net',
                             f'{label}: unknown net became {read["net"] or "no net"}')
        elif not net:
            cell.differ(losses, f'{path}/net', f'{label}: net {read["net"] or "none"}, expected '
                                               f'{track["net"] or "none"}')
    for track in missing:
        if once and any(all(same(track, read)) and same_part(track, read) and all(
                near(a, b) for a, b in zip(track['middle'], read['middle'])) for read in actual):
            continue
        cell.differ(losses, track['path'],
                    f'{track["label"]} at {where(*track["middle"])} is missing')
    for read in compared(extra):
        cell.wrong.append(f'{read["type"]} on {read["layer"]} at {where(*read["middle"])} is extra')
    return cell


def outlines_difference(wanted, got):
    """What is different between two sets of outlines, or None."""
    if len(wanted) != len(got):
        return f'{len(got)} outlines, expected {len(wanted)}'
    left, first = list(got), None
    for outline in wanted:
        differences = [outline_difference(outline, other) for other in left]
        if None in differences:
            left.pop(differences.index(None))
        else:
            first = first or differences[0]
    return first


def copper_differences(wanted, got):
    """The path in the padstack and the text of each difference between what the document says
    about each copper layer and the outlines in the file."""
    found = []
    for layer in sorted(set(wanted) | set(got)):
        said, drawn = wanted.get(layer), got.get(layer)
        if said is None:
            found.append(('layers', f'copper on {layer}, which the document does not describe'))
        elif said['state'] == 'unknown':
            found.append((f'layers/{said["id"]}', f'a shape on {layer} we cannot compare'))
        elif said['state'] == 'none' and drawn:
            found.append((f'layers/{said["id"]}', f'copper on {layer}, expected none'))
        elif said['state'] == 'shape' and not drawn:
            found.append((f'layers/{said["id"]}', f'no copper on {layer}'))
        elif drawn:
            difference = outlines_difference(said['outlines'], drawn)
            if difference:
                found.append((f'layers/{said["id"]}', f'{layer}: {difference}'))
    return found


def pieces_of(area, shapes):
    """The filled shapes that together open an area with holes, or an empty list. KiCad's file
    holds such an area as one shape for each piece. A hole may reach past the outline, so the area
    is what the outline covers and no hole does. The pieces are the shapes with every corner on
    its edge; together they must cover all of it, and nothing of a hole or outside."""
    outline = area['outline']
    outer, *holes = area['contours']
    left, bottom, right, top = outline.bounds()
    known = {(round(x, 3), round(y, 3)) for x, y in outline.corners}

    def on_edge(point):
        return (round(point[0], 3), round(point[1], 3)) in known or any(
            segment_distance(point, a, b) <= TOLERANCE for a, b in outline.chords)

    pieces = []
    for shape in shapes:
        x0, y0, x1, y1 = shape['outline'].bounds()
        if (shape['layer'] == area['layer'] and same_part(area, shape)
                and x0 >= left - TOLERANCE and y0 >= bottom - TOLERANCE
                and x1 <= right + TOLERANCE and y1 <= top + TOLERANCE
                and all(map(on_edge, shape['outline'].corners))):
            pieces.append(shape)
    filled = [shape['outline'] for shape in pieces]
    if not filled or sum(len(o.chords) for o in [outline, *filled]) > MOST_FILL_EDGES:
        return []

    def size(*outlines):
        return union_of(outlines)[0]

    cut = size(*holes)
    covered = size(*holes, *filled)
    missing = size(outer, *holes, *filled) - covered
    outside = size(outer, *filled) - size(outer)
    in_holes = size(*filled) + cut - covered
    if max(missing, outside, in_holes) > outline.length * TOLERANCE:
        return []
    return pieces


def compare_drawings(expected, actual, losses, settings=None):
    (strokes, fills), (drawn, filled) = expected, actual
    # KiCad saves two equal drawings as one. It keeps both of two equal tracks.
    cell = compare_tracks(strokes, drawn, losses, once=True, settings=settings)
    settings = settings or cell
    cell.compared += len(fills)
    remaining, matched = list(filled), []
    apart = []
    for area in fills:
        label = f'{area["label"]} on {area["layer"]}'
        if area['outline'] is None:
            cell.differ(losses, area['path'], f'{label}: a curve we cannot compare')
            continue
        shapes = sorted(remaining + matched, key=lambda shape: not same_part(area, shape))
        found = next((shape for shape in shapes if shape['layer'] == area['layer']
                      and outline_difference(area['outline'], shape['outline']) is None), None)
        if found is None:
            apart.append((area, label))
            continue
        remaining = [shape for shape in remaining if shape is not found]
        matched.append(found)
        compare_part(cell, area, found, label, losses)
        compare_lock(settings, area, found, label, losses)
        # Without a pen the style shows nowhere.
        if area['width']:
            compare_style(settings, area, found, label, losses)
        if not near(area['width'], found['width']):
            cell.differ(losses, f'{area["path"]}/stroke', f'{label}: stroke {found["width"]:g} mm, '
                                                          f'expected {area["width"]:g} mm')
    # Pieces come last, so that a drawing inside the area has claimed its own shape. Equal
    # areas share their pieces, as equal drawings share one shape.
    claimed = []
    for area, label in apart:
        pieces = pieces_of(area, remaining + claimed) if area.get('holed') else []
        claimed += [piece for piece in pieces if any(piece is shape for shape in remaining)]
        if not pieces:
            cell.differ(losses, area['path'],
                        f'{label} at {where(*area["outline"].bounds()[:2])} is missing')
        remaining = [shape for shape in remaining if all(shape is not p for p in pieces)]
    for shape in compared(remaining):
        cell.wrong.append(f'filled shape on {shape["layer"]} at '
                          f'{where(*shape["outline"].bounds()[:2])} is extra')
    return cell


def source_text(source, path):
    """The text of the source board that became the document's text at `path`, or None."""
    if source is None:
        return None
    match = re.fullmatch(r'/boards/[^/]+/texts/text-([0-9]+)', path)
    texts = source['board'].get('texts', [])
    return texts[int(match[1])] if match and int(match[1]) < len(texts) else None


def in_frame(text, spot):
    """Where the anchor of a source text lies from `spot`, in the text's own frame."""
    turn = math.radians(-text['rotation_deg'])
    x, y = text['at']['x'] - spot[0], text['at']['y'] - spot[1]
    x, y = (x * math.cos(turn) - y * math.sin(turn), x * math.sin(turn) + y * math.cos(turn))
    return -x if text['mirrored'] else x, y


def placement_differences(source, lines, read, ink):
    """How far the letters KiCad draws lie from where the source's letters start, in words. We
    check only what we have a rule for: a stroke text in one of Altium's fonts that stands in a
    frame or on its baseline with its left end at the position, and a TrueType text in a frame."""
    frame, font = source.get('frame'), source['font']
    across = source['anchor']['horizontal']
    up = source['anchor']['vertical']
    if source.get('knockout') or source.get('line_pitch') is not None \
            or (source['wrap_width'] is not None) != (frame is not None):
        return []
    stroke, truetype = font.get('Stroke'), font.get('TrueType')
    if stroke is not None:
        if stroke['font'] not in ('Default', 'SansSerif', 'Serif') or stroke['width'] <= 0:
            return []
        if not frame and (up, across) != ('Baseline', 'Left'):
            return []
    elif truetype is None or not frame:
        return []
    # KiCad saves no pen of its own choosing; it then draws an eighth of the height.
    pen = 0.0
    if stroke is not None:
        pen = min(read['thickness'] or read['height'] / 8, read['height'] / 4)
    found = [item for item in ink if item['text'] == read['text']
             and math.dist(item['at'], read['at']) <= TOLERANCE]
    if not found:
        return ['KiCad draws no such text']
    box = found[0]
    left, right = box['left'] + pen / 2, box['right'] - pen / 2
    bottom, top = box['bottom'] + pen / 2, box['top'] - pen / 2
    x, y = in_frame(source, read['at'])
    # A stroke frame holds its pen one width inside its edges, and may reach past its width.
    inset = stroke['width'] if stroke is not None and frame else 0.0
    extension = frame['extension'] if frame else 0.0
    wanted = []
    if across == 'Left':
        wanted.append(('left end', left, x + inset))
    elif across == 'Right':
        wanted.append(('right end', right, x + extension - inset))
    else:
        wanted.append(('middle', (left + right) / 2, x + extension / 2))
    # Capitals alone show the baseline and the cap height of a stroke text; the ink of an
    # outline font is what Altium anchors, whatever the letters.
    if truetype is not None or all(line.strip() and set(line) <= CAPITALS for line in lines):
        if up == 'Baseline':
            wanted.append(('first baseline', top - source['height'], y))
        elif up == 'Bottom':
            wanted.append(('bottom', bottom, y + inset))
        elif up == 'Top':
            wanted.append(('top', top, y - inset))
        else:
            wanted.append(('middle height', (top + bottom) / 2, y))
    tolerance = STROKE_PLACE_TOLERANCE if stroke is not None else TRUETYPE_PLACE_TOLERANCE
    return [f'{word} {got - want:+.4f} mm from the source\'s' for word, got, want in wanted
            if not near(got, want, tolerance)]


def shown_lines(text):
    """The words without the spaces at the end of each line and the empty lines at the end,
    which show nothing."""
    return '\n'.join(line.rstrip() for line in text.split('\n')).rstrip()


def compare_source_text(cell, text, read, source, ink, losses, lacking=frozenset()):
    """A written text against the board it came from: its letters, the lines of its frame, and,
    given KiCad's ink, the place where its letters start."""
    label, path = text['label'], text['path']
    if text['expression']:
        return
    frame = source.get('frame')
    wanted = '\n'.join(frame['lines']) if frame else source['content']
    # A break of a frame stands where a space may stand, and drops no letter.
    if ''.join(wanted.split()) != ''.join(source['content'].split()):
        cell.differ(losses, f'{path}/text', f'{label}: the frame\'s lines {wanted!r} do not '
                                            f'hold the source\'s {source["content"]!r}')
    if shown_lines(read['text']) != shown_lines(wanted):
        cell.differ(losses, f'{path}/text',
                    f'{label}: {read["text"]!r}, the source shows {wanted!r}')
    elif ink is not None and read['face'] in lacking:
        # The letters of another font start and end elsewhere.
        reason = f'KiCad has no font {read["face"]!r}'
        cell.unmeasured[reason] = cell.unmeasured.get(reason, 0) + 1
    elif ink is not None:
        for words in placement_differences(source, wanted.split('\n'), read, ink):
            cell.differ(losses, f'{path}/position', f'{label}: {words}')


def compare_texts(expected, actual, losses, source=None, ink=None, source_losses=None,
                  lacking=frozenset(), settings=None):
    """`source` is the source board's file, `ink` what KiCad draws, and `source_losses` the notes
    of the document and the writer; without them we compare with the document alone. `lacking`
    holds the fonts that KiCad draws another font in place of."""
    cell = Cell(len(expected))
    pairs, missing, extra = pair(expected, actual, lambda t: t['at'], TOLERANCE,
                                 lambda t, r: (t['text'] == r['text']) * 4
                                 + (t['layer'] == r['layer']) * 2 + same_part(t, r))
    for text, read in pairs:
        label, path = text['label'], text['path']
        original = source_text(source, path)
        if original is not None:
            compare_source_text(cell, text, read, original, ink, source_losses or losses,
                                lacking)
        compare_part(cell, text, read, label, losses)
        compare_lock(settings or cell, text, read, label, losses)
        if text['text'] != read['text']:
            cell.differ(losses, f'{path}/{"expression" if text["expression"] else "text"}',
                        f'{label}: {read["text"]!r}, expected {text["text"]!r}')
        if text['layer'] and text['layer'] != read['layer']:
            cell.differ(losses, f'{path}/layer',
                        f'{label}: on {read["layer"]}, expected {text["layer"]}')
        if not near((text['turn'] - read['turn'] + 180) % 360, 180):
            cell.differ(losses, f'{path}/rotation', f'{label}: turned {read["turn"]:g}, expected '
                                                    f'{text["turn"]:g} degrees')
        if not near(text['height'], read['height']):
            cell.differ(losses, f'{path}/size', f'{label}: {read["height"]:g} mm high, expected '
                                                f'{text["height"]:g} mm')
        if text['justify'] != read['justify']:
            words = [' '.join(sorted(item['justify'])) or 'center' for item in (read, text)]
            cell.differ(losses, f'{path}/anchor', f'{label}: {words[0]}, expected {words[1]}')
        if text['knockout'] != read['knockout']:
            cell.differ(losses, f'{path}/knockout', f'{label}: another knockout')
        # Without a width of their own the letters are as wide as they are high.
        wide = text.get('wide')
        if 'width' in read and not near(read['width'], read['height'] if wide is None else wide):
            cell.differ(losses, f'{path}/size', f'{label}: letters {read["width"]:g} mm wide and '
                                                f'{read["height"]:g} mm high')
        if text.get('thickness') is not None and read.get('thickness') is not None \
                and not near(text['thickness'], read['thickness']):
            cell.differ(losses, f'{path}/pen_width', f'{label}: a pen of {read["thickness"]:g} mm, '
                                                     f'expected {text["thickness"]:g} mm')
        for field in ('bold', 'italic'):
            if field in read and text.get(field, False) != read[field]:
                cell.differ(losses, f'{path}/{field}',
                            f'{label}: {"" if read[field] else "not "}{field}')
        if 'face' in read and text.get('face') != read['face']:
            cell.differ(losses, f'{path}/font', f'{label}: font {read["face"]}, '
                                                f'expected {text.get("face")}')
    for text in missing:
        cell.differ(losses, text['path'], f'{text["label"]} is missing')
    for read in compared(extra):
        cell.wrong.append(f'text {read["text"]!r} at {where(*read["at"])} is extra')
    return cell


def unjoined_layers(wanted, read):
    """The layers where the document has a ring, and copper of the net touches it in the file
    without being joined. No loss note explains that."""
    return sorted(layer for layer in read.get('unjoined', ())
                  if wanted.get(layer, {}).get('state') == 'shape')


def without_plane_rings(wanted, read):
    """The copper of a via or pad in the file, less the rings where the document has none and that
    lie inside plane copper of the same net. Such a ring adds no copper."""
    return {layer: outlines for layer, outlines in read['copper'].items()
            if not (layer in read.get('covered', ())
                    and wanted.get(layer, {}).get('state') == 'none')}


def compare_vias(expected, actual, losses, settings=None):
    cell = Cell(len(expected))
    pairs, missing, extra = pair(expected, actual, lambda v: v['at'], TOLERANCE,
                                 lambda v, r: (v['layers'] == r['layers']) * 2
                                 + (v['type'] == r['type']))
    for via, read in pairs:
        if via['type'] != read['type']:
            cell.differ(losses, f'{via["path"]}/via_type',
                        f'{via["label"]}: {read["type"]}, expected {via["type"]}')
        if via['layers'] != read['layers']:
            cell.differ(losses, f'{via["path"]}/span',
                        f'{via["label"]}: from {to(read["layers"])}, expected '
                        + (to(via['layers']) if via['layers'] else 'an unknown span'))
        compare_net_name(cell, via, read, via['label'], losses)
        compare_lock(settings or cell, via, read, via['label'], losses)
        drawn = without_plane_rings(via['copper'], read)
        for field, text in copper_differences(via['copper'], drawn):
            cell.differ(losses, f'{via["path"]}/padstack/{field}', f'{via["label"]}: {text}')
        for layer in unjoined_layers(via['copper'], read):
            cell.wrong.append(f'{via["label"]}: not joined to copper on {layer}')
    for via in missing:
        cell.differ(losses, via['path'], f'{via["label"]} is missing')
    for read in extra:
        cell.wrong.append(f'via at {where(*read["at"])} is extra')
    return cell


def opening_difference(layer, said, pad, read):
    """The path in the padstack and the text of what is different in one opening, or None."""
    is_open = layer in read['open']
    mask = layer.endswith('.Mask')
    margin = read['mask_margin' if mask else 'paste_margin']
    path = f'{said["field"]}/{said["id"]}'
    if said['outlines'] is not None:
        # An opening of its own shape: a drawing in the part, or the pad's own copper.
        drawn = read['drawn'][layer] if mask else []
        used = [next((d for d in drawn if outline_difference(outline, d) is None), None)
                for outline in said['outlines']]
        if said['outlines'] and None not in used and not is_open:
            return None
        copper = read['copper'].get(f'{layer[0]}.Cu', [])
        if is_open and near(margin, 0) and not outlines_difference(said['outlines'], copper):
            return None
        return path, f'{layer}: not the opening of its own shape'
    if is_open != said['open']:
        # The writer puts the note for the paste of a pad with a hole at the layer.
        if not mask and pad['drilled']:
            path = f'layers/{said["id"]}'
        return path, f'{layer} is {"open" if is_open else "closed"}'
    if not is_open:
        return None
    if said['margin'] is None:
        return f'{path}/absolute', f'{layer}: unknown margin became {margin:g} mm'
    if not near(said['margin'], margin):
        return f'{path}/absolute', f'{layer}: margin {margin:g} mm, expected {said["margin"]:g} mm'
    ratio = 0.0 if mask else read.get('paste_ratio', 0.0)
    if not near(said['ratio'] or 0.0, ratio):
        return f'{path}/ratio', f'{layer}: ratio {ratio:g}, expected {said["ratio"] or 0:g}'
    return None


def split_pads(expected, actual):
    """The unplated pads with copper on the two outer faces that the file holds as two: the hole
    with the front copper, and a pad without a hole on the back with the same part, number, net,
    and copper as the document's. As (pad, the hole's pad, the back pad)."""
    found, used = [], set()
    holes, backs = {}, {}
    for read in actual:
        if read['kind'] == 'np_thru_hole' and set(read['copper']) == {'F.Cu'}:
            holes.setdefault(read['ref'], []).append(read)
        elif read['kind'] == 'smd' and not read['drilled'] and set(read['copper']) == {'B.Cu'}:
            backs.setdefault(read['ref'], []).append(read)
    for pad in expected:
        shaped = {name for name, said in pad['copper'].items() if said['state'] != 'none'}
        if not (pad['bare'] and pad['drilled'] and shaped == {'F.Cu', 'B.Cu'}):
            continue
        number = pad['number'] or ''
        # KiCad's own saved copy has no number on the hole.
        for hole in holes.get(pad['ref'], []):
            if id(hole) in used or hole['number'] not in ('', number) \
                    or math.dist(hole['at'], pad['hole']) > TOLERANCE:
                continue
            back = next((read for read in backs.get(pad['ref'], [])
                         if id(read) not in used and read['number'] == number
                         and read['net'] == hole['net']
                         and not copper_differences({'B.Cu': pad['copper']['B.Cu']},
                                                    read['copper'])), None)
            if back:
                used.update((id(hole), id(back)))
                found.append((pad, hole, back))
                break
    return found


# What the document calls each way of KiCad's `zone_connect` to join a pad to a zone.
PAD_JOINS = {'none': '0', 'relief': '1', 'solid': '2'}


def compare_pad_settings(cell, pad, read, label, losses):
    """How zones join one pad, its clearance, and its lock. KiCad has one way for each pad, on
    all of its layers, so where the document has several the writer notes the loss. KiCad's saved
    copy leaves out a spoke angle that is the usual one for the pad: 45 degrees for a round one
    and 90 degrees for the others (a board of our own, saved by KiCad 10.0.9)."""
    compare_lock(cell, pad, read, label, losses)
    said, node = pad.get('pad') or {}, read.get('node')
    if node is None:
        return
    path, stack = f'{pad["path"]}/padstack', said.get('padstack') or {}
    ways = list((stack.get('thermal') or {}).values())
    way = ways[0] if ways and all(other == ways[0] for other in ways) else {}
    join = PAD_JOINS.get(way.get('mode'))
    if way.get('mode') == 'inherit':
        join = '3' if said.get('attributes', {}).get('kicad.zone_connect') == '3' else None
    angle = value(node, 'thermal_bridge_angle')
    if angle is None and node[3] != 'custom':
        angle = 45 if node[3] == 'circle' else 90
    for field, wanted, got in (
            ('thermal/mode', join, value(node, 'zone_connect')),
            ('thermal/spoke_width', way.get('spoke_width'), value(node, 'thermal_bridge_width')),
            ('thermal/spoke_angle', way.get('spoke_angle'), angle),
            ('thermal/gap', way.get('gap'), value(node, 'thermal_gap')),
            ('clearance', stack.get('clearance'), value(node, 'clearance'))):
        if wanted is None:
            continue
        cell.compared += 1
        if got is None and field == 'thermal/spoke_angle':
            continue
        if got is None or not near(float(wanted), float(got)):
            # The writer notes the way as a whole.
            cell.differ(losses, f'{path}/{field}', f'{label}: {field} {got}, expected {wanted}')
    if ways and not way:
        cell.compared += 1
        cell.differ(losses, f'{path}/thermal', f'{label}: joined in one way on all its layers')


def compare_pads(expected, actual, losses, settings=None):
    cell = Cell(len(expected))
    for _, hole, back in split_pads(expected, actual):
        hole.update(copper={**hole['copper'], **back['copper']}, open=hole['open'] | back['open'],
                    number=back['number'], back=back)
        actual = [read for read in actual if read is not back]

    def spot(copper, hole):
        """The middle of the top copper. Without copper, the hole."""
        for _, outlines in sorted(copper.items(), key=lambda item: item[0] != 'F.Cu'):
            if outlines:
                boxes = [outline.bounds() for outline in outlines]
                return tuple((min(b[i] for b in boxes) + max(b[i + 2] for b in boxes)) / 2
                             for i in (0, 1))
        return hole

    for pad in expected:
        pad['spot'] = spot({name: said['outlines'] for name, said in pad['copper'].items()},
                           pad['hole'])
    for read in actual:
        read['spot'] = spot(read['copper'], read['at'])

    def score(pad, read):
        layers = {name for name, said in pad['copper'].items() if said['outlines']}
        drawn = without_plane_rings(pad['copper'], read)
        return ((pad['ref'] == read['ref']) * 4 + ((pad['number'] or '') == read['number']) * 2
                + (layers == set(drawn)) * 8
                + (not copper_differences(pad['copper'], drawn)))

    pairs, missing, extra = pair(expected, actual, lambda p: p['spot'], TOLERANCE, score)
    for pad, read in pairs:
        if read['hole_alone'] and not any(said['outlines'] for said in pad['copper'].values()):
            read['copper'] = {}
        label, path = f'{pad["label"]} at {where(*pad["at"])}', pad['path']
        compare_net_name(cell, pad, read, label, losses)
        compare_pad_settings(settings or cell, pad, read, label, losses)
        if pad['ref'] != read['ref']:
            cell.differ(losses, f'{path}/owner', f'{label}: part {read["ref"] or "without a name"}')
        if pad['number'] != read['number']:
            cell.differ(losses, f'{path}/number', f'{label}: number {read["number"] or "empty"}, '
                                                  f'expected {expected_number(pad["number"])}')
        if pad['split'] and not read.get('whole'):
            cell.differ(losses, f'{path}/padstack/layers', f'{label}: one pad became two')
        if not all(near(a, b) for a, b in zip(pad['at'], read['at'])):
            cell.differ(losses, f'{path}/position', f'{label}: its center is at '
                                                    f'{where(*read["at"])}')
        drawn = without_plane_rings(pad['copper'], read)
        if pad['bare'] and read['inside_hole']:
            # KiCad's saved copy puts such a pad on every layer, where it is drilled away too.
            drawn = {layer: outlines for layer, outlines in drawn.items()
                     if pad['copper'].get(layer, {}).get('state') != 'none'}
        for field, text in copper_differences(pad['copper'], drawn):
            cell.differ(losses, f'{path}/padstack/{field}', f'{label}: {text}')
        for layer in unjoined_layers(pad['copper'], read):
            cell.wrong.append(f'{label}: not joined to copper on {layer}')
        for layer, said in pad['openings'].items():
            # A pad written as two keeps the back's own margins on the back.
            face = read.get('back', read) if layer.startswith('B.') else read
            difference = opening_difference(layer, said, pad, face)
            if difference:
                cell.differ(losses, f'{path}/padstack/{difference[0]}', f'{label}: {difference[1]}')
    for pad in missing:
        cell.differ(losses, pad['path'], f'{pad["label"]} at {where(*pad["at"])} is missing')
    for read in extra:
        cell.wrong.append(f'pad {read["ref"]} {read["number"]}'.rstrip()
                          + f' at {where(*read["at"])} is extra')
    return cell


# --- Mask and paste openings ----------------------------------------------------------------

GERBER_WORD = re.compile(r'(?:G0?([0-9]+))?(?:X([+-]?[0-9]+))?(?:Y([+-]?[0-9]+))?'
                         r'(?:I([+-]?[0-9]+))?(?:J([+-]?[0-9]+))?(?:D0?([0-9]+))?\*')
APERTURE = re.compile(r'%ADD([0-9]+)([CRO]),([0-9.]+)(?:X([0-9.]+))?\*%')


def opening_of(outline, chordal=False, flash=False):
    """One opening KiCad plots: its bounds, area, and length of edge."""
    return {'bounds': outline.bounds(), 'area': abs(outline.area), 'chordal': chordal,
            'flash': flash}


def parse_gerber(text):
    """The openings of a Gerber file that KiCad writes without aperture macros: each flash, each
    region contour, and each filled circle, which it draws as a ring as wide as its radius. Other
    strokes are drawings and texts; the saved board holds those."""
    if '%FSLAX46Y46*%' not in text or '%MOMM*%' not in text:
        raise ParseError('a Gerber file that is not in millimeters with six decimals')
    apertures, found, contour, ring = {}, [], [], []
    at, mode, aperture, region, arcs = (0.0, 0.0), 1, None, False, False

    def finish():
        nonlocal contour, arcs
        if contour:
            outline = Outline()
            for step in contour:
                if len(step) == 2:
                    outline.line(*step)
                else:
                    outline.arc(*step)
            left, low, right, high = outline.bounds()
            if min(right - left, high - low) > NOTHING:
                found.append(opening_of(outline, chordal=not arcs and len(contour) > 8))
        contour, arcs = [], False

    for number, line in enumerate(text.splitlines(), 1):
        line = line.strip()
        if not line or line.startswith(('G04', '%TF', '%TA', '%TO', '%TD')) or line in (
                '%FSLAX46Y46*%', '%MOMM*%', '%LPD*%', 'M02*', 'G75*'):
            continue
        defined = APERTURE.fullmatch(line)
        if defined:
            code, kind, first, second = defined.groups()
            apertures[int(code)] = kind, float(first), float(second or first)
            continue
        if line in ('G36*', 'G37*'):
            finish()
            region = line == 'G36*'
            continue
        word = GERBER_WORD.fullmatch(line)
        if not word or not any(word.groups()):
            raise ParseError(f'Gerber line {number}: unknown: {line}')
        g, x, y, i, j, d = (None if v is None else int(v) for v in word.groups())
        if g in (1, 2, 3):
            mode = g
        elif g is not None:
            raise ParseError(f'Gerber line {number}: unknown code: {line}')
        if d is None:
            if x is not None or y is not None:
                raise ParseError(f'Gerber line {number}: a place without an operation: {line}')
            continue
        if d >= 10:
            aperture = apertures.get(d)
            if aperture is None:
                raise ParseError(f'Gerber line {number}: no aperture {d}')
            continue
        end = (at[0] if x is None else x / 1e6, at[1] if y is None else y / 1e6)
        if d == 1:
            if mode == 1:
                step = (at, end)
            else:
                center = at[0] + (i or 0) / 1e6, at[1] + (j or 0) / 1e6
                start = math.atan2(at[1] - center[1], at[0] - center[0])
                stop = math.atan2(end[1] - center[1], end[0] - center[0])
                turn = (stop - start) % (2 * math.pi) if mode == 3 else -(
                    (start - stop) % (2 * math.pi))
                if at == end:
                    turn = 2 * math.pi if mode == 3 else -2 * math.pi
                step = (center, math.dist(at, center), start, turn)
            if region:
                contour.append(step)
                arcs = arcs or len(step) == 4
            elif len(step) == 4:
                if ring and not near(math.dist(ring[0], step[0]), 0):
                    ring = []
                ring = [step[0], (ring[1] if ring else 0.0) + abs(step[3])]
                width = aperture[1] if aperture else 0.0
                if ring[1] >= 2 * math.pi - 1e-3 and step[1] <= width / 2 + TOLERANCE:
                    disc = Outline()
                    disc.disc(step[0], step[1] + width / 2)
                    found.append(opening_of(disc))
                    ring = []
        elif d == 2:
            if region:
                finish()
        elif d == 3:
            if aperture is None or region:
                raise ParseError(f'Gerber line {number}: a flash without an aperture')
            kind, width, height = aperture
            if kind == 'C':
                outline = Outline()
                outline.disc(end, width / 2)
            else:
                radius = dict.fromkeys(CORNERS, min(width, height) / 2) if kind == 'O' else None
                outline = closed(rectangle(width, height, radius),
                                 lambda u, v, end=end: (u + end[0], v + end[1]))
            # KiCad plots an opening that a negative margin leaves nothing of a nanometer wide.
            if min(width, height) > NOTHING:
                found.append(opening_of(outline, flash=True))
        else:
            raise ParseError(f'Gerber line {number}: unknown operation: {line}')
        at = end
    return found


def convex(outline):
    """Whether an outline turns one way only."""
    edges = [(bx - ax, by - ay) for (ax, ay), (bx, by) in outline.chords
             if math.dist((ax, ay), (bx, by)) > TOLERANCE / 100]
    turns = [a * d - b * c for (a, b), (c, d) in zip(edges, edges[1:] + edges[:1])]
    return all(t >= -ROUNDING for t in turns) or all(t <= ROUNDING for t in turns)


ROUND_FAMILY = ('circle', 'oval', 'rectangle', 'rounded_rectangle')


def wanted_opening(layer_shape, place, margin, ratio=0.0):
    """The opening a margin around one copper shape makes: every point within the margin of the
    copper, or, for a negative one, every point that far inside it. A ratio adds that share of the
    shape's size along each axis. Where that makes the two margins differ, the corners keep their
    ratio; where they are equal, as on a square pad, the corner radius grows or shrinks by the
    margin, as KiCad 10.0.9 plots its paste.
    None when we cannot say, and an empty dictionary when nothing is left."""
    outlines = shape_outlines(layer_shape, place)
    if not outlines:
        return None
    shape = layer_shape['shape']
    kind = shape['type']
    if ratio and kind not in ROUND_FAMILY:
        return None
    if kind in ROUND_FAMILY:
        if kind == 'circle':
            size = {'diameter': shape['diameter'] * (1 + 2 * ratio) + 2 * margin}
            if size['diameter'] <= NOTHING:
                return {}
            grown = shape_outlines({**layer_shape, 'shape': {**shape, **size}}, place)[0]
        else:
            width, height = shape['width'], shape['height']
            short = min(width, height)
            radius = 0.0
            if kind == 'oval':
                radius = short / 2
            elif kind == 'rounded_rectangle':
                # `ratio` is the margin's, not the corners'.
                share = shape.get('corner_radius_ratio')
                radius = shape.get('corner_radius') if share is None else share * short
                if radius is None:
                    return None
            # The margin of both axes, which a square shape has: see below for the others.
            total = margin + ratio * width
            round_by = {}
            for name in CORNERS:
                own = radius if shape.get('corners') is None or name in shape['corners'] else 0.0
                round_by[name] = max(own + total, 0.0) if own > 0 or total > 0 else 0.0
            width = width * (1 + 2 * ratio) + 2 * margin
            height = height * (1 + 2 * ratio) + 2 * margin
            if min(width, height) <= NOTHING:
                return {}
            if ratio and short > 0 and not near(shape['width'], shape['height']):
                share = min(width, height) / short
                round_by = {name: radius * share if shape.get('corners') is None
                            or name in shape['corners'] else 0.0 for name in CORNERS}
            offset, turn = layer_shape.get('offset') or {}, layer_shape.get('rotation', 0.0)

            def on_board(x, y):
                x, y = turned(x, y, turn)
                return place(x + offset.get('x', 0.0), y + offset.get('y', 0.0))

            grown = closed(rectangle(width, height, round_by), on_board)
        area = abs(grown.area)
        return {'bounds': grown.bounds(), 'area': (area, area), 'length': grown.length,
                'inside': False}
    return around(outlines, margin)


def around(outlines, margin):
    """`wanted_opening` for outlines we cannot offset exactly: the bounds and the range of area."""
    boxes = [outline.bounds() for outline in outlines]
    bounds = [min(b[0] for b in boxes), min(b[1] for b in boxes),
              max(b[2] for b in boxes), max(b[3] for b in boxes)]
    areas = [abs(outline.area) for outline in outlines]
    area, length = sum(areas), sum(outline.length for outline in outlines)
    grown = area + length * margin + math.pi * margin * margin
    if margin > 0:
        exact = len(outlines) == 1 and convex(outlines[0])
        ranges = (grown, grown) if exact else (max(areas), grown)
    elif margin < 0:
        ranges = (area + length * margin, area + length * margin + 8 * margin * margin)
    else:
        ranges = (area if len(areas) == 1 else max(areas), area)
    if margin > 0:
        bounds = [bounds[0] - margin, bounds[1] - margin, bounds[2] + margin, bounds[3] + margin]
    return {'bounds': tuple(bounds), 'area': ranges, 'length': length, 'inside': margin < 0,
            'chords': margin > 0}


def mid_of(bounds):
    return (bounds[0] + bounds[2]) / 2, (bounds[1] + bounds[3]) / 2


def size_text(bounds):
    return f'{bounds[2] - bounds[0]:.3f} by {bounds[3] - bounds[1]:.3f} mm'


def same_opening(want, got):
    """Whether KiCad's opening has the place, size, and area that we want."""
    loose = got['chordal']
    tolerance = CHORD if loose else TOLERANCE
    if want['inside']:
        fits = (all(got['bounds'][i] >= want['bounds'][i] - tolerance for i in (0, 1))
                and all(got['bounds'][i] <= want['bounds'][i] + tolerance for i in (2, 3))
                and all(near(a, b, tolerance)
                        for a, b in zip(mid_of(got['bounds']), mid_of(want['bounds']))))
    else:
        fits = all(near(a, b, tolerance) for a, b in zip(got['bounds'], want['bounds']))
    slack = AREA_TOLERANCE + want['length'] * (CHORD if loose else GRID)
    if want.get('chords'):
        # Chords for a rounded corner fall short of the arc, never beyond it.
        x, y, right, top = got['bounds']
        low_x, low_y, high_x, high_y = want['bounds']
        fits = all(-tolerance <= inward <= CHORD + tolerance for inward in
                   (x - low_x, y - low_y, high_x - right, high_y - top))
        return (fits and want['area'][0] - slack - want['length'] * CHORD <= got['area']
                <= want['area'][1] + slack)
    return fits and want['area'][0] - slack <= got['area'] <= want['area'][1] + slack


def opening_item(layer, said, path, label, at, extra=()):
    """One face of one pad or via: what is wanted there, and the fields a note may name."""
    field = f'{path}/padstack/{said["field"]}/{said["id"]}'
    return {'layer': layer, 'label': f'{label} on {layer}', 'at': at, 'field': field,
            'paths': [field, *extra], 'want': None, 'closed': not said['open'], 'problem': None}


def margin_item(item, said, layer_shape, place):
    """Fills in what a margin around the copper asks for."""
    if said['margin'] is None:
        item.update(field=f'{item["field"]}/absolute', problem='the margin is unknown')
    elif said['ratio'] and layer_shape['shape']['type'] not in ROUND_FAMILY:
        item.update(field=f'{item["field"]}/ratio', problem='no margin by ratio')
    else:
        item.update(field=f'{item["field"]}/absolute')
    item['paths'] = [item['field'], *item['paths'][1:]]
    want = wanted_opening(layer_shape, place, said['margin'] or 0.0, said['ratio'] or 0.0)
    if want == {}:
        item['closed'] = True
    else:
        item['want'] = want


def neutral_openings(board_id, board):
    """What KiCad should open on the mask and paste layers over each pad and via, and the holes
    over which it may open the hole alone."""
    items, holes = [], []
    for pad in with_spot(neutral_pads(board_id, board)):
        for layer in OPENING_LAYERS:
            said = pad['openings'].get(layer)
            if said is None:
                if pad['bare'] and layer.endswith('.Mask'):
                    # The opening is at most as large as the hole.
                    hole = wanted_opening(pad['bore'], pad['place'], 0.0) if pad['bore'] else None
                    bounds = hole['bounds'] if hole else None
                    holes.append((layer, pad['hole'], bounds))
                continue
            face = f'{layer[0]}.Cu'
            used = pad['shapes'].get(face) or next(iter(pad['shapes'].values()), None)
            # Without copper, the margin is around the hole.
            around_hole = used[1] if used else pad['bore']
            extra = [f'{pad["path"]}/padstack/layers/{used[0]}'] if used else []
            extra.append(f'{pad["path"]}/padstack/layers/{said["id"]}')
            item = opening_item(layer, said, pad['path'], pad['label'], pad['spot'], extra)
            if said['open'] and said['outlines'] is not None:
                for outline in said['outlines']:
                    want = around([outline], 0.0)
                    items.append({**item, 'at': mid_of(want['bounds']), 'want': want})
                if said['outlines']:
                    continue
                item['problem'] = 'a shape we cannot compare'
            elif said['open'] and around_hole:
                margin_item(item, said, around_hole, pad['place'])
                if item['want']:
                    item['at'] = mid_of(item['want']['bounds'])
            elif said['open']:
                item['problem'] = 'no copper to put the margin around'
            items.append(item)
    for via_id, via in board.get('vias', {}).items():
        x, y = via['position']['x'], via['position']['y']
        span = via.get('span')
        ends = [copper_name(board, span[end]) for end in ('start', 'end')] if span else None
        shapes = {copper_name(board, layer_id): layer_shape
                  for layer_id, layer_shape in via['padstack'].get('layers', {}).items()
                  if board['layers'][layer_id]['kind'] == 'copper'
                  and layer_shape['state'] == 'shape'}
        path = f'/boards/{board_id}/vias/{via_id}'
        for side, face, end in (('top', 'F', 0), ('bottom', 'B', 1)):
            # A via opens no mask on a face it does not reach.
            if ends and ends[end] != f'{face}.Cu':
                continue

            def place(dx, dy, x=x, y=y):
                return x + dx, y + dy

            said = opening(board, via['padstack'], 'solder_mask', side, place)
            if said is None:
                continue
            item = opening_item(f'{face}.Mask', said, path, f'via {via_id}', (x, y))
            used = shapes.get(f'{face}.Cu') or next(iter(shapes.values()), None)
            if said['open'] and used and said['outlines'] is None:
                margin_item(item, said, used, place)
            elif said['open']:
                item['problem'] = 'an opening we cannot compare'
            items.append(item)
    return items, holes


def with_spot(expected):
    """`neutral_pads` with the middle of each pad's top copper, or its hole without copper."""
    for pad in expected:
        outlines = next((said['outlines'] for name, said in
                         sorted(pad['copper'].items(), key=lambda item: item[0] != 'F.Cu')
                         if said['outlines']), None)
        pad['spot'] = pad['hole']
        if outlines:
            pad['spot'] = mid_of(around(outlines, 0.0)['bounds'])
    return expected


def drawn_openings(wanted, filled):
    """The filled drawings of a board file whose plots are no extra openings: those of the board,
    and those of a part that are drawings of the document, such as a source's paste artwork."""
    return [(fill['layer'], fill['outline']) for fill in filled
            if not fill['part'] or any(
                area['layer'] == fill['layer'] and area['outline'] is not None
                and outline_difference(area['outline'], fill['outline']) is None
                for area in wanted)]


def compare_openings(items, holes, plotted, drawings, excused, texts, losses):
    """The openings of one kind. `plotted` holds what KiCad plots on each layer, `drawings` the
    comparison of the drawings on these layers in the saved board, `excused` the outlines of
    filled drawings there, and `texts` the layers that have texts or drawings of footprints."""
    cell = Cell(len(items) + drawings.compared)
    cell.wrong += drawings.wrong
    cell.noted += drawings.noted
    grids = {}
    for layer, openings in plotted.items():
        for got in openings:
            x, y = mid_of(got['bounds'])
            grids.setdefault((layer, math.floor(x), math.floor(y)), []).append(got)

    def close(layer, at, reach):
        """The unclaimed openings within `reach` of a point, the nearest first."""
        x, y = math.floor(at[0]), math.floor(at[1])
        found = [got for dx in (-1, 0, 1) for dy in (-1, 0, 1)
                 for got in grids.get((layer, x + dx, y + dy), [])
                 if not got.get('claimed') and math.dist(mid_of(got['bounds']), at) <= reach]
        return sorted(found, key=lambda got: math.dist(mid_of(got['bounds']), at))

    def differ(item, text):
        explained = next((p for p in item['paths'] if losses.cover(p)), item['field'])
        cell.differ(losses, explained, f'{item["label"]} at {where(*item["at"])}: {text}')

    left = []
    for item in items:
        if item['closed']:
            continue
        got = item['want'] and next((got for got in close(item['layer'], item['at'], 0.5)
                                     if same_opening(item['want'], got)), None)
        if got:
            got['claimed'] = True
            if item['problem']:
                differ(item, item['problem'])
        else:
            left.append(item)
    for item in left:
        near_by = close(item['layer'], item['at'], 0.5)
        if not near_by:
            differ(item, item['problem'] or 'no opening')
            continue
        near_by[0]['claimed'] = True
        wanted = size_text(item['want']['bounds']) if item['want'] else 'another'
        differ(item, item['problem']
               or f'an opening of {size_text(near_by[0]["bounds"])}, expected {wanted}')
    # KiCad saves two equal drawings as one but plots what it was given, so one outline stands
    # for every opening of its size in its place. A second one opens nothing more.
    for outline_layer, outline in excused:
        for got in close(outline_layer, mid_of(outline.bounds()), TOLERANCE):
            if all(near(a, b) for a, b in zip(got['bounds'], outline.bounds())):
                got['claimed'] = True
    for item in items:
        near_by = item['closed'] and close(item['layer'], item['at'], TOLERANCE)
        if near_by:
            near_by[0]['claimed'] = True
            differ(item, 'open, expected covered')
    for layer, at, bounds in holes:
        for got in close(layer, at, TOLERANCE):
            slack = CHORD if got['chordal'] else TOLERANCE
            if bounds is None or all(got['bounds'][i + 2] - got['bounds'][i]
                                     <= bounds[i + 2] - bounds[i] + slack for i in (0, 1)):
                got['claimed'] = True
                break
    def lettering(layer, got):
        """Whether an opening can be a letter: `texts` has for each layer the place and reach
        of its texts, or None where anything may be drawn."""
        if layer not in texts:
            return False
        near_texts = texts[layer] if isinstance(texts, dict) else None
        size = max(got['bounds'][i + 2] - got['bounds'][i] for i in (0, 1))
        # A text's entry may end with the size of its largest letter.
        return near_texts is None or any(
            math.dist(mid_of(got['bounds']), at) <= reach and (not limit or size <= limit[0])
            for at, reach, *limit in near_texts)

    for layer, openings in plotted.items():
        for got in openings:
            if not got.get('claimed') and (got['flash'] or not lettering(layer, got)):
                cell.wrong.append(f'opening of {size_text(got["bounds"])} on {layer} at '
                                  f'{where(*mid_of(got["bounds"]))} is extra')
    return cell


def saved_dielectrics(board):
    """The dielectric sheets of a board file, top first. A layer of the stack holds one, and one
    more after each `addsublayer`."""
    sheets = []
    for setup in children(board, 'setup'):
        for stack in children(setup, 'stackup'):
            for layer in children(stack, 'layer'):
                if not str(layer[1]).startswith('dielectric'):
                    continue
                sheets.append({})
                for field in layer[2:]:
                    if field == 'addsublayer':
                        # The layer states its type once, for all of its sheets.
                        sheets.append({k: v for k, v in sheets[-1].items() if k == 'type'})
                    elif isinstance(field, list) and len(field) > 1:
                        sheets[-1][field[0]] = field[1]
    return sheets


def compare_materials(cell, path, label, stratum, sheet, losses):
    """The material and the constants that a dielectric states, against what KiCad saved."""
    material = stratum.get('material')
    if material and sheet.get('material') != material:
        cell.differ(losses, path + '/material',
                    f'{label} is of {sheet.get("material")}, expected {material}')
    kind = stratum.get('dielectric_type')
    if kind and sheet.get('type') != kind:
        cell.differ(losses, path + '/dielectric_type',
                    f'{label} is a {sheet.get("type")}, expected {kind}')
    for field, token in (('dielectric_constant', 'epsilon_r'), ('loss_tangent', 'loss_tangent')):
        wanted = stratum.get(field)
        if wanted is None:
            continue
        found = sheet.get(token)
        if found is None or abs(float(found) - wanted) > 1e-6:
            cell.differ(losses, f'{path}/{field}',
                        f'{label} has {token} {found}, expected {wanted:g}')


def saved_colors(board):
    """The color word of each layer of a board file's stack that has one."""
    colors = {}
    for setup in children(board, 'setup'):
        for stack in children(setup, 'stackup'):
            for layer in children(stack, 'layer'):
                for color in children(layer, 'color'):
                    colors[str(layer[1])] = color[1]
    return colors


def compare_colors(cell, board_id, board, saved, losses):
    """The color words of the solder mask and silkscreen, against what KiCad saved."""
    found = saved_colors(saved)
    appearance = board.get('appearance') or {}
    for key, kind in (('solder_mask', 'Mask'), ('silkscreen', 'SilkS')):
        for side, prefix in (('top', 'F'), ('bottom', 'B')):
            word = ((appearance.get(key) or {}).get(side) or {}).get('source')
            if not word:
                continue
            cell.compared += 1
            name = f'{prefix}.{kind}'
            if found.get(name) != word:
                cell.differ(losses, f'/boards/{board_id}/appearance/{key}/{side}',
                            f'{name} has the color {found.get(name)}, expected {word}')


def states_no_stack(board):
    """Whether the document only lists the copper layers in their order, and says nothing of them
    or of what lies between: one sheet without a layer stands for all the rest. This is the
    document of a source that states no stack."""
    stackup = board.get('stackup') or {}
    strata = stackup.get('strata', [])
    inside = [stratum for stratum in strata if not stratum.get('layer')]
    said = [stackup.get(key) for key in stackup if key not in ('nominal_thickness', 'strata')]
    said += [stratum[key] for stratum in strata for key in stratum if key not in ('id', 'layer')]
    return (len(inside) == 1 and len(strata) > 1
            and all(board['layers'][stratum['layer']]['kind'] == 'copper'
                    for stratum in strata if stratum.get('layer'))
            and all(thing is None or thing is False or thing in ('', {}) for thing in said))


def compare_layer_table(cell, board, copper, job, saved):
    """The copper layers of a file without a stack, by number, order, and shown name."""
    cell.compared += len(copper)
    if job['copper_layers'] != len(copper):
        cell.wrong.append(f'{job["copper_layers"]} copper layers, expected {len(copper)}')
    if not saved:
        return
    names = [copper_name(board, stratum['layer']) for stratum in copper]
    wanted = [(board['layers'][stratum['layer']].get('attributes') or {}).get('shown_name') or name
              for stratum, name in zip(copper, names)]
    table = {entry[1]: entry[3] if len(entry) > 3 and isinstance(entry[3], str) else entry[1]
             for entry in children(saved, 'layers')[0][1:]}
    found = copper_layers(saved)
    if found != names:
        cell.wrong.append(f'the copper layers are {", ".join(found)}, expected '
                          f'{", ".join(map(str, names))}')
        return
    for name, want in zip(names, wanted):
        if table[name] != want:
            cell.wrong.append(f'{table[name]} in place of {want}')


def compare_stackup(board_id, board, job, written, losses, saved=None, stated=False):
    """`written` says whether our file has a stack, and `stated` whether the source's own KiCad
    file is known to have one. A source without a stack gives a file without one: that is right
    when the thickness of the board and its copper layers agree."""
    stackup = board.get('stackup') or {}
    strata = stackup.get('strata', [])
    cell = Cell()
    nominal = stackup.get('nominal_thickness')
    if nominal is not None:
        cell.compared += 1
        if job['thickness'] is None or not near(nominal, job['thickness']):
            cell.wrong.append(f'board thickness {job["thickness"]} mm, expected {nominal:g} mm')
    if not strata:
        return cell
    copper = [s for s in strata
              if s.get('layer') and board['layers'][s['layer']]['kind'] == 'copper']
    if not written:
        if states_no_stack(board) and not stated:
            compare_layer_table(cell, board, copper, job, saved)
        else:
            cell.differ(losses, f'/boards/{board_id}/stackup', 'no stack in the file')
        return cell
    kinds = {'copper': 'Copper', 'solder_mask': 'SolderMask', 'dielectric': 'Dielectric'}
    expected = []
    for i, stratum in enumerate(strata):
        kind = board['layers'][stratum['layer']]['kind'] if stratum.get('layer') else 'dielectric'
        path = f'/boards/{board_id}/stackup/strata/{i}'
        # A note at the list of all sheets says what one of them lacks, not that they are missing.
        if path in losses.paths or kind not in kinds:
            cell.differ(losses, path, f'stratum {i} ({kind.replace("_", " ")}) is missing')
            continue
        name = None
        if kind == 'copper':
            n = next(k for k, s in enumerate(copper) if s is stratum)
            name = 'F.Cu' if n == 0 else 'B.Cu' if n + 1 == len(copper) else f'In{n}.Cu'
            # KiCad's job file has the name the layer shows, when it has one of its own.
            attributes = board['layers'][stratum['layer']].get('attributes') or {}
            name = attributes.get('shown_name') or name
        expected.append((i, path, kinds[kind], name, stratum.get('thickness')))
    cell.compared += len(expected)
    if saved:
        compare_colors(cell, board_id, board, saved, losses)
    if job['copper_layers'] != len(copper):
        cell.wrong.append(f'{job["copper_layers"]} copper layers, expected {len(copper)}')
    # KiCad lists a mask in the job for each mask layer of the board, stack or no stack. A
    # document that states no mask sheet says nothing of them.
    if not any(e[2] == 'SolderMask' for e in expected):
        job = {**job, 'layers': [s for s in job['layers'] if s['type'] != 'SolderMask']}
    kinds_written = [layer['type'] for layer in job['layers']]
    if kinds_written != [e[2] for e in expected]:
        cell.wrong.append(f'{len(kinds_written)} layers ({", ".join(kinds_written)}), expected '
                          f'{len(expected)} ({", ".join(e[2] for e in expected)})')
        return cell
    dielectrics = iter(saved_dielectrics(saved) if saved else [])
    for (i, path, kind, name, thickness), layer in zip(expected, job['layers']):
        label = name or f'{kind} {i}'
        if name and layer['name'] != name:
            cell.wrong.append(f'{layer["name"]} in place of {name}')
        if (thickness is None) != (layer['thickness'] is None) or (
                thickness is not None and not near(thickness, layer['thickness'])):
            cell.differ(losses, path + '/thickness',
                        f'{label} is {layer["thickness"]} mm, expected {thickness} mm')
        if saved and kind == 'Dielectric':
            compare_materials(cell, path, label, strata[i], next(dielectrics, {}), losses)
    return cell


def copper_name(board, layer_id):
    """KiCad's name for a copper layer; None for an inner layer that is not in the stack."""
    side = board['layers'][layer_id].get('side')
    if side in ('top', 'bottom'):
        return 'F.Cu' if side == 'top' else 'B.Cu'
    copper = [s['layer'] for s in (board.get('stackup') or {}).get('strata', [])
              if s.get('layer') and board['layers'][s['layer']]['kind'] == 'copper']
    return f'In{copper.index(layer_id)}.Cu' if layer_id in copper else None


def outline_difference(wanted, got):
    """What is different between two outlines, or None. KiCad's ring has corners of its own where
    a bridge to a hole starts, so only the corners of the document must be there. A circle of the
    file has no corners: those of the document, where its arcs meet, must lie on it."""
    if abs(abs(wanted.area) - abs(got.area)) > AREA_TOLERANCE + GRID * wanted.length:
        return f'{abs(got.area):.3f} mm2, expected {abs(wanted.area):.3f} mm2'
    if not all(near(a, b) for a, b in zip(wanted.bounds(), got.bounds())):
        return 'another place or size'
    size = TOLERANCE * 4
    grid = {}
    for x, y in got.corners:
        grid.setdefault((math.floor(x / size), math.floor(y / size)), []).append((x, y))
    if got.circle:
        center, radius = got.circle
        for point in wanted.corners:
            if not near(math.dist(center, point), radius):
                return f'no corner at {where(*point)}'
        return None
    for x, y in wanted.corners:
        cx, cy = math.floor(x / size), math.floor(y / size)
        if not any(near(x, u) and near(y, v) for i in (-1, 0, 1) for j in (-1, 0, 1)
                   for u, v in grid.get((cx + i, cy + j), [])):
            return f'no corner at {where(x, y)}'
    return None


def saved_copper(board_id, board):
    """The copper areas of a board: its copper regions and the current fills of its zones, each
    with a name, its layer and net, the path of its pieces, the path of its net, and the pieces."""
    for region_id, region in board.get('copper_regions', {}).items():
        path = f'/boards/{board_id}/copper_regions/{region_id}'
        yield (f'copper {region_id}', region['layer'], region.get('net'), f'{path}/regions',
               f'{path}/net', region['regions'])
    for zone_id, zone in board.get('zones', {}).items():
        path = f'/boards/{board_id}/zones/{zone_id}'
        fill = zone.get('fill') or {}
        if fill.get('validity') != 'current':
            continue
        for layer_id, pieces in fill.get('regions', {}).items():
            yield (f'fill of zone {zone_id}', layer_id, zone.get('net'),
                   f'{path}/fill/regions/{layer_id}', f'{path}/net', pieces)


def compare_copper(cell, board_id, board, shapes, losses, settings=None):
    """Every piece of copper of every area against the filled shapes of the file."""
    remaining, matched, cut_up = list(shapes), [], []
    regions = {f'/boards/{board_id}/copper_regions/{region_id}/regions': region
               for region_id, region in board.get('copper_regions', {}).items()}
    for name, layer_id, net_of_area, path, net_path, pieces in saved_copper(board_id, board):
        layer = copper_name(board, layer_id)
        state = (net_of_area or {}).get('state', 'unknown')
        net = board['nets'][net_of_area['id']]['net_name'] if state == 'net' else ''
        # The region itself, for its part and its lock. The fill of a zone has neither.
        region = regions.get(path, {})
        part = owner_of(board, region)
        for i, piece in enumerate(pieces):
            cell.compared += 1
            label = f'{name} on {layer or "a layer outside the stack"}'
            wanted = neutral_outline(piece)
            if wanted is None:
                cell.differ(losses, f'{path}/{i}', f'{label}: a curve we cannot compare')
                continue
            # The note on a fill names the region within the fill's layer.
            said = {f'{path}/{i}', f'{path}/regions/{i}'} & losses.pieces
            if said:
                bound = max((losses.bounds.get(p, 0.0) for p in said), default=0.0)
                cut_up.append((label, layer, net, f'{path}/{i}', wanted, bound))
                continue
            box = wanted.bounds()
            # The shape in the same place, if possible with the same net and outline.
            options = []
            for shape in remaining:
                if shape['layer'] == layer and all(
                        near(a, b) for a, b in zip(box, shape['outline'].bounds())):
                    difference = outline_difference(wanted, shape['outline'])
                    options.append((shape['net'] != net, difference is not None,
                                    shape.get('part', '') != part, len(options), difference,
                                    shape))
            # KiCad saves two equal shapes as one.
            if not options and any(
                    shape['layer'] == layer and shape['net'] == net
                    and outline_difference(wanted, shape['outline']) is None for shape in matched):
                continue
            if not options:
                cell.gone(losses, f'{path}/{i}', f'{label} at {where(*box[:2])} is missing')
                continue
            other_net, _, _, _, difference, shape = min(options, key=lambda option: option[:4])
            remaining = [other for other in remaining if other is not shape]
            matched.append(shape)
            if region:
                area = {'path': path.removesuffix('/regions'), 'part': part,
                        'locked': region.get('locked')}
                compare_lock(settings or cell, area, shape, label, losses)
                compare_part(cell, area, {'part': '', **shape}, label, losses)
            if state == 'unknown':
                cell.unknown_net(losses, net_path,
                                 f'{label}: unknown net became {shape["net"] or "no net"}')
            elif other_net:
                cell.differ(losses, net_path, f'{label}: net {shape["net"] or "none"}, '
                                                   f'expected {net or "none"}')
            if difference:
                items = cell.noted if losses.cover_shape(f'{path}/{i}') else cell.wrong
                items.append(f'{label}: {difference}')
    # Last, so that another area inside a hole of a large one has its own shape already.
    for label, layer, net, path, wanted, bound in cut_up:
        remaining = take_pieces(cell, label, layer, net, path, wanted, bound, remaining, losses)
    return remaining


def take_pieces(cell, label, layer, net, path, wanted, bound, shapes, losses):
    """Judges the shapes within a large area as their union, which must be the area. Returns the
    other shapes. A shape in the area's box is its piece when a point inside the shape lies in
    the area: another area of the same net can lie in a hole or a notch of this one."""
    left, bottom, right, top = wanted.bounds()
    taken, others = [], []
    for shape in shapes:
        piece = False
        if shape['layer'] == layer and shape['net'] == net:
            box = shape['outline'].bounds()
            piece = (box[0] >= left - TOLERANCE and box[1] >= bottom - TOLERANCE
                     and box[2] <= right + TOLERANCE and box[3] <= top + TOLERANCE)
        if piece:
            point = point_within(shape['outline'])
            piece = point is None or inside(wanted, point)
        (taken if piece else others).append(shape)
    if not taken:
        cell.gone(losses, path, f'{label} at {where(left, bottom)} is missing')
        return others
    limit = AREA_TOLERANCE + (GRID + bound) * wanted.length
    outlines = [shape['outline'] for shape in taken]
    # A piece that runs across itself fills what its area takes off again, and the union of all
    # pieces can hide that.
    for outline in outlines:
        # An outline with arcs has its area from the arcs and its union from their chords.
        straight = len(outline.corners) == 2 * len(outline.chords)
        over = union_of([outline])[0] - abs(outline.area) if straight else 0.0
        if over > limit:
            cell.wrong.append(f'{label}: a piece of it at {where(*outline.bounds()[:2])} runs '
                              f'across itself and fills {over:.3f} mm2 more than its area')
    area, both = union_of([wanted])[0], union_of(outlines + [wanted])[0]
    covered = union_of(outlines)[0]
    if both - area > limit or both - covered > limit:
        cell.wrong.append(f'{label}: its pieces cover {covered:.3f} mm2, {both - area:.3f} mm2 '
                          f'of it outside, expected {area:.3f} mm2')
    return others


def compare_copper_drawings(cell, board_id, board, saved, shapes, losses, settings=None):
    """The drawings of the document on copper against the lines of the file and the filled
    shapes that no copper area accounts for. Every other such shape is extra."""
    strokes, fills = neutral_drawings(board_id, board, ('.Cu',))
    drawn, filled = (file_drawings(saved, own_items(board, 'graphics'), ('.Cu',))
                     if saved else ([], []))
    # A part's own filled copper can be a drawing of the document, and is never extra here.
    parts = [{**s, 'uncompared': True} for s in filled if s['part']]
    # A part's lines that are no drawing of the document are compared with the tracks.
    tracks = {id(line) for line in tracks_alone(drawn, strokes, neutral_tracks(board_id, board))
              if line['inside']}
    drawn = [line for line in drawn if id(line) not in tracks]
    loose = [s for s in shapes if not s['net'] and not s.get('part')]
    found = compare_drawings((strokes, fills), (drawn, loose + parts), losses, settings)
    cell.compared += found.compared
    cell.wrong += [text.replace('filled shape on', 'copper on') for text in found.wrong]
    cell.noted += found.noted
    cell.wrong += [f'copper on {shape["layer"]} at {where(*shape["outline"].bounds()[:2])} is extra'
                   for shape in shapes if shape['net'] and not shape.get('part')]
    # Filled copper in a footprint is one of the document's areas or drawings. A footprint's own
    # drawings are not compared.
    if own_items(board, 'graphics'):
        return
    spare = [shape for shape in shapes if shape.get('part')]
    for area in fills:
        if not area['part'] or area['outline'] is None:
            continue
        found = next((shape for shape in spare if shape['layer'] == area['layer']
                      and outline_difference(area['outline'], shape['outline']) is None), None)
        claimed = [found] if found else (pieces_of(area, spare) if area.get('holed') else [])
        spare = [shape for shape in spare if all(shape is not other for other in claimed)]
    cell.wrong += [f'copper on {shape["layer"]} of part {shape["part"]} at '
                   f'{where(*shape["outline"].bounds()[:2])} is extra' for shape in spare]


def compare_zones(board_id, board, written, shapes, losses, saved=None, settings=None):
    """`written` is the net name and layer of each zone layer of the file, as `zone_layers` gives
    them."""
    zones = board.get('zones', {})
    cell = Cell(len(zones))
    remaining = list(written)
    # For each net and layer, how many zones more the file may hold, as the notes on zones
    # written by their boundary regions say.
    split = collections.Counter()
    # Zones of one net and layer look alike here, so the one that is missing is one a note names.
    for zone_id, zone in sorted(
            zones.items(), key=lambda item: losses.cover(f'/boards/{board_id}/zones/{item[0]}')):
        state, _ = net_of(board, zone.get('net'))
        name = board['nets'][zone['net']['id']]['net_name'] if state == 'net' else ''
        path = f'/boards/{board_id}/zones/{zone_id}'
        several = losses.zones.get(f'{path}/boundary', 1)
        layers = zone.get('layers', [])
        wanted = [(f'{path}/layers/{i}', copper_name(board, layer))
                  for i, layer in enumerate(layers)] or [(path, None)]
        for _, layer in wanted:
            split[name, layer] += several - 1
        missing = []
        for layer_path, layer in wanted:
            if (name, layer) in remaining:
                remaining.remove((name, layer))
            else:
                missing.append((layer_path, layer))
        label = f'zone {zone_id} on {name or "no net"}'
        if len(missing) == len(wanted):
            cell.differ(losses, path, f'{label} is missing')
            continue
        for layer_path, layer in missing:
            cell.differ(losses, layer_path,
                        f'{label} is missing on {layer or "a layer outside the stack"}')
    for name, layer in remaining:
        items = cell.noted if split[name, layer] > 0 else cell.wrong
        split[name, layer] -= 1
        items.append(f'a zone on {name or "no net"} is extra' + (f' on {layer}' if layer else ''))
    left = compare_copper(cell, board_id, board, shapes, losses, settings)
    compare_copper_drawings(cell, board_id, board, saved, left, losses, settings)
    if saved:
        compare_boundaries(cell, board_id, board, saved, losses, settings)
        compare_keepouts(cell, board_id, board, saved, losses, settings)
    return cell


# --- Edges: the outline of the board, of a zone, and of a rule area --------------------------

# How far the chords of two drawings of one arc may lie apart.
CHORD_PAIR = 2 * CHORD_ERROR
CHORDED = re.compile(r'(?:chords|straight lines,) at most ([0-9.]+) mm')


def chorded(notes):
    """How far the chords at each path may lie from the arcs, as the writer's notes say."""
    return {path: float(found[1]) for note in notes
            if (found := CHORDED.search(note.get('message', ''))) for path in note['paths']}


def off_edges(chords, others, tolerance):
    """A point of the chords, at most 1 mm from the next one, that lies on none of the others,
    or None."""
    if not others:
        return chords[0][0] if chords else None
    index = Shape(others, filled=True)
    for a, b in chords:
        steps = 2 * max(1, math.ceil(math.dist(a, b)))
        for k in range(steps + 1):
            x, y = (a[0] + (b[0] - a[0]) * k / steps, a[1] + (b[1] - a[1]) * k / steps)
            if not any(segment_distance((x, y), c, d) <= tolerance for c, d in
                       index.near_chords(x - tolerance, y - tolerance, x + tolerance,
                                         y + tolerance)):
                return x, y
    return None


def compare_boundaries(cell, board_id, board, saved, losses, settings=None):
    """The layers, edge, and settings of each zone that the file holds as a zone."""
    written = [zone for zone in children(saved, 'zone') if not children(zone, 'keepout')]
    bounds = losses.bounds
    for zone_id, zone in board.get('zones', {}).items():
        path = f'/boards/{board_id}/zones/{zone_id}'
        # A zone written as its saved copper has no edge in the file, and its note says so.
        if path in losses.paths or not zone.get('boundary'):
            continue
        outlines = [neutral_outline(region) for region in zone['boundary']]
        if None in outlines:
            cell.differ(losses, f'{path}/boundary', f'zone {zone_id}: an edge we cannot compare')
            continue
        want = [chord for outline in outlines for chord in outline.chords]
        holed = any(region.get('holes') for region in zone['boundary'])
        several = len(zone['boundary']) > 1
        tolerance = TOLERANCE + CHORD_PAIR + max(
            (bounds.get(f'{path}/boundary/{i}', 0.0) for i in range(len(outlines))), default=0.0)
        state = (zone.get('net') or {}).get('state')
        net = board['nets'][zone['net']['id']]['net_name'] if state == 'net' else ''
        for layer_id in zone.get('layers', []):
            layer = copper_name(board, layer_id)
            here = [z for z in written
                    if layer in [word for n in children(z, 'layer') + children(z, 'layers')
                                 for word in n[1:]]
                    and (children(z, 'net')[0][-1] if children(z, 'net') else '') == net]
            label = f'zone {zone_id} on {layer}'
            cell.compared += 1
            if not here:
                cell.differ(losses, f'{path}/layers', f'{label}: no zone of its net there')
                continue
            got = [[chord for node in children(z, 'polygon')
                    for chord in file_outline(node).chords] for z in here]
            fits = [i for i, chords in enumerate(got)
                    if off_edges(want, chords, tolerance) is None
                    # A bridge to a hole is an edge of its own.
                    and (holed or several or off_edges(chords, want, tolerance) is None)]
            if not fits:
                # Rings that were joined or merged have edges of their own, and a note says so.
                said = (f'{path}/boundary' in losses.paths
                        or any(f'{path}/boundary/{i}' in losses.paths
                               and f'{path}/boundary/{i}' not in bounds
                               for i in range(len(outlines))))
                (cell.noted if said else cell.wrong).append(f'{label}: another edge')
                continue
            compare_zone_settings(cell, path, label, zone, here[fits[0]], losses)
            compare_zone_fill(settings or cell, path, label, zone, here[fits[0]], losses)


def compare_zone_settings(cell, path, label, zone, written, losses):
    def number(*names):
        node = written
        for name in names[:-1]:
            node = next(iter(children(node, name)), [])
        found = value(node, names[-1])
        return None if found is None else float(found)

    thermal = zone.get('thermal') or {}
    # `yes` joins solid, `no` not at all, and no word by spokes.
    join = {'solid': 'yes', 'none': 'no', 'relief': ''}.get(thermal.get('mode'))
    if join is not None:
        pads = next(iter(children(written, 'connect_pads')), [])
        said = next((word for word in pads[1:] if isinstance(word, str)), '')
        if said != join:
            cell.differ(losses, f'{path}/thermal/mode',
                        f'{label}: pads join {said or "by spokes"}, expected {thermal["mode"]}')
    for field, wanted, got in (
            ('clearance', zone.get('clearance'), number('connect_pads', 'clearance')),
            ('min_width', zone.get('min_width'), number('min_thickness')),
            ('priority', zone.get('priority') or None, number('priority')),
            ('thermal/gap', thermal.get('gap'), number('fill', 'thermal_gap')),
            ('thermal/spoke_width', thermal.get('spoke_width'),
             number('fill', 'thermal_bridge_width'))):
        if wanted is not None and (got is None or not near(wanted, got)):
            cell.differ(losses, f'{path}/{field}', f'{label}: {field} {got}, expected {wanted}')


def compare_zone_fill(cell, path, label, zone, written, losses):
    """The lock of a zone, its hatch, what a refill does with islands, and its corners. With no
    `mode` a zone is solid, and with no `island_removal_mode` a refill removes every island."""
    compare_lock(cell, {**zone, 'path': path}, {'locked': is_yes(written, 'locked')}, label,
                 losses)
    fill = next(iter(children(written, 'fill')), [])
    hatched = value(fill, 'mode') == 'hatch'
    wanted = {'hatched': True, 'solid': False}.get(zone.get('fill_style'))
    if wanted is not None:
        cell.compared += 1
        if wanted != hatched:
            cell.differ(losses, f'{path}/fill_style',
                        f'{label}: {"hatched" if hatched else "solid"}')
    fields = []
    hatch = zone.get('hatch')
    if hatch and wanted and hatched:
        fields += [('hatch/width', hatch['width'], value(fill, 'hatch_thickness')),
                   ('hatch/pitch', hatch['pitch'] - hatch['width'], value(fill, 'hatch_gap')),
                   # The grid is the same after a quarter turn.
                   ('hatch/angle', hatch['angle'] % 90, value(fill, 'hatch_orientation', 0))]
    islands = zone.get('island_removal')
    if islands:
        area = islands.get('min_area')
        mode = 1 if not islands['enabled'] else 0 if area is None else 2
        fields.append(('island_removal', mode, value(fill, 'island_removal_mode', 0)))
        if mode == 2:
            fields.append(('island_removal/min_area', area, value(fill, 'island_area_min')))
    own = zone.get('attributes') or {}
    # KiCad's own words, which the document keeps for a zone of a KiCad board.
    for key, got in (('smoothing', value(fill, 'smoothing')), ('radius', value(fill, 'radius')),
                     ('hatch_border_algorithm', value(fill, 'hatch_border_algorithm')),
                     ('hatch_min_hole_area', value(fill, 'hatch_min_hole_area'))):
        if f'kicad.{key}' in own and (hatched or not key.startswith('hatch_')):
            fields.append((f'attributes/kicad.{key}', own[f'kicad.{key}'], got))
    for field, want, got in fields:
        cell.compared += 1
        if not same_value(want, got):
            cell.differ(losses, f'{path}/{field}', f'{label}: {field} {got}, expected {want}')


def same_value(wanted, got):
    """Whether two settings are the same number, or the same word."""
    try:
        return near(float(wanted), float(got))
    except (TypeError, ValueError):
        return wanted == got


KEEPOUT_WORDS = (('tracks', 'track'), ('vias', 'via'), ('pads', 'pad'), ('copperpour', 'pour'),
                 ('footprints', 'component'))


def compare_keepouts(cell, board_id, board, saved, losses, settings=None):
    """Each prohibiting keepout against the rule areas of the file, layer by layer."""
    areas = []
    # A keepout of a part stands inside its footprint, in board coordinates too.
    zones = [zone for holder in [saved, *children(saved, 'footprint')]
             for zone in children(holder, 'zone')]
    for zone in zones:
        for rules in children(zone, 'keepout'):
            kept = frozenset(name for word, name in KEEPOUT_WORDS
                             if value(rules, word) == 'not_allowed')
            chords = [chord for node in children(zone, 'polygon')
                      for chord in file_outline(node).chords]
            for node in children(zone, 'layer') + children(zone, 'layers'):
                areas += [{'layer': layer, 'affects': kept, 'chords': chords, 'used': False,
                           'locked': is_yes(zone, 'locked')}
                          for layer in node[1:]]
    bounds = losses.bounds
    for keepout_id, keepout in board.get('keepouts', {}).items():
        path = f'/boards/{board_id}/keepouts/{keepout_id}'
        layers = ([copper_name(board, i) for i in keepout.get('layers', [])]
                  or stack_names(board))
        for layer in layers:
            for i, region in enumerate(keepout.get('regions', [])):
                cell.compared += 1
                label = f'keepout {keepout_id} on {layer or "a layer outside the stack"}'
                region_path = f'{path}/regions/{i}'
                outline = neutral_outline(region)
                if keepout.get('restriction') != 'prohibit' or outline is None:
                    cell.differ(losses, region_path, f'{label} is missing')
                    continue
                tolerance = TOLERANCE + CHORD_PAIR + bounds.get(region_path, 0.0)
                holed = bool(region.get('holes'))
                here = [a for a in areas if not a['used'] and a['layer'] == layer
                        and off_edges(outline.chords, a['chords'], tolerance) is None
                        and (holed or off_edges(a['chords'], outline.chords, tolerance) is None)]
                if not here:
                    joined = (region_path in losses.paths and region_path not in bounds)
                    if joined:
                        cell.noted.append(f'{label}: another edge')
                    else:
                        cell.differ(losses, region_path, f'{label} is missing')
                    continue
                wanted = frozenset(keepout.get('affects', [])) & {n for _, n in KEEPOUT_WORDS}
                area = next((a for a in here if a['affects'] == wanted), here[0])
                area['used'] = True
                compare_lock(settings or cell, {**keepout, 'path': path}, area, label, losses)
                if area['affects'] != wanted:
                    cell.differ(losses, f'{path}/affects',
                                f'{label}: keeps out {", ".join(sorted(area["affects"]))}, '
                                f'expected {", ".join(sorted(wanted))}')
    cell.wrong += [f'a rule area on {a["layer"]} is extra' for a in areas if not a['used']]


def edge_outlines(saved):
    """The lines, arcs, and circles of the edge layer of a board file."""
    found = []
    for shape in saved:
        if not (isinstance(shape, list) and shape[0].startswith('gr_')
                and value(shape, 'layer') == 'Edge.Cuts'):
            continue
        outline = Outline()
        if shape[0] == 'gr_circle':
            center, edge = (xy(children(shape, name)[0]) for name in ('center', 'end'))
            outline.disc(center, math.dist(center, edge))
        elif shape[0] in ('gr_line', 'gr_arc'):
            start, end = (xy(children(shape, name)[0]) for name in ('start', 'end'))
            if shape[0] == 'gr_arc':
                arc_through(outline, start, xy(children(shape, 'mid')[0]), end)
            else:
                outline.line(start, end)
        else:
            raise ParseError(f'an edge we do not know: {shape[0]}')
        found.append(outline)
    return found


def split_at(a, b, chords, tolerance):
    """The parts of the line from a to b between the places where the chords cross it or end on
    it, as pairs of fractions of its length."""
    dx, dy = b[0] - a[0], b[1] - a[1]
    size = dx * dx + dy * dy
    if not size:
        return []
    low = min(a[0], b[0]) - tolerance, min(a[1], b[1]) - tolerance
    high = max(a[0], b[0]) + tolerance, max(a[1], b[1]) + tolerance
    cuts = {0.0, 1.0}
    for c, d in chords:
        if (max(c[0], d[0]) < low[0] or min(c[0], d[0]) > high[0]
                or max(c[1], d[1]) < low[1] or min(c[1], d[1]) > high[1]):
            continue
        # How far each end lies to the left of the line.
        s, t = (dx * (p[1] - a[1]) - dy * (p[0] - a[0]) for p in (c, d))
        meets = [p for p in (c, d) if segment_distance(p, a, b) <= tolerance]
        if s * t < 0:
            k = s / (s - t)
            meets.append((c[0] + (d[0] - c[0]) * k, c[1] + (d[1] - c[1]) * k))
        cuts.update(min(1.0, max(0.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / size))
                    for p in meets)
    cuts = sorted(cuts)
    return list(zip(cuts, cuts[1:]))


def open_edges(outlines, tolerance):
    """The pieces of a board's outer edge and cut-outs that stay edges when the cut-outs are
    joined: not inside or on another cut-out, and a cut-out's inside the outer edge.
    `outlines` holds the outer edge first."""
    outer, *holes = outlines

    def near_edge(outline, point):
        return any(segment_distance(point, a, b) <= tolerance for a, b in outline.chords)

    for i, outline in enumerate(outlines):
        others = [chord for j, other in enumerate(outlines) if j != i for chord in other.chords]
        for a, b in outline.chords:
            for start, end in split_at(a, b, others, tolerance):
                p, q = ((a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
                        for t in (start, end))
                middle = (p[0] + q[0]) / 2, (p[1] + q[1]) / 2
                if i and (near_edge(outer, middle) or not inside(outer, middle)):
                    continue
                if not any(near_edge(hole, middle) or inside(hole, middle)
                           for j, hole in enumerate(holes, 1) if j != i):
                    yield p, q


def compare_outline(board_id, board, saved, losses):
    """The outline of the board and its cut-outs: every point of each edge in the document
    lies on an edge of the file, the other way around too, and the lengths agree."""
    cell = Cell()
    edges = edge_outlines(saved)
    got = [chord for outline in edges for chord in outline.chords]
    want, length, merged = [], 0.0, False
    # Each region's outer edge and cut-outs, and how far chords of a note may lie from arcs.
    regions, slack = [], 0.0
    for i, region in enumerate(board.get('boundary', [])):
        path = f'/boards/{board_id}/boundary/{i}'
        outline = neutral_outline(region)
        cell.compared += 1 + len(region.get('holes', []))
        if outline is None or region.get('fill_rule') or path in losses.paths:
            cell.differ(losses, path, f'region {i} of the outline is missing')
            continue
        merged = merged or f'{path}/holes' in losses.paths
        regions.append([neutral_outline({'outer': loop})
                        for loop in [region['outer'], *region.get('holes', [])]])
        slack = max(slack, losses.bounds.get(f'{path}/holes', 0.0),
                    losses.bounds.get(path, 0.0))
        want += outline.chords
        length += outline.length
    if not want:
        cell.wrong += ['an edge that the document does not have'] if got and not cell.noted else []
        return cell
    tolerance = TOLERANCE + CHORD_PAIR + slack
    for chords, others, word in ((want, got, 'missing'), (got, want, 'extra')):
        if merged and word == 'missing':
            # Cut-outs that cross each other or the edge lose the pieces inside one another.
            chords = [piece for outlines in regions for piece in open_edges(outlines, tolerance)]
        point = chords and off_edges(chords, others, tolerance)
        if point:
            cell.wrong.append(f'the edge at {where(*point)} is {word}')
    written = sum(outline.length for outline in edges)
    if merged:
        cell.noted.append('cut-outs are joined')
    elif not cell.wrong and abs(written - length) > TOLERANCE * len(edges) + ROUNDING:
        cell.wrong.append(f'edges of {written:.3f} mm, expected {length:.3f} mm')
    return cell


# --- Parts ----------------------------------------------------------------------------------

def take_link(model, lines, nodes):
    """Takes the `model` line that keeps this source model's link out of `lines`: the link as the
    source has it, or its file name in the project's folder. None when there is none, and else the
    line's node in a list, which is empty when no nodes are given."""
    source = model['source']
    if not isinstance(source, dict) or 'External' not in source:
        return None
    file = source['External']['file']
    name = re.split(r'[/\\]', file)[-1]
    for link in (file, '${KIPRJMOD}/' + name):
        if link in lines:
            # `nodes` are the `model` lines of `lines`, in the same order, when they are given.
            at = lines.index(link)
            del lines[at]
            found = nodes[at:at + 1]
            del nodes[at:at + 1]
            return found
    return None


def model_matrix(node):
    """Where a `model` line puts its file, as the twelve numbers of the document's transform:
    scaled, turned about X, Y, and Z by the negated `rotate` angles, then moved."""
    def triple(name, default):
        found = children(node, name)
        return [float(v) for v in children(found[0], 'xyz')[0][1:4]] if found else default

    offset, scale = triple('offset', [0.0] * 3), triple('scale', [1.0] * 3)
    (cx, sx), (cy, sy), (cz, sz) = ((math.cos(a), math.sin(a)) for a in (
        math.radians(-v) for v in triple('rotate', [0.0] * 3)))
    turn = ((cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx),
            (sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx),
            (-sy, cy * sx, cy * cx))
    return [v for row, move in zip(turn, offset)
            for v in (*(r * s for r, s in zip(row, scale)), move)]


def compare_linked(cell, what, found, models, index, hidden):
    """The `model` line that keeps a link, against the model of the document: its place, size, and
    turn, and whether it is hidden. `found` is what `take_link` gave."""
    model = models[index] if index < len(models) else {}
    hidden = hidden or model.get('visible') is False
    for node in found:
        want = (model.get('transform') or {}).get('matrix')
        if want and not all(near(a, b) for a, b in zip(want, model_matrix(node))):
            cell.wrong.append(f'{what} stands elsewhere')
        if is_yes(node, 'hide') != hidden:
            cell.wrong.append(f'{what} is {"shown" if hidden else "hidden"}')


def compare_placed(cell, what, node, model, folder, resources):
    """One written `model` line against the model of the document that it stands for."""
    want = (model.get('transform') or {}).get('matrix')
    if want and not all(near(a, b) for a, b in zip(want, model_matrix(node))):
        cell.wrong.append(f'{what} stands elsewhere')
    digest = resources.get(model.get('resource'), {}).get('sha256')
    file = folder / node[1].removeprefix('${KIPRJMOD}/')
    if digest and file.is_file() and hashlib.sha256(file.read_bytes()).hexdigest() != digest:
        cell.wrong.append(f'{what}: {file.name!r} holds another model')


def compare_models(cell, path, source_path, label, part, lines, folder, notes, placed=None):
    """A part's `model` lines against the models of the source part: each has its STEP file beside
    the board, or the source's link stays, or a note says why it has neither. `notes` are the
    notes of NAME.notes.json: those of the document name the part as `source_path`, and those of
    the writer as `path`. `placed` is the `model` lines themselves, the models of the document's
    component, and the document's resources: each line of a file beside the board must stand
    where its model does and name its bytes."""
    written = []
    def noted(stage):
        return {p for note in notes.get(stage, [])
                if note['code'] in ('target.feature_dropped', 'resource.unresolved')
                for p in note['paths']}
    adapter, writer = noted('kicad_document'), noted('kicad')
    expected = document_index = 0
    lines = list(lines)
    nodes = list(placed[0]) if placed else []
    for i, model in enumerate(part.get('models', [])):
        cell.compared += 1
        kind = model['source'] if isinstance(model['source'], str) else next(iter(model['source']))
        what = f'{label}: 3D model {i + 1} ({kind})'
        if part.get('models_hidden'):
            (cell.noted if source_path in adapter else cell.wrong).append(f'{what} is hidden')
        elif f'{source_path}/models/{i}' in adapter:
            cell.noted.append(f'{what} is left out')
        elif (found := take_link(model, lines, nodes)) is not None:
            compare_linked(cell, what, found, placed[1] if placed else [], document_index, False)
            document_index += 1
        elif kind != 'Embedded' and not (placed and document_index < len(placed[1])):
            # A body that the document has no file for has its note on the part.
            (cell.noted if source_path in adapter else cell.wrong).append(f'{what} is left out')
        else:
            if f'{path}/models/{document_index}' in writer:
                cell.noted.append(f'{what} is not written')
            else:
                expected += 1
                written.append((document_index, what))
            document_index += 1
    for i, model in enumerate(part.get('hidden_models', [])):
        cell.compared += 1
        what = f'{label}: hidden 3D model {i + 1}'
        found = take_link(model, lines, nodes)
        if found is None:
            noted_here = f'{path}/models/{document_index}' in writer
            (cell.noted if noted_here else cell.wrong).append(what)
        else:
            compare_linked(cell, what, found, placed[1] if placed else [], document_index, True)
        document_index += 1
    if len(lines) != expected:
        cell.wrong.append(f'{label}: {len(lines)} model lines, expected {expected}')
    elif placed:
        _, models, resources = placed
        for node, (index, what) in zip(nodes, written):
            if index < len(models):
                compare_placed(cell, what, node, models[index], folder, resources)
    for name in lines:
        if not name.startswith('${KIPRJMOD}/'):
            cell.wrong.append(f'{label}: the model {name!r} is not beside the board')
            continue
        file = folder / name.removeprefix('${KIPRJMOD}/')
        if not file.is_file():
            cell.wrong.append(f'{label}: no file {name.removeprefix("${KIPRJMOD}/")!r}')
        elif not file.read_bytes().removeprefix(b'\xef\xbb\xbf').lstrip().startswith(
                b'ISO-10303-21'):
            cell.wrong.append(f'{label}: {file.name!r} is not a STEP file')


def compare_parts(board_id, board, saved, losses, source=None, folder=None, notes=None,
                  resources=None, settings=None):
    """Each part by its designator: place, side, turn, value, footprint name, and whether it is
    fitted. Given the source board, the folder of the written board, and the notes, also its 3D
    models."""
    footprints = []
    for part in children(saved, 'footprint'):
        reference, turn, on_board = part_frame(part)
        attributes = [word for node in children(part, 'attr') for word in node[1:]]
        footprints.append({
            'ref': reference, 'turn': turn, 'at': on_board(0.0, 0.0), 'name': part[1],
            'side': value(part, 'layer'), 'fitted': 'dnp' not in attributes,
            'no part': {'exclude_from_bom', 'exclude_from_pos_files'} <= set(attributes),
            'locked': is_yes(part, 'locked'),
            'models': [model[1] for model in children(part, 'model')],
            'model lines': children(part, 'model'),
            'value': next((p[2] for p in children(part, 'property') if p[1] == 'Value'), ''),
            'holds': next((p[2] for p in children(part, 'property') if p[1] == 'holds'), '')})
    cell = Cell()
    for component_id, component in board.get('components', {}).items():
        path = f'/boards/{board_id}/components/{component_id}'
        label = f'part {component["designator"]}'
        placement = component['placement']
        at = placement['position']['x'], placement['position']['y']
        cell.compared += 1
        here = sorted((f for f in footprints if f['ref'] == component['designator']),
                      key=lambda f: math.dist(f['at'], at))
        if not here:
            cell.differ(losses, path, f'{label} is missing')
            continue
        read = here[0]
        footprints.remove(read)
        compare_lock(settings or cell, {**component, 'path': path}, read, label, losses)
        number = re.fullmatch(r'component-([0-9]+)', component_id)
        parts = source['board'].get('components', []) if source else []
        if number and int(number[1]) < len(parts):
            compare_models(cell, path, f'/components/{number[1]}', label,
                           parts[int(number[1])], read['models'], folder, notes or {},
                           (read['model lines'], component.get('models', []), resources or {}))
        no_part = component.get('attributes', {}).get('holds') == 'pads_of_no_part'
        if no_part and not read['no part']:
            cell.differ(losses, f'{path}/attributes',
                        f'{label}: a pad of no part is in the bill of materials')
        if not all(near(a, b) for a, b in zip(at, read['at'])):
            cell.differ(losses, f'{path}/placement/position',
                        f'{label}: at {where(*read["at"])}, expected {where(*at)}')
        side = 'B.Cu' if placement['side'] == 'bottom' else 'F.Cu'
        if read['side'] != side:
            cell.differ(losses, f'{path}/placement/side', f'{label}: on {read["side"]}')
        turn = placement.get('rotation', 0.0)
        if abs((turn - read['turn'] + 180) % 360 - 180) > 0.01:
            cell.differ(losses, f'{path}/placement/rotation',
                        f'{label}: turned {read["turn"]:g}, expected {turn:g} degrees')
        if read['value'] != (component.get('value') or ''):
            cell.differ(losses, f'{path}/value', f'{label}: value {read["value"]!r}, '
                                                 f'expected {component.get("value")!r}')
        name = board['footprints'].get(component['footprint'], {}).get('name')
        if name and read['name'] != name:
            cell.differ(losses, f'/boards/{board_id}/footprints/{component["footprint"]}/name',
                        f'{label}: footprint {read["name"]!r}, expected {name!r}')
        if read['fitted'] != (component.get('fitted') is not False):
            cell.differ(losses, f'{path}/fitted',
                        f'{label}: {"fitted" if read["fitted"] else "not fitted"}')
    # A hole of the board itself is a footprint without a designator. The stand-in for the 3D
    # bodies of no part is made for KiCad only, so no other document of the board has it.
    cell.wrong += [f'part {f["ref"]} at {where(*f["at"])} is extra'
                   for f in footprints
                   if f['ref'] and not (f['no part'] and f['holds'] == 'bodies_of_no_part')]
    return cell


def union_of(outlines):
    """The area of the union of filled outlines, and the number of separate pieces of it. We cut
    the plane into strips at every corner and add up what is covered along the middle of each."""
    edges = []
    for outline in outlines:
        turn = 1 if outline.area >= 0 else -1
        for a, b in outline.chords:
            if a[1] != b[1]:
                low, high = sorted((a, b), key=lambda point: point[1])
                slope = (high[0] - low[0]) / (high[1] - low[1])
                edges.append((low[1], high[1], low[0], slope, turn if b[1] > a[1] else -turn))
    edges.sort()
    levels = sorted({y for edge in edges for y in edge[:2]})
    area, parent, active, before, taken = 0.0, [], [], [], 0

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for bottom, top in zip(levels, levels[1:]):
        while taken < len(edges) and edges[taken][0] <= bottom:
            active.append(edges[taken])
            taken += 1
        active = [edge for edge in active if edge[1] > bottom]
        middle = (bottom + top) / 2
        crossed = sorted((x + slope * (middle - low), low, x, slope, turn)
                         for low, _, x, slope, turn in active)
        # Each run of copper, as its left and right edge.
        runs, winding = [], 0
        for edge in crossed:
            if winding == 0:
                # Two shapes that share an edge are one run.
                if runs and edge[0] - runs[-1][1][0] <= GRID:
                    left = runs.pop()[0]
                else:
                    left = edge
            winding += edge[4]
            if winding == 0:
                runs.append((left, edge))
        here = []
        for left, right in runs:
            area += (right[0] - left[0]) * (top - bottom)
            start, end, up_start, up_end = (e[2] + e[3] * (y - e[1])
                                            for y in (bottom, top) for e in (left, right))
            piece = len(parent)
            parent.append(piece)
            for other_start, other_end, other in before:
                if min(end, other_end) - max(start, other_start) >= -GRID:
                    parent[root(other)] = root(piece)
            here.append((up_start, up_end, piece))
        before = here
    return area, len({root(i) for i in range(len(parent))})


def raster(outlines, left, bottom, step, rows):
    """The union of filled outlines on a grid: one number for each row, with a bit for each point
    inside. A point counts as inside by the nonzero winding rule, so the two sides of a slit
    that joins a hole to its outline cancel."""
    grid = [0] * rows
    for outline in outlines:
        crossings = {}
        for a, b in outline.chords:
            if a[1] == b[1]:
                continue
            low, high = sorted((a, b), key=lambda point: point[1])
            first = max(0, math.ceil((low[1] - bottom) / step - 0.5))
            end = min(rows, math.ceil((high[1] - bottom) / step - 0.5))
            slope = (high[0] - low[0]) / (high[1] - low[1])
            turn = 1 if b[1] > a[1] else -1
            for row in range(first, end):
                x = low[0] + slope * (bottom + (row + 0.5) * step - low[1])
                crossings.setdefault(row, []).append((x, turn))
        for row, found in crossings.items():
            winding, start, inside = 0, 0.0, 0
            for x, turn in sorted(found):
                if winding == 0:
                    start = x
                winding += turn
                if winding == 0:
                    first, end = (math.ceil((v - left) / step - 0.5) for v in (start, x))
                    inside |= ((1 << (end - first)) - 1) << first
            grid[row] |= inside
    return grid


def smear(row, reach, shrink=False):
    """A row of a grid grown, or shrunk, by `reach` points to each side."""
    done = 0
    while done < reach and row:
        step = min(2 * done + 1, reach - done)
        row = row & (row << step) & (row >> step) if shrink else row | row << step | row >> step
        done += step
    return row


def disc(radius):
    """The rows of a disc of this many grid points, each as its offset and half width."""
    return [(dy, math.isqrt(radius * radius - dy * dy)) for dy in range(-radius, radius + 1)]


def grown(grid, row, shape):
    """One row of `grid` grown by the disc `shape`."""
    found = 0
    for dy, half in shape:
        if 0 <= row + dy < len(grid):
            found |= smear(grid[row + dy], half)
    return found


def shrunk(grid, row, shape):
    """One row of `grid` shrunk by the disc `shape`."""
    found = -1
    for dy, half in shape:
        if not found or not 0 <= row + dy < len(grid):
            return 0
        found &= smear(grid[row + dy], half, shrink=True)
    return found


def beyond_narrow(saved, again):
    """What a refill changed beyond leaving out narrow copper, as text, or None.

    `saved` holds each saved fill as its zone's minimum width and its outline, `again` the
    outlines that KiCad filled. Narrow is what no disc as wide as the minimum width covers
    within the saved fill. So all that such discs cover must still be there, also when it was
    cut off at a narrow place, and there must be no copper that was not saved. An edge may lie
    `REFILL_EDGE` off."""
    outlines = [outline for _, outline in saved] + again
    if not outlines:
        return None
    boxes = [outline.bounds() for outline in outlines]
    widest = max(width for width, _ in saved) if saved else 0.0
    step = REFILL_GRID
    margin = widest / 2 + REFILL_EDGE + 2 * step
    left, bottom = (min(box[i] for box in boxes) - margin for i in (0, 1))
    right, top = (max(box[i] for box in boxes) + margin for i in (2, 3))
    if max(right - left, top - bottom) / step > MOST_GRID_POINTS:
        return 'not measured, too large an area'
    rows = math.ceil((top - bottom) / step)
    old = raster([outline for _, outline in saved], left, bottom, step, rows)
    new = raster(again, left, bottom, step, rows)
    slack = disc(round(REFILL_EDGE / step))

    def place(row, bits):
        column = (bits & -bits).bit_length() - 1
        return where(left + (column + 0.5) * step, bottom + (row + 0.5) * step)

    for row in range(rows):
        extra = new[row] & ~old[row]
        if extra:
            extra &= ~grown(old, row, slack)
        if extra:
            return f'the refill adds copper at {place(row, extra)}'
    gone = {}
    for row in range(rows):
        lost = old[row] & ~new[row]
        if lost:
            lost &= ~grown(new, row, slack)
        if lost:
            gone[row] = lost
    for width in sorted({width for width, _ in saved}):
        fills = raster([o for w, o in saved if w == width], left, bottom, step, rows)
        # Rounded up: copper less than two grid steps wider than the minimum width counts as
        # narrow, which is within `REFILL_EDGE`.
        wide = disc(math.ceil(width / 2 / step - ROUNDING))
        cores = {}
        for row, lost in gone.items():
            covered = 0
            for dy, half in wide:
                other = row + dy
                if other not in cores:
                    cores[other] = shrunk(fills, other, wide) if 0 <= other < rows else 0
                covered |= smear(cores[other], half)
            if lost & covered:
                return (f'copper at least {width:g} mm wide, the minimum width, is gone at '
                        f'{place(row, lost & covered)}')
    return None


def probe_files(board, project):
    """The texts of a board file and its project file, changed so that filling again keeps
    copper down to the width `PROBE` and follows round clearances that closely. All else stays."""
    board = re.sub(r'\(min_thickness [0-9.eE+-]+\)', f'(min_thickness {PROBE})', board)
    project = json.loads(project) if project else {'meta': {'version': 3}}
    settings = project.setdefault('board', {}).setdefault('design_settings', {})
    settings.setdefault('rules', {})['max_error'] = PROBE
    return board, json.dumps(project, indent=2)


def fills_by_net(board):
    """The outlines of the saved zone fills, by layer and net name."""
    groups = {}
    for fill in zone_fills(board):
        groups.setdefault((fill['layer'], fill['net']), []).append(fill['outline'])
    return groups


def refill_zones(board_id, board, notes):
    """The zones that a note says a refill changes, by layer and net name: only where such a note
    names every filled zone of that net on that layer, since their fills are compared as one."""
    named = {path for note in notes if REFILL_NOTE in note.get('message', '')
             for path in note['paths']}
    groups = {}
    for zone_id, zone in board.get('zones', {}).items():
        if 'fill' not in zone:
            continue
        for layer in zone.get('layers', []):
            key = copper_name(board, layer), net_name(board, zone.get('net')) or ''
            groups.setdefault(key, []).append(zone_id)
    return {key: zones for key, zones in groups.items()
            if all(f'/boards/{board_id}/zones/{zone}' in named for zone in zones)}


def opened_nets(written, refilled):
    """The nets with more open connections after a refill than before, by KiCad's two counts."""
    return {net for net, count in refilled['nets'].items()
            if count > written['nets'].get(net, 0)}


def refill_additions(board_id, board, notes, written, refilled):
    """We supply the existing board facts to the separate own-net refill proof."""
    geometry = SimpleNamespace(
        children=children, value=value, xy=xy, Outline=Outline, arc_through=arc_through,
        net_name=net_name, copper_name=copper_name, zone_layers=zone_layers,
        without_zones=without_zones, never_filled=never_filled, neutral_outline=neutral_outline,
        off_edges=off_edges, file_outline=file_outline, file_pad=file_pad,
        copper_layers=copper_layers, part_frame=part_frame, ParseError=ParseError,
        zone_fills=zone_fills, TOLERANCE=TOLERANCE, CHORD_PAIR=CHORD_PAIR,
        MOST_FILL_EDGES=MOST_FILL_EDGES)
    return own_net_additions(board_id, board, notes, written, refilled, geometry)


def compare_refill(written, refilled, probe=None, original=None, named=None, opened=None,
                   additions=None):
    """The copper of each net on each layer as we saved it, and as KiCad fills it again.

    A bounded difference beside own-net tracks and vias needs the exact zone's Altium
    note and the containment proof in `refill_additions`, including own-net pad/via copper
    and the measured edge allowance.

    Another difference can be a note: KiCad leaves out copper narrower
    than a zone's minimum width, and cuts round clearances as chords. The difference then needs a
    note that names the zones (`named`, from `refill_zones`), and a fill that leaves out only
    narrow copper and adds none (`beyond_narrow`). `probe` gives the board filled again with the
    minimum width and the arc error set to `PROBE`, which must have the saved area; it is asked
    only when something differs. `opened` gives the nets that lost a connection (`opened_nets`),
    and a difference on one of them stays wrong.

    A zone saved without a fill has no saved area, so what KiCad fills there is left out.

    `original` gives the source's own board filled again, or None without one. Where KiCad fills
    it as it fills ours, the difference is that the source's saved fill is out of date."""
    named = named or {}
    never = never_filled(written)
    saved, filled = fills_by_net(written), fills_by_net(without_zones(refilled, never))
    widths = {}
    for fill in zone_fills(written):
        widths.setdefault((fill['layer'], fill['net']), []).append(
            (fill['width'], fill['outline']))
    cell = Cell(len(saved))
    probed, source_fills, lost = None, None, None
    for (layer, net), outlines in sorted(saved.items()):
        again = filled.get((layer, net), [])
        label = f'{net or "no net"} on {layer}'
        if sum(len(o.chords) for o in outlines + again) > MOST_FILL_EDGES:
            cell.wrong.append(f'{label}: not measured, too many edges')
            continue
        (area, pieces), (new_area, new_pieces) = union_of(outlines), union_of(again)
        allowed = REFILL_SHARE * area + AREA_TOLERANCE
        text = (f'{label}: {new_area:.3f} mm2 in {new_pieces} piece(s), saved '
                f'{area:.3f} mm2 in {pieces}')
        added = (additions or {}).get((layer, net))
        if added and added[2]:
            zones, problem, _ = added
            if problem:
                cell.wrong.append(f'{text}; {problem}')
            else:
                cell.noted.append(f'{text}; refill differs only inside the zone outline beside '
                                  f'its own-net tracks and vias, allowing pad/via coverage '
                                  f'and edge rounding; '
                                  f'a note names {", ".join(zones)}')
            continue
        if abs(new_area - area) <= allowed and new_pieces == pieces:
            continue
        if original is not None and source_fills is None:
            board = original()
            source_fills = {} if board is None else fills_by_net(board)
        theirs = (source_fills or {}).get((layer, net))
        if theirs and sum(len(o.chords) for o in theirs) <= MOST_FILL_EDGES:
            their_area, their_pieces = union_of(theirs)
            if abs(new_area - their_area) <= allowed and new_pieces == their_pieces:
                cell.noted.append(f'{text}; KiCad fills the source board the same way, so its '
                                  'saved fill is out of date')
                continue
        # A fill that adds copper has another cause, and needs no probe to say so.
        if probe is None or new_area > area + AREA_TOLERANCE:
            cell.wrong.append(text)
            continue
        zones = named.get((layer, net))
        if not zones:
            cell.wrong.append(f'{text}; no note names this area')
            continue
        if lost is None:
            lost = opened() if opened is not None else set()
        if net in lost:
            cell.wrong.append(f'{text}; the net loses a connection')
            continue
        other = beyond_narrow(widths[layer, net], again)
        if other:
            cell.wrong.append(f'{text}; {other}')
            continue
        if probed is None:
            probed = fills_by_net(without_zones(probe(), never))
        fine = probed.get((layer, net), [])
        if (sum(len(o.chords) for o in fine) <= MOST_FILL_EDGES
                and abs(union_of(fine)[0] - area) <= allowed):
            cell.noted.append(f'{text}; KiCad leaves out copper narrower than the minimum width, '
                              f'and has the saved area with a width and arc error of {PROBE} mm; '
                              f'a note names {", ".join(zones)}')
        else:
            cell.wrong.append(text)
    return cell


# --- What touches what --------------------------------------------------------------------------

class Shape:
    """Copper on one layer: chords with half a width around them (a track, a disc, or a slot), or
    the area that closed chords enclose."""

    CELL = 1.0
    # Copper of a zone fill.
    zone_fill = False
    # Saved copper of a pour or a zone: no pad, via, or track.
    area = False

    def __init__(self, chords, radius=0.0, filled=False):
        self.chords, self.radius, self.filled = chords, radius, filled
        xs = [point[0] for chord in chords for point in chord]
        ys = [point[1] for chord in chords for point in chord]
        self.box = min(xs) - radius, min(ys) - radius, max(xs) + radius, max(ys) + radius
        # One point of each contour, to find a shape that lies wholly inside another one.
        self.starts, end = [], None
        for a, b in chords:
            if end is None or math.dist(a, end) > TOLERANCE:
                self.starts.append(a)
            end = b
        self.cells = self.bands = None

    def near_chords(self, left, bottom, right, top):
        """The chords that may reach into a box."""
        if len(self.chords) <= 32:
            return self.chords
        size = self.CELL
        if self.cells is None:
            self.cells = {}
            for chord in self.chords:
                (ax, ay), (bx, by) = chord
                # A long chord is filed piece by piece: the box of a long diagonal is huge.
                count = max(1, math.ceil(max(abs(bx - ax), abs(by - ay)) / size))
                for k in range(count):
                    xs = sorted(ax + (bx - ax) * t / count for t in (k, k + 1))
                    ys = sorted(ay + (by - ay) * t / count for t in (k, k + 1))
                    for i in range(math.floor(xs[0] / size), math.floor(xs[1] / size) + 1):
                        for j in range(math.floor(ys[0] / size), math.floor(ys[1] / size) + 1):
                            self.cells.setdefault((i, j), []).append(chord)
        columns = range(math.floor(left / size), math.floor(right / size) + 1)
        rows = range(math.floor(bottom / size), math.floor(top / size) + 1)
        if len(columns) * len(rows) > len(self.chords):
            return self.chords
        return {chord for i in columns for j in rows for chord in self.cells.get((i, j), ())}

    def contains(self, point):
        """Whether a point lies in the area, by the crossings of a line to its right."""
        x, y = point
        left, bottom, right, top = self.box
        if not (self.filled and left <= x <= right and bottom <= y <= top):
            return False
        size = self.CELL
        if self.bands is None:
            self.bands = {}
            for chord in self.chords:
                (_, ay), (_, by) = chord
                for j in range(math.floor(min(ay, by) / size), math.floor(max(ay, by) / size) + 1):
                    self.bands.setdefault(j, []).append(chord)
        crossings = 0
        for (ax, ay), (bx, by) in self.bands.get(math.floor(y / size), ()):
            if (ay > y) != (by > y) and x < ax + (bx - ax) * (y - ay) / (by - ay):
                crossings += 1
        return crossings % 2 == 1


def chord_distance(a, b, c, d):
    """The distance of the chords a-b and c-d."""
    def side(p, q, r):
        return (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    if side(a, b, c) * side(a, b, d) < 0 and side(c, d, a) * side(c, d, b) < 0:
        return 0.0
    return min(segment_distance(a, c, d), segment_distance(b, c, d),
               segment_distance(c, a, b), segment_distance(d, a, b))


def touching(one, two):
    """Whether two shapes on one layer are within `TOLERANCE` of each other."""
    if len(one.chords) > len(two.chords):
        one, two = two, one
    reach = one.radius + two.radius + TOLERANCE + ROUNDING
    margin = TOLERANCE + ROUNDING
    a, b = one.box, two.box
    if a[0] > b[2] + margin or b[0] > a[2] + margin or a[1] > b[3] + margin \
            or b[1] > a[3] + margin:
        return False
    for start, end in one.chords:
        left, right = sorted((start[0], end[0]))
        bottom, top = sorted((start[1], end[1]))
        if left > b[2] + reach or right < b[0] - reach or bottom > b[3] + reach \
                or top < b[1] - reach:
            continue
        for other in two.near_chords(left - reach, bottom - reach, right + reach, top + reach):
            if chord_distance(start, end, *other) <= reach:
                return True
    return (any(two.contains(point) for point in one.starts)
            or any(one.contains(point) for point in two.starts))


def outline_shape(outline):
    """The shape of an outline. One without corners and with one center is a disc, which we keep
    exact."""
    if not outline.corners and len(outline.edge) == 4:
        left, bottom, right, top = outline.bounds()
        middle_of = (left + right) / 2, (bottom + top) / 2
        return Shape([(middle_of, middle_of)], (right - left) / 2)
    return Shape(outline.chords, filled=True)


def stack_names(board):
    """KiCad's names of the copper layers, from the top down."""
    names = [copper_name(board, s['layer'])
             for s in (board.get('stackup') or {}).get('strata', [])
             if s.get('layer') and board['layers'][s['layer']]['kind'] == 'copper']
    return names or ['F.Cu', 'B.Cu']


def hole_shapes(board, drill, place, bottom=False):
    """The barrel of a plated hole on each copper layer that it joins, by layer name."""
    profile, span = drill['profile'], drill['span']
    if drill.get('plating') == 'unplated' or profile['type'] not in ('round', 'slot', 'square'):
        return {}
    stack = stack_names(board)
    if span['type'] == 'through':
        layers = stack
    elif span['type'] == 'layers':
        ends = [board_layer(board, span[end], bottom) for end in ('start', 'end')]
        if not all(end in stack for end in ends):
            return {}
        first, last = sorted(stack.index(end) for end in ends)
        layers = stack[first:last + 1]
    else:
        return {}
    x, y = drill.get('offset', {}).get('x', 0.0), drill.get('offset', {}).get('y', 0.0)
    # A square hole counts as the circle inside it.
    size, dx, dy = profile.get('diameter', profile.get('size')), 0.0, 0.0
    if profile['type'] == 'slot':
        size = profile['width']
        dx, dy = turned((profile['length'] - size) / 2, 0.0, profile.get('rotation', 0.0))
    barrel = Shape([(place(x - dx, y - dy), place(x + dx, y + dy))], size / 2)
    return dict.fromkeys(layers, barrel)


def holed_nodes(rings, barrels):
    """The nodes of a pad or via. A plated hole joins its layers into one node; without one, the
    copper of each layer stands alone. Each node is a list of (layer, shape)."""
    joined = [item for barrel in barrels for item in barrel.items()]
    if joined:
        return [joined + rings]
    layers = {}
    for layer, shape in rings:
        layers.setdefault(layer, []).append((layer, shape))
    return list(layers.values())


def written_as_zones(board_id, board, fills):
    """The saved fills of zones, by name and layer ID, that the file holds as zones. `fills` are
    the zone fills of the written file. A zone whose saved copper is written as filled shapes has
    none there."""
    found = set()
    for name, layer_id, net, _, _, pieces in saved_copper(board_id, board):
        if not name.startswith('fill of '):
            continue
        layer = copper_name(board, layer_id)
        net_name = (board['nets'][net['id']]['net_name']
                    if (net or {}).get('state') == 'net' else '')
        boxes = [fill['outline'].bounds() for fill in fills
                 if fill['layer'] == layer and fill['net'] == net_name]
        for piece in pieces:
            outline = neutral_outline(piece)
            if outline is not None and outline.chords and any(
                    all(near(a, b) for a, b in zip(outline.bounds(), box)) for box in boxes):
                found.add((name, layer_id))
                break
    return found


def front_copper(stack, rings):
    """The rings on the front-most copper layer that an unplated pad has."""
    first = min((layer for layer, _ in rings),
                key=lambda layer: stack.index(layer) if layer in stack else len(stack))
    return [ring for ring in rings if ring[0] == first]


def source_nodes(board_id, board, fills=(), loose=None, front_only=False, apart=(),
                 parts_join=False):
    """The pieces of copper of each net of the document, by net name. `fills` are the zone fills
    of the written file. `loose`, when given, gets the pieces that have no net and through which
    KiCad joins others: tracks, vias, and filled shapes, but no pads and no zone fill.
    `front_only` gives an unplated pad its copper on the front-most layer only, as KiCad joins
    it, unless the file holds its back as a pad of its own (`apart`, by path). Copper in a
    footprint joins nothing in KiCad 10.0.9; `parts_join` counts it all the same."""
    found = {}

    def add(reference, node, pad=False):
        if (reference or {}).get('state') == 'net' and node:
            found.setdefault(board['nets'][reference['id']]['net_name'], []).append(node)
        elif loose is not None and node and not pad \
                and not any(shape.zone_fill for _, shape in node):
            loose.append(node)

    for route in board.get('routes', {}).values():
        if of_part(route) and not parts_join:
            continue
        layer, width = copper_name(board, route['layer']), route['width'].get('width')
        for used in route['path']:
            pieces = curve_pieces(used)
            if pieces is None or width is None or layer is None:
                continue
            line = Outline()
            if len(pieces[0]) == 1:
                line.line(pieces[0][0], pieces[-1][0])
            else:
                for piece in pieces:
                    arc_through(line, *piece)
            add(route.get('net'), [(layer, Shape(line.chords, width / 2))])
    for path, component, pad_id, pad in pads(board_id, board):
        placement = component['placement']
        bottom = placement['side'] == 'bottom'

        def place(x, y, placement=placement, pad=pad):
            x, y = turned(x, y, pad.get('rotation', 0.0))
            return placed(placement, x + pad['position']['x'], y + pad['position']['y'])

        copper = stack_copper(board, pad['padstack'], place, bottom)
        rings = [(layer, outline_shape(outline)) for layer, said in copper.items()
                 for outline in said['outlines']]
        barrels = [hole_shapes(board, drill, place, bottom) for drill in pad.get('drills', [])]
        nodes = holed_nodes(rings, barrels)
        if front_only and rings and not any(barrels) and any(
                drill.get('plating') == 'unplated' for drill in pad.get('drills', [])):
            # KiCad 10.0.9 joins copper to such a pad on its front-most copper layer only, and
            # asks for no connection to the rest; the writer notes it.
            front = front_copper(stack_names(board), rings)
            back = [ring for ring in rings if ring not in front]
            nodes = [front, back] if path in apart and back else [front]
        for node in nodes:
            add(component.get('pad_nets', {}).get(pad_id), node, pad=True)
    for via in board.get('vias', {}).values():
        def place(x, y, via=via):
            return x + via['position']['x'], y + via['position']['y']

        copper = stack_copper(board, via['padstack'], place)
        rings = [(layer, outline_shape(outline)) for layer, said in copper.items()
                 for outline in said['outlines']]
        barrels = [hole_shapes(board, drill, place) for drill in via.get('drills', [])]
        for node in holed_nodes(rings, barrels):
            add(via.get('net'), node)
    zoned = written_as_zones(board_id, board, fills)
    held = {f'/boards/{board_id}/copper_regions/{region_id}/regions'
            for region_id, region in board.get('copper_regions', {}).items()
            if of_part(region) and not parts_join}
    for name, layer_id, net, path, _, pieces in saved_copper(board_id, board):
        if path in held:
            continue
        layer = copper_name(board, layer_id)
        for piece in pieces:
            outline = neutral_outline(piece)
            if outline is not None and outline.chords and layer is not None:
                shape = Shape(outline.chords, filled=True)
                shape.zone_fill = (name, layer_id) in zoned
                shape.area = True
                add(net, [(layer, shape)])
    return found


def open_count(nodes):
    """How many connections a net still needs: its groups of touching copper, less one. As in
    KiCad, a group of zone fill alone needs none."""
    return max(len(copper_groups(nodes)) - 1, 0)


def lone_count(nodes):
    """How many of the open connections of a net are to filled shapes that touch no pad, via, or
    track of it."""
    groups = copper_groups(nodes)
    lone = sum(all(shape.area for i in group for _, shape in nodes[i]) for group in groups)
    anchored = any(not all(shape.area for _, shape in node) for node in nodes)
    return max(lone - (0 if anchored else 1), 0)


def copper_groups(nodes, names=None):
    """The places of the nodes of each group of touching copper that KiCad asks to connect.
    `names`, when given, holds the net of each node or None, and nodes of two nets are not joined
    to each other."""
    parent = list(range(len(nodes)))

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    layers = {}
    for i, node in enumerate(nodes):
        for layer, shape in node:
            layers.setdefault(layer, []).append((i, shape))
    for shapes in layers.values():
        shapes.sort(key=lambda item: item[1].box[0])
        active = []
        for i, shape in shapes:
            left, bottom, _, top = shape.box
            active = [(j, other) for j, other in active if other.box[2] >= left - 2 * TOLERANCE]
            for j, other in active:
                if (other.box[1] > top + 2 * TOLERANCE or other.box[3] < bottom - 2 * TOLERANCE
                        or root(i) == root(j)):
                    continue
                if names and None not in (names[i], names[j]) and names[i] != names[j]:
                    continue
                if touching(shape, other):
                    parent[root(i)] = root(j)
            active.append((i, shape))
    groups = {}
    for i in range(len(nodes)):
        groups.setdefault(root(i), []).append(i)
    return [group for group in groups.values()
            if not all(shape.zone_fill for i in group for _, shape in nodes[i])]


def source_connections(board_id, board, fills=(), kicad=True, apart=()):
    """The connections that each net of the document still needs, by net name. `fills` are the
    zone fills of the written file: a lone piece of copper needs a connection when it is written
    as a filled shape, and none when it is part of a zone. With `kicad`, copper joins as KiCad
    has it: copper without a net joins what it touches, and an unplated pad counts on its
    front-most layer, but for those the file holds as two (`apart`, by path): the hole does not
    join their faces."""
    loose = []
    found = source_nodes(board_id, board, fills, loose if kicad else None, front_only=kicad,
                         apart=apart, parts_join=not kicad)
    nodes = [node for own in found.values() for node in own] + loose
    names = [name for name, own in found.items() for _ in own] + [None] * len(loose)
    groups = dict.fromkeys(found, 0)
    # One pass over all nets: copper of two nets never joins here, and a piece without a net
    # joins what it touches.
    for group in copper_groups(nodes, names):
        for name in {names[i] for i in group} - {None}:
            groups[name] += 1
    return {name: max(count - 1, 0) for name, count in groups.items()}


def source_lone(board_id, board, fills=()):
    """`lone_count` of each net of the document that has any, by net name."""
    counts = {name: lone_count(nodes)
              for name, nodes in source_nodes(board_id, board, fills).items()}
    return {name: count for name, count in counts.items() if count}


LONE_NOTE = re.compile(
    r'(\d+) piece\(s\) of saved copper on net (.*) touch no pad, via, or track; ')
LONE_UNKNOWN = 'Whether saved copper written as filled shapes touches no pad, via, or track is '


def lone_notes(notes):
    """What the writer says about lone copper: the count by net name, or None when it says that
    it cannot tell."""
    said = {}
    for note in notes:
        message = note.get('message', '')
        if message.startswith(LONE_UNKNOWN):
            return None
        found = LONE_NOTE.match(message)
        if found:
            said[found[2]] = said.get(found[2], 0) + int(found[1])
    return said


def parse_count(text):
    """What `COUNT` printed, among the messages of KiCad."""
    for line in text.splitlines():
        if line.startswith('OPEN '):
            return json.loads(line.removeprefix('OPEN '))
    raise ParseError('KiCad printed no count of its connections')


def compare_connections(wanted, written, refilled, lone=None, notes=(), unfilled=(),
                        original=None):
    """The open connections of each net: in the source, in the board as written, and after KiCad
    filled its zones again. No loss note explains a difference. A net of `unfilled` has a zone
    without a fill in the source too, so filling may close connections of it, and never open one. `lone` counts, by net, the open
    connections to filled shapes that touch no pad, via, or track: a note of the writer must say
    each one. `original` gives KiCad's count of the source's own board filled again, or None."""
    cell = Cell(len(wanted))
    for counted, when in ((written, ''), (refilled, ' after a refill')):
        total = sum(counted['nets'].values())
        if total != counted['total']:
            cell.wrong.append(f'KiCad counts {counted["total"]} open connections{when}, and we '
                              f'find {total} by net')
    for name in sorted(set(wanted) | set(written['nets']) | set(refilled['nets'])):
        want = wanted.get(name, 0)
        got, after = (counted['nets'].get(name, 0) for counted in (written, refilled))
        if got != want:
            cell.wrong.append(f'net {name}: {got} open in KiCad, {want} in the source')
        if name in unfilled and got == want and after < want:
            cell.noted.append(f'net {name}: {after} open in KiCad after a refill, {want} in the '
                              'source, which has a zone of this net that was never filled')
        elif after != want and after != got:
            text = f'net {name}: {after} open in KiCad after a refill, {want} in the source'
            theirs = original() if original is not None else None
            if theirs is not None and theirs['nets'].get(name, 0) == after:
                cell.noted.append(f'{text}, and as many in the source board after a refill')
            else:
                cell.wrong.append(text)
    lone, said = lone or {}, lone_notes(notes)
    if said is None:
        cell.noted.append('the writer cannot tell which copper touches no pad, via, or track')
        return cell
    for name in sorted(set(lone) | set(said)):
        if lone.get(name, 0) != said.get(name, 0):
            cell.wrong.append(f'net {name}: {lone.get(name, 0)} lone piece(s) of copper left '
                              f'open, and the writer says {said.get(name, 0)}')
    return cell


# --- Shorts -------------------------------------------------------------------------------------

# What the items of a board file are called that `with_uuids` names.
UUID_ITEMS = frozenset(('segment', 'arc', 'via', 'pad', 'zone', 'gr_line', 'gr_arc', 'gr_circle',
                        'gr_rect', 'gr_poly', 'gr_curve', 'gr_text', 'fp_line', 'fp_arc',
                        'fp_circle', 'fp_rect', 'fp_poly', 'fp_curve', 'fp_text'))
NODE = re.compile(r'"(?:[^"\\]|\\.)*"|\(\s*([A-Za-z0-9_]*)|\)', re.S)
# The most points of one contact that we look up in the source.
MOST_CONTACTS = 5000
# The most pairs of shapes we look at for one board, so that the check ends.
MOST_PAIR_TESTS = 200_000_000


class TooMuchCopper(Exception):
    """A board with more copper than we compare pair by pair."""


def with_uuids(text):
    """The text of a board file in which every copper item and drawing has an identifier, so that
    KiCad's report names the same item on every run. Our writer writes none."""
    stack, inserts, count = [], [], 0
    for token in NODE.finditer(text):
        word = token.group()
        if word[0] == '(':
            if token[1] in ('uuid', 'tstamp') and stack:
                stack[-1][1] = True
            stack.append([token[1], False])
        elif word == ')' and stack:
            head, named = stack.pop()
            if head in UUID_ITEMS and not named and stack \
                    and stack[-1][0] in ('kicad_pcb', 'footprint'):
                count += 1
                inserts.append((token.start(),
                                f' (uuid "00000000-0000-4000-8000-{count:012d}")'))
    parts, end = [], 0
    for at, added in inserts:
        parts += [text[end:at], added]
        end = at
    return ''.join([*parts, text[end:]])


def item_net(node):
    found = children(node, 'net')
    return found[0][-1] if found else ''


def graphic_shape(node, place):
    """The copper of a line, arc, circle, rectangle, or polygon, or None for another drawing."""
    kind = node[0][3:]
    stroke = children(node, 'stroke')
    half = float(value(stroke[0], 'width', 0) if stroke else value(node, 'width', 0)) / 2
    filled = value(node, 'fill') in ('yes', 'solid')

    def point(name):
        return xy(children(node, name)[0])

    outline = Outline()
    if kind == 'line':
        outline.line(place(*point('start')), place(*point('end')))
    elif kind == 'arc':
        arc_through(outline, *(place(*point(name)) for name in ('start', 'mid', 'end')))
    elif kind == 'circle':
        center = place(*point('center'))
        outline.disc(center, math.dist(point('center'), point('end')))
        if filled:
            return Shape([(center, center)], math.dist(point('center'), point('end')) + half)
    elif kind == 'rect':
        (ax, ay), (bx, by) = point('start'), point('end')
        outline = closed([((ax, ay),), ((bx, ay),), ((bx, by),), ((ax, by),)], place)
    elif kind == 'poly':
        outline = file_outline(['gr_poly', *node[1:]], place)
    else:
        return None
    if not outline.chords:
        return None
    return Shape(outline.chords, half, filled=filled and kind in ('rect', 'poly'))


def slot_shape(at, width, height, turn):
    """A round hole or a slot `width` by `height`, turned by `turn` degrees about its center."""
    half = min(width, height) / 2
    reach = max(width, height) / 2 - half
    dx, dy = turned(*((reach, 0.0) if width >= height else (0.0, reach)), turn)
    return Shape([((at[0] - dx, at[1] - dy), (at[0] + dx, at[1] + dy))], half)


def pad_barrel(pad, stack, on_board):
    """The wall of a plated hole on each copper layer of its pad. A hole can be larger than the
    pad's copper, as a slot in a round pad is, and KiCad still finds what touches it."""
    if pad[2] != 'thru_hole':
        return []
    named = children(pad, 'layers')[0][1:]
    layers = [name for name in stack if name in named or '*.Cu' in named]
    spot = children(pad, 'at')[0]
    for drill in children(pad, 'drill'):
        sizes = [float(word) for word in drill[1:] if isinstance(word, str) and word != 'oval']
        if sizes and min(sizes) > 0:
            wall = slot_shape(on_board(*xy(spot)), sizes[0], sizes[-1],
                              float(spot[3]) if len(spot) > 3 else 0.0)
            return [(layer, wall) for layer in layers]
    return []


def board_copper(board):
    """The copper of a board file, item by item: its identifier, net name (empty for none),
    shapes as (layer, shape), and whether it is a fill of a zone. Copper texts are not here."""
    stack, found = copper_layers(board), []

    def add(node, net, shapes, zone=False):
        if shapes:
            found.append({'uuid': value(node, 'uuid'), 'net': net, 'shapes': shapes,
                          'zone': zone})

    def add_drawing(node, place):
        layers = [word for token in children(node, 'layer') + children(node, 'layers')
                  for word in token[1:]]
        layers = [name for name in stack if name in layers or '*.Cu' in layers]
        shape = graphic_shape(node, place) if layers else None
        if shape:
            add(node, item_net(node), [(layer, shape) for layer in layers])

    def add_zone(zone):
        if children(zone, 'keepout'):
            return
        for fill in children(zone, 'filled_polygon'):
            layer = children(fill, 'layer') or children(zone, 'layer')
            outline = file_outline(fill)
            if outline.chords and layer[0][1] in stack:
                add(zone, item_net(zone), [(layer[0][1], Shape(outline.chords, filled=True))],
                    zone=True)

    for node in board:
        if not isinstance(node, list):
            continue
        if node[0] in ('segment', 'arc'):
            line = Outline()
            start, end = xy(children(node, 'start')[0]), xy(children(node, 'end')[0])
            if node[0] == 'arc':
                arc_through(line, start, xy(children(node, 'mid')[0]), end)
            else:
                line.line(start, end)
            add(node, item_net(node), [(value(node, 'layer'),
                                        Shape(line.chords, float(value(node, 'width')) / 2))])
        elif node[0] == 'via':
            first, last = children(node, 'layers')[0][1:]
            span = stack[stack.index(first):stack.index(last) + 1]
            own = {entry[1]: float(value(entry, 'size'))
                   for padstack in children(node, 'padstack')
                   for entry in children(padstack, 'layer')}
            at, kept = xy(children(node, 'at')[0]), rings(node, span)
            add(node, item_net(node),
                [(layer, Shape([(at, at)], own.get(layer, float(value(node, 'size'))) / 2))
                 for layer in span if layer in kept])
        elif node[0] == 'zone':
            add_zone(node)
        elif node[0].startswith('gr_'):
            add_drawing(node, lambda x, y: (x, y))
        elif node[0] == 'footprint':
            _, _, on_board = part_frame(node)
            for pad in children(node, 'pad'):
                read = file_pad(pad, stack, on_board)
                # An unplated pad as large as its hole is drilled away.
                if not read['hole_alone']:
                    add(pad, item_net(pad),
                        [(layer, outline_shape(outline))
                         for layer, outlines in read['copper'].items() for outline in outlines
                         if outline.chords] + pad_barrel(pad, stack, on_board))
            for child in node:
                if not isinstance(child, list):
                    continue
                if child[0] == 'zone':
                    add_zone(child)
                elif child[0].startswith('fp_'):
                    add_drawing(['gr_' + child[0][3:], *child[1:]], on_board)
    return found


def touching_items(items):
    """The pairs of items of different nets, and of two items without a net, whose copper touches:
    (place of the first, place of the second, layer, shape, shape)."""
    layers = {}
    for i, item in enumerate(items):
        for layer, shape in item['shapes']:
            layers.setdefault(layer, []).append((i, shape))
    tests = 0
    for layer, shapes in sorted(layers.items()):
        shapes.sort(key=lambda entry: entry[1].box[0])
        active = []
        for i, shape in shapes:
            left, bottom, _, top = shape.box
            active = [(j, other) for j, other in active if other.box[2] >= left - 2 * TOLERANCE]
            net = items[i]['net']
            tests += len(active)
            if tests > MOST_PAIR_TESTS:
                raise TooMuchCopper
            for j, other in active:
                if (i != j and not (net and items[j]['net'] == net)
                        and other.box[1] <= top + 2 * TOLERANCE
                        and other.box[3] >= bottom - 2 * TOLERANCE and touching(shape, other)):
                    yield j, i, layer, other, shape
            active.append((i, shape))


def nearest_points(a, b, c, d):
    """A point of each of the chords a-b and c-d, at their distance from each other."""
    dx, dy, ex, ey = b[0] - a[0], b[1] - a[1], d[0] - c[0], d[1] - c[1]
    cross = dx * ey - dy * ex
    if cross:
        t = ((c[0] - a[0]) * ey - (c[1] - a[1]) * ex) / cross
        u = ((c[0] - a[0]) * dy - (c[1] - a[1]) * dx) / cross
        if 0 <= t <= 1 and 0 <= u <= 1:
            point = a[0] + t * dx, a[1] + t * dy
            return point, point

    def foot(point, start, end):
        x, y = end[0] - start[0], end[1] - start[1]
        square = x * x + y * y
        t = ((point[0] - start[0]) * x + (point[1] - start[1]) * y) / square if square else 0.0
        t = max(0.0, min(1.0, t))
        return start[0] + t * x, start[1] + t * y

    return min([(a, foot(a, c, d)), (b, foot(b, c, d)), (foot(c, a, b), c),
                (foot(d, a, b), d)], key=lambda pair: math.dist(*pair))


def contacts(one, two):
    """Points where two touching shapes have copper in common: between their nearest chords, and
    the ends of the chords of one that lie in the area of the other."""
    if len(one.chords) > len(two.chords):
        one, two = two, one
    reach = one.radius + two.radius + TOLERANCE + ROUNDING
    found = {}

    def add(point):
        found.setdefault((round(point[0], 3), round(point[1], 3)), point)

    for a, b in one.chords:
        left, right = sorted((a[0], b[0]))
        bottom, top = sorted((a[1], b[1]))
        for c, d in two.near_chords(left - reach, bottom - reach, right + reach, top + reach):
            p, q = nearest_points(a, b, c, d)
            apart = math.dist(p, q)
            if apart <= reach:
                low = max(0.0, 1 - two.radius / apart) if apart else 0.0
                high = min(1.0, one.radius / apart) if apart else 0.0
                t = max(0.0, min(1.0, (low + high) / 2))
                add((p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t))
    for inner, area in ((one, two), (two, one)):
        if area.filled:
            left, bottom, right, top = area.box
            for chord in inner.near_chords(left, bottom, right, top):
                for point in chord:
                    if area.contains(point):
                        add(point)
        if len(found) > MOST_CONTACTS:
            break
    return list(found.values())


def covered(point, shapes):
    """Whether a point lies on one of the shapes."""
    x, y = point
    for shape in shapes:
        reach = shape.radius + TOLERANCE + ROUNDING
        left, bottom, right, top = shape.box
        if not (left - TOLERANCE <= x <= right + TOLERANCE
                and bottom - TOLERANCE <= y <= top + TOLERANCE):
            continue
        if shape.contains(point) or any(
                segment_distance(point, a, b) <= reach
                for a, b in shape.near_chords(x - reach, y - reach, x + reach, y + reach)):
            return True
    return False


def contour_chords(outline, contour):
    """Adds the pieces of a contour of the source board to an outline."""
    for segment in contour['segments']:
        (kind, data), = segment.items()
        if kind == 'Line':
            outline.line((data['from']['x'], data['from']['y']), (data['to']['x'], data['to']['y']))
        else:
            start, end = data['start_deg'], data['end_deg']
            sweep = (start - end if data['clockwise'] else end - start) % 360
            sweep = 360.0 if sweep < 1e-9 else sweep
            outline.arc((data['center']['x'], data['center']['y']), data['radius'],
                        math.radians(start), math.radians(-sweep if data['clockwise'] else sweep))


def filled_shape(contours, radius=0.0):
    outline = Outline()
    for contour in contours:
        contour_chords(outline, contour)
    return Shape(outline.chords, radius, filled=True) if outline.chords else None


def source_pad_shape(kind, width, height, at, turn):
    def place(x, y):
        x, y = turned(x, y, turn)
        return x + at['x'], y + at['y']

    short = min(width, height)
    if short <= 0:
        return None
    if kind == 'Round' and width == height:
        return Shape([(place(0.0, 0.0), place(0.0, 0.0))], width / 2)
    if kind in ('Round', 'Oval'):
        radius = short / 2
    elif kind == 'Rectangle':
        radius = 0.0
    else:
        radius = kind['RoundedRectangle']['radius_ratio'] * short
    round_by = dict.fromkeys(CORNERS, radius) if radius else None
    return outline_shape(closed(rectangle(width, height, round_by), place))


def source_hole_shape(hole, at, turn):
    """The wall of a hole of the source board's pad, turned with its pad by `turn` degrees."""
    (kind, data), = hole.items()
    spot, turn = (at['x'], at['y']), turn + data.get('rotation_deg', 0.0)
    if kind == 'Round':
        return slot_shape(spot, data['diameter'], data['diameter'], turn)
    if kind == 'Slot':
        return slot_shape(spot, data['length'], data['width'], turn)
    return source_pad_shape('Rectangle', data['side'], data['side'], at, turn)


def source_copper(source, board, stack):
    """The copper that the source board itself holds, as shapes by layer name and net name (None
    for none): its tracks, vias, pads, and copper drawings. A fill that we worked out is no
    proof, and neither `source.json` nor the document tells it from a drawn area of a net. So of
    the document's copper regions we take only those without a net and without a hole: a pour
    has a net, and the planes that we work out have holes."""
    found = {}
    if not source:
        return found
    source = source['board']

    def name_of(index):
        layer = board['layers'].get(f'layer-{index}')
        if not layer or layer['kind'] != 'copper':
            return None
        name = copper_name(board, f'layer-{index}')
        return name if name in stack else None

    def add(layers, net, shape):
        for layer in layers:
            if layer and shape:
                found.setdefault((layer, net), []).append(shape)

    for item in source.get('copper', []):
        (kind, data), = item.items()
        net = data.get('net')
        if kind == 'Track':
            ends = [(data[end]['x'], data[end]['y']) for end in ('from', 'to')]
            add([name_of(data['layer'])], net, Shape([tuple(ends)], data['width'] / 2))
        elif kind == 'TrackArc':
            line = Outline()
            sweep = (data['end_deg'] - data['start_deg']) % 360
            line.arc((data['center']['x'], data['center']['y']), data['radius'],
                     math.radians(data['start_deg']), math.radians(sweep or 360.0))
            add([name_of(data['layer'])], net, Shape(line.chords, data['width'] / 2))
        elif kind == 'Via':
            span = stack
            if data.get('layers'):
                ends = [name_of(index) for index in data['layers']]
                if None in ends:
                    continue
                first, last = sorted(stack.index(end) for end in ends)
                span = stack[first:last + 1]
            at = data['at']['x'], data['at']['y']
            add(span, net, Shape([(at, at)], data['diameter'] / 2))
        elif kind in ('Pad', 'PolygonPad'):
            own = name_of(data['layer'])
            hole = data.get('hole')
            layers = stack if hole and (data.get('plated') or not own) else [own]
            inner = {name_of(index): contours for index, contours in data.get('inner') or []}
            if hole and data.get('plated'):
                add(stack, net, source_hole_shape(hole, data['at'],
                                                  data.get('rotation_deg', 0.0)))
            for layer in layers:
                below = layer == 'B.Cu' and data.get('bottom')
                if layer in inner:
                    for contour in inner[layer]:
                        add([layer], net, filled_shape([contour]))
                elif kind == 'PolygonPad':
                    for contour in below or data['shapes']:
                        add([layer], net, filled_shape([contour]))
                else:
                    form, width, height = below or (data['shape'], data['size_x'], data['size_y'])
                    add([layer], net, source_pad_shape(form, width, height, data['at'],
                                                       data['rotation_deg']))
    for item in source.get('graphics', []):
        (kind, data), = item.items()
        layer = name_of(data['layer'])
        if not layer:
            continue
        if kind == 'Area':
            add([layer], None, filled_shape([data['contour'], *data.get('holes', [])]))
            continue
        line = Outline()
        if kind == 'Path':
            contour_chords(line, data['contour'])
        elif kind == 'Line':
            line.line(*((data[end]['x'], data[end]['y']) for end in ('from', 'to')))
        else:
            sweep = (data['end_deg'] - data['start_deg']) % 360
            line.arc((data['center']['x'], data['center']['y']), data['radius'],
                     math.radians(data['start_deg']), math.radians(sweep or 360.0))
        if line.chords:
            add([layer], None, Shape(line.chords, data['width'] / 2))
    for region in board.get('copper_regions', {}).values():
        layer = copper_name(board, region['layer'])
        if net_name(board, region.get('net')) is not None:
            continue
        for piece in region['regions']:
            outline = None if piece.get('holes') else neutral_outline(piece)
            if outline is not None and outline.chords and layer in stack:
                add([layer], None, Shape(outline.chords, filled=True))
    return found


def kicad_fills(board, stack):
    """The saved fills of the zones that came from a KiCad file, as shapes by layer name and net
    name. Our KiCad reader fills no zone, so such a fill is the source's own copper."""
    found = {}
    for zone in board.get('zones', {}).values():
        fill = zone.get('fill') or {}
        if (zone.get('attributes', {}).get('kicad.zone') != 'yes'
                or fill.get('validity') != 'current'):
            continue
        net = net_name(board, zone.get('net'))
        for layer_id, pieces in fill.get('regions', {}).items():
            layer = copper_name(board, layer_id)
            for piece in pieces:
                outline = neutral_outline(piece)
                if layer in stack and outline is not None and outline.chords:
                    found.setdefault((layer, net), []).append(Shape(outline.chords, filled=True))
    return found


def evidence_of(source, board_id, board, stack, names):
    """The copper against which a short is judged: that of the source board, or for a document
    written by hand, which has none, that of the document itself."""
    if source:
        found = source_copper(source, board, stack)
        for key, shapes in kicad_fills(board, stack).items():
            found.setdefault(key, []).extend(shapes)
        return found
    found = {}
    loose = []
    found_nodes = source_nodes(board_id, board, loose=loose, parts_join=True)
    for net, nodes in [*found_nodes.items(), ('', loose)]:
        for node in nodes:
            for layer, shape in node:
                found.setdefault((layer, (names.get(net, net)) or None), []).append(shape)
    return found


def short_text(nets, layer, place):
    first, second = sorted((net or 'copper without a net' for net in nets),
                           key=lambda net: net == 'copper without a net')
    return f'{first} and {second} on {layer} at {where(*place)}'


def find_shorts(items, source, names):
    """The shorts of the copper `items`, by (nets, layer, place): (whether the source has it, the
    pairs of identifiers). Two nets short where their copper touches, or where copper without a
    net joins them. Copper without a net on copper of a net is listed too, with the net '', as
    KiCad reports it. `names` gives the source's name of a net that we wrote under another one."""
    parent = list(range(len(items)))

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    direct, bridged, internal = [], [], []
    for i, j, layer, one, two in touching_items(items):
        nets = items[i]['net'], items[j]['net']
        entry = (i, j, layer, one, two)
        if all(nets):
            direct.append(entry)
        elif any(nets):
            bridged.append(entry if not nets[0] else (j, i, layer, two, one))
        else:
            parent[root(i)] = root(j)
            internal.append(entry)

    def judge(layer, one, two, first, second):
        """Where two shapes touch, and the first of those places where the source lacks copper of
        one of the two nets (None for none)."""
        points = contacts(one, two)
        own = [source.get((layer, names.get(net, net) or None), []) for net in (first, second)]
        for point in points[:MOST_CONTACTS]:
            if not all(covered(point, shapes) for shapes in own):
                return points[0], point
        if not points:
            # No point to prove it at: never the source's.
            return one.chords[0][0], one.chords[0][0]
        return points[0], points[MOST_CONTACTS] if len(points) > MOST_CONTACTS else None

    found = {}

    def add(nets, layer, place, lacking, pair):
        at = lacking or place
        key = (tuple(sorted(nets)), layer, (round(at[0], 2), round(at[1], 2)))
        excused, pairs = found.get(key, (True, set()))
        found[key] = excused and lacking is None, pairs | {pair}

    for i, j, layer, one, two in direct:
        nets = items[i]['net'], items[j]['net']
        add(nets, layer, *judge(layer, one, two, *nets),
            frozenset((items[i]['uuid'], items[j]['uuid'])))
    # The nets that each piece of copper without a net touches.
    joined, broken = {}, {}
    for i, j, layer, one, two in internal:
        lacking = judge(layer, one, two, '', '')[1]
        if lacking:
            broken[root(i)] = lacking
    for i, j, layer, one, two in bridged:
        net = items[j]['net']
        place, lacking = judge(layer, one, two, '', net)
        add(('', net), layer, place, lacking, frozenset((items[i]['uuid'], items[j]['uuid'])))
        said = joined.setdefault(root(i), {}).setdefault(net, [layer, place, None, set()])
        if lacking and not said[2]:
            said[0], said[2] = layer, lacking
        said[3].add(frozenset((items[i]['uuid'], items[j]['uuid'])))
    for group, nets in joined.items():
        ordered = sorted(nets)
        for n, first in enumerate(ordered):
            for second in ordered[n + 1:]:
                one, two = nets[first], nets[second]
                worse = two if two[2] and not one[2] else one
                add((first, second), worse[0], worse[1], worse[2] or broken.get(group),
                    frozenset().union(*one[3], *two[3]))
    return found


# What KiCad 10.0.9 calls copper of two nets that touches. A clearance violation is one only when
# the distance is nothing; zones against zones are not reported this way, and we look ourselves.
KICAD_SHORTS = ('shorting_items', 'tracks_crossing')
KICAD_TOUCHES = ('clearance', 'hole_clearance')
NO_DISTANCE = re.compile(r'actual 0\.0+ mm')
KICAD_NET = re.compile(r'\[(.*)\]')


def kicad_shorts(report, items):
    """The pairs of items of two nets, or of a net and none, that KiCad's report says touch:
    (nets, layer, place, identifiers). The nets are those of the file as we wrote it: KiCad gives
    a track or via the net of a pad under it when it loads a board. An item that is not among
    ours counts only in a short that KiCad names one: a hole without copper is near copper in
    other reports."""
    nets = {item['uuid']: item['net'] for item in items}
    for violation in report.get('violations', []):
        kind, both = violation['type'], violation.get('items', [])
        if len(both) != 2 or not (kind in KICAD_SHORTS or (
                kind in KICAD_TOUCHES and NO_DISTANCE.search(violation['description']))):
            continue
        pair = []
        for item in both:
            said = KICAD_NET.search(item['description'])
            said = said[1] if said and said[1] != '<no net>' else ''
            pair.append(nets.get(item.get('uuid'), said))
        unknown = any(item.get('uuid') not in nets for item in both)
        if pair[0] == pair[1] or (unknown and (kind not in KICAD_SHORTS or any(
                item['description'].startswith('NPTH') for item in both))):
            continue
        layer = next((word for item in both for word in item['description'].split()
                      if word.endswith(('.Cu', '.Cu,'))), 'a copper layer').rstrip(',')
        position = both[0].get('pos', {})
        yield (tuple(sorted(pair)), layer, (position.get('x', 0.0), -position.get('y', 0.0)),
               frozenset(item.get('uuid') for item in both))


def numbered_twins(written, source, stack, names):
    """Says of two written pads, by their identifiers, whether they are two pads of one part
    with one number that the source board holds too, with these nets and their copper apart.
    KiCad reports such pads as shorted although nothing joins them."""
    pads, held = {}, {}
    for part, node in enumerate(children(written, 'footprint')):
        reference, _, on_board = part_frame(node)
        for pad in children(node, 'pad'):
            read = file_pad(pad, stack, on_board)
            shapes = [(layer, outline_shape(outline))
                      for layer, outlines in read['copper'].items() for outline in outlines
                      if outline.chords]
            pads[value(pad, 'uuid')] = part, reference, pad[1], item_net(pad), shapes
    for item in (source or {}).get('board', {}).get('copper', []):
        (kind, data), = item.items()
        if kind in ('Pad', 'PolygonPad') and data.get('owner') and data.get('number'):
            held.setdefault((data['owner'], data['number']), []).append(item)

    def as_held(uuid):
        """The source's pads that the written pad stands for: of its part, number, and net,
        with their center on its copper."""
        _, reference, number, net, shapes = pads[uuid]
        net = names.get(net, net) or None
        return [item for item in held.get((reference, number), [])
                for data in item.values()
                if data.get('net') == net
                and covered((data['at']['x'], data['at']['y']), [shape for _, shape in shapes])]

    def apart(one, two, board):
        first, second = (source_copper({'board': {'copper': [item]}}, board, stack)
                         for item in (one, two))
        return not any(contacts(a, b)
                       for (layer, _), shapes in first.items()
                       for (other, _), others in second.items() if layer == other
                       for a in shapes for b in others)

    def twins(pair, board):
        if len(pair) != 2 or not all(uuid in pads for uuid in pair):
            return False
        one, two = (pads[uuid] for uuid in pair)
        if one[0] != two[0] or not one[2] or one[2] != two[2] or one[3] == two[3]:
            return False
        first, second = (as_held(uuid) for uuid in pair)
        return bool(first and second) and all(apart(a, b, board)
                                              for a in first for b in second)

    return twins


def compare_shorts(written, refilled, reports, source, document, renamed=None):
    """Copper of two nets that touches, in the board as written and with the zones that KiCad
    filled again, by our own look at the copper and by KiCad's reports of both. A short is noted
    only where the source's own copper of both nets is, and wrong otherwise. One that only KiCad
    reports is noted for two pads with one number that the source holds apart. No note of the
    writer explains one. `renamed` gives the source's name of a net that we wrote under another."""
    board_id, board = the_board(document)
    items = board_copper(written)
    stages = {'as saved': items,
              'after a refill': [item for item in items if not item['zone']]
                                + [item for item in board_copper(refilled) if item['zone']]}
    names = dict(renamed or {})
    evidence = evidence_of(source, board_id, board, copper_layers(written), names)
    twins = numbered_twins(written, source, copper_layers(written), names)
    cell = Cell(len(items))
    found, reported = {}, set()
    for stage, copper in stages.items():
        try:
            shorts = find_shorts(copper, evidence, names)
        except TooMuchCopper:
            cell.wrong.append(f'not measured {stage}: too much copper to compare')
            continue
        for nets, layer, place, pair in kicad_shorts(reports.get(stage, {}), items):
            if any(key[0] == nets and pair <= frozenset().union(*merged)
                   for key, (_, merged) in shorts.items()):
                continue
            key = (nets, layer, (round(place[0], 2), round(place[1], 2)))
            proven = twins(pair, board)
            if key not in shorts:
                reported.add(key)
                shorts[key] = proven, {pair}
            elif key in reported:
                shorts[key] = shorts[key][0] and proven, shorts[key][1] | {pair}
        for key, (excused, _) in shorts.items():
            said = found.setdefault(key, {})
            said[stage] = excused
    for (nets, layer, place), said in sorted(found.items()):
        only = f', only {next(iter(said))}' if len(said) == 1 else ''
        if (nets, layer, place) in reported:
            only += ', only KiCad reports it'
        text = short_text(nets, layer, place) + only
        (cell.noted if all(said.values()) else cell.wrong).append(text)
    return cell


# --- Running KiCad --------------------------------------------------------------------------

class KiCad:
    """Runs kicad-cli. Runs at the same time need their own settings folder each."""

    def __init__(self, program, homes, python=sys.executable):
        self.program = program
        self.python = python
        self.homes = homes
        self.local = threading.local()

    def run(self, *args, program=None):
        if not hasattr(self.local, 'home'):
            self.local.home = tempfile.mkdtemp(dir=self.homes)
        env = {**os.environ, 'HOME': self.local.home}
        for name in ('XDG_CONFIG_HOME', 'XDG_CACHE_HOME', 'XDG_DATA_HOME'):
            env.pop(name, None)
        try:
            return subprocess.run([program or self.program, *args], env=env, text=True,
                                  errors='replace',
                                  stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                  stderr=subprocess.STDOUT, timeout=COMMAND_TIMEOUT)
        except subprocess.TimeoutExpired as error:
            raise KiCadError(f'no answer in {COMMAND_TIMEOUT} seconds') from error

    def count(self, board):
        """The open connections of a board file, as KiCad counts them."""
        done = self.run('-c', COUNT, str(board), program=self.python)
        if done.returncode != 0:
            lines = done.stdout.strip().splitlines() or ['no message']
            raise KiCadError(f'{lines[-1]} (exit code {done.returncode})')
        return parse_count(done.stdout)

    def ink(self, board):
        """Where KiCad draws the letters of each text of a board file."""
        done = self.run('-c', INK, str(board), program=self.python)
        lines = done.stdout.strip().splitlines() or ['no message']
        found = next((line for line in lines if line.startswith('INK ')), None)
        if done.returncode != 0 or found is None:
            raise KiCadError(f'{lines[-1]} (exit code {done.returncode})')
        return json.loads(found.removeprefix('INK '))

    def has_font(self, face):
        """Whether KiCad has this font. It draws another one in place of a font it lacks, as
        fontconfig's `fc-match` says; without that program we take it to have the font."""
        try:
            done = self.run('-f', '%{family}', face, program='fc-match')
        except OSError:
            return True
        names = [name.strip().casefold() for name in done.stdout.split(',')]
        return done.returncode != 0 or face.casefold() in names

    def make(self, output, *args):
        """Runs a command that must write `output`."""
        done = self.run(*args)
        if done.returncode != 0 or not output.exists():
            lines = [line.strip() for line in done.stdout.splitlines() if line.strip()]
            # The settings messages of a first run come before the reason.
            reason = lines[-1] if lines else 'no message'
            raise KiCadError(f'{reason} (exit code {done.returncode})')


def check_board(kicad, name, source, work):
    document = json.loads((source / f'{name}.neutral.json').read_text(encoding='utf-8'))
    notes = json.loads((source / f'{name}.notes.json').read_text(encoding='utf-8'))
    board_id, board = the_board(document)
    changes, misnamed = rename_nets(board_id, board, notes['kicad'])
    notes = {stage: at_parts(own, board) for stage, own in notes.items()}
    losses = Losses(notes['kicad'])
    original = source / f'{name}.source.json'
    original = json.loads(original.read_text(encoding='utf-8')) if original.exists() else None
    # What the source shows and the document does not is noted by the adapter or the writer.
    source_losses = Losses(notes.get('kicad_document', []) + notes['kicad'])
    # KiCad writes settings beside a board, so it gets a copy.
    pcb = work / f'{name}.kicad_pcb'
    shutil.copyfile(source / pcb.name, pcb)
    written = parse_board(pcb.read_text(encoding='utf-8'))
    counts = {stage: sum(note['count'] for note in notes[stage]) for stage in notes}
    row = {'board': name, 'cells': {}, 'violations': {}, 'note_counts': counts}
    cells = row['cells']

    # The design check also writes KiCad's own saved copy, which holds what it read.
    report, saved = work / 'drc.json', work / 'saved' / pcb.name
    saved.parent.mkdir()
    # Named items, so that both design checks report the same ones. The first check, on a copy
    # that it leaves alone, judges the zones as we saved them.
    named = with_uuids(pcb.read_text(encoding='utf-8'))
    saved.write_text(named, encoding='utf-8')
    as_saved = work / 'as-saved' / pcb.name
    as_saved.parent.mkdir()
    as_saved.write_text(named, encoding='utf-8')
    # The project file holds settings that a refill follows.
    for ending in ('.kicad_pro', '.kicad_dru'):
        beside = source / f'{name}{ending}'
        if beside.exists():
            for folder in (work, saved.parent, as_saved.parent):
                shutil.copyfile(beside, folder / beside.name)
    try:
        kicad.make(report, 'pcb', 'drc', '--format', 'json', '--severity-all', '--refill-zones',
                   '--save-board', '-o', str(report), str(saved))
    except KiCadError as error:
        loads = Cell(1)
        loads.wrong.append(str(error).replace(f'{work}/', ''))
        cells['loads'] = loads.result()
        for column in COLUMNS[1:-1]:
            cell = Cell()
            cell.wrong.append('not measured, KiCad could not load the file')
            cells[column] = cell.result()
        return row
    cells['loads'] = Cell(1).result()
    drc = json.loads(report.read_text(encoding='utf-8'))
    for violation in drc['violations'] + drc['unconnected_items']:
        kind = violation['type']
        row['violations'][kind] = row['violations'].get(kind, 0) + 1

    kept = parse_board(saved.read_text(encoding='utf-8'))

    refilled_originals = []
    counted = {}
    # Locks, line styles, and how zones join pads, which the columns of the objects find.
    settings = Cell()

    def count(path):
        """KiCad's count of the open connections of a board, asked once for each."""
        if path not in counted:
            counted[path] = kicad.count(path)
        return counted[path]

    def original_refilled():
        """KiCad's copy of the source's own board with its zones filled again, or None where
        `NAME.original.kicad_pcb` is not there."""
        if refilled_originals:
            return refilled_originals[0]
        beside = source / f'{name}.original.kicad_pcb'
        if not beside.exists():
            return None
        folder = work / 'original'
        folder.mkdir()
        board_file = folder / pcb.name
        shutil.copyfile(beside, board_file)
        for ending in ('.kicad_pro', '.kicad_dru'):
            settings = source / f'{name}.original{ending}'
            if settings.exists():
                shutil.copyfile(settings, folder / f'{name}{ending}')
        output = folder / 'drc.json'
        kicad.make(output, 'pcb', 'drc', '--format', 'json', '--severity-all', '--refill-zones',
                   '--save-board', '-o', str(output), str(board_file))
        refilled_originals.append(board_file)
        return board_file

    def apart():
        """The paths of the pads that the file holds as two."""
        return {pad['path'] for pad, *_ in split_pads(neutral_pads(board_id, board),
                                                      file_pads(written))}

    def nets():
        output = work / 'netlist.d356'
        kicad.make(output, 'pcb', 'export', 'ipcd356', '-o', str(output), str(pcb))
        points = whole_names(parse_ipcd356(output.read_text(encoding='utf-8')), kept)
        cell = compare_nets(neutral_points(board_id, board, apart()), points, losses,
                            short_nets(board_id, board, notes['kicad']))
        cell.wrong += misnamed
        return cell

    def stackup():
        folder = work / 'gerbers'
        output = folder / f'{name}-job.gbrjob'
        kicad.make(output, 'pcb', 'export', 'gerbers', '--layers', 'F.Cu,B.Cu',
                   '-o', f'{folder}/', str(pcb))
        beside = source / f'{name}.original.kicad_pcb'
        # The source's own file tells a stack that we failed to read from one that is not there.
        stated = beside.exists() and has_stack(parse_board(beside.read_text(encoding='utf-8')))
        return compare_stackup(board_id, board, parse_job(output.read_text(encoding='utf-8')),
                               has_stack(written), losses, kept, stated)

    def drills():
        folder = work / 'drills'
        kicad.make(folder, 'pcb', 'export', 'drill', '--format', 'excellon',
                   '--excellon-separate-th', '-o', f'{folder}/', str(pcb))
        holes = [hole for path in sorted(folder.glob('*.drl'))
                 for hole in numbered(parse_excellon(path.read_text(encoding='utf-8')),
                                      copper_layers(kept))]
        return compare_drills(neutral_holes(board_id, board), holes, losses)

    def tracks():
        strokes = neutral_drawings(board_id, board, ('.Cu',))[0]
        routes = neutral_tracks(board_id, board)
        return compare_tracks(routes, tracks_alone(file_tracks(kept), strokes, routes), losses,
                              settings=settings)

    def vias():
        return compare_vias(neutral_vias(board_id, board), file_vias(kept), losses, settings)

    def pads_of_parts():
        return compare_pads(neutral_pads(board_id, board), file_pads(kept), losses, settings)

    plots = {}

    def openings(suffix):
        if not plots:
            folder = work / 'openings'
            done = kicad.run('pcb', 'export', 'gerbers', '--layers', ','.join(OPENING_LAYERS),
                             '--disable-aperture-macros', '--no-protel-ext', '-o', f'{folder}/',
                             str(pcb))
            if done.returncode != 0:
                raise KiCadError(f'no mask and paste plots (exit code {done.returncode})')
            for layer in OPENING_LAYERS:
                path = folder / f'{name}-{layer.replace(".", "_")}.gbr'
                plots[layer] = (parse_gerber(path.read_text(encoding='utf-8'))
                                if path.exists() else [])
        items, holes = neutral_openings(board_id, board)
        layers = [layer for layer in OPENING_LAYERS if layer.endswith(suffix)]
        items = [item for item in items if item['layer'] in layers]
        wanted = neutral_drawings(board_id, board, (suffix,))
        filed = file_drawings(kept, own_items(board, 'graphics'), (suffix,), wanted[1])
        # The drawings column compares the mask; the paste is drawn only here.
        drawings = compare_drawings(wanted, filed, losses,
                                    settings if suffix == '.Paste' else Cell())
        excused = drawn_openings(wanted[1], filed[1])
        excused += [(stroke['layer'], stroke['disc']) for stroke in filed[0] if 'disc' in stroke
                    and (not stroke['part'] or any(
                        item['ends'] and item['layer'] == stroke['layer']
                        and math.dist(item['middle'], stroke['middle']) <= TOLERANCE
                        for item in wanted[0]))]
        texts = {}
        for text in neutral_texts(board_id, board):
            reach = (len(text['text']) + 2) * text['height'] * 1.5
            # A letter is at most twice the text's height; a knockout text is one box.
            largest = 2 * (reach if text.get('knockout') else text['height'])
            texts.setdefault(text['layer'], []).append((text['at'], reach, largest))
        if own_items(board, 'texts') or own_items(board, 'graphics'):
            texts.update(dict.fromkeys(layers))
        return compare_openings(items, holes, {layer: plots[layer] for layer in layers},
                                drawings, excused, texts, losses)

    def mask():
        return openings('.Mask')

    def paste():
        return openings('.Paste')

    def zones():
        # KiCad filled the zones again in its copy, so the saved fills are those we wrote.
        shapes = filled_copper(kept) + zone_fills(written)
        return compare_zones(board_id, board, zone_layers(kept), shapes, losses, kept, settings)

    def outline():
        return compare_outline(board_id, board, kept, losses)

    def parts():
        return compare_parts(board_id, board, kept, losses, original, source, notes,
                             document.get('resources', {}), settings)

    def refill_finer():
        folder = work / 'probe'
        folder.mkdir()
        beside = source / f'{name}.kicad_pro'
        board_text, project = probe_files(
            pcb.read_text(encoding='utf-8'),
            beside.read_text(encoding='utf-8') if beside.exists() else None)
        finer = folder / pcb.name
        finer.write_text(board_text, encoding='utf-8')
        (folder / beside.name).write_text(project, encoding='utf-8')
        rules = source / f'{name}.kicad_dru'
        if rules.exists():
            shutil.copyfile(rules, folder / rules.name)
        output = folder / 'drc.json'
        kicad.make(output, 'pcb', 'drc', '--format', 'json', '--severity-all', '--refill-zones',
                   '--save-board', '-o', str(output), str(finer))
        return parse_board(finer.read_text(encoding='utf-8'))

    def refill():
        def original():
            found = original_refilled()
            if found is None:
                return None
            saved = (source / f'{name}.original.kicad_pcb').read_text(encoding='utf-8')
            again = parse_board(found.read_text(encoding='utf-8'))
            return without_zones(again, never_filled(parse_board(saved)))

        # The reader's notes are among those of the document.
        named = refill_zones(board_id, board, notes.get('kicad_document', []) + notes['kicad'])
        additions = refill_additions(board_id, board,
                                     notes.get('kicad_document', []) + notes['kicad'], written, kept)
        return compare_refill(written, kept, refill_finer, original, named,
                              lambda: opened_nets(count(pcb), count(saved)), additions)

    def texts():
        user = user_layers(kept, board)
        rest, _ = compare_dimensions(document, board, kept, user)
        rest, _ = compare_tables(document, rest, kept, user)
        wanted = neutral_texts(board_id, rest, user)
        ink = kicad.ink(pcb) if original and wanted else None
        filed = file_texts(kept, own_items(board, 'texts'))
        faces = {item['face'] for item in filed if item['face']} if ink is not None else ()
        lacking = {face for face in faces if not kicad.has_font(face)}
        return compare_texts(wanted, filed, losses, original, ink, source_losses, lacking,
                             settings)

    def drawings():
        user = user_layers(kept, board)
        rest, dimensions = compare_dimensions(document, board, kept, user)
        rest, tables = compare_tables(document, rest, kept, user)
        wanted = neutral_drawings(board_id, rest, DRAWING_LAYERS, user)
        filed = file_drawings(kept, own_items(board, 'graphics'), DRAWING_LAYERS, wanted[1])
        cell = compare_drawings(wanted, filed, losses, settings)
        for found in (dimensions, tables):
            cell.compared += found.compared
            cell.wrong += found.wrong
        return cell

    def connections():
        fills = zone_fills(written)
        wanted = source_connections(board_id, board, fills, apart=apart())
        def original():
            found = original_refilled()
            return None if found is None else count(found)

        return compare_connections(wanted, count(pcb), count(saved),
                                   source_lone(board_id, board, fills), notes['kicad'],
                                   unfilled_nets(board), original)

    def shorts():
        output = as_saved.parent / 'drc.json'
        kicad.make(output, 'pcb', 'drc', '--format', 'json', '--severity-all',
                   '--all-track-errors', '-o', str(output), str(as_saved))
        reports = {'as saved': json.loads(output.read_text(encoding='utf-8')),
                   'after a refill': drc}
        # The source names a net as it did before the writer gave it another name.
        renamed = {new: old for old, new in changes}
        return compare_shorts(parse_board(named), kept, reports, original, document, renamed)

    def all_settings():
        # KiCad does not write these two files back, so we read the ones beside our board.
        beside, rules = source / f'{name}.kicad_pro', source / f'{name}.kicad_dru'
        project = json.loads(beside.read_text(encoding='utf-8')) if beside.exists() else {}
        custom = custom_rules(rules.read_text(encoding='utf-8')) if rules.exists() else []
        compare_classes(settings, board_id, board, project, losses)
        compare_rules(settings, board_id, board, project, custom, losses)
        compare_project_rules(settings, document, project, losses)
        compare_title_block(settings, document, kept, losses)
        compare_variants(settings, document, board, kept, losses)
        compare_placed_things(settings, document, board, kept, user_layers(kept, board), losses)
        return settings

    for column, compare in (('nets', nets), ('stackup', stackup), ('outline', outline),
                            ('parts', parts), ('drills', drills),
                            ('tracks', tracks), ('vias', vias), ('pads', pads_of_parts),
                            ('mask', mask), ('paste', paste), ('zones', zones),
                            ('refill', refill), ('texts', texts), ('drawings', drawings),
                            ('connections', connections), ('shorts', shorts),
                            # Last, for the other columns add to it.
                            ('settings', all_settings)):
        try:
            cell = compare()
        except KiCadError as error:
            cell = Cell()
            cell.wrong.append(f'{NO_EXPORT}: {error}')
        cells[column] = cell.result()
    return row


def open_board(kicad, pcb, work):
    """Why KiCad cannot load a written board, or None. For the boards that are only opened."""
    work.mkdir(parents=True)
    for ending in ('.kicad_pcb', '.kicad_pro', '.kicad_dru'):
        beside = pcb.with_suffix(ending)
        if beside.exists():
            shutil.copyfile(beside, work / beside.name)
    report = work / 'drc.json'
    try:
        kicad.make(report, 'pcb', 'drc', '--format', 'json', '-o', str(report),
                   str(work / pcb.name))
    except KiCadError as error:
        return str(error).replace(f'{work}/', '')
    return None


# --- Net classes and design rules ----------------------------------------------------------

# Each value of a net class of the document has KiCad's own name.
CLASS_VALUES = ('clearance', 'track_width', 'via_diameter', 'via_drill', 'diff_pair_width',
                'diff_pair_gap')
# Of a rule for the whole board: KiCad's minimum, by the kind of the rule and by the name of a
# smallest size that the document has no kind for.
MINIMUMS = {'clearance': 'min_clearance', 'edge_clearance': 'min_copper_edge_clearance',
            'track_width': 'min_track_width', 'hole_size': 'min_through_hole_diameter',
            'hole_to_hole': 'min_hole_to_hole', 'annular_ring': 'min_via_annular_width'}


def step(key):
    """One step of a path in a note."""
    return str(key).replace('~', '~0').replace('/', '~1')


def custom_rules(text):
    """The rules of a custom rules file (`.kicad_dru`): the condition, and each constraint as its
    kind and its values in millimeters by `min`, `opt`, and `max`."""
    found = []
    for rule in children(parse_board(f'(kicad_pcb {text})'), 'rule'):
        limits = {}
        for constraint in children(rule, 'constraint'):
            limits[constraint[1]] = {
                entry[0]: float(entry[1].removesuffix('mm'))
                for entry in constraint[2:] if isinstance(entry, list) and len(entry) == 2
                and re.fullmatch(r'-?[0-9.]+mm', str(entry[1]))}
        found.append((value(rule, 'condition', ''), limits))
    return found


def compare_classes(cell, board_id, board, project, losses):
    """Each net class with its values, and the classes of each net."""
    settings = project.get('net_settings') or {}
    written = {entry.get('name'): entry for entry in settings.get('classes') or []}
    names, wanted, changed = {}, set(), False
    for class_id, item in (board.get('netclasses') or {}).items():
        path = f'/boards/{board_id}/netclasses/{step(class_id)}'
        name = item.get('name') or class_id
        cell.compared += 1
        if name not in written:
            renamed = f'{path}/name' in losses.paths
            if renamed:
                changed = True
                cell.noted.append(f'net class {name} has another name')
            else:
                cell.differ(losses, path, f'net class {name} is missing')
            continue
        names[class_id] = name
        wanted.add(name)
        values = [(key, item.get(key)) for key in CLASS_VALUES]
        values.append(('priority', (item.get('attributes') or {}).get('kicad_priority')))
        for key, want in values:
            got = written[name].get(key)
            if want is not None and not same_value(want, got):
                cell.differ(losses, f'{path}/{key}', f'net class {name}: {key} {got}, '
                                                     f'expected {want}')
    # KiCad always has the class Default.
    if not changed:
        cell.wrong += [f'net class {name} is extra' for name in written
                       if name not in wanted and name != 'Default']
    given = settings.get('netclass_assignments') or {}
    for net_id, net in board['nets'].items():
        classes = {names[i] for i in net.get('classes') or [] if i in names}
        got = set(given.get(net['net_name']) or [])
        if not (classes or got):
            continue
        cell.compared += 1
        # Every net is in Default, whether the file says so or not.
        if classes - {'Default'} != got - {'Default'}:
            cell.differ(losses, f'/boards/{board_id}/nets/{step(net_id)}/classes',
                        f'net {net["net_name"]}: in {", ".join(sorted(got)) or "no class"}, '
                        f'expected {", ".join(sorted(classes)) or "none"}')


def rule_condition(board, scope):
    """The condition of a custom rule for one net or one net class, or None for another scope."""
    if len(scope) != 1:
        return None
    if scope[0]['type'] == 'net':
        net = board['nets'].get(scope[0]['id'])
        return net and f"A.NetName == '{net['net_name']}'"
    if scope[0]['type'] == 'net_class':
        item = (board.get('netclasses') or {}).get(scope[0]['id'])
        return item and f"A.hasNetclass('{item.get('name') or scope[0]['id']}')"
    return None


def compare_rules(cell, board_id, board, project, custom, losses):
    """Each design rule: one for the whole board against KiCad's minimum, and one for a net or a
    net class against the custom rules."""
    minimums = ((project.get('board') or {}).get('design_settings') or {}).get('rules') or {}
    for rule_id, rule in (board.get('rules') or {}).items():
        path = f'/boards/{board_id}/rules/{step(rule_id)}'
        label = f'rule {rule.get("name") or rule_id}'
        limit, scope = rule['constraint'], rule.get('scope') or []
        kind = limit['type']
        cell.compared += 1
        stated = {key: limit[word] for word, key in (('min', 'min'), ('preferred', 'opt'),
                                                     ('max', 'max'))
                  if limit.get(word) is not None}
        if any(part['type'] != 'all' for part in scope):
            condition = rule_condition(board, scope)
            found = next((limits[kind] for where_, limits in custom
                          if condition and where_ == condition and kind in limits), None)
            if found is None:
                # A note that the rule goes into that file does not explain that it is not there.
                cell.gone(losses, path, f'{label} is missing')
            elif set(found) != set(stated) or not all(
                    near(found[key], stated[key]) for key in stated):
                cell.wrong.append(f'{label}: {found}, expected {stated}')
            continue
        field = 'min'
        if kind == 'opaque':
            field = 'expression'
            kind, _, size = (limit['expression'].partition(' ')
                             if limit['language'] == 'board-minimum' else ('', '', ''))
            stated = {'min': size}
        key = MINIMUMS.get(kind)
        if key is None:
            cell.differ(losses, path, f'{label} is missing')
        elif 'min' in stated and not same_value(stated['min'], minimums.get(key)):
            cell.differ(losses, f'{path}/constraint/{field}',
                        f'{label}: {key} {minimums.get(key)}, expected {stated["min"]}')
        for word, key in (('preferred', 'opt'), ('max', 'max')):
            if key in stated:
                cell.differ(losses, f'{path}/constraint/{word}', f'{label}: no {word} value')


def compare_project_rules(cell, document, project, losses):
    """What the document keeps of a KiCad project's own design settings."""
    key = 'kicad.design_rules'
    own = ((document.get('extensions') or {}).get(key) or {}).get('value') or {}
    settings = (project.get('board') or {}).get('design_settings') or {}
    fillets = 'zones_allow_external_fillets'
    wanted = [(f'minimums/{step(name)}', want, (settings.get('rules') or {}).get(name))
              for name, want in (own.get('minimums') or {}).items()]
    wanted += [(f'severities/{step(name)}', want, (settings.get('rule_severities') or {}).get(name))
               for name, want in (own.get('severities') or {}).items()]
    if fillets in own:
        wanted.append((fillets, own[fillets], settings.get(fillets)))
    for field, want, got in wanted:
        cell.compared += 1
        if not same_value(want, got):
            path = f'/extensions/{key}/{field}'
            (cell.noted if path in losses.paths else cell.wrong).append(
                f'{field} {got}, expected {want}')


# --- Reporting ------------------------------------------------------------------------------

def cell_text(text):
    return re.sub(r'\s+', ' ', text).replace('\\', '\\\\').replace('|', '\\|').replace('<', '&lt;')


def markdown(report):
    rows = report['boards']
    lines = [f'# Our KiCad boards in KiCad {report["kicad"]}', '',
             f'| Result ({len(rows)} boards) | ' + ' | '.join(COLUMNS[:-1]) + ' |',
             '|---' * len(COLUMNS) + '|']
    checked = [row['cells'] for row in rows if row['cells']]
    for word in ('right', 'noted', 'wrong'):
        counts = [str(sum(cells[c]['result'] == word for cells in checked)) for c in COLUMNS[:-1]]
        lines.append(f'| {word} | ' + ' | '.join(counts) + ' |')
    empty = [str(sum(cells[c]['result'] == 'right' and not cells[c]['compared']
                     for cells in checked)) for c in COLUMNS[:-1]]
    lines += ['| right, with nothing to compare | ' + ' | '.join(empty) + ' |', '',
              '| Board | ' + ' | '.join(COLUMNS) + ' |', '|---' * (len(COLUMNS) + 1) + '|']
    for row in rows:
        if row['cells']:
            counts = row['note_counts']
            texts = [row['cells'][c]['text'] for c in COLUMNS[:-1]]
            texts.append(f'{counts["document"]} reading, {counts["kicad"]} writing')
        else:
            texts = [f'the check broke: {row["error"]}'] + [''] * (len(COLUMNS) - 1)
        lines.append('| ' + ' | '.join(cell_text(t) for t in [row['board'], *texts]) + ' |')
    return '\n'.join(lines) + '\n'


# The columns that must not be wrong on our own test boards.
JOINED = ('nets', 'pads', 'connections', 'shorts')
KNOWN = Path(__file__).with_name('kicad-known.json')
NO_EXPORT = 'KiCad could not export it'


def failures(rows, known):
    """The wrong results that fail the check, and the listed differences that did not happen.
    `known` lists the expected ones: the board, the column, the difference as the check prints
    it, and why it is expected. An export that failed is never expected."""
    listed = {(entry['board'], entry['column'], entry['difference']): False for entry in known}
    new = []
    for row in rows:
        for column, cell in row['cells'].items():
            for text in cell.get('wrong', []):
                if column != 'loads' and text.startswith(NO_EXPORT):
                    new.append(f'{row["board"]}: {column}: {text}')
                elif column in JOINED:
                    key = row['board'], column, text
                    if key in listed:
                        listed[key] = True
                    else:
                        new.append(f'{row["board"]}: {column}: {text}')
    gone = [f'{board}: {column}: no longer happens: {text}'
            for (board, column, text), seen in listed.items() if not seen]
    return new + gone


def exit_code(rows, known=None):
    """2 when the check broke, else 1 when KiCad cannot load a board or, unless `known` is None,
    for what `failures` finds."""
    if not rows or any('error' in row for row in rows):
        return 2
    if any(row['cells']['loads']['result'] != 'right' for row in rows):
        return 1
    return int(known is not None and bool(failures(rows, known)))


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('converted', type=Path)
    parser.add_argument('out', type=Path)
    parser.add_argument('--kicad-cli', default='kicad-cli')
    parser.add_argument('--kicad-python', default=sys.executable)
    parser.add_argument('--jobs', type=int, default=os.cpu_count() or 1)
    parser.add_argument('--known', type=Path, default=KNOWN,
                        help='the expected differences of our test boards')
    parser.add_argument('--measure', action='store_true',
                        help='for boards that are only measured: fail only when KiCad cannot '
                             'load one or the check breaks')
    parser.add_argument('--opens', type=Path, action='append', default=[],
                        help='a folder of written boards that KiCad only has to load')
    args = parser.parse_args()
    known = None if args.measure else json.loads(args.known.read_text(encoding='utf-8'))
    names = sorted(path.name.removesuffix('.kicad_pcb')
                   for path in args.converted.glob('*.kicad_pcb')
                   # A source board beside its conversion: see `original_refilled`.
                   if not path.name.endswith('.original.kicad_pcb'))
    if not names:
        print(f'no boards in {args.converted}', file=sys.stderr)
        return 2
    args.out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as scratch:
        scratch = Path(scratch)
        (scratch / 'homes').mkdir()
        kicad = KiCad(args.kicad_cli, scratch / 'homes', args.kicad_python)
        version = kicad.run('version')
        if version.returncode != 0:
            print(f'kicad-cli does not run: {version.stdout}', file=sys.stderr)
            return 2

        def check(name):
            work = scratch / 'boards' / name
            work.mkdir(parents=True)
            try:
                return check_board(kicad, name, args.converted, work)
            except Exception as error:  # Report every other board before we fail.
                return {'board': name, 'cells': {}, 'error': f'{type(error).__name__}: {error}'}

        opened = [(i, pcb) for i, folder in enumerate(args.opens)
                  for pcb in sorted(folder.glob('*.kicad_pcb'))]
        # A folder without boards would pass for the wrong reason.
        empty = [folder for folder in args.opens if not any(folder.glob('*.kicad_pcb'))]
        if empty:
            print(f'no boards in {empty[0]}', file=sys.stderr)
            return 2

        with ThreadPoolExecutor(max(1, args.jobs)) as pool:
            rows = list(pool.map(check, names))
            reasons = pool.map(lambda found: open_board(
                kicad, found[1], scratch / 'opens' / str(found[0]) / found[1].stem), opened)
            unloaded = [f'{pcb.parent.name}/{pcb.name}: KiCad could not load the file: {why}'
                        for (_, pcb), why in zip(opened, reasons) if why]
    report = {'kicad': version.stdout.split()[-1], 'boards': rows}
    (args.out / 'kicad-acceptance.json').write_text(
        json.dumps(report, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')
    text = markdown(report)
    (args.out / 'kicad-acceptance.md').write_text(text, encoding='utf-8')
    print(text)
    if args.opens:
        print(f'KiCad loaded {len(opened) - len(unloaded)} of {len(opened)} other boards')
    for line in unloaded:
        print(line, file=sys.stderr)
    for row in rows:
        if 'error' in row:
            print(f'{row["board"]}: the check broke: {row["error"]}', file=sys.stderr)
        elif row['cells']['loads']['result'] != 'right':
            print(f'{row["board"]}: KiCad could not load the file: '
                  f'{row["cells"]["loads"]["text"]}', file=sys.stderr)
    if known is not None:
        for line in failures([row for row in rows if 'error' not in row], known):
            print(line, file=sys.stderr)
    code = exit_code(rows, known)
    return code if code else int(bool(unloaded))


if __name__ == '__main__':
    sys.exit(main())
