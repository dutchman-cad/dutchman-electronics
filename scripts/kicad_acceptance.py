#!/usr/bin/env python3
"""Check our written KiCad boards with KiCad itself. Uses only the standard library.

  kicad_acceptance.py CONVERTED_DIR OUT_DIR [--kicad-cli kicad-cli] [--jobs N]

CONVERTED_DIR holds NAME.kicad_pcb, NAME.neutral.json, and NAME.notes.json for each board, as
the example `altium_to_targets` of crates/board-neutral writes them. We run kicad-cli on every
board and compare what it says with the neutral document. OUT_DIR gets kicad-acceptance.json
and kicad-acceptance.md. docs/neutral-format/kicad-acceptance.md explains each cell.

Exit code: 0 when KiCad loaded every board (wrong cells are results, not failures), 1 when it
could not load one, 2 when the check itself broke.
"""
import argparse
from concurrent.futures import ThreadPoolExecutor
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

COLUMNS = ('loads', 'nets', 'stackup', 'drills', 'zones', 'notes')
# Drill files and the job file, millimeters.
TOLERANCE = 0.001
# One step of the netlist's coordinates, 0.0001 inch, in millimeters.
NETLIST_STEP = 0.00254
NO_NET = 'N/C'
COMMAND_TIMEOUT = 300
# Rounding of decimal numbers in binary must not fail a comparison at exactly the tolerance.
ROUNDING = 1e-9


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
    r'.{10}X(?P<x>[+-][0-9]{6})Y(?P<y>[+-][0-9]{6})')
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
    if not ended:
        raise ParseError('the netlist has no end record')
    for point in points:
        name = point['net']
        point['net'] = None if name == NO_NET else net_key(aliases.get(name, name))
    return points


COORDINATES = r'(?:X([+-]?[0-9]*\.?[0-9]+))?(?:Y([+-]?[0-9]*\.?[0-9]+))?'
HIT = re.compile(COORDINATES + '(?:G85' + COORDINATES + ')?')
TOOL = re.compile(r'T([0-9]+)C([0-9]*\.?[0-9]+)')
PLATING = {'Plated': True, 'NonPlated': False, 'MixedPlating': None}


def parse_excellon(text):
    """The holes of a metric drill file with decimal points: plated, diameter, start, and end."""
    holes, tools = [], {}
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
                word = attribute[2].split(',')[0]
                if word not in PLATING:
                    raise bad('unknown plating')
                if attribute[1].startswith('TF'):
                    file_plated = PLATING[word]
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
                          'start': ends[0], 'end': ends[1]})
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
                             else re.sub(r'\\(.)', r'\1', token[2], flags=re.S))
    if len(stack) != 1 or len(stack[0]) != 1 or stack[0][0][:1] != ['kicad_pcb']:
        raise ParseError('not one KiCad board')
    return stack[0][0]


def children(node, name):
    return [c for c in node if isinstance(c, list) and c[:1] == [name]]


def zone_nets(board):
    """The net name of each copper zone (empty for none). Rule areas hold no copper."""
    return [net[0][-1] if (net := children(zone, 'net')) else ''
            for zone in children(board, 'zone') if not children(zone, 'keepout')]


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


def net_of(board, reference):
    """(state, name) of a net reference; an absent one is unknown."""
    state = (reference or {}).get('state', 'unknown')
    return state, net_key(board['nets'][reference['id']]['net_name']) if state == 'net' else None


def neutral_points(board_id, board):
    """What the netlist should say for each pad and via."""
    points = []
    for path, component, pad_id, pad in pads(board_id, board):
        x, y = placed(component['placement'], pad['position']['x'], pad['position']['y'])
        state, net = net_of(board, component.get('pad_nets', {}).get(pad_id))
        points.append({'path': path, 'ref': net_key(component['designator'])[:6],
                       'label': f'{component["designator"]} {pad_id}', 'pin': pad.get('number'),
                       'state': state, 'net': net, 'x': x, 'y': y})
    for via_id, via in board.get('vias', {}).items():
        state, net = net_of(board, via.get('net'))
        points.append({'path': f'/boards/{board_id}/vias/{via_id}', 'ref': 'VIA',
                       'label': f'via {via_id}', 'pin': None, 'state': state, 'net': net,
                       'x': via['position']['x'], 'y': via['position']['y']})
    return points


def neutral_holes(board_id, board):
    """Every drilled hole on the board, as the two ends of the tool's travel."""
    found = []

    def add(path, drill, place):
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
                      'at': place(x, y), 'start': place(x - dx, y - dy),
                      'end': place(x + dx, y + dy)})

    for path, component, _, pad in pads(board_id, board):
        def on_board(x, y, component=component, pad=pad):
            x, y = turned(x, y, pad.get('rotation', 0.0))
            return placed(component['placement'], x + pad['position']['x'],
                          y + pad['position']['y'])
        for i, drill in enumerate(pad.get('drills', [])):
            add(f'{path}/drills/{i}', drill, on_board)
    for via_id, via in board.get('vias', {}).items():
        def at_via(x, y, via=via):
            return x + via['position']['x'], y + via['position']['y']
        for i, drill in enumerate(via.get('drills', [])):
            add(f'/boards/{board_id}/vias/{via_id}/drills/{i}', drill, at_via)
    for i, drill in enumerate(board.get('drills', [])):
        add(f'/boards/{board_id}/drills/{i}', drill, lambda x, y: (x, y))
    return found


# --- Comparing ------------------------------------------------------------------------------

class Losses:
    """The writer's loss notes, by path.

    The writer also puts one note on every nonempty collection of a board (`/boards/ID/vias`),
    whatever happened to its members. Such a note explains no single difference.
    """

    def __init__(self, notes):
        self.paths = {path for note in notes for path in note['paths']}

    def cover(self, path):
        parts = path.split('/')
        return any('/'.join(parts[:n]) in self.paths for n in range(5, len(parts) + 1))


class Cell:
    """One comparison: how much we compared, what is wrong, and what a loss note explains."""

    def __init__(self, compared=0):
        self.compared = compared
        self.wrong = []
        self.noted = []
        self.written = True

    def differ(self, losses, path, text):
        (self.noted if losses.cover(path) else self.wrong).append(text)

    def result(self):
        if self.wrong:
            word, items = 'wrong', self.wrong
        elif not self.written:
            word, items = 'not written', []
        elif self.noted:
            word, items = 'noted', self.noted
        else:
            word, items = 'right', []
        text = word
        if items:
            more = f'; and {len(items) - 3} more' if len(items) > 3 else ''
            text += f': {"; ".join(items[:3])}{more}'
        return {'result': word, 'text': text, 'compared': self.compared,
                'wrong': self.wrong, 'noted': self.noted}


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


def where(x, y):
    # Adding zero turns -0.0 into 0.0.
    return f'({round(x, 3) + 0.0:g}, {round(y, 3) + 0.0:g})'


def compare_nets(expected, actual, losses):
    cell = Cell(len(expected))

    def same(point, record):
        pin = (point['pin'] is None or record['pin'] is None
               or net_key(point['pin'])[:4] == net_key(record['pin']))
        return (point['ref'] == net_key(record['ref']), point['net'] == record['net'], pin)

    pairs, missing, extra = pair(expected, actual, lambda p: (p['x'], p['y']), NETLIST_STEP,
                                 lambda p, r: sum(w * s for w, s in zip((4, 2, 1), same(p, r))))
    for point, record in pairs:
        ref, net, pin = same(point, record)
        label = f'{point["label"]} at {where(point["x"], point["y"])}'
        if not ref:
            cell.differ(losses, point['path'], f'{label}: reference {record["ref"]}')
        if not pin:
            cell.differ(losses, point['path'] + '/number',
                        f'{label}: pin {record["pin"] or "empty"}, expected {point["pin"]}')
        if point['state'] == 'unknown':
            cell.differ(losses, point['path'] + '/net',
                        f'{label}: unknown net became {record["net"] or "no net"}')
        elif not net:
            cell.differ(losses, point['path'] + '/net',
                        f'{label}: net {record["net"] or "none"}, expected {point["net"] or "none"}')
    for point in missing:
        cell.differ(losses, point['path'],
                    f'{point["label"]} at {where(point["x"], point["y"])} is missing')
    for record in extra:
        cell.wrong.append(f'{record["ref"]} {record["pin"] or ""}'.rstrip()
                          + f' at {where(record["x"], record["y"])} is extra')
    return cell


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
                hole['plating'] == ('plated' if drilled['plated'] else 'unplated'), travel)

    pairs, missing, extra = pair(expected, actual,
                                 lambda h: h['at'] if 'at' in h else middle(h), TOLERANCE,
                                 lambda h, d: sum(same(h, d)))
    for hole, drilled in pairs:
        if not all(same(hole, drilled)):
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


def compare_stackup(board_id, board, job, written, losses):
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
    if not written:
        cell.written = False
        return cell
    kinds = {'copper': 'Copper', 'solder_mask': 'SolderMask', 'dielectric': 'Dielectric'}
    copper = [s for s in strata
              if s.get('layer') and board['layers'][s['layer']]['kind'] == 'copper']
    expected = []
    for i, stratum in enumerate(strata):
        kind = board['layers'][stratum['layer']]['kind'] if stratum.get('layer') else 'dielectric'
        path = f'/boards/{board_id}/stackup/strata/{i}'
        if losses.cover(path) or kind not in kinds:
            cell.differ(losses, path, f'stratum {i} ({kind.replace("_", " ")}) is missing')
            continue
        name = None
        if kind == 'copper':
            n = next(k for k, s in enumerate(copper) if s is stratum)
            name = 'F.Cu' if n == 0 else 'B.Cu' if n + 1 == len(copper) else f'In{n}.Cu'
        expected.append((i, path, kinds[kind], name, stratum.get('thickness')))
    cell.compared += len(expected)
    if job['copper_layers'] != len(copper):
        cell.wrong.append(f'{job["copper_layers"]} copper layers, expected {len(copper)}')
    kinds_written = [layer['type'] for layer in job['layers']]
    if kinds_written != [e[2] for e in expected]:
        cell.wrong.append(f'{len(kinds_written)} layers ({", ".join(kinds_written)}), expected '
                          f'{len(expected)} ({", ".join(e[2] for e in expected)})')
        return cell
    for (i, path, kind, name, thickness), layer in zip(expected, job['layers']):
        label = name or f'{kind} {i}'
        if name and layer['name'] != name:
            cell.wrong.append(f'{layer["name"]} in place of {name}')
        if (thickness is None) != (layer['thickness'] is None) or (
                thickness is not None and not near(thickness, layer['thickness'])):
            cell.differ(losses, path + '/thickness',
                        f'{label} is {layer["thickness"]} mm, expected {thickness} mm')
    return cell


def compare_zones(board_id, board, nets, losses):
    zones, regions = board.get('zones', {}), board.get('copper_regions', {})
    cell = Cell(len(zones))
    remaining = list(nets)
    if not nets and (zones or regions):
        cell.written = False
        return cell
    for zone_id, zone in zones.items():
        state, _ = net_of(board, zone.get('net'))
        name = board['nets'][zone['net']['id']]['net_name'] if state == 'net' else ''
        if name in remaining:
            remaining.remove(name)
        else:
            cell.differ(losses, f'/boards/{board_id}/zones/{zone_id}',
                        f'zone {zone_id} on {name or "no net"} is missing')
    cell.wrong.extend(f'a zone on {name or "no net"} is extra' for name in remaining)
    if regions:
        cell.noted.append(f'{len(regions)} copper region{"s" if len(regions) > 1 else ""} '
                          'not written')
    return cell


# --- Running KiCad --------------------------------------------------------------------------

class KiCad:
    """Runs kicad-cli. Runs at the same time need their own settings folder each."""

    def __init__(self, program, homes):
        self.program = program
        self.homes = homes
        self.local = threading.local()

    def run(self, *args):
        if not hasattr(self.local, 'home'):
            self.local.home = tempfile.mkdtemp(dir=self.homes)
        env = {**os.environ, 'HOME': self.local.home}
        for name in ('XDG_CONFIG_HOME', 'XDG_CACHE_HOME', 'XDG_DATA_HOME'):
            env.pop(name, None)
        try:
            return subprocess.run([self.program, *args], env=env, text=True, errors='replace',
                                  stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                  stderr=subprocess.STDOUT, timeout=COMMAND_TIMEOUT)
        except subprocess.TimeoutExpired as error:
            raise KiCadError(f'no answer in {COMMAND_TIMEOUT} seconds') from error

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
    losses = Losses(notes['kicad'])
    # KiCad writes settings beside a board, so it gets a copy.
    pcb = work / f'{name}.kicad_pcb'
    shutil.copyfile(source / pcb.name, pcb)
    written = parse_board(pcb.read_text(encoding='utf-8'))
    counts = {stage: sum(note['count'] for note in notes[stage]) for stage in notes}
    row = {'board': name, 'cells': {}, 'violations': {}, 'note_counts': counts}
    cells = row['cells']

    report = work / 'drc.json'
    try:
        kicad.make(report, 'pcb', 'drc', '--format', 'json', '--severity-all', '-o', str(report),
                   str(pcb))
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

    def nets():
        output = work / 'netlist.d356'
        kicad.make(output, 'pcb', 'export', 'ipcd356', '-o', str(output), str(pcb))
        return compare_nets(neutral_points(board_id, board),
                            parse_ipcd356(output.read_text(encoding='utf-8')), losses)

    def stackup():
        folder = work / 'gerbers'
        output = folder / f'{name}-job.gbrjob'
        kicad.make(output, 'pcb', 'export', 'gerbers', '--layers', 'F.Cu,B.Cu',
                   '-o', f'{folder}/', str(pcb))
        has_stackup = any(children(setup, 'stackup') for setup in children(written, 'setup'))
        return compare_stackup(board_id, board, parse_job(output.read_text(encoding='utf-8')),
                               has_stackup, losses)

    def drills():
        folder = work / 'drills'
        kicad.make(folder, 'pcb', 'export', 'drill', '--format', 'excellon',
                   '--excellon-separate-th', '-o', f'{folder}/', str(pcb))
        holes = [hole for path in sorted(folder.glob('*.drl'))
                 for hole in parse_excellon(path.read_text(encoding='utf-8'))]
        return compare_drills(neutral_holes(board_id, board), holes, losses)

    def zones():
        found = []
        if children(written, 'zone'):
            # KiCad's own saved copy lists the zones it read.
            saved = work / 'saved.kicad_pcb'
            shutil.copyfile(pcb, saved)
            output = work / 'saved.json'
            kicad.make(output, 'pcb', 'drc', '--format', 'json', '--refill-zones', '--save-board',
                       '-o', str(output), str(saved))
            found = zone_nets(parse_board(saved.read_text(encoding='utf-8')))
        return compare_zones(board_id, board, found, losses)

    for column, compare in (('nets', nets), ('stackup', stackup), ('drills', drills),
                            ('zones', zones)):
        try:
            cell = compare()
        except KiCadError as error:
            cell = Cell()
            cell.wrong.append(f'KiCad could not export it: {error}')
        cells[column] = cell.result()
    return row


# --- Reporting ------------------------------------------------------------------------------

def cell_text(text):
    return re.sub(r'\s+', ' ', text).replace('\\', '\\\\').replace('|', '\\|').replace('<', '&lt;')


def markdown(report):
    rows = report['boards']
    lines = [f'# Our KiCad boards in KiCad {report["kicad"]}', '',
             f'| Result ({len(rows)} boards) | ' + ' | '.join(COLUMNS[:-1]) + ' |',
             '|---' * len(COLUMNS) + '|']
    checked = [row['cells'] for row in rows if row['cells']]
    for word in ('right', 'noted', 'not written', 'wrong'):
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


def exit_code(rows):
    if not rows or any('error' in row for row in rows):
        return 2
    return int(any(row['cells']['loads']['result'] != 'right' for row in rows))


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('converted', type=Path)
    parser.add_argument('out', type=Path)
    parser.add_argument('--kicad-cli', default='kicad-cli')
    parser.add_argument('--jobs', type=int, default=os.cpu_count() or 1)
    args = parser.parse_args()
    names = sorted(path.name.removesuffix('.kicad_pcb')
                   for path in args.converted.glob('*.kicad_pcb'))
    if not names:
        print(f'no boards in {args.converted}', file=sys.stderr)
        return 2
    args.out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as scratch:
        scratch = Path(scratch)
        (scratch / 'homes').mkdir()
        kicad = KiCad(args.kicad_cli, scratch / 'homes')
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

        with ThreadPoolExecutor(max(1, args.jobs)) as pool:
            rows = list(pool.map(check, names))
    report = {'kicad': version.stdout.split()[-1], 'boards': rows}
    (args.out / 'kicad-acceptance.json').write_text(
        json.dumps(report, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')
    text = markdown(report)
    (args.out / 'kicad-acceptance.md').write_text(text, encoding='utf-8')
    print(text)
    for row in rows:
        if 'error' in row:
            print(f'{row["board"]}: the check broke: {row["error"]}', file=sys.stderr)
        elif row['cells']['loads']['result'] != 'right':
            print(f'{row["board"]}: KiCad could not load the file: '
                  f'{row["cells"]["loads"]["text"]}', file=sys.stderr)
    return exit_code(rows)


if __name__ == '__main__':
    sys.exit(main())
