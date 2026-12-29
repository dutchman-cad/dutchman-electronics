"""We check the KiCad acceptance script on small hand-written samples, without KiCad."""

import math
import contextlib
import importlib.util
import io
import json
from pathlib import Path
import stat
import sys
import tempfile
import unittest
from unittest import mock

SCRIPT = Path(__file__).resolve().parents[1] / 'kicad_acceptance.py'
SPEC = importlib.util.spec_from_file_location('kicad_acceptance', SCRIPT)
check = importlib.util.module_from_spec(SPEC)
with mock.patch.object(sys, 'path', [str(SCRIPT.parent), *sys.path]):
    SPEC.loader.exec_module(check)

BOARDS = SCRIPT.parents[1] / 'crates/kicad-pcb/tests/boards'
UNUSED = (SCRIPT.parents[1] / 'board-format/crates/dutchman-board-format-kicad/tests/data'
          / 'k10-unused-layers.kicad_pcb')

NETLIST = '''\
P  JOB   sample
P  UNITS CUST 0
P  NNAMEM0000 A_NET_NAME_LONGER_THAN_14
317SIG              VIA        MD0157PA00X+003937Y+007874X0315Y0000R000 S3
307M0000            VIA        MD0157PA01X+007874Y-003937               S3L01L02
027M0000            VIA               A01X+007874Y-003937X0315Y0000R000 S3
327N/C              R1    -2          A01X+011811Y+007874X0394Y0394R000 S3
367N/C              LONGRE     MD0394UA00X+015748Y+007874X0394Y0000R000 S3
999
'''

DRILLS = '''\
M48
; #@! TF.FileFunction,MixedPlating,1,2
FMAT,2
METRIC
; #@! TA.AperFunction,Plated,PTH,ViaDrill
T1C0.400
; #@! TA.AperFunction,NonPlated,NPTH,ComponentDrill
T2C1.000
%
G90
G05
T1
X10.0Y20.0
X12.5
T2
X20.0Y5.0G85X21.0Y5.0
G05
M30
'''

JOB = {
    'GeneralSpecs': {'LayerNumber': 2, 'BoardThickness': 1.6},
    'MaterialStackup': [
        {'Type': 'Legend', 'Name': 'Top Silk Screen'},
        {'Type': 'Copper', 'Thickness': 0.035, 'Name': 'F.Cu'},
        {'Type': 'Dielectric', 'Thickness': 1.53, 'Name': 'F.Cu/B.Cu'},
        {'Type': 'Copper', 'Thickness': 0.035, 'Name': 'B.Cu'},
    ],
}

STACK = '''(setup (stackup (layer "F.Cu" (type "copper") (thickness 0.035))
  (layer "dielectric 1" (thickness 1.53)) (layer "B.Cu" (type "copper") (thickness 0.035))))'''


# KiCad's copy of `board()`: Y down, and the turn of a pad holds that of its part.
LAYERS = '(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user))'
VIA = '(via (at 10 -20) (size 0.8) (drill 0.4) (layers "F.Cu" "B.Cu") (net "sig"))'
PART = '''(footprint "f" (layer "F.Cu") (at 30 -20 90) (property "Reference" "R1")
  (pad "2" thru_hole oval (at 1 0 90) (size 4 2) (drill oval 3 1) (layers "*.Cu" "*.Mask")
    (net "GND") (solder_mask_margin 0.1)))'''


def shape(kind, **numbers):
    return {'state': 'shape', 'shape': {'type': kind, **numbers}}


def board():
    """A via at (10, 20) on SIG, and R1 at (30, 20) turned 90 degrees with a slotted pad."""
    through = {'type': 'through'}
    ring, oval = shape('circle', diameter=0.8), shape('oval', width=4.0, height=2.0)
    return {
        'layers': {'top': {'kind': 'copper', 'side': 'top'},
                   'bottom': {'kind': 'copper', 'side': 'bottom'},
                   'mask': {'kind': 'solder_mask', 'side': 'top'},
                   'low_mask': {'kind': 'solder_mask', 'side': 'bottom'},
                   'paste': {'kind': 'paste', 'side': 'top'},
                   'silk': {'kind': 'silkscreen', 'side': 'top'}},
        'stackup': {'nominal_thickness': 1.6, 'strata': [
            {'id': 'a', 'layer': 'top', 'thickness': 0.035},
            {'id': 'b', 'thickness': 1.53},
            {'id': 'c', 'layer': 'bottom', 'thickness': 0.035}]},
        'nets': {'n1': {'net_name': 'sig'}, 'n2': {'net_name': 'GND'}},
        'footprints': {'f': {'pads': {'p': {
            'number': '2', 'position': {'x': 1.0, 'y': 0.0}, 'rotation': 0.0,
            'drills': [{'profile': {'type': 'slot', 'width': 1.0, 'length': 3.0},
                        'plating': 'plated', 'span': through}],
            'padstack': {'layers': {'top': oval, 'bottom': oval},
                         'margins': {'mask': {'absolute': 0.1}, 'low_mask': {'absolute': 0.1}}}}}}},
        'components': {'c': {'footprint': 'f', 'designator': 'R1',
                             'placement': {'position': {'x': 30.0, 'y': 20.0}, 'rotation': 90.0,
                                           'side': 'top'},
                             'pad_nets': {'p': {'state': 'net', 'id': 'n2'}}}},
        'vias': {'v': {'net': {'state': 'net', 'id': 'n1'}, 'position': {'x': 10.0, 'y': 20.0},
                       'via_type': 'through', 'span': {'start': 'top', 'end': 'bottom'},
                       'padstack': {'layers': {'top': ring, 'bottom': ring}},
                       'drills': [{'profile': {'type': 'round', 'diameter': 0.4},
                                   'plating': 'plated', 'span': through}]}},
    }


def gerber(*lines):
    return '\n'.join(['%FSLAX46Y46*%', '%MOMM*%', '%LPD*%', 'G01*', *lines, 'M02*', ''])


def losses(*paths):
    return check.Losses([{'paths': [path]} for path in paths])


def record(net, ref, pin, x, y):
    return {'net': net, 'ref': ref, 'pin': pin, 'x': x, 'y': y}


def hole(diameter, start, end=None, plated=True, layers=('F.Cu', 'B.Cu')):
    return {'plated': plated, 'diameter': diameter, 'start': start, 'end': end or start,
            'layers': layers}


def parsed(*items):
    return check.parse_board(f'(kicad_pcb {LAYERS} {" ".join(items)})')


def read(name):
    return check.parse_board((BOARDS / f'{name}.kicad_pcb').read_text(encoding='utf-8'))


class NetlistTests(unittest.TestCase):
    def test_reads_net_reference_pin_and_position(self):
        points = check.parse_ipcd356(NETLIST)
        self.assertEqual([(p['net'], p['ref'], p['pin']) for p in points], [
            ('SIG', 'VIA', ''), ('A_NET_NAME_LONGER_THAN_14', 'VIA', ''),
            (None, 'R1', '2'), (None, 'LONGRE', None)])
        for point, x, y in zip(points, (10, 20, 30, 40), (20, -10, 20, 20)):
            self.assertAlmostEqual(point['x'], x, delta=0.001)
            self.assertAlmostEqual(point['y'], y, delta=0.001)

    def test_refuses_what_it_does_not_know(self):
        for old, new in [('CUST 0', 'CUST 1'), ('999\n', ''), ('367N/C', '378N/C'),
                         ('X+003937', 'X+00393 '), ('P  UNITS CUST 0\n', ''),
                         ('027M0000', '027SIG  ')]:
            with self.subTest(new=new), self.assertRaises(check.ParseError):
                check.parse_ipcd356(NETLIST.replace(old, new, 1))

    def test_net_names_are_compared_as_the_netlist_prints_them(self):
        self.assertEqual(check.net_key('Net with \u00dc'), 'NET?WITH??')


class DrillTests(unittest.TestCase):
    def test_reads_tools_hits_slots_and_plating(self):
        self.assertEqual(check.parse_excellon(DRILLS), [
            hole(0.4, (10.0, 20.0), layers=(1, 2)), hole(0.4, (12.5, 20.0), layers=(1, 2)),
            hole(1.0, (20.0, 5.0), (21.0, 5.0), plated=False, layers=(1, 2))])

    def test_the_layers_of_a_file_get_names(self):
        stack = ['F.Cu', 'In1.Cu', 'In2.Cu', 'B.Cu']
        holes = [hole(0.4, (1, 1), layers=numbers) for numbers in [(1, 4), (2, 3)]]
        self.assertEqual([h['layers'] for h in check.numbered(holes, stack)],
                         [('F.Cu', 'B.Cu'), ('In1.Cu', 'In2.Cu')])
        with self.assertRaises(check.ParseError):
            list(check.numbered([hole(0.4, (1, 1), layers=(1, 5))], stack))

    def test_a_tool_without_its_own_plating_uses_the_files(self):
        text = DRILLS.replace('; #@! TA.AperFunction,Plated,PTH,ViaDrill\n', '')
        self.assertRaises(check.ParseError, check.parse_excellon, text)
        text = text.replace('MixedPlating', 'NonPlated')
        self.assertFalse(check.parse_excellon(text)[0]['plated'])

    def test_refuses_what_it_does_not_know(self):
        for old, new in [('METRIC', 'INCH'), ('METRIC\n', ''), ('M30\n', ''), ('T2\n', 'T3\n'),
                         ('X12.5', 'G00X12.5'), ('X10.0Y20.0', 'X10.0'),
                         ('MixedPlating', 'Other'), (',1,2', '')]:
            with self.subTest(new=new), self.assertRaises(check.ParseError):
                check.parse_excellon(DRILLS.replace(old, new, 1))


class JobAndBoardTests(unittest.TestCase):
    def test_reads_the_physical_layers(self):
        job = check.parse_job(json.dumps(JOB))
        self.assertEqual((job['copper_layers'], job['thickness']), (2, 1.6))
        self.assertEqual([(e['type'], e['name'], e['thickness']) for e in job['layers']], [
            ('Copper', 'F.Cu', 0.035), ('Dielectric', 'F.Cu/B.Cu', 1.53),
            ('Copper', 'B.Cu', 0.035)])
        with self.assertRaises(check.ParseError):
            check.parse_job('{"GeneralSpecs": {}}')

    def test_reads_each_sublayer_of_a_dielectric(self):
        text = '''(kicad_pcb (setup (stackup (layer "F.Cu" (thickness 0.035))
            (layer "dielectric 1" (type "core") (thickness 0.11) (material "MatA")
                (epsilon_r 4.1) (loss_tangent 0.011) addsublayer (thickness 0.13)
                (material "MatB") (epsilon_r 3.3) (loss_tangent 0.013))
            (layer "B.Cu" (thickness 0.035)))))'''
        sheets = check.saved_dielectrics(check.parse_board(text))
        self.assertEqual([(s['thickness'], s['material'], s['epsilon_r'], s['loss_tangent'])
                          for s in sheets],
                         [('0.11', 'MatA', '4.1', '0.011'), ('0.13', 'MatB', '3.3', '0.013')])
        cell = check.Cell()
        stratum = {'material': 'MatA', 'dielectric_constant': 4.1, 'loss_tangent': 0.011}
        check.compare_materials(cell, '/p', 'sheet', stratum, sheets[0], losses())
        self.assertEqual(cell.wrong, [])
        check.compare_materials(cell, '/p', 'sheet', stratum, sheets[1], losses())
        self.assertEqual(len(cell.wrong), 3)
        # The type of the layer holds for each of its sublayers.
        self.assertEqual([s['type'] for s in sheets], ['core', 'core'])
        cell = check.Cell()
        check.compare_materials(cell, '/p', 'sheet', {'dielectric_type': 'prepreg'}, sheets[1],
                                losses())
        self.assertEqual(cell.wrong, ['sheet is a core, expected prepreg'])

    def test_compares_the_color_words(self):
        saved = check.parse_board('''(kicad_pcb (setup (stackup
            (layer "F.SilkS" (color "White")) (layer "F.Mask" (color "#33CC99")))))''')
        board = {'appearance': {
            'solder_mask': {'top': {'source': '#33CC99'}, 'bottom': {'source': 'Red'}},
            'silkscreen': {'top': {'source': 'White'}, 'bottom': {'rgba': [1, 1, 1, 1]}}}}
        cell = check.Cell()
        check.compare_colors(cell, 'b', board, saved, losses())
        self.assertEqual(cell.compared, 3)
        self.assertEqual(cell.wrong, ['B.Mask has the color None, expected Red'])
        cell = check.Cell()
        check.compare_colors(cell, 'b', board, saved,
                             losses('/boards/b/appearance/solder_mask/bottom'))
        self.assertEqual((cell.wrong, len(cell.noted)), ([], 1))

    def test_reads_zones_without_rule_areas(self):
        text = r'''(kicad_pcb (zone (net "A \"(1)\"")) (zone (keepout)) (zone (layer "F.Cu"))
            (footprint "f" (zone (net "B"))))'''
        self.assertEqual(check.zone_layers(check.parse_board(text)),
                         [('A "(1)"', None), ('', 'F.Cu')])
        self.assertEqual(check.parse_board(r'(kicad_pcb "a\r\nb\\n")')[1], 'a\r\nb\\n')
        for bad in ['', '(kicad_pcb', '(kicad_pcb))', '(other)', '(kicad_pcb "x)']:
            with self.subTest(bad=bad), self.assertRaises(check.ParseError):
                check.parse_board(bad)


def line(a, b):
    return {'curve': {'type': 'line', 'start': dict(zip('xy', a)), 'end': dict(zip('xy', b))}}


class CompareTests(unittest.TestCase):
    VIA = '/boards/b/vias/v'
    PAD = '/boards/b/components/c/pads/p'

    def nets(self, records, *paths, data=None):
        points = check.neutral_points('b', data or board())
        return check.compare_nets(points, records, losses(*paths)).result()

    def test_a_via_on_copper_of_another_net_needs_the_note_of_the_short(self):
        data = board()
        records = [record('GND', 'VIA', '', 10, 20), record('GND', 'R1', '2', 30, 21)]
        points = check.neutral_points('b', data)
        words = 'Nets GND and sig touch on Top at (10.000, 20.000) mm in the source file itself'

        def compare(*paths, message=words, found=records):
            notes = [{'message': message, 'paths': list(paths)}]
            return check.compare_nets(points, found, check.Losses(notes),
                                      check.short_nets('b', data, notes)).result()

        noted = compare(self.VIA, self.PAD)
        self.assertEqual((noted['result'], noted['wrong']), ('noted', []))
        self.assertIn('via v at (10, 20): net GND, expected SIG', noted['noted'][0])
        # Without the note, with the via not named, or with no copper of the other net named.
        for paths in [(), (self.PAD,), (self.VIA,)]:
            self.assertEqual(compare(*paths)['result'], 'wrong', paths)
        self.assertEqual(compare(self.VIA, self.PAD, message='other')['result'], 'wrong')
        # A third net is no part of the short, and neither is a via without a net.
        for net in ('OTHER', None):
            found = [record(net, 'VIA', '', 10, 20), records[1]]
            self.assertEqual(compare(self.VIA, self.PAD, found=found)['result'], 'wrong', net)
        # Two notes do not make one: the via's note must name the other copper itself.
        notes = [{'message': words, 'paths': [path]} for path in (self.VIA, self.PAD)]
        apart = check.compare_nets(points, records, check.Losses(notes),
                                   check.short_nets('b', data, notes))
        self.assertEqual(apart.result()['result'], 'wrong')
        # We never saw KiCad give a pad another net.
        found = [record('SIG', 'VIA', '', 10, 20), record('SIG', 'R1', '2', 30, 21)]
        self.assertEqual(compare(self.VIA, self.PAD, found=found)['result'], 'wrong')
        # The note covers no other difference: the via is missing.
        self.assertEqual(compare(self.VIA, self.PAD, found=records[1:])['result'], 'wrong')

    def drills(self, holes, *paths):
        expected = check.neutral_holes('b', board())
        return check.compare_drills(expected, holes, losses(*paths)).result()

    def stackup(self, data, *paths, job=None, written=True):
        parsed = check.parse_job(json.dumps(job or JOB))
        return check.compare_stackup('b', data, parsed, written, losses(*paths)).result()

    def test_nets(self):
        via, pad = record('SIG', 'VIA', '', 10, 20), record('GND', 'R1', '2', 30, 21)
        self.assertEqual(self.nets([pad, via])['text'], 'right')
        self.assertEqual(self.nets([pad, via])['compared'], 2)
        # One netlist step away is the same place; two steps are not.
        self.assertEqual(self.nets([pad, {**via, 'x': 10.0025}])['text'], 'right')
        self.assertEqual(self.nets([pad, {**via, 'x': 10.0051}])['result'], 'wrong')
        self.assertEqual(self.nets([pad, {**via, 'net': None}])['text'],
                         'wrong: via v at (10, 20): net none, expected SIG')
        self.assertIn('pin 3, expected 2', self.nets([{**pad, 'pin': '3'}, via])['text'])
        self.assertEqual(self.nets([{**pad, 'pin': None}, via])['text'], 'right')
        self.assertIn('reference R2', self.nets([{**pad, 'ref': 'R2'}, via])['text'])
        self.assertIn('VIA at (1, 2) is extra',
                      self.nets([pad, via, {**via, 'x': 1, 'y': 2}])['text'])

    def test_a_pad_on_both_faces_without_a_hole_is_two_pads(self):
        via, pad = record('SIG', 'VIA', '', 10, 20), record('GND', 'R1', '2', 30, 21)
        data = board()
        data['footprints']['f']['pads']['p']['drills'] = []
        self.assertEqual(self.nets([pad, pad, via], data=data)['text'], 'right')
        self.assertEqual(self.nets([pad, via], data=data)['text'],
                         'wrong: R1 p at (30, 21) is missing')
        self.assertIn('R1 2 at (30, 21) is extra', self.nets([pad, pad, via])['text'])

    def test_a_surface_pad_on_both_sides_is_one_netlist_record(self):
        # KiCad 10.0.9 writes side A00 for a surface pad with copper on all layers.
        text = '''P  UNITS CUST 0
327GND              R1    -2          A00X+011811Y+008268X1575Y0787R000 S0
999
'''
        points = check.parse_ipcd356(text)
        self.assertEqual(len(points), 2)
        self.assertEqual(points[0], points[1])
        self.assertEqual(len(check.parse_ipcd356(text.replace('A00X', 'A01X'))), 1)

    def test_of_two_pads_at_one_place_the_one_with_copper_is_written(self):
        via, pad = record('SIG', 'VIA', '', 10, 20), record('GND', 'R1', '2', 30, 21)
        data = board()
        pads = data['footprints']['f']['pads']
        bare = {'top': {'state': 'no_copper'}, 'bottom': {'state': 'no_copper'}}
        pads['a'] = {**pads['p'], 'drills': [], 'padstack': {'layers': bare}}
        pads['z'] = pads['a']
        for name in 'az':
            data['components']['c']['pad_nets'][name] = {'state': 'net', 'id': 'n2'}
        notes = [f'/boards/b/components/c/pads/{name}' for name in 'az']
        self.assertEqual(self.nets([pad, via], *notes, data=data)['text'],
                         'noted: R1 a at (30, 21) is missing; R1 z at (30, 21) is missing')

    def test_a_note_explains_only_its_own_object(self):
        pad = record('GND', 'R1', '2', 30, 21)
        self.assertEqual(self.nets([pad], self.VIA)['text'], 'noted: via v at (10, 20) is missing')
        for path in ['/boards/b/vias', '/boards/b/vias/v2', self.PAD]:
            with self.subTest(path=path):
                self.assertEqual(self.nets([pad], path)['result'], 'wrong')

    def test_an_unknown_net_is_never_right(self):
        data = board()
        data['vias']['v']['net'] = {'state': 'unknown'}
        records = [record('GND', 'R1', '2', 30, 21), record(None, 'VIA', '', 10, 20)]
        self.assertEqual(self.nets(records, data=data)['result'], 'wrong')
        self.assertEqual(self.nets(records, self.VIA + '/net', data=data)['result'], 'noted')

    def test_a_pad_on_no_net_is_right_and_one_whose_net_is_unknown_is_noted(self):
        data = board()
        via = record('SIG', 'VIA', '', 10, 20)
        bare, named = record(None, 'R1', '2', 30, 21), record('GND', 'R1', '2', 30, 21)
        data['components']['c']['pad_nets']['p'] = {'state': 'unconnected'}
        self.assertEqual(self.nets([bare, via], data=data)['text'], 'right')
        self.assertEqual(self.nets([named, via], data=data)['result'], 'wrong')
        data['components']['c']['pad_nets']['p'] = {'state': 'unknown'}
        self.assertEqual(self.nets([bare, via], data=data)['result'], 'wrong')
        self.assertEqual(self.nets([bare, via], self.PAD + '/net', data=data)['result'], 'noted')

    def test_the_note_on_unknown_nets_accepts_the_objects_that_it_names(self):
        data = board()
        data['vias']['v']['net'] = {'state': 'unknown'}
        data['components']['c']['pad_nets'] = {}
        via, pad = record(None, 'VIA', '', 10, 20), record(None, 'R1', '2', 30, 21)

        def nets(records, *paths, of=data, words='The original does not say which net this copper '
                                                 'is on, so it has no net in the KiCad board.'):
            said = check.Losses([{'message': words, 'paths': [f'{path}/net' for path in paths]}])
            return check.compare_nets(check.neutral_points('b', of), records, said).result()

        both = nets([via, pad], self.VIA, self.PAD)
        self.assertEqual((both['result'], both['wrong'], len(both['noted'])), ('noted', [], 2))
        # The command's own words for the pads of a KiCad board.
        words = 'The original does not say which net this pad is on, and the new file says the same'
        self.assertEqual(nets([via, pad], self.VIA, self.PAD, words=words)['wrong'], [])
        # An object that the note does not name.
        self.assertEqual(nets([via, pad], self.VIA)['wrong'],
                         ['R1 p at (30, 21): unknown net became no net'])
        # The note says that the pad has no net, so one that it has is made up.
        self.assertEqual(nets([via, {**pad, 'net': 'GND'}], self.VIA, self.PAD)['wrong'],
                         ['R1 p at (30, 21): unknown net became GND'])
        # It is no excuse for a net that the document states and the file does not have.
        self.assertEqual(nets([via, pad], self.VIA, self.PAD, of=board())['wrong'],
                         ['R1 p at (30, 21): net none, expected GND',
                          'via v at (10, 20): net none, expected SIG'])

    def test_bottom_parts_are_mirrored(self):
        placement = {'position': {'x': 5, 'y': 5}, 'rotation': 90, 'side': 'bottom'}
        x, y = check.placed(placement, 1, 2)
        self.assertAlmostEqual(x, 7)
        self.assertAlmostEqual(y, 6)

    def test_drills(self):
        via, slot = hole(0.4, (10, 20)), hole(1.0, (30, 20), (30, 22))
        self.assertEqual(self.drills([slot, via])['text'], 'right')
        # A slot may be cut from either end.
        self.assertEqual(self.drills([hole(1.0, (30, 22), (30, 20)), via])['text'], 'right')
        self.assertEqual(self.drills([slot, hole(0.4, (10.001, 20))])['text'], 'right')
        self.assertEqual(self.drills([slot, hole(0.4, (10.002, 20))])['result'], 'wrong')
        self.assertEqual(
            self.drills([slot, hole(0.402, (10, 20))])['text'],
            'wrong: plated 0.402 mm hole at (10, 20), expected plated 0.4 mm hole')
        self.assertEqual(self.drills([slot, hole(0.4, (10, 20), plated=False)])['result'], 'wrong')
        self.assertEqual(
            self.drills([hole(1.0, (30, 20.5), (30, 21.5)), via])['text'],
            'wrong: plated 1 x 2 mm slot at (30, 21), expected plated 1 x 3 mm slot')
        self.assertEqual(self.drills([slot], self.VIA)['result'], 'noted')

    def test_a_hole_joins_the_layers_the_document_names(self):
        slot, short = hole(1.0, (30, 20), (30, 22)), hole(0.4, (10, 20), layers=('F.Cu', 'In1.Cu'))
        self.assertEqual(self.drills([slot, short])['text'],
                         'wrong: hole at (10, 20) from F.Cu to In1.Cu, expected F.Cu to B.Cu')
        data = board()
        drill = data['vias']['v']['drills'][0]
        drill['span'] = {'type': 'layers', 'start': 'top', 'end': 'bottom'}
        self.assertEqual(check.neutral_holes('b', data)[1]['layers'], ('F.Cu', 'B.Cu'))
        drill['span'] = {'type': 'unknown'}
        holes = check.neutral_holes('b', data)
        self.assertIn('expected an unknown layer', check.compare_drills(
            holes, [slot, hole(0.4, (10, 20))], losses()).result()['text'])

    def test_the_note_on_every_via_explains_nothing(self):
        slot, wide = hole(1.0, (30, 20), (30, 22)), hole(0.5, (10, 20))
        for field in ('drills', 'padstack'):
            self.assertEqual(self.drills([slot, wide], f'{self.VIA}/{field}')['result'], 'wrong')
        self.assertEqual(self.drills([slot, wide], f'{self.VIA}/drills/0')['result'], 'noted')

    def test_stackup(self):
        self.assertEqual(self.stackup(board())['text'], 'right')
        self.assertEqual(self.stackup(board(), written=False)['text'],
                         'wrong: no stack in the file')
        thicker = board()
        thicker['stackup']['strata'][1]['thickness'] = 1.55
        self.assertEqual(self.stackup(thicker)['text'],
                         'wrong: Dielectric 1 is 1.53 mm, expected 1.55 mm')
        thicker['stackup']['nominal_thickness'] = 1.62
        self.assertIn('board thickness 1.6 mm, expected 1.62 mm',
                      self.stackup(thicker, written=False)['text'])
        # KiCad's job lists masks that a document with no mask sheet says nothing of.
        mask = {'Type': 'SolderMask', 'Thickness': 0.01, 'Name': 'Top Solder Mask'}
        masked = {**JOB, 'MaterialStackup': [mask, *JOB['MaterialStackup'], mask]}
        self.assertEqual(self.stackup(board(), job=masked)['text'], 'right')
        fewer = {**JOB, 'MaterialStackup': JOB['MaterialStackup'][:3]}
        self.assertIn('2 layers (Copper, Dielectric), expected 3',
                      self.stackup(board(), job=fewer)['text'])
        # A note at the list of all sheets does not hide them; one at a sheet does.
        self.assertEqual(self.stackup(board(), '/boards/b/stackup/strata')['text'], 'right')
        self.assertIn('expected 2',
                      self.stackup(board(), '/boards/b/stackup/strata/1')['text'])
        # A copper layer with a name of its own has it in the job file, as on
        # k10-bare-openings.
        named = board()
        named['layers']['top']['attributes'] = {'shown_name': 'Top side'}
        renamed = json.loads(json.dumps(JOB).replace('"Name": "F.Cu"}', '"Name": "Top side"}'))
        self.assertEqual(self.stackup(named, job=renamed)['text'], 'right')
        self.assertIn('F.Cu in place of Top side', self.stackup(named)['text'])

    def test_a_source_without_a_stack(self):
        def bare(**changes):
            data = board()
            data['stackup'] = {'nominal_thickness': 1.6, 'strata': [
                {'id': 'a', 'layer': 'top', 'attributes': {}},
                {'id': 'c', 'layer': 'bottom', 'attributes': {}},
                {'id': 'unresolved-interior', 'attributes': {}}], **changes}
            return data

        def result(data, saved=None, stated=False, **general):
            job = {**JOB, 'GeneralSpecs': {**JOB['GeneralSpecs'], **general}}
            return check.compare_stackup('b', data, check.parse_job(json.dumps(job)), False,
                                         losses(), saved, stated).result()
        found = result(bare(), parsed())
        self.assertEqual((found['text'], found['compared']), ('right', 3))
        # The thickness and the copper layers must still agree.
        self.assertEqual(result(bare(), BoardThickness=1.0)['text'],
                         'wrong: board thickness 1.0 mm, expected 1.6 mm')
        self.assertEqual(result(bare(), LayerNumber=4)['text'],
                         'wrong: 4 copper layers, expected 2')
        four = check.parse_board('(kicad_pcb (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) '
                                 '(2 "B.Cu" signal)))')
        self.assertIn('the copper layers are F.Cu, In1.Cu, B.Cu', result(bare(), four)['text'])
        named = check.parse_board('(kicad_pcb (layers (0 "F.Cu" signal "Top side") '
                                  '(2 "B.Cu" signal)))')
        self.assertEqual(result(bare(), named)['text'], 'wrong: Top side in place of F.Cu')
        data = bare()
        data['layers']['top']['attributes'] = {'shown_name': 'Top side'}
        self.assertEqual(result(data, named)['text'], 'right')
        # Anything that the source does say of its stack is lost without one.
        gone = 'wrong: no stack in the file'
        strata = bare()['stackup']['strata']
        self.assertEqual(result(bare(), stated=True)['text'], gone)
        self.assertEqual(result(bare(edge_plating=True))['text'], gone)
        self.assertEqual(result(bare(strata=strata[:2]))['text'], gone)
        self.assertEqual(result(bare(strata=[*strata, {'id': 'd'}]))['text'], gone)
        for key, value in [('thickness', 0.035), ('material', 'FR4'), ('finish', 'ENIG')]:
            for i in range(3):
                said = [{**sheet, key: value} if j == i else sheet
                        for j, sheet in enumerate(strata)]
                self.assertEqual(result(bare(strata=said))['text'], gone, (key, i))
        self.assertTrue(check.has_stack(parsed(STACK)))
        self.assertFalse(check.has_stack(parsed('(setup (pad_to_mask_clearance 0))')))

    def test_zones(self):
        data = board()
        on = lambda nets: [(net, None) for net in nets]
        compare = lambda nets: check.compare_zones(
            'b', data, on(nets), [], losses()).result()['text']
        self.assertEqual(compare([]), 'right')
        data['zones'] = {'z': {'net': {'state': 'net', 'id': 'n1'}}}
        self.assertEqual(compare([]), 'wrong: zone z on sig is missing')
        self.assertEqual(compare(['sig']), 'right')
        self.assertEqual(compare(['GND']),
                         'wrong: zone z on sig is missing; a zone on GND is extra')
        # Of two zones on one net, the one that is missing is the one a note names.
        data['zones']['y'] = {'net': {'state': 'net', 'id': 'n1'}}
        for zone in 'zy':
            found = check.compare_zones('b', data, on(['sig']), [], check.Losses([
                {'paths': [f'/boards/b/zones/{zone}']}])).result()
            self.assertEqual(found['text'], f'noted: zone {zone} on sig is missing')
        self.assertEqual(compare(['sig']), 'wrong: zone y on sig is missing')
        del data['zones']['y']
        # A zone of several boundary regions may be several zones, on its own net only.
        noted = check.Losses([{
            'paths': ['/boards/b/zones/z/boundary'],
            'message': 'The 2 boundary regions of one zone are written as 2 separate zones'}])
        split = lambda nets: check.compare_zones('b', data, on(nets), [], noted).result()['text']
        self.assertEqual(split(['sig', 'sig']), 'noted: a zone on sig is extra')
        # As many as the note says, and no more.
        self.assertTrue(split(['sig', 'sig', 'sig']).startswith('wrong: a zone on sig is extra'))
        # Two rings on two layers are two zones on each layer.
        data['zones']['z']['layers'] = ['top', 'bottom']
        each = [('sig', 'F.Cu'), ('sig', 'B.Cu')]
        both = lambda written: check.compare_zones('b', data, written, [], noted).result()['text']
        self.assertEqual(both(each * 2).count('extra'), 2)
        self.assertTrue(both(each * 2).startswith('noted'))
        self.assertTrue(both(each * 2 + each[:1]).startswith('wrong'))
        # One ring on two layers is one zone on each, with or without the note on the layers.
        noted = losses('/boards/b/zones/z/layers')
        self.assertEqual(both(each), 'right')
        self.assertTrue(both(each + each[:1]).startswith('wrong'))
        del data['zones']['z']['layers']
        self.assertEqual(split(['sig', 'GND']), 'wrong: a zone on GND is extra')
        self.assertEqual(compare(['sig', 'sig']), 'wrong: a zone on sig is extra')

    def test_zones_count_each_layer(self):
        data = board()
        data['zones'] = {'z': {'net': {'state': 'net', 'id': 'n1'}, 'layers': ['top', 'bottom']}}

        def compare(layers, *paths):
            text = f'(kicad_pcb (zone (net "sig") {layers}))'
            written = check.zone_layers(check.parse_board(text))
            return check.compare_zones('b', data, written, [], losses(*paths)).result()['text']

        self.assertEqual(compare('(layers "F.Cu" "B.Cu")'), 'right')
        lost = 'zone z on sig is missing on B.Cu'
        self.assertEqual(compare('(layer "F.Cu")'), f'wrong: {lost}')
        self.assertEqual(compare('(layer "F.Cu")', '/boards/b/zones/z/layers/1'), f'noted: {lost}')
        self.assertEqual(compare('(layers "F.Cu" "B.Cu" "In1.Cu")'),
                         'wrong: a zone on sig is extra on In1.Cu')

    # A 10 by 8 plate at (30, 20) with a round hole of radius 1 at (35, 24), and a half disc of
    # radius 2 on net GND: 80 - pi and 2 pi mm2. KiCad's file has Y down.
    COPPER = {
        'r': {'layer': 'top', 'net': {'state': 'unconnected'}, 'regions': [{
            'outer': [line((30, 20), (40, 20)), line((40, 20), (40, 28)),
                      line((40, 28), (30, 28)), line((30, 28), (30, 20))],
            'holes': [[{'curve': {'type': 'circle', 'center': {'x': 35, 'y': 24}, 'radius': 1},
                        'reversed': True}]]}]},
        'half': {'layer': 'bottom', 'net': {'state': 'net', 'id': 'n2'}, 'regions': [{
            'outer': [line((8, 10), (12, 10)),
                      {'curve': {'type': 'arc', 'center': {'x': 10, 'y': 10}, 'radius': 2,
                                 'start_angle': 0, 'sweep': 180}}]}]},
    }
    PLATE = ('''(gr_poly (pts (xy 40 -20) (xy 40 -28) (xy 30 -28) (xy 30 -24)
        (arc (start 34 -24) (mid 35 -25) (end 36 -24)) (arc (start 36 -24) (mid 35 -23) (end 34 -24))
        (xy 30 -24) (xy 30 -20)) (fill yes) (layer "F.Cu"))''')
    HALF = ('''(gr_poly (pts (arc (start 12 -10) (mid 11.414214 -11.414214) (end 10 -12))
        (arc (start 10 -12) (mid 8.585786 -11.414214) (end 8 -10)))
        (fill yes) (layer "B.Cu") (net "GND"))''')

    def copper(self, *shapes, paths=(), **changes):
        data = {**board(), 'copper_regions': self.COPPER, **changes}
        found = check.filled_copper(check.parse_board(f'(kicad_pcb {" ".join(shapes)})'))
        return check.compare_zones('b', data, [], found, losses(*paths)).result()

    def test_an_area_in_pieces_is_judged_as_their_union(self):
        square = {'outer': [line((0, 0), (4, 0)), line((4, 0), (4, 2)),
                            line((4, 2), (0, 2)), line((0, 2), (0, 0))]}
        data = {**board(), 'copper_regions': {
            'r': {'layer': 'top', 'net': {'state': 'unconnected'}, 'regions': [square]}}}
        noted = check.Losses([{'paths': ['/boards/b/copper_regions/r/regions/0'],
                               'message': 'written as 2 pieces that share their edges'}])

        def compare(*spans):
            text = ' '.join(f'(gr_poly (pts (xy {a} 0) (xy {b} 0) (xy {b} -2) (xy {a} -2)) '
                            '(fill yes) (layer "F.Cu"))' for a, b in spans)
            found = check.filled_copper(check.parse_board(f'(kicad_pcb {text})'))
            return check.compare_zones('b', data, [], found, noted).result()

        self.assertEqual(compare((0, 1.5), (1.5, 4))['result'], 'right')
        # A gap, and copper outside the area, are wrong and no note excuses them.
        self.assertEqual(compare((0, 1.5), (1.6, 4))['result'], 'wrong')
        self.assertEqual(compare((0, 2), (2, 4.1))['result'], 'wrong')

    def test_a_shape_in_the_hole_of_an_area_is_not_its_piece(self):
        def square(low, high, turn=1):
            corners = [(low, low), (high, low), (high, high), (low, high)][::turn]
            return [line(a, b) for a, b in zip(corners, corners[1:] + corners[:1])]

        data = {**board(), 'copper_regions': {
            'ring': {'layer': 'top', 'net': {'state': 'unconnected'},
                     'regions': [{'outer': square(0, 10), 'holes': [square(2, 8, -1)]}]},
            'island': {'layer': 'top', 'net': {'state': 'unconnected'},
                       'regions': [{'outer': square(4, 6)}]}}}
        noted = check.Losses([{
            'paths': [f'/boards/b/copper_regions/{name}/regions/0' for name in ('ring', 'island')],
            'message': 'written as pieces that share their edges'}])
        shapes = ''.join(
            f'(gr_poly (pts {" ".join(f"(xy {x} {-y})" for x, y in corners)}) (fill yes) '
            '(layer "F.Cu"))'
            for corners in ([(0, 0), (10, 0), (10, 2), (0, 2)], [(0, 8), (10, 8), (10, 10), (0, 10)],
                            [(0, 2), (2, 2), (2, 8), (0, 8)], [(8, 2), (10, 2), (10, 8), (8, 8)],
                            [(4, 4), (6, 4), (6, 6), (4, 6)]))
        found = check.filled_copper(check.parse_board(f'(kicad_pcb {shapes})'))
        result = check.compare_zones('b', data, [], found, noted).result()
        self.assertEqual(result['result'], 'right', result)

    def test_a_piece_that_runs_across_itself_is_wrong(self):
        square = {'outer': [line((0, 0), (4, 0)), line((4, 0), (4, 2)),
                            line((4, 2), (0, 2)), line((0, 2), (0, 0))]}
        data = {**board(), 'copper_regions': {
            'r': {'layer': 'top', 'net': {'state': 'unconnected'}, 'regions': [square]}}}
        noted = check.Losses([{'paths': ['/boards/b/copper_regions/r/regions/0'],
                               'message': 'written as 2 pieces that share their edges'}])

        def compare(*pieces):
            text = ' '.join(f'(gr_poly (pts {" ".join(f"(xy {x} {-y})" for x, y in piece)}) '
                            '(fill yes) (layer "F.Cu"))' for piece in pieces)
            found = check.filled_copper(check.parse_board(f'(kicad_pcb {text})'))
            return check.compare_zones('b', data, [], found, noted).result()

        whole = [(0, 0), (4, 0), (4, 2), (0, 2)]
        # The second piece has a loop that goes the other way round, which covers copper that
        # the first one holds already.
        looped = [(0, 0), (1, 0), (1, 1), (2, 1), (3, 0), (3, 1), (2, 0), (1, 0), (1, 1), (0, 1)]
        self.assertEqual(compare(whole)['result'], 'right')
        result = compare(whole, looped)
        self.assertIn('runs across itself', result['text'], result)

    def test_zone_fills(self):
        data = {**board(), 'copper_regions': {}, 'zones': {'z': {
            'net': {'state': 'net', 'id': 'n2'}, 'layers': ['bottom'],
            'fill': {'validity': 'current', 'regions': {'bottom': self.COPPER['half']['regions']}},
        }}}
        fill = self.HALF.replace('gr_poly', 'filled_polygon').replace('(fill yes) ', '') \
            .replace(' (net "GND")', '')
        def compare(text, net='GND'):
            written = check.parse_board(f'(kicad_pcb (zone (net "{net}") (layer "B.Cu") {text}))')
            found = check.zone_fills(written)
            return check.compare_zones('b', data, check.zone_layers(written), found,
                                       losses()).result()
        right = compare(fill)
        self.assertEqual((right['text'], right['compared']), ('right', 2))
        self.assertIn('fill of zone z on B.Cu at (8, 10) is missing', compare('')['text'])
        self.assertIn('net sig, expected GND', compare(fill, 'sig')['text'])

    def test_refill(self):
        # Rectangles 10 mm high, each as its left edge and width.
        def filled(*spans, net='GND'):
            zones = ''.join(
                f'(zone (net "{net}") (layer "F.Cu") (filled_polygon (layer "F.Cu") (pts '
                f'(xy {x} 0) (xy {x + width} 0) (xy {x + width} 10) (xy {x} 10))))'
                for x, width in spans)
            return check.parse_board(f'(kicad_pcb {zones})')

        def compare(saved, again):
            return check.compare_refill(saved, again).result()['text']

        # Two squares of 10 mm that overlap by half, saved whole and cut apart again: 150 mm2.
        whole = filled((0, 10), (5, 10))
        self.assertEqual(compare(whole, filled((0, 10), (10, 5))), 'right')
        self.assertEqual(check.union_of([f['outline'] for f in check.zone_fills(whole)]),
                         (150.0, 1))
        self.assertEqual(compare(filled((0, 10), (20, 10)), filled((0, 10))),
                         'wrong: GND on F.Cu: 100.000 mm2 in 1 piece(s), saved 200.000 mm2 in 2')
        # 0.1 percent of 100 mm2 is 0.1 mm2.
        self.assertEqual(compare(filled((0, 10)), filled((0, 10.004))), 'right')
        self.assertIn('wrong', compare(filled((0, 10)), filled((0, 10.02))))
        # A board with no saved fill has nothing to compare.
        self.assertEqual(compare(filled(), filled((0, 10))), 'right')

    def test_refill_of_a_zone_without_a_fill(self):
        def zone(left, fill, pieces=''):
            return (f'(zone (net "GND") (layer "F.Cu") {fill} (polygon (pts (xy {left} 0) '
                    f'(xy {left + 10} 0) (xy {left + 10} 10) (xy {left} 10))) {pieces})')

        def piece(left, width=10):
            return (f'(filled_polygon (layer "F.Cu") (pts (xy {left} 0) (xy {left + width} 0) '
                    f'(xy {left + width} 10) (xy {left} 10)))')

        def parsed(*zones):
            return check.parse_board(f'(kicad_pcb {" ".join(zones)})')

        written = parsed(zone(0, '(fill yes)', piece(0)), zone(20, '(fill)'))
        # KiCad fills the second zone for the first time, which is no copper we added.
        again = parsed(zone(0, '(fill yes)', piece(0)), zone(20, '(fill yes)', piece(20)))
        self.assertEqual(check.compare_refill(written, again).result()['text'], 'right')
        # What the filled zone loses stays a loss, however much the other one gains.
        lost = parsed(zone(0, '(fill yes)', piece(0, 5)), zone(20, '(fill yes)', piece(20)))
        self.assertEqual(check.compare_refill(written, lost).result()['result'], 'wrong')

    @staticmethod
    def filled_zone(*outlines, width=0.2):
        """A zone of GND with these saved fills, each as its corners, and this minimum width."""
        fills = ''.join(
            f'(filled_polygon (layer "F.Cu") (pts {" ".join(f"(xy {x} {y})" for x, y in points)}))'
            for points in outlines)
        least = '' if width is None else f'(min_thickness {width})'
        return check.parse_board(f'(kicad_pcb (zone (net "GND") (layer "F.Cu") {least} {fills}))')

    def fingered(self, length, at=5.0, width=0.2):
        """A square of 10 mm with a finger of copper 0.05 mm wide on its right side."""
        finger = [(10, at), (10 + length, at), (10 + length, at + 0.05), (10, at + 0.05)]
        return self.filled_zone([(0, 0), (10, 0), *(finger if length else []), (10, 10), (0, 10)],
                                width=width)

    def test_refill_probe(self):
        filled = self.fingered

        def compare(again, finer):
            return check.compare_refill(filled(10), again, lambda: finer,
                                        named={('F.Cu', 'GND'): ['z']}).result()

        # The copper that a refill loses is back with a finer width and arc: a note.
        noted = compare(filled(0), filled(9.999))
        self.assertEqual((noted['result'], noted['wrong']), ('noted', []))
        self.assertIn('100.000 mm2 in 1 piece(s), saved 100.500', noted['noted'][0])
        self.assertIn('minimum width', noted['noted'][0])
        self.assertTrue(noted['noted'][0].endswith('a note names z'))
        # Copper that stays lost, or a probe with copper to spare, has another cause.
        self.assertEqual(compare(filled(0), filled(5))['result'], 'wrong')
        self.assertEqual(compare(filled(0), filled(15))['result'], 'wrong')
        # A whole fill that is gone, also from the probe.
        self.assertEqual(compare(filled(0), check.parse_board('(kicad_pcb)'))['result'], 'wrong')
        # A refill that adds copper is wrong, and no probe is asked.
        def unasked():
            self.fail('the probe was asked')
        # The source's own board, filled again, explains a saved fill that is out of date.
        old = check.compare_refill(filled(10), filled(15), None, lambda: filled(15)).result()
        self.assertEqual(old['wrong'], [])
        self.assertIn('out of date', old['noted'][0])
        other = check.compare_refill(filled(10), filled(15), None, lambda: filled(25)).result()
        self.assertEqual(len(other['wrong']), 1)
        added = check.compare_refill(filled(10), filled(15), unasked).result()
        self.assertEqual(added['result'], 'wrong')
        # Nothing differs, so nothing is asked.
        same = check.compare_refill(filled(10), filled(10), unasked).result()
        self.assertEqual(same['result'], 'right')

    def test_only_narrow_copper_may_go(self):
        square = [(0, 0), (10, 0), (10, 10), (0, 10)]
        # A second square of 3 mm that hangs on a neck 0.05 mm wide.
        hung = [(0, 0), (10, 0), (10, 5), (12, 5), (12, 4), (15, 4), (15, 7), (12, 7), (12, 5.05),
                (10, 5.05), (10, 10), (0, 10)]

        def compare(saved, again, width=0.2):
            # The finer fill has all the saved copper, so only the shapes can tell.
            written = self.filled_zone(saved, width=width)
            return check.compare_refill(written, self.filled_zone(again), lambda: written,
                                        named={('F.Cu', 'GND'): ['z']}).result()

        # KiCad cuts the neck and removes what it cut off: that copper was wide.
        gone = compare(hung, square)
        self.assertEqual((gone['result'], gone['noted']), ('wrong', []))
        self.assertIn('copper at least 0.2 mm wide, the minimum width, is gone at', gone['wrong'][0])
        # The neck goes, and what hung on it stays.
        cut = self.filled_zone(square, [(12, 4), (15, 4), (15, 7), (12, 7)])
        self.assertEqual(check.compare_refill(
            self.filled_zone(hung), cut, lambda: self.filled_zone(hung),
            named={('F.Cu', 'GND'): ['z']}).result()['result'], 'noted')
        # A corner of a wide area goes, however small the area is.
        bitten = [(0, 0), (10, 0), (10, 9.5), (9.5, 10), (0, 10)]
        self.assertIn('is gone at', compare(square, bitten)['wrong'][0])
        # The same piece is narrow for a minimum width of 3.2 mm, but the square it hung on is not.
        self.assertEqual(compare(hung, square, width=3.2)['result'], 'noted')
        # A zone that states no minimum width has no narrow copper.
        self.assertEqual(compare(hung, square, width=None)['result'], 'wrong')

    def test_a_refill_adds_no_copper_in_place_of_what_it_leaves_out(self):
        def compare(again):
            written = self.fingered(10)
            return check.compare_refill(written, again, lambda: written,
                                        named={('F.Cu', 'GND'): ['z']}).result()

        self.assertEqual(compare(self.fingered(0))['result'], 'noted')
        # Less copper in all, but some of it where none was saved.
        moved = compare(self.fingered(5, at=8))
        self.assertEqual((moved['result'], moved['noted']), ('wrong', []))
        self.assertIn('the refill adds copper at', moved['wrong'][0])

    def test_narrow_copper_beside_a_hole_and_an_edge_that_moves(self):
        def shape(finger, left=0.0, hole=4.0):
            # A square of 10 mm with a hole, joined to the outline by a slit as KiCad writes it.
            ring = [(left, 0), (10, 0)]
            ring += [(10, 5), (11, 5), (11, 5.05), (10, 5.05)] if finger else []
            ring += [(10, 10), (left, 10), (left, 5), (3, 5), (3, 7), (3 + hole, 7),
                     (3 + hole, 3), (3, 3), (3, 5), (left, 5)]
            return ring

        def beyond(again):
            fills = check.zone_fills(self.filled_zone(shape(True)))
            found = check.zone_fills(self.filled_zone(again))
            return check.beyond_narrow([(f['width'], f['outline']) for f in fills],
                                       [f['outline'] for f in found])

        self.assertIsNone(beyond(shape(False)))
        self.assertIsNone(beyond(shape(False, left=0.008)))
        self.assertIn('is gone', beyond(shape(False, left=0.03)))
        self.assertIn('adds copper', beyond(shape(False, hole=3.9)))
        self.assertIn('is gone', beyond(shape(False, hole=4.1)))

    def test_a_refill_needs_a_note_that_names_the_zones(self):
        filled = self.fingered

        def zone(net, layer, **more):
            return {'net': {'state': 'net', 'id': net}, 'layers': [layer], 'fill': {}, **more}

        data = board()
        data['zones'] = {'z': zone('n2', 'top')}
        words = ('The copper zone(s) of net GND on Top take the polygon\'s edge width, 0.300 mm, '
                 f'as minimum width; {check.REFILL_NOTE}, and the saved fill keeps it')

        def note(*zones):
            return {'message': words, 'paths': [f'/boards/b/zones/{zone}' for zone in zones]}

        def compare(*notes, again=0, opened=frozenset()):
            return check.compare_refill(
                filled(10), filled(again), lambda: filled(10), None,
                check.refill_zones('b', data, notes), lambda: opened).result()

        # Named: less copper, at places too narrow for the minimum width.
        named = compare(note('z'))
        self.assertEqual((named['result'], named['wrong']), ('noted', []))
        self.assertIn('GND on F.Cu', named['noted'][0])
        # Without the note, with one on another zone, or with one that names no zone.
        for notes in [(), (note('other'),), (note(),), ({**note('z'), 'message': 'other'},)]:
            unnamed = compare(*notes)
            self.assertEqual((unnamed['result'], unnamed['noted']), ('wrong', []))
            self.assertIn('no note names this area', unnamed['wrong'][0])
        # Disconnected: the note explains no connection that a refill loses.
        cut = compare(note('z'), opened={'GND'})
        self.assertEqual((cut['result'], cut['noted']), ('wrong', []))
        self.assertIn('loses a connection', cut['wrong'][0])
        self.assertEqual(compare(note('z'), opened={'sig'})['result'], 'noted')
        # The note explains no copper that a refill adds.
        self.assertEqual(compare(note('z'), again=15)['result'], 'wrong')
        # Every filled zone of the net on the layer needs its name.
        data['zones'].update(y=zone('n2', 'top'), x=zone('n2', 'bottom'), w=zone('n1', 'top'))
        self.assertEqual(compare(note('z'))['result'], 'wrong')
        self.assertEqual(compare(note('z'), note('y'))['result'], 'noted')
        # The note covers no other difference of the zone.
        self.assertEqual(check.Losses([note('z')]).paths, set())

    def test_the_nets_that_a_refill_opens(self):
        self.assertEqual(check.opened_nets({'nets': {'a': 1, 'b': 2}},
                                           {'nets': {'a': 1, 'b': 3, 'c': 1, 'd': 0}}),
                         {'b', 'c'})

    def test_probe_files(self):
        text = '(kicad_pcb (zone (connect_pads yes (clearance 0.2)) (min_thickness 0.254)))'
        project = '{"board": {"design_settings": {"rules": {"min_clearance": 0.15}}}}'
        board_text, finer = check.probe_files(text, project)
        self.assertEqual(board_text, text.replace('0.254', '0.001'))
        self.assertEqual(json.loads(finer)['board']['design_settings']['rules'],
                         {'min_clearance': 0.15, 'max_error': 0.001})
        _, alone = check.probe_files(text, None)
        self.assertEqual(json.loads(alone)['board']['design_settings']['rules'],
                         {'max_error': 0.001})

    def test_filled_copper(self):
        right = self.copper(self.PLATE, self.HALF)
        self.assertEqual((right['text'], right['compared']), ('right', 2))
        self.assertIn('copper r on F.Cu at (30, 20) is missing', self.copper()['text'])
        for old, new, expected in [
                ('(net "GND")', '', 'copper half on B.Cu: net none, expected GND'),
                ('(net "GND")', '(net "sig")', 'copper half on B.Cu: net sig, expected GND'),
                ('B.Cu', 'F.Cu', 'copper half on B.Cu at (8, 10) is missing; '
                                 'copper on F.Cu at (8, 10) is extra'),
                ('(start 12 -10)', '(start 12.002 -10)', 'copper half on B.Cu at (8, 10) is '
                 'missing; copper on B.Cu at (8, 10) is extra'),
                ('mid 35 -23', 'mid 35 -22.99', 'copper r on F.Cu: 76.838 mm2, expected 76.858 mm2'),
                ('(xy 40 -28)', '(xy 40 -27.998) (xy 39.998 -28)',
                 'copper r on F.Cu: no corner at (40, 28)'),
                ('fill yes', 'fill no', 'copper r on F.Cu at (30, 20) is missing')]:
            with self.subTest(new=new):
                self.assertTrue((self.PLATE + self.HALF).count(old))
                text = self.copper(self.PLATE.replace(old, new), self.HALF.replace(old, new)
                                   if 'fill' not in old else self.HALF)['text']
                self.assertTrue(text.startswith(f'wrong: {expected}'), text)

    def test_copper_that_a_note_explains_is_not_right(self):
        path = '/boards/b/copper_regions/r'
        for paths in [(path,), (f'{path}/regions/0',)]:
            data = {**board(), 'copper_regions': self.COPPER}
            found = check.filled_copper(check.parse_board(f'(kicad_pcb {self.HALF})'))

            def judged(code, shapes=found):
                said = check.Losses([{'code': code, 'paths': list(paths)}])
                return check.compare_zones('b', data, [], shapes, said).result()['text']

            self.assertEqual(judged('target.feature_dropped'),
                             'noted: copper r on F.Cu at (30, 20) is missing')
            # A note that says how copper is written explains none that is not there.
            self.assertEqual(judged('target.intent_flattened'),
                             'wrong: copper r on F.Cu at (30, 20) is missing')
        # The note on a bridge says that no copper is lost.
        self.assertEqual(self.copper(self.HALF, paths=(f'{path}/regions/0/holes',))['result'],
                         'wrong')

    def test_copper_of_a_drawing_is_not_extra(self):
        circle = '(gr_circle (center 5 -5) (end 6 -5) (fill yes) (layer "F.Cu"))'
        shapes = self.PLATE, self.HALF, circle
        self.assertEqual(self.copper(*shapes)['text'], 'wrong: copper on F.Cu at (4, 4) is extra')
        disc = {'curve': {'type': 'circle', 'center': {'x': 5.0, 'y': 5.0}, 'radius': 1.0}}
        graphic = {'layer': 'top', 'filled': True,
                   'geometry': {'type': 'area', 'region': {'outer': [disc]}}}
        self.assertEqual(self.copper(*shapes, graphics={'g': graphic})['text'], 'right')
        # A drawing on the layer does not excuse other copper there.
        other = '(gr_circle (center 9 -9) (end 10 -9) (fill yes) (layer "F.Cu"))'
        self.assertEqual(self.copper(*shapes, other, graphics={'g': graphic})['text'],
                         'wrong: copper on F.Cu at (8, 8) is extra')

    def test_a_circle_of_the_file_is_the_arcs_of_the_document(self):
        def arc(start, sweep, x=5.0):
            return {'curve': {'type': 'arc', 'center': {'x': x, 'y': 5.0}, 'radius': 1.0,
                              'start_angle': start, 'sweep': sweep}}
        disc = check.file_outline(parsed(
            '(gr_circle (center 5 -5) (end 6 -5) (fill yes) (layer "F.Mask"))')[-1])
        for count in (2, 4):
            turn = 360 / count
            region = {'outer': [arc(turn * i, turn) for i in range(count)]}
            self.assertIsNone(check.outline_difference(check.neutral_outline(region), disc))
        moved = {'outer': [arc(0, 180, 5.01), arc(180, 180, 5.01)]}
        self.assertIsNotNone(check.outline_difference(check.neutral_outline(moved), disc))

    def test_paste_artwork_of_a_part_is_no_extra_opening(self):
        fill = {'layer': 'F.Paste', 'outline': check.neutral_outline({'outer': [
            {'curve': {'type': 'circle', 'center': {'x': 5.0, 'y': 5.0}, 'radius': 1.0}}]})}
        part = {**fill, 'part': 'R1'}
        self.assertEqual(len(check.drawn_openings([fill], [part])), 1)
        self.assertEqual(check.drawn_openings([], [part]), [])
        self.assertEqual(len(check.drawn_openings([], [{**fill, 'part': ''}])), 1)

    def test_filled_copper_of_a_part_is_a_drawing_of_the_document(self):
        disc = {'curve': {'type': 'circle', 'center': {'x': 5.0, 'y': 5.0}, 'radius': 1.0}}
        graphic = {'layer': 'top', 'filled': True,
                   'geometry': {'type': 'area', 'region': {'outer': [disc]}}}
        graphic['owner'] = {'kind': 'component', 'id': 'c'}
        data = {**board(), 'graphics': {'g': graphic}, 'components': {'c': {'designator': 'R1'}}}
        saved = parsed('(footprint "f" (layer "F.Cu") (at 5 -5) (property "Reference" "R1") '
                       '(fp_circle (center 0 0) (end 1 0) '
                       '(stroke (width 0)) (fill yes) (layer "F.Cu")))')
        for tree, expected in [(saved, 'right'),
                               (parsed(), 'wrong: drawing g on F.Cu at (4, 4) is missing')]:
            cell = check.Cell()
            check.compare_copper_drawings(cell, 'b', data, tree, [], losses())
            self.assertEqual(cell.result()['text'], expected)

    def test_other_filled_copper_of_a_part_is_extra(self):
        saved = parsed('(footprint "f" (layer "F.Cu") (at 5 -5) (property "Reference" "R1") '
                       '(fp_circle (center 0 0) (end 1 0) '
                       '(stroke (width 0)) (fill yes) (layer "F.Cu") (net "A")))')
        data = {**board(), 'components': {'c': {'designator': 'R1'}}}
        cell = check.Cell()
        check.compare_copper_drawings(cell, 'b', data, saved, check.filled_copper(saved), losses())
        self.assertEqual(cell.result()['text'], 'wrong: copper on F.Cu of part R1 at (4, 4) is extra')
        # The drawing of the document that the shape is does account for it.
        disc = {'curve': {'type': 'circle', 'center': {'x': 5.0, 'y': 5.0}, 'radius': 1.0}}
        data['graphics'] = {'g': {'layer': 'top', 'filled': True,
                                  'owner': {'kind': 'component', 'id': 'c'},
                                  'geometry': {'type': 'area', 'region': {'outer': [disc]}}}}
        cell = check.Cell()
        check.compare_copper_drawings(cell, 'b', data, saved, check.filled_copper(saved), losses())
        self.assertEqual(cell.result()['text'], 'right')

    def test_copper_in_a_footprint_is_found_as_a_part_s_tracks_and_areas(self):
        owner = {'kind': 'component', 'id': 'c'}
        line = {'curve': {'type': 'line', 'start': {'x': 5.0, 'y': 5.0},
                          'end': {'x': 7.0, 'y': 5.0}}}
        disc = {'curve': {'type': 'circle', 'center': {'x': 5.0, 'y': 9.0}, 'radius': 1.0}}
        data = {**board(), 'components': {'c': {'designator': 'R1'}},
                'routes': {'r': {'layer': 'top', 'path': [line], 'width': {'width': 0.2},
                                 'net': {'state': 'unknown'}, 'owner': owner}},
                'copper_regions': {'a': {'layer': 'top', 'owner': owner,
                                         'net': {'state': 'unconnected'},
                                         'regions': [{'outer': [disc]}]}}}
        saved = parsed('(footprint "f" (layer "F.Cu") (at 5 -5) (property "Reference" "R1") '
                       '(fp_line (start 0 0) (end 2 0) (stroke (width 0.2)) (layer "F.Cu")) '
                       '(fp_circle (center 0 -4) (end 1 -4) (stroke (width 0)) (fill yes) '
                       '(layer "F.Cu")))')
        tracks = check.file_tracks(saved)
        self.assertEqual([(t['part'], t['ends']) for t in tracks],
                         [('R1', ((5.0, 5.0), (7.0, 5.0)))])
        filled = check.filled_copper(saved)
        self.assertEqual([shape['part'] for shape in filled], ['R1'])
        cell = check.Cell()
        left = check.compare_copper(cell, 'b', data, filled, losses())
        check.compare_copper_drawings(cell, 'b', data, saved, left, losses())
        self.assertEqual(cell.result()['text'], 'right')

    def test_copper_in_a_footprint_connects_nothing_in_kicad(self):
        line = {'curve': {'type': 'line', 'start': {'x': 0.0, 'y': 0.0},
                          'end': {'x': 2.0, 'y': 0.0}}}
        route = {'layer': 'top', 'path': [line], 'width': {'width': 0.2},
                 'net': {'state': 'net', 'id': 'n'}}
        layers = {key: board()[key] for key in ('layers', 'stackup')}
        data = {**layers, 'nets': {'n': {'net_name': 'A'}}, 'routes': {'r': route}}
        self.assertEqual(list(check.source_nodes('b', data)), ['A'])
        route['owner'] = {'kind': 'component', 'id': 'c'}
        self.assertEqual(check.source_nodes('b', data), {})
        self.assertEqual(list(check.source_nodes('b', data, parts_join=True)), ['A'])

    def test_an_inner_layer_is_named_by_the_stack(self):
        data = {'layers': {name: {'kind': 'copper', 'side': 'internal'} for name in 'abc'},
                'stackup': {'strata': [{'layer': 'a'}, {}, {'layer': 'b'}]}}
        self.assertEqual([check.copper_name(data, name) for name in 'abc'],
                         ['In0.Cu', 'In1.Cu', None])

    def test_long_lists_are_cut_in_the_table_only(self):
        cell = check.Cell()
        cell.wrong = ['a', 'b', 'c', 'd', 'e']
        self.assertEqual(cell.result()['text'], 'wrong: a; b; c; and 2 more')
        self.assertEqual(len(cell.result()['wrong']), 5)


class SavedBoardTests(unittest.TestCase):
    """What we read from boards that KiCad saved, against the numbers in their README.txt. Page
    positions have Y down."""

    def near(self, got, wanted):
        for a, b in zip(got, wanted, strict=True):
            self.assertAlmostEqual(a, b, delta=0.001)

    def test_tracks_and_arcs(self):
        tracks = check.file_tracks(read('k10-one-track-arc-via'))
        expected = [('F.Cu', 'SIG', 0.5, (110, 110), (115, 110), (120, 110)),
                    ('B.Cu', 'GND', 0.4, (110, 120), (120, 120), (130, 120)),
                    ('F.Cu', 'SIG', 0.3, (130, 110), (133.535534, 111.464466), (135, 115))]
        self.assertEqual(len(tracks), 3)
        for layer, net, width, *points in expected:
            track = next(t for t in tracks if t['width'] == width)
            self.assertEqual((track['layer'], track['net']), (layer, net))
            start, end = sorted(track['ends'])
            for got, (x, y) in zip((start, track['middle'], end), points):
                self.near(got, (x, -y))

    def test_the_span_of_each_kind_of_via(self):
        vias = {v['type']: v for v in check.file_vias(read('k10-buried-via'))}
        for kind, x, y, size, *layers in [('through', 108, 106, 1.0, 'F.Cu', 'B.Cu'),
                                          ('blind', 116, 111, 0.8, 'F.Cu', 'In2.Cu'),
                                          ('buried', 124, 117, 0.7, 'In1.Cu', 'In4.Cu'),
                                          ('micro', 132, 123, 0.45, 'In4.Cu', 'B.Cu')]:
            self.assertEqual(vias[kind]['layers'], tuple(layers))
            self.near(vias[kind]['at'], (x, -y))
            left, _, right, _ = vias[kind]['copper'][layers[0]][0].bounds()
            self.near([right - left], [size])

    def test_rings_that_copper_needs(self):
        """KiCad saves a filled board with no ring named. A via of 0.8 mm with a hole of 0.4 mm
        then has no ring on In1.Cu by its own words. A filled shape over
        the whole ring keeps the metal there, copper that reaches only the ring is not joined, and a
        track that reaches the hole keeps the ring. The measurements are in the writer's doc."""
        stack = '(layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (2 "B.Cu" signal))'
        via = ('(via (at 10 10) (size 0.8) (drill 0.4) (layers "F.Cu" "B.Cu") '
               '(remove_unused_layers yes) (keep_end_layers yes) '
               '(zone_layer_connections) (net "sig"))')
        square = ('(gr_poly (pts (xy 9 9) (xy 11 9) (xy 11 11) (xy 9 11)) (stroke (width 0)) '
                  '(fill yes) (layer "In1.Cu") (net "sig"))')

        def track(end):
            return (f'(segment (start {end} 10) (end 12 10) (width 0.1) (layer "In1.Cu") '
                    '(net "sig"))')

        for copper, ring, unjoined in [
                ((), False, False),
                ((square,), True, False),
                ((track(10.35),), False, True),
                ((track(10.21),), True, False),
                ((track(10.5),), False, False)]:
            with self.subTest(copper=copper):
                text = f'(kicad_pcb {stack} {via} {" ".join(copper)})'
                [read_via] = check.file_vias(check.parse_board(text))
                self.assertEqual('In1.Cu' in read_via['copper'], ring)
                self.assertEqual(read_via['unjoined'], {'In1.Cu'} if unjoined else set())

    def test_a_ring_inside_plane_copper_of_its_net_adds_none(self):
        """The document has no ring on In1.Cu. A written ring is no difference where plane copper
        of the net covers all of it, and is one where the plane is cleared around the hole, ends
        under the ring, or belongs to another net."""
        stack = '(layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (2 "B.Cu" signal))'
        via = ('(via (at 10 10) (size 0.8) (drill 0.4) (layers "F.Cu" "B.Cu") '
               '(padstack (mode custom) (layer "In1.Cu" (size 0.8)) (layer "B.Cu" (size 0.8))) '
               '(net "sig"))')

        def plane(points, net='sig'):
            listed = ' '.join(f'(xy {x} {y})' for x, y in points)
            return (f'(gr_poly (pts {listed}) (stroke (width 0)) (fill yes) (layer "In1.Cu") '
                    f'(net "{net}"))')

        whole = [(8, 8), (12, 8), (12, 12), (8, 12)]

        def holed(half):
            """The plane with a square hole around the via, reached by a bridge from the left."""
            low, high = 10 - half, 10 + half
            return [(8, 8), (12, 8), (12, 12), (8, 12), (8, 10), (low, 10), (low, high),
                    (high, high), (high, low), (low, low), (low, 10), (8, 10)]

        none = {'id': 'i', 'state': 'none', 'outlines': []}
        for name, copper, covered in [
                ('the whole plane', plane(whole), True),
                ('a hole inside the drill', plane(holed(0.1)), True),
                ('a cleared gap', plane(holed(0.3)), False),
                ('an edge under the ring', plane([(8, 8), (10.3, 8), (10.3, 12), (8, 12)]), False),
                ('a seam of two pieces',
                 plane([(8, 8), (12, 8), (12, 10), (8, 10)])
                 + plane([(12, 12), (8, 12), (8, 10), (12, 10)]), True),
                ('a seam with a corner of a third piece',
                 plane([(8, 8), (12, 8), (12, 10), (8, 10)])
                 + plane([(8, 10), (10.3, 10), (10.3, 12), (8, 12)])
                 + plane([(10.3, 10), (12, 10), (12, 12), (10.3, 12)]), True),
                ('a gap between two pieces',
                 plane([(8, 8), (12, 8), (12, 10), (8, 10)])
                 + plane([(8, 10.01), (12, 10.01), (12, 12), (8, 12)]), False),
                ('a missing piece',
                 plane([(8, 8), (12, 8), (12, 10), (8, 10)])
                 + plane([(8, 10), (10.3, 10), (10.3, 12), (8, 12)]), False),
                ('another net', plane(whole, 'other'), False),
                ('no plane', '', False)]:
            with self.subTest(name):
                text = f'(kicad_pcb {stack} {via} {copper})'
                [read_via] = check.file_vias(check.parse_board(text))
                self.assertEqual('In1.Cu' in read_via['covered'], covered)
                left = check.without_plane_rings({'In1.Cu': none}, read_via)
                self.assertEqual('In1.Cu' not in left, covered)

    def test_rings_of_a_padstack(self):
        stack = '(layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (2 "B.Cu" signal))'
        via = ('(via (at 10 10) (size 0.8) (drill 0.4) (layers "F.Cu" "B.Cu") '
               '(padstack (mode custom) (layer "In1.Cu" (size 0.4)) (layer "B.Cu" (size 0.8))) '
               '(net "sig"))')
        [read_via] = check.file_vias(check.parse_board(f'(kicad_pcb {stack} {via})'))
        self.assertEqual(sorted(read_via['copper']), ['B.Cu', 'F.Cu'])

    def test_a_via_that_is_not_joined_is_wrong_whatever_the_note_says(self):
        data = board()
        found = check.file_vias(parsed(VIA))
        found[0]['unjoined'] = {'B.Cu'}
        cell = check.compare_vias(check.neutral_vias('b', data), found,
                                  losses('/boards/b/vias/v/padstack/layers'))
        self.assertIn('not joined to copper on B.Cu', cell.result()['text'])
        self.assertEqual(cell.result()['result'], 'wrong')

    def test_rings_that_kicad_leaves_out(self):
        found = check.parse_board(UNUSED.read_text(encoding='utf-8'))
        rings = {round(v['at'][0]): sorted(v['copper']) for v in check.file_vias(found)}
        ends, four = ['B.Cu', 'F.Cu'], ['B.Cu', 'F.Cu', 'In2.Cu', 'In3.Cu']
        self.assertEqual(rings, {105: ends, 110: four, 115: ['F.Cu'], 120: []})
        self.assertEqual({p['number']: sorted(p['copper']) for p in check.file_pads(found)},
                         {'1': ends, '2': four})

    def test_pad_corners_are_those_kicad_plots(self):
        """KiCad's own Gerber export has the corners of these pads: trapezoids, cut corners, and
        polygons with a square or round anchor, turned and on both sides."""
        seen = 0
        for name in ('pad-shapes', 'pad-shapes-turned'):
            pads = check.file_pads(read(name)) + check.file_pads(read(f'k10-{name}'))
            for side in 'FB':
                plot = BOARDS.parent / 'gerber' / f'{name}-{side}_Cu.corners.txt'
                for row in plot.read_text(encoding='utf-8').splitlines():
                    label, _, corners = row.split('|')
                    corners = [tuple(map(float, c.split(','))) for c in corners.split()]
                    found = [p for p in pads if f'{p["ref"]} {p["number"]}' == label.strip()]
                    self.assertEqual(len(found), 2)
                    for outlines in (p['copper'][f'{side}.Cu'] for p in found if corners):
                        for i, outline in enumerate(outlines):
                            others = outlines[:i] + outlines[i + 1:]
                            for corner in outline.corners:
                                # A corner inside another piece of the pad is no corner of it.
                                if not any(check.inside(o, corner) for o in others):
                                    self.assertTrue(any(
                                        abs(corner[0] - x) <= 0.001 and abs(corner[1] - y) <= 0.001
                                        for x, y in corners), (name, label, corner))
                                    seen += 1
                        if len(outlines) == 1:
                            area = sum(a[0] * b[1] - b[0] * a[1] for a, b in
                                       zip(corners, corners[1:] + corners[:1])) / 2
                            self.assertAlmostEqual(abs(area), abs(outlines[0].area), delta=0.005)
        self.assertGreater(seen, 100)

    def test_the_copper_of_a_pad_whose_hole_is_off_its_middle(self):
        pads = {p['ref'] + p['number']: p for p in check.file_pads(read('k10-oval-drills'))}
        for name, x, y, u, v in [('U14', 32.9, 9, 35.9, 11), ('U16', 9, 16.1, 11, 19.1),
                                 ('U23', 20.3546, 24.5141, 23.9526, 27.7462)]:
            self.near(pads[name]['copper']['F.Cu'][0].bounds(),
                      (100 + x, -100 - v, 100 + u, -100 - y))
        # The unplated slot is as large as its pad: a hole alone.
        self.assertEqual([name for name, pad in pads.items() if pad['hole_alone']], ['U1'])

    def test_a_pad_without_a_hole_with_its_copper_set_off(self):
        """The numbers of k10-bare-openings.README.txt: KiCad plots pad A at (19.8, 30) and its
        netlist has it at (20, 30)."""
        [pad] = check.file_pads(parsed(
            '(footprint "f" (layer "F.Cu") (at 20 30) (property "Reference" "J1")'
            ' (pad "A" smd rect (at 0 0 90) (size 0.6 1.25) (drill (offset 0 -0.2))'
            ' (layers "F.Cu" "F.Mask")))'))
        self.near(pad['at'], (20, -30))
        self.near(pad['copper']['F.Cu'][0].bounds(), (19.175, -30.3, 20.425, -29.7))
        self.assertFalse(pad['hole_alone'])

    def test_a_pad_with_a_shape_for_each_layer(self):
        pads = {p['ref'] + p['number']: p for p in check.file_pads(read('k10-padstack'))}
        for name, layer, width, height in [
                ('U11', 'F.Cu', 2, 2), ('U11', 'In2.Cu', 1.2, 1.2), ('U11', 'B.Cu', 3, 1.5),
                ('U12', 'B.Cu', 3, 1.6), ('U21', 'F.Cu', 3, 1.5), ('U21', 'In1.Cu', 2, 2)]:
            box = pads[name]['copper'][layer][0].bounds()
            self.near((box[2] - box[0], box[3] - box[1]), (width, height))
        self.near([abs(pads['U14']['copper'][layer][0].area) for layer in ('F.Cu', 'B.Cu')],
                  [3.2 - (4 - 3.14159265) * 0.16, 3.2])

    def test_refuses_what_it_does_not_know(self):
        for old, new in [('oval', 'star'), ('"*.Mask"', '"F.Adhes"'),
                         ('(net "GND")', '(padstack (mode other))')]:
            with self.subTest(new=new), self.assertRaises(check.ParseError):
                check.file_pads(parsed(PART.replace(f' {old}', f' {new}', 1)))
        with self.assertRaises(check.ParseError):
            check.file_vias(parsed(VIA.replace('(via', '(via other')))


class ObjectTests(unittest.TestCase):
    """Tracks, vias, pads, texts, and drawings, one change at a time."""

    PAD = '/boards/b/components/c/pads/p'
    ARC = {'curve': {'type': 'arc', 'center': {'x': 10, 'y': 10}, 'radius': 2, 'start_angle': 0,
                     'sweep': 270}}
    # The arc of 270 degrees is two of 135.
    TRACKS = '''(segment (start 5 -1) (end 1 -1) (width 0.2) (layer "F.Cu") (net "sig"))
      (arc (start 12 -10) (mid 10.765367 -11.847759) (end 8.585786 -11.414214) (width 0.3)
        (layer "B.Cu") (net ""))
      (arc (start 8.585786 -11.414214) (mid 8.152241 -9.234633) (end 10 -8) (width 0.3)
        (layer "B.Cu") (net ""))'''

    def tracks(self, text, *paths, **changes):
        routes = {'r': {'layer': 'top', 'net': {'state': 'net', 'id': 'n1'},
                        'width': {'type': 'fixed', 'width': 0.2}, 'path': [line((1, 1), (5, 1))]},
                  'a': {'layer': 'bottom', 'net': {'state': 'unconnected'}, 'path': [self.ARC],
                        'width': {'type': 'fixed', 'width': 0.3}}}
        routes['r'].update(changes)
        return check.compare_tracks(check.neutral_tracks('b', {**board(), 'routes': routes}),
                                    check.file_tracks(parsed(text)), losses(*paths)).result()

    def test_tracks(self):
        self.assertEqual(self.tracks(self.TRACKS)['text'], 'right')
        self.assertEqual(self.tracks(self.TRACKS)['compared'], 3)
        for old, new, expected in [
                ('"F.Cu"', '"B.Cu"', 'track r at (3, 1): on B.Cu, expected F.Cu'),
                ('"sig"', '"GND"', 'track r at (3, 1): net GND, expected sig'),
                ('0.2', '0.202', 'track r at (3, 1): 0.202 mm wide, expected 0.2 mm'),
                ('(start 5 -1) (end 1 -1)', '(start 5.002 -1) (end 0.998 -1)',
                 'track r at (3, 1): from (5.002, 1) to (0.998, 1), expected (1, 1) to (5, 1)'),
                ('mid 8.152241', 'mid 8.155', 'track a at (8.152, 9.235) is missing; '
                                              'arc on B.Cu at (8.155, 9.235) is extra')]:
            with self.subTest(new=new):
                self.assertEqual(self.tracks(self.TRACKS.replace(old, new, 1))['text'],
                                 f'wrong: {expected}')
        # Less than the tolerance is no difference.
        self.assertEqual(self.tracks(self.TRACKS.replace('0.2', '0.2009', 1))['text'], 'right')

    def test_a_track_that_a_note_explains(self):
        path = '/boards/b/routes/r'
        arcs = self.TRACKS[self.TRACKS.index('(arc'):]
        self.assertEqual(self.tracks(arcs)['result'], 'wrong')
        self.assertEqual(self.tracks(arcs, path)['text'],
                         'noted: track r at (3, 1) is missing')
        self.assertEqual(self.tracks(arcs, '/boards/b/routes')['result'], 'wrong')
        profile = {'width': {'type': 'profile', 'stations': []}}
        self.assertEqual(self.tracks(arcs, path, **profile)['result'], 'noted')
        bare = self.TRACKS.replace('"sig"', '""')
        unknown = {'net': {'state': 'unknown'}}
        self.assertEqual(self.tracks(bare, **unknown)['result'], 'wrong')
        self.assertEqual(self.tracks(bare, f'{path}/net', **unknown)['result'], 'noted')

    def vias(self, text, *paths, **changes):
        data = board()
        data['vias']['v'].update(changes)
        return check.compare_vias(check.neutral_vias('b', data), check.file_vias(parsed(text)),
                                  losses(*paths)).result()['text']

    def test_vias(self):
        self.assertEqual(self.vias(VIA), 'right')
        spot = 'wrong: via v at (10, 20)'
        for old, new, expected in [
                ('(via', '(via micro', ': micro, expected through'),
                ('"F.Cu" "B.Cu"', '"F.Cu" "F.Cu"', ': from F.Cu to F.Cu, expected F.Cu to B.Cu'),
                ('0.8', '0.82', ': B.Cu: 0.528 mm2, expected 0.503 mm2'),
                ('(net', '(remove_unused_layers yes) (keep_end_layers no) '
                         '(zone_layer_connections "F.Cu") (net', ': no copper on B.Cu'),
                ('(at 10', '(at 10.002', ' is missing; via at (10.002, 20) is extra')]:
            with self.subTest(new=new):
                text = self.vias(VIA.replace(old, new))
                self.assertTrue(text.startswith(spot + expected), text)
        self.assertIn('expected an unknown span', self.vias(VIA, span=None))
        # The note on every via does not explain a ring of another size.
        self.assertIn('wrong', self.vias(VIA.replace('0.8', '0.9'), '/boards/b/vias/v/padstack'))
        self.assertIn('noted', self.vias(VIA.replace('0.8', '0.9'),
                                         '/boards/b/vias/v/padstack/layers'))

    def pads(self, text, *paths, change=lambda pad, data: None):
        data = board()
        change(data['footprints']['f']['pads']['p'], data)
        return check.compare_pads(check.neutral_pads('b', data), check.file_pads(parsed(text)),
                                  losses(*paths)).result()['text']

    def test_pads(self):
        self.assertEqual(self.pads(PART), 'right')
        spot = 'wrong: R1 p at (30, 21)'
        for old, new, expected in [
                ('"R1"', '"R2"', ': part R2'),
                ('(pad "2"', '(pad "3"', ': number 3, expected 2'),
                ('"*.Cu"', '"F.Cu"', ': no copper on B.Cu'),
                ('(size 4 2)', '(size 4 2.01)', ': B.Cu: 7.173 mm2, expected 7.142 mm2'),
                ('oval (at', 'rect (at', ': B.Cu: 8.000 mm2, expected 7.142 mm2'),
                ('(at 1 0 90)', '(at 1 0 91)', ': B.Cu: another place or size'),
                ('(at 1 0 90)', '(at 1.002 0 90)',
                 ' is missing; pad R1 2 at (30, 21.002) is extra'),
                ('margin 0.1', 'margin 0.11', ': F.Mask: margin 0.11 mm, expected 0.1 mm'),
                ('"*.Mask"', '"F.Mask"', ': B.Mask is closed')]:
            with self.subTest(new=new):
                self.assertTrue(PART.count(old))
                text = self.pads(PART.replace(old, new))
                self.assertTrue(text.startswith(spot + expected), text)

    def test_a_note_explains_only_its_own_part_of_a_pad(self):
        square = PART.replace('oval (at', 'rect (at')
        self.assertTrue(self.pads(square, f'{self.PAD}/padstack/layers').startswith('noted'))
        for path in [f'{self.PAD}/number', f'{self.PAD}/padstack/margins/mask', f'{self.PAD}2']:
            self.assertTrue(self.pads(square, path).startswith('wrong'))

        def nameless(pad, data):
            del pad['number']
        bare = PART.replace('(pad "2"', '(pad ""')
        self.assertIn('wrong: R1 p at (30, 21): number empty, expected an unknown one',
                      self.pads(bare, change=nameless))
        self.assertIn('noted', self.pads(bare, f'{self.PAD}/number', change=nameless))

        def empty(pad, data):
            pad['number'] = ''
        self.assertEqual(self.pads(bare, change=empty), 'right')
        self.assertIn('wrong: R1 p at (30, 21): number 2, expected an empty one',
                      self.pads(PART, change=empty))

    def test_every_shape_of_the_document(self):
        """Each shape 4 wide and 2 high, on a part turned by 90 degrees."""
        arc = {'curve': {'type': 'arc', 'center': {'x': 0, 'y': -0.5}, 'radius': 1,
                         'start_angle': 0, 'sweep': 180}}
        half_disc = {'operations': [{'op': 'union', 'region': {
            'outer': [arc, line((-1, -0.5), (1, -0.5))]}}]}
        size = {'width': 4.0, 'height': 2.0}
        smd = PART.replace('thru_hole', 'smd').replace('(drill oval 3 1)', '')
        custom = '(options (anchor circle)) (primitives (gr_poly (pts {}) (width 0) (fill yes)))'
        for wanted, word, more in [
                (shape('circle', diameter=2.0), 'circle', None),
                (shape('rectangle', **size), 'rect', ''),
                (shape('rounded_rectangle', corner_radius=0.5, **size), 'roundrect',
                 '(roundrect_rratio 0.25)'),
                (shape('rounded_rectangle', corner_radius_ratio=0.25, **size), 'roundrect',
                 '(roundrect_rratio 0.25)'),
                (shape('chamfered_rectangle', chamfer=0.5, corners=['top_left'], **size),
                 'roundrect', '(roundrect_rratio 0) (chamfer_ratio 0.25) (chamfer top_left)'),
                (shape('trapezoid', width=5.0, top_width=3.0, height=2.0), 'trapezoid',
                 '(rect_delta 0 1)'),
                (shape('polygon', points=[{'x': -2, 'y': -1}, {'x': 2, 'y': -1}, {'x': 0, 'y': 1}]),
                 'custom', custom.format('(xy -2 1) (xy 2 1) (xy 0 -1)')),
                (shape('custom', **half_disc), 'custom',
                 custom.format('(arc (start 1 0.5) (mid 0 -0.5) (end -1 0.5)) (xy -1 0.5)'))]:
            def change(pad, data, wanted=wanted):
                pad.update(drills=[])
                pad['padstack']['layers'] = {'top': wanted}
            text = smd.replace(' oval', f' {word}').replace('"*.Cu"', '"F.Cu"')
            text = text.replace('"*.Mask"', '"F.Mask"')
            if more is None:
                text = text.replace('(size 4 2)', '(size 2 2)')
            elif word == 'custom':
                text = text.replace('(size 4 2)', '(size 0.1 0.1)')
            with self.subTest(wanted=wanted):
                text = text.replace('(net "GND")', more or '')
                self.assertEqual(self.pads(text, change=change), 'right')
        # An anchor that reaches out of the shape adds copper.
        self.assertIn('2 outlines, expected 1',
                      self.pads(text.replace('(size 0.1 0.1)', '(size 3 3)'), change=change))

    def test_a_part_on_the_bottom(self):
        """A flipped part keeps its description from the top, so its layers change places."""
        def change(pad, data):
            data['components']['c']['placement'].update(side='bottom', rotation=0.0)
            pad.update(drills=[], position={'x': 1.0, 'y': 3.0})
            pad['padstack']['layers'] = {'top': shape('trapezoid', width=5.0, top_width=3.0,
                                                      height=2.0)}
        text = '''(footprint "f" (layer "B.Cu") (at 30 -20) (property "Reference" "R1")
            (pad "2" smd trapezoid (at 1 3) (size 4 2) (rect_delta 0 -1) (layers "B.Cu" "B.Mask")
              (solder_mask_margin 0.1)))'''
        self.assertEqual(self.pads(text, change=change), 'right')
        self.assertIn('no copper on B.Cu', self.pads(text.replace('B.', 'F.'), change=change))
        self.assertIn('no corner', self.pads(text.replace('0 -1', '0 1'), change=change))

    def test_a_pad_on_both_faces_without_a_hole(self):
        def change(pad, data):
            pad.update(drills=[])
        text = PART.replace('thru_hole', 'smd').replace('(drill oval 3 1)', '')
        front = text.replace('"*.Cu" "*.Mask"', '"F.Cu" "F.Mask"')
        both = front + front.replace('F.', 'B.')
        self.assertEqual(self.pads(both, change=change),
                         'wrong: R1 p at (30, 21): one pad became two')
        self.assertIn('noted', self.pads(both, f'{self.PAD}/padstack/layers', change=change))
        self.assertIn('R1 p at (30, 21) is missing', self.pads(front, change=change))
        # One KiCad pad on all copper layers is one pad, with the copper of both faces.
        self.assertEqual(self.pads(text, change=change), 'right')

    def test_openings(self):
        def tented(pad, data):
            pad['padstack']['tenting'] = {'mask': True, 'low_mask': False}
        self.assertIn('F.Mask is open', self.pads(PART, change=tented))
        self.assertEqual(self.pads(PART.replace('*.Mask', 'B.Mask'), change=tented), 'right')

        def drawn(pad, data):
            pad['padstack']['layers']['mask'] = shape('rectangle', width=3.0, height=1.0)
        # 3 by 1 mm in the frame of the pad, which lies 1 mm to the right in the part.
        opening = '''(fp_poly (pts (xy -0.5 0.5) (xy 2.5 0.5) (xy 2.5 -0.5) (xy -0.5 -0.5))
            (fill yes) (layer "F.Mask"))'''
        text = PART.replace('*.Mask', 'B.Mask')
        self.assertIn('F.Mask: not the opening', self.pads(text, change=drawn))
        self.assertEqual(self.pads(f'{text[:-1]} {opening})', change=drawn), 'right')
        self.assertIn('F.Mask: not the opening', self.pads(
            f'{text[:-1]} {opening.replace("2.5", "2.6")})', change=drawn))

        def unsaid(pad, data):
            pad['padstack']['margins'] = {}
        self.assertEqual(self.pads(PART, change=unsaid), 'right')

        def unknown(pad, data):
            pad['padstack'].update(margins={}, tenting={'mask': False})
        self.assertIn('F.Mask: unknown margin became 0.1 mm', self.pads(PART, change=unknown))

        def pasted(pad, data):
            pad['padstack']['margins']['paste'] = {'absolute': -0.05}
        self.assertIn('F.Paste is closed', self.pads(PART, change=pasted))
        text = PART.replace('"*.Mask"', '"*.Mask" "F.Paste"')
        self.assertIn('F.Paste: margin 0 mm, expected -0.05 mm', self.pads(text, change=pasted))
        text = text.replace('(net "GND")', '(solder_paste_margin -0.05)')
        self.assertEqual(self.pads(text, change=pasted), 'right')

    def test_a_hole_of_the_board_itself(self):
        def change(pad, data):
            data['drills'] = [{'profile': {'type': 'round', 'diameter': 3.0}, 'plating': 'unplated',
                               'offset': {'x': 4.0, 'y': 26.0}, 'span': {'type': 'through'}}]
        hole = '''(footprint "h" (layer "F.Cu") (at 4 -26) (property "Reference" "")
            (pad "" np_thru_hole circle (at 0 0) (size 3 3) (drill 3) (layers "*.Cu")))'''
        self.assertEqual(self.pads(PART + hole, change=change), 'right')
        self.assertIn('hole 0 at (4, 26) is missing', self.pads(PART, change=change))
        # A larger pad has copper that the document does not have.
        self.assertIn('copper on B.Cu', self.pads(PART + hole.replace('3 3', '4 4'),
                                                  change=change))

    def test_texts(self):
        data = {**board(), 'texts': {'t': {'text': 'A "1"\r\nB', 'layer': 'silk', 'size': 1.2,
                                           'anchor': 'bottom_left', 'rotation': -90.0,
                                           'position': {'x': 3, 'y': 4}}}}
        text = r'''(gr_text "A \"1\"\r\nB" (at 3 -4 270) (layer "F.SilkS")
            (effects (font (size 1.2 1.2)) (justify left bottom)))'''

        def texts(written, *paths):
            return check.compare_texts(check.neutral_texts('b', data), check.file_texts(
                parsed(written)), losses(*paths)).result()['text']
        self.assertEqual(texts(text), 'right')
        # A text without words draws nothing. KiCad adds such fields to a part.
        empty = text.replace(r'A \"1\"\r\nB', '')
        self.assertIn('(gr_text ""', empty)
        self.assertEqual(texts(text + empty), 'right')
        for old, new, expected in [
                ('nB', 'nC', "'A \"1\"\\r\\nC', expected 'A \"1\"\\r\\nB'"),
                ('270', '271', 'turned 271, expected -90 degrees'),
                ('1.2 1.2', '1.3 1.3', '1.3 mm high, expected 1.2 mm'),
                ('F.SilkS', 'B.SilkS', 'on B.SilkS, expected F.SilkS'),
                ('left bottom', 'left', 'left, expected bottom left'),
                ('left bottom', 'left bottom mirror', 'bottom left mirror, expected bottom left'),
                ('"F.SilkS"', '"F.SilkS" knockout', 'another knockout')]:
            with self.subTest(new=new):
                self.assertEqual(texts(text.replace(old, new)),
                                 f'wrong: text t at (3, 4): {expected}')
        self.assertEqual(texts('', '/boards/b/texts/t'), 'noted: text t at (3, 4) is missing')

    def test_the_size_of_a_truetype_text_is_its_em(self):
        text = {'size': 2.0 * 1.4 * 358.0 / 358.25,
                'font': {'type': 'true_type', 'name': 'Sample Sans'}}
        self.assertEqual(check.kicad_text_size(text), 2.0)
        self.assertEqual(check.kicad_text_size({'size': 1.2}), 1.2)

    def test_drawings(self):
        square = [line((0, 0), (2, 0)), line((2, 0), (2, 2)), line((2, 2), (0, 2)),
                  line((0, 2), (0, 0))]
        circle = {'curve': {'type': 'circle', 'center': {'x': 9, 'y': 9}, 'radius': 1}}
        graphics = {
            'l': {'layer': 'silk', 'stroke': {'width': 0.15},
                  'geometry': {'type': 'path', 'path': [line((1, 5), (3, 5)), circle]}},
            'a': {'layer': 'mask', 'filled': True,
                  'geometry': {'type': 'area', 'region': {'outer': square}}}}
        # KiCad keeps one of two equal drawings.
        graphics.update(l2=graphics['l'], a2=graphics['a'])
        text = '''(gr_line (start 3 -5) (end 1 -5) (stroke (width 0.15)) (layer "F.SilkS"))
            (gr_circle (center 9 -9) (end 9 -10) (stroke (width 0.15)) (fill no) (layer "F.SilkS"))
            (gr_poly (pts (xy 0 0) (xy 2 0) (xy 2 -2) (xy 0 -2)) (stroke (width 0)) (fill yes)
              (layer "F.Mask")) (gr_line (start 0 0) (end 9 0) (layer "Edge.Cuts"))'''

        def drawings(written, *paths):
            data = {**board(), 'graphics': graphics}
            return check.compare_drawings(
                check.neutral_drawings('b', data), check.file_drawings(parsed(written)),
                losses(*paths)).result()['text']
        self.assertEqual(drawings(text), 'right')
        for old, new, expected in [
                ('0.15', '0.16', '0.16 mm wide, expected 0.15 mm'),
                ('(end 9 -10)', '(end 9 -10.01)', 'drawing l at (9, 10) is missing'),
                ('(xy 2 0)', '(xy 2.01 0)', 'drawing a on F.Mask at (0, 0) is missing'),
                ('(width 0)', '(width 0.1)', 'stroke 0.1 mm, expected 0 mm')]:
            with self.subTest(new=new):
                self.assertIn(expected, drawings(text.replace(old, new, 1)))
        self.assertTrue(drawings(text[:text.index('(gr_circle')], '/boards/b/graphics/a',
                                 '/boards/b/graphics/a2', '/boards/b/graphics/l',
                                 '/boards/b/graphics/l2').startswith('noted'))

    def test_arcs_around_a_circle_are_one_circle(self):
        def arc(start, sweep, x=9):
            return {'curve': {'type': 'arc', 'center': {'x': x, 'y': 9}, 'radius': 1,
                              'start_angle': start, 'sweep': sweep}}

        def drawn(path, width=0.15):
            data = {**board(), 'graphics': {'g': {
                'layer': 'silk', 'stroke': {'width': width},
                'geometry': {'type': 'path', 'path': path}}}}
            text = (f'(gr_circle (center 9 -9) (end 10 -9) (stroke (width {width})) (fill no) '
                    '(layer "F.SilkS"))')
            filed = check.file_drawings(parsed(text))
            found = check.compare_drawings(check.neutral_drawings('b', data), filed, losses())
            return found.result()['result'], 'disc' in filed[0][0]
        quarters = [arc(45 + turn, 90) for turn in (0, 90, 180, 270)]
        self.assertEqual(drawn(quarters), ('right', False))
        self.assertEqual(drawn([arc(30, 180), arc(210, 180)], 2), ('right', True))
        backward = [{**arc(45 + turn, 90), 'reversed': True} for turn in (270, 180, 90, 0)]
        self.assertEqual(drawn(backward), ('right', False))
        self.assertEqual(drawn(quarters[:3]), ('wrong', False))
        self.assertEqual(drawn([*quarters[:3], arc(315, 90, x=9.01)]), ('wrong', False))

    def test_a_copper_line_of_a_part_is_no_extra_track(self):
        data = {**board(), 'routes': {}, 'graphics': {'g': {
            'layer': 'top', 'stroke': {'width': 0.2}, 'owner': {'kind': 'component', 'id': 'c'},
            'geometry': {'type': 'path', 'path': [line((1, 5), (3, 5))]}}}}
        ref = data['components']['c']['designator']
        text = (f'(footprint "F" (layer "F.Cu") (at 0 0) (property "Reference" "{ref}") '
                '(fp_line (start 1 -5) (end 3 -5) (stroke (width 0.2)) (layer "F.Cu")) {more})')

        def tracks(more=''):
            found = check.file_tracks(parsed(text.replace('{more}', more)))
            alone = check.tracks_alone(found, check.neutral_drawings('b', data, ('.Cu',))[0])
            return check.compare_tracks([], alone, losses()).result()
        self.assertEqual(tracks()['result'], 'right', tracks())
        # A second line that the document does not have is extra.
        other = '(fp_line (start 1 -7) (end 3 -7) (stroke (width 0.2)) (layer "F.Cu"))'
        self.assertEqual(tracks(other)['wrong'], ['track on F.Cu at (2, 7) is extra'])

    def test_each_copper_line_of_a_part_is_compared_in_one_column(self):
        owner = {'kind': 'component', 'id': 'c'}
        arc = {'curve': {'type': 'arc', 'center': {'x': 10, 'y': 10}, 'radius': 2,
                         'start_angle': 0, 'sweep': 90}}
        triangle = [line((20, 5), (22, 5)), line((22, 5), (22, 7)), line((22, 7), (20, 5))]
        none = {'state': 'unconnected'}
        width = {'type': 'fixed', 'width': 0.2}
        for name in ('R1', ''):
            data = {**board(), 'components': {'c': {'designator': name}},
                    'routes': {
                        'r': {'layer': 'top', 'net': none, 'width': width, 'owner': owner,
                              'path': [line((1, 5), (3, 5))]},
                        'a': {'layer': 'top', 'net': none, 'width': width, 'owner': owner,
                              'path': [arc]}},
                    'graphics': {'g': {
                        'layer': 'top', 'stroke': {'width': 0.2}, 'owner': owner,
                        'geometry': {'type': 'path', 'path': [line((1, 8), (3, 8))]}}},
                    'copper_regions': {'p': {'layer': 'top', 'net': none, 'owner': owner,
                                             'regions': [{'outer': triangle}]}}}
            pen = '(stroke (width 0.2)) (layer "F.Cu")'
            route = f'(fp_line (start 1 -5) (end 3 -5) {pen})'
            round_one = ('(fp_arc (start 12 -10) (mid 11.414214 -11.414214) (end 10 -12) '
                         f'{pen})')
            drawing = f'(fp_line (start 1 -8) (end 3 -8) {pen})'
            area = ('(fp_poly (pts (xy 20 -5) (xy 22 -5) (xy 22 -7)) (stroke (width 0)) '
                    '(fill yes) (layer "F.Cu"))')

            def both(*items):
                kept = parsed(f'(footprint "F" (layer "F.Cu") (at 0 0) (property "Reference" '
                              f'"{name}") {" ".join(items)})')
                strokes = check.neutral_drawings('b', data, ('.Cu',))[0]
                routes = check.neutral_tracks('b', data)
                alone = check.tracks_alone(check.file_tracks(kept), strokes, routes)
                zones = check.compare_zones('b', data, [], check.filled_copper(kept), losses(),
                                            kept)
                return (check.compare_tracks(routes, alone, losses()).result()['wrong'],
                        zones.result()['wrong'])

            with self.subTest(name=name):
                self.assertEqual(both(route, round_one, drawing, area), ([], []))
                # A missing one, in the column that it belongs to.
                self.assertEqual(both(round_one, drawing, area),
                                 (['track r at (2, 5) is missing'], []))
                self.assertEqual(both(route, drawing, area),
                                 (['track a at (11.414, 11.414) is missing'], []))
                self.assertEqual(both(route, round_one, area),
                                 ([], ['drawing g at (2, 8) is missing']))
                self.assertEqual(both(route, round_one, drawing),
                                 ([], ['copper p on F.Cu at (20, 5) is missing']))
                # A doubled one counts once.
                self.assertEqual(both(route, route, round_one, drawing, area),
                                 (['track on F.Cu at (2, 5) is extra'], []))
                tracks, zones = both(route, round_one, drawing, area, area)
                self.assertEqual((tracks, len(zones)), ([], 1))
                self.assertIn('is extra', zones[0])
                # Another width, on a route and on a drawing.
                thick = pen.replace('0.2', '0.3')
                tracks, zones = both(route.replace(pen, thick), round_one, drawing, area)
                self.assertEqual((len(tracks), zones), (1, []))
                self.assertIn('0.3 mm wide, expected 0.2 mm', tracks[0])
                tracks, zones = both(route, round_one, drawing.replace(pen, thick), area)
                self.assertEqual((tracks, len(zones)), ([], 1))
                self.assertIn('0.3 mm wide, expected 0.2 mm', zones[0])

    def test_filled_copper_has_the_part_and_the_lock_of_its_region(self):
        triangle = [line((20, 5), (22, 5)), line((22, 5), (22, 7)), line((22, 7), (20, 5))]
        data = {**board(), 'copper_regions': {'p': {
            'layer': 'top', 'net': {'state': 'unconnected'}, 'locked': True,
            'owner': {'kind': 'component', 'id': 'c'}, 'regions': [{'outer': triangle}]}}}
        text = ('(footprint "F" (layer "F.Cu") (at 0 0) (property "Reference" "R1") '
                '(fp_poly (pts (xy 20 -5) (xy 22 -5) (xy 22 -7)) (stroke (width 0)) (fill yes) '
                '(locked yes) (layer "F.Cu")))')

        def wrong(written, *paths):
            cell = check.Cell()
            left = check.compare_copper(cell, 'b', data, check.filled_copper(parsed(written)),
                                        losses(*paths))
            self.assertEqual(left, [])
            return cell.wrong
        self.assertEqual(wrong(text), [])
        self.assertEqual(wrong(text.replace('"R1"', '"Z9"')),
                         ['copper p on F.Cu: in Z9, expected R1'])
        unlocked = text.replace('(locked yes) ', '')
        self.assertEqual(wrong(unlocked), ['copper p on F.Cu: not locked'])
        self.assertEqual(wrong(unlocked, '/boards/b/copper_regions/p/locked'), [])
        # Of two equal shapes, the one in the right part is taken.
        cell = check.Cell()
        both = parsed(text.replace('"R1"', '"Z9"'), text)
        left = check.compare_copper(cell, 'b', data, check.filled_copper(both), losses())
        self.assertEqual((cell.wrong, [shape['part'] for shape in left]), ([], ['Z9']))

    def test_a_copper_line_in_another_part_is_wrong(self):
        data = {**board(), 'routes': {'r': {
            'layer': 'top', 'net': {'state': 'unconnected'}, 'width': {'width': 0.2},
            'owner': {'kind': 'component', 'id': 'c'}, 'path': [line((1, 5), (3, 5))]}}}
        kept = parsed('(footprint "F" (layer "F.Cu") (at 0 0) (property "Reference" "Z9") '
                      '(fp_line (start 1 -5) (end 3 -5) (stroke (width 0.2)) (layer "F.Cu")))')
        routes = check.neutral_tracks('b', data)
        alone = check.tracks_alone(check.file_tracks(kept), [], routes)
        self.assertEqual(check.compare_tracks(routes, alone, losses()).result()['wrong'],
                         ['track r at (2, 5): in Z9, expected R1'])

    def test_the_decimal_sign_of_a_dimension(self):
        def same(wanted, shown, **words):
            words = {'prefix': '', 'suffix': '', 'override_value': None, **words}
            return check.same_measure({'format': words}, wanted, shown)
        self.assertTrue(same('57,15 mm', '57.15 mm'))
        self.assertTrue(same('57,15', '57,15'))
        self.assertTrue(same('R 5,2', 'R 5.2', prefix='R '))
        self.assertTrue(same('2,5x 3,2 mm', '2,5x 3.2 mm', prefix='2,5x '))
        # Another number, precision, or unit, and other words.
        for shown in ('57.16 mm', '57.1 mm', '57.150 mm', '5715 mm', '571.5 mm', '57.15 in',
                      '57.15', '57;15 mm'):
            self.assertFalse(same('57,15 mm', shown), shown)
        self.assertFalse(same('57.15 mm', '57,15 mm'))
        self.assertFalse(same('2,5x 3,2', '2.5x 3.2', prefix='2,5x '))
        self.assertFalse(same('1,2,3', '1.2.3'))
        # KiCad does not touch words that stand in place of the number.
        self.assertFalse(same('57,15', '57.15', override_value='57,15'))

    def test_a_dimension_stands_for_its_lines_and_text(self):
        data = {**board(), 'texts': {'t': {'text': '57.15'}, 'u': {'text': 'other'}},
                'graphics': {'a': {}, 'b': {}, 'c': {}}}
        record = {'kind': 'aligned', 'layer': 'silk', 'from': [1, 2], 'to': [5, 2], 'height': -3,
                  'graphics': ['a', 'b'], 'text': 't'}
        document = {'extensions': {'board_neutral.dimensions': {'value': {
            'dimensions': [record]}}}}
        text = ('(dimension (type aligned) (pts (xy 1 -2) (xy 5 -2)) (height -3) '
                '(layer "F.SilkS") (gr_text "57.15" (at 3 -5 0) (layer "F.SilkS")))')

        def found(written):
            rest, cell = check.compare_dimensions(document, data, parsed(written), {})
            return sorted(rest['graphics']), sorted(rest['texts']), cell.wrong
        self.assertEqual(found(text), (['c'], ['u'], []))
        # Without a dimension in the file, its lines and text are still compared.
        self.assertEqual(found(''), (['a', 'b', 'c'], ['t', 'u'], []))
        self.assertEqual(found(text.replace('57.15', '58'))[2],
                         ["dimension at (1, 2): shows ['58'], expected '57.15'"])
        # The same number with a decimal comma, and another one.
        data['texts']['t']['text'] = '57,15'
        self.assertEqual(found(text)[2], [])
        self.assertEqual(found(text.replace('57.15', '57.25'))[2],
                         ["dimension at (1, 2): shows ['57.25'], expected '57,15'"])
        data['texts']['t']['text'] = '57.15'
        self.assertEqual(found(text.replace('height -3', 'height -4'))[2],
                         ['dimension at (1, 2): height -4, expected -3 mm'])
        self.assertEqual(found(text + text)[2], ['dimension at (1, 2) is extra'])

    def test_an_area_that_its_hole_cuts_apart(self):
        def ring(*corners):
            return [line(a, b) for a, b in zip(corners, corners[1:] + corners[:1])]
        # A square of 4 mm whose hole reaches from its bottom edge to its top edge.
        region = {'outer': ring((0, 0), (4, 0), (4, 4), (0, 4)),
                  'holes': [ring((1, 0), (1, 4), (3, 4), (3, 0))]}
        data = {**board(), 'graphics': {'a': {'layer': 'mask', 'filled': True,
                                              'geometry': {'type': 'area', 'region': region}}}}

        def piece(x0, x1):
            return (f'(gr_poly (pts (xy {x0} 0) (xy {x1} 0) (xy {x1} -4) (xy {x0} -4)) '
                    f'(stroke (width 0)) (fill yes) (layer "F.Mask"))')

        def drawings(*pieces):
            return check.compare_drawings(
                check.neutral_drawings('b', data),
                check.file_drawings(parsed(''.join(pieces))), losses()).result()['text']
        self.assertEqual(drawings(piece(0, 1), piece(3, 4)), 'right')
        for wrong in [(piece(0, 1),), (piece(0, 1), piece(2.9, 4))]:
            with self.subTest(wrong=wrong):
                self.assertIn('drawing a on F.Mask at (0, 0) is missing', drawings(*wrong))

    def test_an_area_whose_hole_reaches_past_its_outline(self):
        def ring(*corners):
            return [line(a, b) for a, b in zip(corners, corners[1:] + corners[:1])]
        # A square of 4 mm whose hole cuts it apart and reaches 1 mm past it above and below.
        region = {'outer': ring((0, 0), (4, 0), (4, 4), (0, 4)),
                  'holes': [ring((1, -1), (1, 5), (3, 5), (3, -1))]}
        graphic = {'layer': 'mask', 'filled': True,
                   'geometry': {'type': 'area', 'region': region}}

        def piece(x0, x1, y1=4):
            return (f'(gr_poly (pts (xy {x0} 0) (xy {x1} 0) (xy {x1} -{y1}) (xy {x0} -{y1})) '
                    f'(stroke (width 0)) (fill yes) (layer "F.Mask"))')

        def drawings(*pieces, names=('a',)):
            data = {**board(), 'graphics': dict.fromkeys(names, graphic)}
            return check.compare_drawings(
                check.neutral_drawings('b', data),
                check.file_drawings(parsed(''.join(pieces))), losses()).result()['text']
        self.assertEqual(drawings(piece(0, 1), piece(3, 4)), 'right')
        # Two equal areas have the pieces of one.
        self.assertEqual(drawings(piece(0, 1), piece(3, 4), names=('a', 'c')), 'right')
        for wrong in [(piece(0, 1),), (piece(0, 1), piece(3, 4, 3)),
                      (piece(0, 1), piece(3, 4, 5)), (piece(0, 4),)]:
            with self.subTest(wrong=wrong):
                self.assertIn('drawing a on F.Mask at (0, -1) is missing', drawings(*wrong))

    def test_texts_and_drawings_of_a_part(self):
        data = board()
        part, item = next(iter(data['components'].items()))
        name, owner = item['designator'], {'kind': 'component', 'id': part}
        # The part is at (20, 10) and turned by 90 degrees: (x, y) in it is (20 - y, 10 + x).
        data['texts'] = {'t': {'text': name, 'layer': 'silk', 'size': 1.0, 'anchor': 'center',
                               'rotation': 180.0, 'position': {'x': 20, 'y': 12}, 'owner': owner}}
        data['graphics'] = {'l': {'layer': 'silk', 'stroke': {'width': 0.15}, 'owner': owner,
                                  'geometry': {'type': 'path', 'path': [line((20, 11), (17, 11))]}}}
        effects = '(effects (font (size 1 1)))'
        text = f'''(footprint "f" (layer "F.Cu") (at 20 -10 90)
            (property "Reference" "{name}" (at 2 0 180) (unlocked yes) (layer "F.SilkS") {effects})
            (property "Value" "x" (at 0 0 90) (layer "F.Fab") (hide yes) {effects})
            (fp_line (start 1 0) (end 1 -3) (stroke (width 0.15)) (layer "F.SilkS"))
            (fp_poly (pts (xy 0 0) (xy 1 0) (xy 1 1)) (stroke (width 0)) (fill yes)
              (layer "F.Mask")))'''

        def both(written, own=False):
            kept = parsed(written)
            return (check.compare_texts(check.neutral_texts('b', data),
                                        check.file_texts(kept, own), losses()).result()['text'],
                    check.compare_drawings(check.neutral_drawings('b', data),
                                           check.file_drawings(kept, own),
                                           losses()).result()['text'])
        self.assertEqual(both(text), ('right', 'right'))
        # KiCad draws a text of a part upright unless it is unlocked.
        self.assertIn('turned 360, expected 180', both(text.replace('(unlocked yes)', ''))[0])
        self.assertIn('is missing', both(text.replace('(at 20 -10 90)', '(at 20 -10 0)'))[1])
        # The right place in the wrong part, or in none.
        other = both(text.replace(f'"{name}"', '"Z9"', 1))
        self.assertIn(f'in Z9, expected {name}', other[1])
        free = f'''(gr_text "{name}" (at 20 -12 180) (layer "F.SilkS") {effects})
            (gr_line (start 20 -11) (end 17 -11) (stroke (width 0.15)) (layer "F.SilkS"))'''
        for result in both(free):
            self.assertIn(f'in no part, expected {name}', result)
        # What a footprint has besides is extra, unless the document has such items.
        more = f'''(fp_text user "M" (at 5 5 0) (layer "F.SilkS") {effects})
            (fp_line (start 5 5) (end 6 5) (stroke (width 0.1)) (layer "F.SilkS")))'''
        for result in both(text[:-1] + more):
            self.assertIn('is extra', result)
        self.assertEqual(both(text[:-1] + more, own=True), ('right', 'right'))


def track(a, b, net, layer='F.Cu'):
    return (f'(segment (start {a[0]} {-a[1]}) (end {b[0]} {-b[1]}) (width 0.2) (layer "{layer}") '
            f'(net "{net}"))')


def corners(*points):
    return '(pts ' + ' '.join(f'(xy {x} {-y})' for x, y in points) + ')'


def copper_zone(net, left, right):
    area = corners((left, -1), (right, -1), (right, 1), (left, 1))
    return (f'(zone (net "{net}") (layer "F.Cu") (polygon {area}) '
            f'(filled_polygon (layer "F.Cu") {area}))')


def copper_poly(net, left, right):
    named = f'(net "{net}")' if net else ''
    return (f'(gr_poly {corners((left, -0.1), (right, -0.1), (right, 0.1), (left, 0.1))} '
            f'(stroke (width 0) (type solid)) (fill yes) (layer "F.Cu") {named})')


def source_track(a, b, net, layer=0):
    return {'Track': {'from': {'x': a[0], 'y': a[1]}, 'to': {'x': b[0], 'y': b[1]},
                      'layer': layer, 'net': net, 'width': 0.2}}


def source_via(x, y, net):
    return {'Via': {'at': {'x': x, 'y': y}, 'diameter': 0.6, 'drill': 0.3, 'layers': None,
                    'net': net}}


class ShortTests(unittest.TestCase):
    BOARD = {'layers': {'layer-0': {'kind': 'copper', 'side': 'top'},
                        'layer-1': {'kind': 'copper', 'side': 'bottom'}}}

    def shorts(self, *items, copper=(), graphics=(), refilled=None, reports=None):
        source = {'board': {'copper': list(copper), 'graphics': list(graphics)}}
        written = parsed(*items)
        return check.compare_shorts(written, written if refilled is None else parsed(*refilled),
                                    reports or {}, source,
                                    {'boards': {'b': self.BOARD}}).result()

    def test_copper_of_two_nets_apart_is_right(self):
        cell = self.shorts(track((0, 0), (5, 0), 'A'), track((0, 1), (5, 1), 'B'),
                           track((0, 0), (5, 0), 'B', 'B.Cu'), copper_zone('A', 6, 8))
        self.assertEqual((cell['result'], cell['compared']), ('right', 4))

    def test_a_track_that_crosses_another_is_wrong_and_named(self):
        cell = self.shorts(track((0, 0), (4, 0), 'A'), track((2, -2), (2, 2), 'B'),
                           copper=[source_track((0, 0), (4, 0), 'A')])
        self.assertEqual(cell['wrong'], ['A and B on F.Cu at (2, 0)'])

    def test_a_zone_fill_or_a_shape_on_a_track_is_wrong(self):
        for other in (copper_zone('A', 1, 3), copper_poly('A', 1, 3)):
            cell = self.shorts(track((0, 0), (5, 0), 'B'), other,
                               copper=[source_track((0, 0), (5, 0), 'B')])
            self.assertEqual(cell['result'], 'wrong', other)
            self.assertIn('A and B on F.Cu', cell['wrong'][0])

    def test_fills_that_overlap_are_found_in_the_state_that_has_them(self):
        apart = [copper_zone('A', 0, 2), copper_zone('B', 3, 5)]
        overlap = [copper_zone('A', 0, 3), copper_zone('B', 2, 5)]
        saved = self.shorts(*overlap, refilled=apart)
        self.assertEqual(saved['result'], 'wrong')
        self.assertTrue(all(text.endswith('only as saved') for text in saved['wrong']), saved)
        filled = self.shorts(*apart, refilled=overlap)
        self.assertTrue(all(text.endswith('only after a refill') for text in filled['wrong']))
        self.assertEqual(filled['result'], 'wrong')

    def test_the_sources_own_short_is_noted(self):
        cell = self.shorts(track((0, 0), (2, 0), 'A'), track((2, 0), (4, 0), 'B'),
                           copper=[source_track((0, 0), (2, 0), 'A'),
                                   source_track((2, 0), (4, 0), 'B')])
        self.assertEqual((cell['result'], cell['wrong']), ('noted', []))
        via = ('(via (at 2 0) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") (net "B"))')
        cell = self.shorts(track((0, 0), (2, 0), 'A'), via,
                           copper=[source_track((0, 0), (2, 0), 'A'), source_via(2, 0, 'B')])
        self.assertEqual(cell['result'], 'noted')

    def test_copper_of_the_same_nets_elsewhere_excuses_nothing(self):
        cell = self.shorts(track((0, 0), (4, 0), 'A'), track((2, -2), (2, 2), 'B'),
                           copper=[source_track((0, 0), (4, 0), 'A'),
                                   source_track((2, -2), (2, 2), 'B', layer=1),
                                   source_track((9, 0), (9, 1), 'B')])
        self.assertEqual(cell['result'], 'wrong')

    def test_copper_without_a_net_joins_two_nets(self):
        items = [track((0, -1), (0, 1), 'A'), track((10, -1), (10, 1), 'B'),
                 copper_poly('', 0, 6), copper_poly('', 5, 10)]
        cell = self.shorts(*items)
        self.assertEqual(cell['result'], 'wrong')
        self.assertTrue(any(text.startswith('A and B on F.Cu') for text in cell['wrong']), cell)
        own = [source_track((0, -1), (0, 1), 'A'), source_track((10, -1), (10, 1), 'B')]
        area = {'Area': {'layer': 0, 'holes': [], 'contour': {'segments': [
            {'Line': {'from': {'x': a[0], 'y': a[1]}, 'to': {'x': b[0], 'y': b[1]}}}
            for a, b in [((0, -0.1), (10, -0.1)), ((10, -0.1), (10, 0.1)),
                         ((10, 0.1), (0, 0.1)), ((0, 0.1), (0, -0.1))]]}}}
        cell = self.shorts(*items, copper=own, graphics=[area])
        self.assertEqual((cell['result'], cell['wrong']), ('noted', []))

    def test_copper_without_a_net_on_one_net_is_a_touch_that_the_source_must_have(self):
        items = [track((0, -1), (0, 1), 'A'), copper_poly('', 0, 4)]
        cell = self.shorts(*items, copper=[source_track((0, -1), (0, 1), 'A')])
        self.assertEqual(len(cell['wrong']), 1)
        self.assertTrue(cell['wrong'][0].startswith('A and copper without a net on F.Cu'))

    def test_a_hole_larger_than_its_pad_touches_like_copper(self):
        pad = ('(footprint "f" (at 2 0) (property "Reference" "J1") (pad "1" thru_hole circle '
               '(at 0 0) (size 0.8 0.8) (drill oval 3 0.8) (layers "*.Cu") (net "B")))')
        cell = self.shorts(track((0.6, -1), (0.6, 1), 'A'), pad,
                           copper=[source_track((0, -1), (0, 1), 'A')])
        self.assertEqual(cell['result'], 'wrong')
        hole = {'Pad': {'at': {'x': 2, 'y': 0}, 'shape': 'Round', 'size_x': 0.8, 'size_y': 0.8,
                        'rotation_deg': 0.0, 'bottom': None, 'inner': [], 'layer': 9,
                        'plated': True, 'net': 'B',
                        'hole': {'Slot': {'width': 0.8, 'length': 3.0, 'rotation_deg': 0.0}}}}
        cell = self.shorts(track((0.6, -1), (0.6, 1), 'A'), pad,
                           copper=[source_track((0.6, -1), (0.6, 1), 'A'), hole])
        self.assertEqual((cell['result'], cell['wrong']), ('noted', []))

    def test_a_drawn_area_of_the_document_is_the_sources_and_a_holed_one_is_not(self):
        def line(a, b):
            return {'curve': {'type': 'line', 'start': {'x': a[0], 'y': a[1]},
                              'end': {'x': b[0], 'y': b[1]}}}
        outer = [line(a, b) for a, b in [((0, -0.1), (4, -0.1)), ((4, -0.1), (4, 0.1)),
                                         ((4, 0.1), (0, 0.1)), ((0, 0.1), (0, -0.1))]]
        items = [track((0, -1), (0, 1), 'A'), copper_poly('', 0, 4)]
        for holes, word in (([], 'noted'), ([outer], 'wrong')):
            board = dict(self.BOARD, copper_regions={'r': {
                'layer': 'layer-0', 'regions': [{'outer': outer, 'holes': holes}]}})
            with mock.patch.object(ShortTests, 'BOARD', board):
                cell = self.shorts(*items, copper=[source_track((0, -1), (0, 1), 'A')])
            self.assertEqual(cell['result'], word, holes)

    def test_a_fill_of_a_net_among_the_drawn_areas_is_no_proof(self):
        def line(a, b):
            return {'curve': {'type': 'line', 'start': {'x': a[0], 'y': a[1]},
                              'end': {'x': b[0], 'y': b[1]}}}
        outer = [line(a, b) for a, b in [((0, -0.1), (4, -0.1)), ((4, -0.1), (4, 0.1)),
                                         ((4, 0.1), (0, 0.1)), ((0, 0.1), (0, -0.1))]]
        board = dict(self.BOARD, nets={'n': {'net_name': 'B'}}, copper_regions={'r': {
            'layer': 'layer-0', 'net': {'state': 'net', 'id': 'n'},
            'regions': [{'outer': outer, 'holes': []}]}})
        with mock.patch.object(ShortTests, 'BOARD', board):
            cell = self.shorts(track((0, -1), (0, 1), 'A'), copper_poly('B', 0, 4),
                               copper=[source_track((0, -1), (0, 1), 'A')])
        self.assertEqual(cell['result'], 'wrong')

    def test_two_pads_with_one_number_that_the_source_holds_apart_are_noted(self):
        def pad(number, x, net, uuid):
            net = f' (net "{net}")' if net else ''
            return (f'(pad "{number}" smd rect (at {x} 0) (size 1 1) (layers "F.Cu"){net} '
                    f'(uuid "{uuid}"))')

        def part(second):
            return ['(footprint "x" (layer "F.Cu") (at 0 0) (property "Reference" "J1") '
                    f'{pad("2", 0, "A", "one")} {second})']

        def held(number, x, net, owner='J1'):
            return {'Pad': {'layer': 0, 'at': {'x': x, 'y': 0}, 'shape': 'Rectangle',
                            'size_x': 1, 'size_y': 1, 'rotation_deg': 0, 'net': net,
                            'number': number, 'owner': owner, 'hole': None, 'plated': False}}

        entry = {'uuid': 'one', 'description': 'Pad 2 [A] of J1 on F.Cu', 'pos': {'x': 0, 'y': 0}}
        other = {'uuid': 'two', 'description': 'Pad 2 [<no net>] of J1 on F.Cu'}
        report = {'violations': [{'type': 'shorting_items', 'items': [entry, other],
                                  'description': 'Items shorting two nets'}]}
        own = [held('2', 0, 'A'), held('2', 1.05, None)]
        for items, copper, result in (
                (part(pad('2', 1.05, '', 'two')), own, 'noted'),
                # The source numbers the pads apart, or has the other one in another part.
                (part(pad('2', 1.05, '', 'two')), [own[0], held('3', 1.05, None)], 'wrong'),
                (part(pad('2', 1.05, '', 'two')), [own[0], held('2', 1.05, None, 'J2')], 'wrong'),
                # Our pad stands where the source has none.
                (part(pad('2', 3, '', 'two')), own, 'wrong'),
                # We wrote two numbers: KiCad's report is not about one number.
                (part(pad('3', 1.05, '', 'two')), own, 'wrong')):
            cell = self.shorts(*items, copper=copper, reports={'as saved': report})
            self.assertEqual(cell['result'], result, (items, copper, cell))

    def test_kicad_reports_count_when_the_distance_is_nothing(self):
        def report(kind, actual):
            item = {'description': 'Text [B] on F.Cu', 'uuid': 'x', 'pos': {'x': 1, 'y': -2}}
            own = {'description': 'Track [B] on F.Cu', 'uuid': 'one', 'pos': {'x': 0, 'y': 0}}
            return {'violations': [{'type': kind, 'items': [own, item],
                                    'description': f'Violation (actual {actual} mm)'}]}
        items = ['(segment (start 0 0) (end 5 0) (width 0.2) (layer "F.Cu") (net "A") '
                 '(uuid "one"))']
        cell = self.shorts(*items, reports={'as saved': report('shorting_items', '0.0000')})
        self.assertEqual(cell['wrong'], ['A and B on F.Cu at (0, 0), only as saved, only KiCad reports it'])
        for kind, actual in (('clearance', '0.0206'), ('silk_overlap', '0.0000')):
            cell = self.shorts(*items, reports={'as saved': report(kind, actual)})
            self.assertEqual(cell['result'], 'right', kind)

    def test_every_item_gets_a_name_of_its_own(self):
        text = ('(kicad_pcb (gr_line (start 0 0) (end 1 0) (layer "F.Cu")) '
                '(footprint "a(b" (pad "1" smd rect)) (segment (uuid "kept")) '
                '(zone (polygon (pts (arc (start 0 0))))))')
        named = check.with_uuids(text)
        self.assertEqual(named.count('(uuid "00000000-'), 3)
        self.assertIn('(segment (uuid "kept"))', named)
        self.assertIn('(arc (start 0 0))', named)


# Stands in for kicad-cli: it refuses the board whose name says so and prints the samples.
FAKE = '''#!{python}
import json, pathlib, sys
args = sys.argv[1:]
if args == ['version']:
    print('10.0.9')
    sys.exit()
out = pathlib.Path(args[args.index('-o') + 1])
name = pathlib.Path(args[-1]).stem
if name == 'refused':
    print('Failed to load board: a | reason')
    sys.exit(3)
if args[1] == 'drc':
    out.write_text(json.dumps({{'violations': [{{'type': 'via_dangling'}}],
                                'unconnected_items': []}}))
elif args[2] == 'ipcd356':
    out.write_text({netlist!r})
elif args[2] == 'gerbers' and 'F.Mask' in args[args.index('--layers') + 1]:
    out.mkdir()
    for layer in ('F_Mask', 'B_Mask'):
        (out / (name + '-' + layer + '.gbr')).write_text({mask!r})
elif args[2] == 'gerbers':
    out.mkdir()
    (out / (name + '-job.gbrjob')).write_text({job!r})
else:
    out.mkdir()
    (out / 'a.drl').write_text({drills!r})
'''


def step(x, y, operation=1, center=None):
    place = f'X{round(x * 1e6)}Y{round(y * 1e6)}'
    if center:
        place += f'I{round(center[0] * 1e6)}J{round(center[1] * 1e6)}'
    return f'{place}D0{operation}*'


def rounded(x, y, width, height, radius):
    """A region as KiCad 10.0.9 plots a rectangle with round corners without aperture macros."""
    w, h = width / 2, height / 2
    lines = ['G36*', 'G01*', step(x - w, y - h + radius, 2)]
    for corner, along, center in [
            ((x - w, y + h - radius), (x - w + radius, y + h), (radius, 0)),
            ((x + w - radius, y + h), (x + w, y + h - radius), (0, -radius)),
            ((x + w, y - h + radius), (x + w - radius, y - h), (-radius, 0)),
            ((x - w + radius, y - h), (x - w, y - h + radius), (0, radius))]:
        lines += ['G01*', step(*corner), 'G75*', 'G02*', step(*along, center=center)]
    return [*lines, 'G37*']


class OpeningTests(unittest.TestCase):
    """The openings of KiCad's plots against what the document says. The forms of the Gerber
    lines are those KiCad 10.0.9 plotted of boards written by hand."""

    def test_a_rounded_pad_grows_by_its_margin_and_not_by_the_ratio_of_its_corners(self):
        def opening(ratio, **corners):
            shape = {'type': 'rounded_rectangle', 'width': 0.6, 'height': 1.0, **corners}
            found = check.wanted_opening({'shape': shape}, lambda x, y: (x, y), 0.05, ratio)
            left, low, right, high = found['bounds']
            return round(right - left, 6), round(high - low, 6)

        for corners in ({'corner_radius_ratio': 0.25}, {'corner_radius': 0.15}):
            self.assertEqual(opening(0.0, **corners), (0.7, 1.1))
            # A ratio adds its share of each side at both ends: 0.6 * 0.8 and 1.0 * 0.8.
            self.assertEqual(opening(-0.1, **corners), (0.58, 0.9))
        # On a square pad the two margins are equal, and the radius shrinks by the margin:
        # 0.4 - 0.2 on a side of 2 - 2 * 0.2.
        shape = {'type': 'rounded_rectangle', 'width': 2.0, 'height': 2.0,
                 'corner_radius_ratio': 0.2}
        found = check.wanted_opening({'shape': shape}, lambda x, y: (x, y), 0.0, -0.1)
        self.assertAlmostEqual(found['area'][0], 1.6 * 1.6 - (4 - math.pi) * 0.2 * 0.2, 2)

    def test_a_grown_outline_may_fall_short_by_the_chords_of_its_corners(self):
        want = {'bounds': (0.0, 0.0, 1.25, 2.6), 'area': (2.5, 2.5), 'length': 6.0,
                'inside': False, 'chords': True}

        def same(top, area=2.498):
            got = {'bounds': (0.0, 0.0, 1.25, top), 'area': area, 'chordal': False}
            return check.same_opening(want, got)

        self.assertTrue(same(2.596))
        self.assertFalse(same(2.58))
        self.assertFalse(same(2.604))
        self.assertFalse(same(2.6, area=2.4))

    VIA_PATH = '/boards/b/vias/v'
    PAD = '/boards/b/components/c/pads/p'

    def data(self, margin=0.1, tenting=None):
        data = board()
        stack = data['vias']['v']['padstack']
        if tenting is not None:
            stack['tenting'] = {'mask': tenting, 'low_mask': True}
        if margin is not None:
            stack['margins'] = {'mask': {'absolute': margin}}
        return data

    def cells(self, data, front, back, *paths):
        items, holes = check.neutral_openings('b', data)
        plotted = {'F.Mask': check.parse_gerber(gerber(*front)),
                   'B.Mask': check.parse_gerber(gerber(*back))}
        items = [item for item in items if item['layer'] in plotted]
        return check.compare_openings(items, holes, plotted, check.Cell(), [], set(),
                                      losses(*paths)).result()

    PAD_FLASH = ['%ADD10O,2.200000X4.200000*%', 'D10*', step(30, 21, 3)]

    def via(self, diameter):
        return [f'%ADD11C,{diameter:.6f}*%', 'D11*', step(10, 20, 3)]

    def test_a_via_and_a_pad_with_their_margins(self):
        data = self.data()
        cell = self.cells(data, self.PAD_FLASH + self.via(1.0), self.PAD_FLASH)
        self.assertEqual((cell['text'], cell['compared']), ('right', 3))
        cell = self.cells(data, self.PAD_FLASH + self.via(0.8), self.PAD_FLASH)
        self.assertEqual(cell['text'], 'wrong: via v on F.Mask at (10, 20): an opening of '
                                       '0.800 by 0.800 mm, expected 1.000 by 1.000 mm')
        path = f'{self.VIA_PATH}/padstack/margins/mask/absolute'
        cell = self.cells(data, self.PAD_FLASH + self.via(0.8), self.PAD_FLASH, path)
        self.assertEqual(cell['result'], 'noted')
        # A note on another field explains nothing.
        cell = self.cells(data, self.PAD_FLASH + self.via(0.8), self.PAD_FLASH,
                          f'{self.VIA_PATH}/padstack/margins/low_mask')
        self.assertEqual(cell['result'], 'wrong')

    def test_covered_open_and_extra(self):
        covered = self.data(tenting=True)
        self.assertEqual(self.cells(covered, self.PAD_FLASH, self.PAD_FLASH)['text'], 'right')
        cell = self.cells(covered, self.PAD_FLASH + self.via(0.8), self.PAD_FLASH)
        self.assertEqual(cell['text'],
                         'wrong: via v on F.Mask at (10, 20): open, expected covered')
        cell = self.cells(self.data(), self.PAD_FLASH, self.PAD_FLASH)
        self.assertEqual(cell['text'], 'wrong: via v on F.Mask at (10, 20): no opening')
        cell = self.cells(covered, self.PAD_FLASH + ['X5000000Y5000000D03*'], self.PAD_FLASH)
        self.assertEqual(cell['text'],
                         'wrong: opening of 2.200 by 4.200 mm on F.Mask at (5, 5) is extra')
        unknown = self.data(margin=None, tenting=False)
        cell = self.cells(unknown, self.PAD_FLASH + self.via(0.8), self.PAD_FLASH)
        self.assertEqual(cell['text'],
                         'wrong: via v on F.Mask at (10, 20): the margin is unknown')

    def test_two_openings_of_one_filled_drawing_are_not_extra(self):
        front = ['%ADD10O,2.200000X4.200000*%', 'D10*', 'X5000000Y5000000D03*',
                 'X5000000Y5000000D03*']
        plotted = {'F.Mask': check.parse_gerber(gerber(*front))}
        bounds = plotted['F.Mask'][0]['bounds']
        drawing = mock.Mock(bounds=mock.Mock(return_value=bounds))
        cell = check.compare_openings([], [], plotted, check.Cell(), [('F.Mask', drawing)],
                                      set(), losses()).result()
        self.assertNotIn('extra', cell['text'])

    def test_a_margin_rounds_the_corners_of_a_rectangle(self):
        data = self.data(margin=None)
        pad = data['footprints']['f']['pads']['p']
        pad['drills'] = []
        pad['padstack']['layers'] = {'top': shape('rectangle', width=4.0, height=2.0)}
        pad['padstack']['margins'] = {'mask': {'absolute': 0.2}}
        # The part is turned by 90 degrees.
        region = rounded(30, 21, 2.4, 4.4, 0.2)
        self.assertEqual(self.cells(data, region, [])['text'], 'right')
        sharp = ['%ADD10R,2.400000X4.400000*%', 'D10*', step(30, 21, 3)]
        self.assertEqual(self.cells(data, sharp, [])['result'], 'wrong')

    def test_a_filled_circle_is_a_ring_as_wide_as_its_radius(self):
        ring = gerber('%ADD10C,1.000000*%', 'D10*', step(66.5, -10, 2), 'G75*', 'G02*',
                      step(65.5, -10, center=(-0.5, 0)), step(66.5, -10, center=(0.5, 0)))
        found = check.parse_gerber(ring)
        self.assertEqual([[round(v, 3) for v in got['bounds']] for got in found],
                         [[65, -11, 67, -9]])
        # A negative margin that leaves nothing gets a flash of one step of KiCad's grid.
        nothing = gerber('%ADD10R,0.000001X0.000001*%', 'D10*', step(1, 2, 3))
        self.assertEqual(check.parse_gerber(nothing), [])
        with self.assertRaises(check.ParseError):
            check.parse_gerber(gerber('%LPC*%'))
        with self.assertRaises(check.ParseError):
            check.parse_gerber('M02*')


# Stands in for the Python of KiCad: it prints the count after a message of KiCad's own.
PYTHON = '''#!{python}
print('a message of KiCad')
print('OPEN {count}')
'''


class SplitPadTests(unittest.TestCase):
    """An unplated pad with a ring on each face, which the file holds as two pads."""
    FRONT = ('(pad "1" np_thru_hole circle (at 0 0) (size 4 4) (drill 3) '
             '(layers "F.Cu" "F.Mask") (solder_mask_margin 0.1) (net "sig"))')
    BACK = ('(pad "1" smd circle (at 0 0) (size 4 4) (layers "B.Cu" "B.Mask") '
            '(solder_mask_margin 0.1) (net "sig"))')

    def board(self):
        ring = shape('circle', diameter=4.0)
        opened = {'absolute': 0.1}
        drill = {'profile': {'type': 'round', 'diameter': 3.0}, 'plating': 'unplated',
                 'span': {'type': 'through'}}
        data = board()
        data['vias'], data['nets'] = {}, {'n': {'net_name': 'sig'}}
        data['footprints']['f']['pads'] = {'p': {
            'number': '1', 'position': {'x': 0, 'y': 0}, 'drills': [drill], 'padstack': {
                'layers': {'top': ring, 'bottom': ring},
                'margins': {'mask': opened, 'low_mask': opened}}}}
        data['components'] = {'c': {
            'footprint': 'f', 'designator': 'R1', 'pad_nets': {'p': {'state': 'net', 'id': 'n'}},
            'placement': {'position': {'x': 30, 'y': 20}, 'side': 'top'}}}
        return data

    def written(self, *pads):
        return parsed('(footprint "f" (layer "F.Cu") (at 30 -20) (property "Reference" "R1") '
                      + ' '.join(pads) + ')')

    def pads(self, *pads):
        return check.compare_pads(check.neutral_pads('b', self.board()),
                                  check.file_pads(self.written(*pads)), losses()).result()

    def apart(self, *pads):
        found = check.split_pads(check.neutral_pads('b', self.board()),
                                 check.file_pads(self.written(*pads)))
        return {pad['path'] for pad, *_ in found}

    def test_the_two_pads_are_one(self):
        self.assertEqual(self.pads(self.FRONT, self.BACK)['text'], 'right')
        self.assertEqual(len(self.apart(self.FRONT, self.BACK)), 1)
        # KiCad's saved copy has no number on the hole.
        saved = self.FRONT.replace('(pad "1"', '(pad ""')
        self.assertEqual(self.pads(saved, self.BACK)['text'], 'right')

    def test_another_pad_is_not_the_back(self):
        for old, new in [('(pad "1"', '(pad "2"'), ('(net "sig")', '(net "other")'),
                         ('(at 0 0)', '(at 0.5 0)'), ('(size 4 4)', '(size 3.5 3.5)'),
                         ('"B.Cu" "B.Mask"', '"F.Cu" "F.Mask"')]:
            back = self.BACK.replace(old, new)
            self.assertEqual(self.apart(self.FRONT, back), set(), new)
            self.assertIn('is extra', ' '.join(self.pads(self.FRONT, back)['wrong']), new)
        # A second back pad is extra, and so is one without the hole's pad.
        for pads in ((self.FRONT, self.BACK, self.BACK), (self.BACK,)):
            self.assertEqual(self.pads(*pads)['result'], 'wrong', pads)

    def test_the_outer_layers_by_one_name(self):
        both = self.FRONT.replace('"F.Cu" "F.Mask"', '"F&B.Cu" "*.Mask"')
        [read] = check.file_pads(self.written(both))
        self.assertEqual(set(read['copper']), {'F.Cu', 'B.Cu'})
        self.assertEqual(self.pads(both)['text'], 'right')

    def test_copper_inside_the_hole_is_drilled_away_on_every_layer(self):
        data = self.board()
        data['layers']['in1'] = {'kind': 'copper', 'side': 'internal'}
        data['stackup']['strata'].insert(1, {'id': 'i', 'layer': 'in1', 'thickness': 0.035})
        stack = data['footprints']['f']['pads']['p']['padstack']['layers']
        stack.update(top=shape('circle', diameter=2.0), bottom=shape('circle', diameter=2.0),
                     in1={'state': 'no_copper'})

        def pads(size):
            text = (f'(footprint "f" (layer "F.Cu") (at 30 -20) (property "Reference" "R1") '
                    f'(pad "1" np_thru_hole circle (at 0 0) (size {size} {size}) (drill 3) '
                    '(layers "*.Cu" "*.Mask") (solder_mask_margin 0.1) (net "sig")))')
            board_file = check.parse_board(
                '(kicad_pcb (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (2 "B.Cu" signal) '
                f'(1 "F.Mask" user) (3 "B.Mask" user)) {text})')
            return check.compare_pads(check.neutral_pads('b', data), check.file_pads(board_file),
                                      losses()).result()

        self.assertEqual(pads(2)['text'], 'right')
        # A ring past the hole on the inner layer is real copper.
        for layer in ('top', 'bottom'):
            stack[layer] = shape('circle', diameter=4.0)
        self.assertIn('copper on In1.Cu, expected none', pads(4)['wrong'][0])

    def test_the_netlist_has_both_and_the_faces_are_not_joined(self):
        data, apart = self.board(), self.apart(self.FRONT, self.BACK)
        self.assertEqual(len(check.neutral_points('b', data)), 1)
        self.assertEqual(len(check.neutral_points('b', data, apart)), 2)
        self.assertEqual(check.source_connections('b', data), {'sig': 0})
        self.assertEqual(check.source_connections('b', data, apart=apart), {'sig': 1})


class ConnectionTests(unittest.TestCase):
    """Copper with known gaps, on a board of two copper layers."""

    def pad(self, name, x, y, layer='top', size=1.0):
        return (name, {'position': {'x': x, 'y': y}, 'padstack': {'layers': {
            layer: shape('rectangle', width=size, height=size)}}})

    def board(self, pads, **objects):
        return {'layers': {'top': {'kind': 'copper', 'side': 'top'},
                           'bottom': {'kind': 'copper', 'side': 'bottom'}},
                'nets': {'n': {'net_name': 'sig'}},
                'footprints': {'f': {'pads': dict(pads)}},
                'components': {'c': {'footprint': 'f', 'designator': 'U1', 'pad_nets': {
                    name: {'state': 'net', 'id': 'n'} for name, _ in pads},
                    'placement': {'position': {'x': 0, 'y': 0}, 'side': 'top'}}},
                **objects}

    def open(self, pads, fills=(), **objects):
        board = self.board(pads, **objects)
        return check.source_connections('b', board, fills).get('sig', 0)

    def route(self, start, end, layer='top'):
        return {'net': {'state': 'net', 'id': 'n'}, 'layer': layer,
                'width': {'width': 0.2}, 'path': [{'curve': {
                    'type': 'line', 'start': {'x': start[0], 'y': start[1]},
                    'end': {'x': end[0], 'y': end[1]}}}]}

    def region(self, left, bottom, right, top, layer='top'):
        corners = [(left, bottom), (right, bottom), (right, top), (left, top)]
        outer = [{'curve': {'type': 'line', 'start': {'x': a[0], 'y': a[1]},
                            'end': {'x': b[0], 'y': b[1]}}}
                 for a, b in zip(corners, corners[1:] + corners[:1])]
        return {'net': {'state': 'net', 'id': 'n'}, 'layer': layer,
                'regions': [{'outer': outer}]}

    def test_pads_touch_within_one_micrometer(self):
        for x, open_connections in ((0.5, 0), (1.0, 0), (1.0009, 0), (1.002, 1)):
            pads = [self.pad('1', 0, 0), self.pad('2', x, 0)]
            self.assertEqual(self.open(pads), open_connections, x)

    def test_tracks_and_regions_join_pads(self):
        pads = [self.pad('1', 0, 0), self.pad('2', 10, 0)]
        self.assertEqual(self.open(pads), 1)
        self.assertEqual(self.open(pads, routes={'r': self.route((0, 0), (10, 0))}), 0)
        # A track that stops 0.101 mm short of the pad, with a half width of 0.1 mm.
        self.assertEqual(self.open(pads, routes={'r': self.route((0, 0), (9.299, 0))}), 1)
        self.assertEqual(self.open(pads, copper_regions={'z': self.region(0, -1, 10, 1)}), 0)
        # A pad wholly inside a region touches it, though no edges meet.
        self.assertEqual(self.open(pads, copper_regions={'z': self.region(-5, -5, 15, 5)}), 0)

    def test_zone_fill_alone_needs_no_connection(self):
        """KiCad asks for no connection to a piece of zone fill that touches no pad, via, or
        track. It asks for one when the same copper is written as a filled shape, or is a copper
        region."""
        pads = [self.pad('1', 0, 0), self.pad('2', 10, 0)]
        island = self.region(20, -1, 22, 1)
        zone = {'net': {'state': 'net', 'id': 'n'},
                'fill': {'validity': 'current', 'regions': {'top': island['regions']}}}
        written = check.Outline()
        for a, b in [((20, -1), (22, -1)), ((22, -1), (22, 1)), ((22, 1), (20, 1)),
                     ((20, 1), (20, -1))]:
            written.line(a, b)
        layer = check.copper_name(self.board(pads), 'top')
        fills = [{'layer': layer, 'net': 'sig', 'outline': written}]
        self.assertEqual(self.open(pads, fills, zones={'z': zone}), 1)
        self.assertEqual(self.open(pads, zones={'z': zone}), 2)
        self.assertEqual(self.open(pads, fills, copper_regions={'z': island}), 2)
        # Fill that joins the two pads still joins them, however it is written.
        zone['fill']['regions']['top'] = self.region(0, -1, 10, 1)['regions']
        self.assertEqual(self.open(pads, zones={'z': zone}), 0)

    def test_only_a_hole_joins_two_layers(self):
        pads = [self.pad('1', 0, 0), self.pad('2', 10, 0, 'bottom')]
        routes = {'r': self.route((0, 0), (5, 0)), 's': self.route((5, 0), (10, 0), 'bottom')}
        self.assertEqual(self.open(pads, routes=routes), 1)
        via = {'position': {'x': 5, 'y': 0}, 'net': {'state': 'net', 'id': 'n'},
               'padstack': {'layers': {}},
               'drills': [{'profile': {'type': 'round', 'diameter': 0.3},
                           'span': {'type': 'through'}, 'plating': 'plated'}]}
        self.assertEqual(self.open(pads, routes=routes, vias={'v': via}), 0)

    def test_an_arc_is_followed_within_the_tolerance(self):
        # A quarter circle of radius 50 mm; a pad corner 0.0005 mm from it at 45 degrees.
        arc = self.route((0, 0), (0, 0))
        arc['path'] = [{'curve': {'type': 'arc', 'center': {'x': 0, 'y': 0}, 'radius': 50,
                                  'start_angle': 0, 'sweep': 90}}]
        for gap, open_connections in ((0.0005, 0), (0.002, 1)):
            corner = (50.1 + gap) / 2 ** 0.5
            pads = [self.pad('1', 50, 0), self.pad('2', corner + 0.5, corner + 0.5)]
            self.assertEqual(self.open(pads, routes={'r': arc}), open_connections, gap)

    def test_copper_without_a_net_joins_what_it_touches(self):
        """As KiCad 10.0.9 has it: a track, a via, or a filled shape without a net joins the
        copper of a net, and a pad or a zone fill without one does not."""
        pads = [self.pad('1', 0, 0), self.pad('2', 10, 0)]
        loose = {**self.route((0, 0), (10, 0)), 'net': {'state': 'unconnected'}}
        self.assertEqual(self.open(pads, routes={'r': loose}), 0)
        self.assertEqual(self.open(pads, routes={'r': {**loose, 'net': {'state': 'unknown'}}}), 0)
        filled = {**self.region(0, -1, 10, 1), 'net': {'state': 'unconnected'}}
        self.assertEqual(self.open(pads, copper_regions={'z': filled}), 0)
        # A pad without a net between the ends of two tracks.
        board = self.board(
            pads + [self.pad('3', 5, 0)],
            routes={'r': self.route((0, 0), (4.6, 0)), 's': self.route((5.4, 0), (10, 0))})
        del board['components']['c']['pad_nets']['3']
        self.assertEqual(check.source_connections('b', board), {'sig': 1})

    def test_copper_without_a_net_does_not_count_for_the_circuit_check(self):
        pads = [self.pad('1', 0, 0), self.pad('2', 10, 0)]
        loose = {**self.route((0, 0), (10, 0)), 'net': {'state': 'unconnected'}}
        board = self.board(pads, routes={'r': loose})
        self.assertEqual(check.source_connections('b', board, kicad=False), {'sig': 1})

    def test_an_unplated_pad_joins_on_its_front_layer_only(self):
        ring = shape('circle', diameter=3)
        hole = {'profile': {'type': 'round', 'diameter': 1}, 'span': {'type': 'through'},
                'plating': 'unplated'}
        mounting = ('1', {'position': {'x': 0, 'y': 0}, 'drills': [hole],
                          'padstack': {'layers': {'top': ring, 'bottom': ring}}})
        # Alone, its two rings ask for no connection.
        self.assertEqual(self.open([mounting]), 0)
        front = [mounting, self.pad('2', 10, 0)]
        self.assertEqual(self.open(front, routes={'r': self.route((0, 1), (10, 0))}), 0)
        # A track on the back that ends on the back ring does not reach the pad.
        back = [mounting, self.pad('2', 10, 0, 'bottom')]
        routes = {'r': self.route((0, 1), (10, 0), 'bottom')}
        self.assertEqual(self.open(back, routes=routes), 1)

    def test_more_or_fewer_open_in_kicad_is_wrong(self):
        def counted(**nets):
            return {'total': sum(nets.values()), 'nets': nets}

        self.assertEqual(check.compare_connections({'a': 1}, counted(a=1), counted(a=1))
                         .result()['text'], 'right')
        # Open after a refill as in the source's own board, filled again.
        both = check.compare_connections({}, counted(), counted(a=1),
                                         original=lambda: counted(a=1)).result()
        self.assertEqual(both['wrong'], [])
        self.assertIn('as many in the source board', both['noted'][0])
        ours = check.compare_connections({}, counted(), counted(a=1), original=counted).result()
        self.assertEqual(len(ours['wrong']), 1)
        self.assertEqual(check.compare_connections({'a': 1}, counted(a=3), counted(a=3))
                         .result()['text'], 'wrong: net a: 3 open in KiCad, 1 in the source')
        self.assertEqual(check.compare_connections({'a': 1}, counted(), counted())
                         .result()['text'], 'wrong: net a: 0 open in KiCad, 1 in the source')
        self.assertEqual(
            check.compare_connections({}, counted(), counted(a=2)).result()['text'],
            'wrong: net a: 2 open in KiCad after a refill, 0 in the source')

    def test_a_net_with_a_zone_without_a_fill_may_close_on_a_refill(self):
        def counted(**nets):
            return {'total': sum(nets.values()), 'nets': nets}

        def compare(written, refilled, unfilled=('a',)):
            return check.compare_connections({'a': 1}, written, refilled,
                                             unfilled=unfilled).result()

        closed = compare(counted(a=1), counted())
        self.assertEqual((closed['result'], closed['wrong']), ('noted', []))
        # Without such a zone, after it is written wrong, or with more open: a real loss.
        self.assertEqual(compare(counted(a=1), counted(), ())['result'], 'wrong')
        self.assertEqual(compare(counted(), counted())['result'], 'wrong')
        self.assertEqual(compare(counted(a=1), counted(a=2))['result'], 'wrong')

    def test_lone_filled_shapes_are_counted_by_group(self):
        route = self.route((10, 0), (15, 0))
        pieces = {'a': self.region(0, 0, 2, 2), 'b': self.region(1, 1, 3, 3)}

        def lone(regions):
            board = self.board([], routes={'r': route}, copper_regions=regions)
            return check.source_lone('b', board).get('sig', 0)

        self.assertEqual(lone({'a': pieces['a']}), 1)
        self.assertEqual(lone(pieces), 1)
        self.assertEqual(lone({'a': self.region(9, -1, 11, 1)}), 0)
        board = self.board([], copper_regions={'a': pieces['a']})
        self.assertEqual(check.source_lone('b', board), {})

    def test_a_lone_piece_needs_the_note_of_the_writer(self):
        counted = {'total': 1, 'nets': {'a': 1}}
        note = {'message': '1 piece(s) of saved copper on net a touch no pad, via, or track; '
                           'and more'}

        def result(lone, notes):
            cell = check.compare_connections({'a': 1}, counted, counted, lone, notes)
            return cell.result()['text']

        self.assertEqual(result({'a': 1}, [note]), 'right')
        self.assertTrue(result({'a': 1}, []).startswith('wrong: net a: 1 lone piece(s)'))
        self.assertTrue(result({}, [note]).startswith('wrong: net a: 0 lone piece(s)'))
        unknown = {'message': check.LONE_UNKNOWN + 'unknown'}
        self.assertTrue(result({'a': 1}, [unknown]).startswith('noted'))
        lost = check.compare_connections({'a': 0}, counted, counted, {}, [note])
        self.assertIn('1 open in KiCad, 0 in the source', lost.result()['text'])

    def test_the_count_is_one_line_among_kicad_messages(self):
        self.assertEqual(check.parse_count('noise\nOPEN {"total": 0, "nets": {}}\n'),
                         {'total': 0, 'nets': {}})
        with self.assertRaises(check.ParseError):
            check.parse_count('noise\n')


@unittest.skipIf(sys.platform == 'win32', 'the stand-in program needs a #! line')
def square(x0, y0, x1, y1):
    corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    return {'holes': [], 'outer': [line(a, b) for a, b in zip(corners, corners[1:] + corners[:1])]}


def kicad(*items):
    return check.parse_board(f'(kicad_pcb {" ".join(items)})')


class UnseenLossTests(unittest.TestCase):
    """Faults that once came out right."""

    def test_a_note_on_a_pad_of_a_footprint_is_for_each_part_that_uses_it(self):
        value = board()
        part = value['components']['c']
        value['components'] = {'c': part, 'd': part, 'other': {**part, 'footprint': 'g/1'}}
        note = {'code': 'target.feature_dropped', 'count': 5, 'paths': [
            '/boards/b/footprints/f/pads/p/padstack/margins/mask',
            '/boards/b/components/c/pad_nets/p', '/boards/b/footprints/f/name',
            '/boards/b/footprints/g~11/texts/t', '/boards/b/footprints/unused/pads/p']}
        [placed] = check.at_parts([note], value)
        self.assertEqual(placed['paths'], [
            '/boards/b/components/c/pads/p/padstack/margins/mask',
            '/boards/b/components/d/pads/p/padstack/margins/mask',
            '/boards/b/components/c/pads/p/net',
            '/boards/b/footprints/f/name', '/boards/b/components/c/footprint/name',
            '/boards/b/components/d/footprint/name',
            '/boards/b/components/other/texts/t', '/boards/b/footprints/unused/pads/p'])
        self.assertEqual(note['paths'][0], '/boards/b/footprints/f/pads/p/padstack/margins/mask')
        # The pads that we compare have these paths.
        said = check.Losses([placed])
        for path, _, _, _ in check.pads('b', {**value, 'footprints': {
                **value['footprints'], 'g/1': {'pads': {}}}}):
            self.assertTrue(said.cover(path + '/padstack/margins/mask/absolute'), path)
        self.assertTrue(said.cover('/boards/b/components/c/pads/p/net'))
        self.assertFalse(said.cover('/boards/b/components/d/pads/p/net'))

    def test_the_report_of_the_writer_names_fields_the_same_way(self):
        note = {'field_paths': ['/boards/b/components/c/pad_nets/p', '/boards/b/vias/v']}
        [placed] = check.at_parts([note], board())
        self.assertEqual(placed, {'field_paths': ['/boards/b/components/c/pads/p/net',
                                                  '/boards/b/vias/v']})

    def test_a_note_on_a_whole_object_does_not_explain_another_value(self):
        said = losses('/boards/b/components/c', '/boards/b/components/c/pads/p',
                      '/boards/b/routes/r/width')
        for path in ('/boards/b/components/c/pads/p/net', '/boards/b/components/c/pads/p/number',
                     '/boards/b/components/c/value'):
            self.assertFalse(said.cover(path), path)
        for path in ('/boards/b/components/c', '/boards/b/components/c/pads/p/padstack/layers/l',
                     '/boards/b/routes/r/width'):
            self.assertTrue(said.cover(path), path)

    def edge(self, *lines, more=()):
        data = {'boundary': [square(0, 0, 10, 10)]}
        return check.compare_outline('b', data, kicad(*lines), losses(*more)).result()

    def test_the_outline(self):
        def side(a, b):
            return f'(gr_line (start {a}) (end {b}) (layer "Edge.Cuts"))'
        sides = [side('0 0', '10 0'), side('10 0', '10 -10'), side('10 -10', '0 -10'),
                 side('0 -10', '0 0')]
        self.assertEqual(self.edge(*sides)['result'], 'right')
        for changed in (sides[:3], [*sides, sides[0]], [*sides[:3], side('0 -10', '0.05 0')],
                        [*sides, side('2 -2', '3 -2')]):
            self.assertEqual(self.edge(*changed)['result'], 'wrong', changed)

    def keepout(self, *areas, affects=('track',)):
        data = {**board(), 'keepouts': {'k': {
            'layers': ['top'], 'affects': list(affects), 'restriction': 'prohibit',
            'regions': [square(1, 1, 4, 4)]}}}
        return check.compare_zones('b', data, [], [], losses(), kicad(*areas)).result()

    def test_keepouts(self):
        def area(tracks='not_allowed', layer='F.Cu', right=4):
            return (f'(zone (layer "{layer}") (keepout (tracks {tracks}) (vias allowed))'
                    f' (polygon (pts (xy 1 -1) (xy {right} -1) (xy {right} -4) (xy 1 -4))))')
        self.assertEqual(self.keepout(area())['result'], 'right')
        # The area of a part stands in its footprint, in board coordinates too.
        def held(zone):
            return f'(footprint "F" (layer "F.Cu") (at 5 -5 90) {zone})'
        self.assertEqual(self.keepout(held(area()))['result'], 'right')
        self.assertEqual(self.keepout(held(area('allowed')))['result'], 'wrong')
        for areas in ((), (area('allowed'),), (area(layer='B.Cu'),), (area(right=4.05),),
                      (area(), area())):
            self.assertEqual(self.keepout(*areas)['result'], 'wrong', areas)

    def test_the_edge_and_settings_of_a_zone(self):
        data = {**board(), 'copper_regions': {}, 'zones': {'z': {
            'net': {'state': 'net', 'id': 'n2'}, 'layers': ['top'], 'clearance': 0.25,
            'boundary': [square(1, 1, 4, 4)]}}}

        def found(layer='F.Cu', right=4, clearance=0.25):
            zone = (f'(zone (net "GND") (layer "{layer}") (connect_pads (clearance {clearance}))'
                    f' (polygon (pts (xy 1 -1) (xy {right} -1) (xy {right} -4) (xy 1 -4))))')
            written = [('GND', 'F.Cu')]
            return check.compare_zones('b', data, written, [], losses(), kicad(zone)).result()
        data['nets']['n2']['net_name'] = 'GND'
        self.assertEqual(found()['result'], 'right', found())
        for changes in ({'layer': 'B.Cu'}, {'right': 4.3}, {'clearance': 0.15}):
            self.assertEqual(found(**changes)['result'], 'wrong', changes)

    def test_parts(self):
        data = {'footprints': {'f': {'name': 'R0402'}}, 'components': {'c': {
            'designator': 'R1', 'value': '10k', 'footprint': 'f', 'fitted': True,
            'placement': {'position': {'x': 3.0, 'y': 4.0}, 'rotation': 90, 'side': 'top'}}}}

        def found(name='R0402', ref='R1', value='10k', turn=90, layer='F.Cu', attributes='smd'):
            part = (f'(footprint "{name}" (layer "{layer}") (at 3 -4 {turn})'
                    f' (property "Reference" "{ref}") (property "Value" "{value}")'
                    f' (attr {attributes}))')
            return check.compare_parts('b', data, kicad(part), losses()).result()['result']
        self.assertEqual(found(), 'right')
        for changes in ({'name': 'R0603'}, {'ref': 'R2'}, {'value': '1k'}, {'turn': 270},
                        {'layer': 'B.Cu'}, {'attributes': 'smd dnp'}):
            self.assertEqual(found(**changes), 'wrong', changes)

    def test_a_net_that_differs_only_in_case(self):
        cell = check.Cell(1)
        item = {'net': 'GND', 'path': '/boards/b/vias/v'}
        check.compare_net_name(cell, item, {'net': 'GND'}, 'via', losses())
        self.assertEqual(cell.wrong, [])
        check.compare_net_name(cell, item, {'net': 'gnd'}, 'via', losses())
        self.assertEqual(cell.wrong, ['via: net gnd, expected GND'])

    def test_the_letters_of_a_text(self):
        def found(font='(size 1 1) (thickness 0.2)'):
            text = (f'(gr_text "A" (at 0 0 0) (layer "F.SilkS")'
                    f' (effects (font {font})))')
            data = {'layers': {'s': {'kind': 'silkscreen', 'side': 'top'}}, 'texts': {'t': {
                'text': 'A', 'layer': 's', 'anchor': 'center', 'size': 1.0, 'pen_width': 0.2,
                'position': {'x': 0.0, 'y': 0.0}}}}
            return check.compare_texts(check.neutral_texts('b', data),
                                       check.file_texts(kicad(text)), losses()).result()
        self.assertEqual(found()['result'], 'right', found())
        for font in ('(size 1 2) (thickness 0.2)', '(size 1 1) (thickness 0.3)',
                     '(size 1 1) (thickness 0.2) (bold yes)',
                     '(size 1 1) (thickness 0.2) (italic yes)',
                     '(face "Arial") (size 1 1) (thickness 0.2)'):
            self.assertEqual(found(font)['result'], 'wrong', font)

    def test_a_mechanical_drawing_is_on_the_user_layer_of_its_name(self):
        saved = kicad('(layers (39 "User.1" user "Mechanical 2"))')
        data = {'layers': {'m': {'kind': 'mechanical', 'side': 'none', 'name': 'Mechanical 2'}},
                'graphics': {'g': {'layer': 'm', 'stroke': {'width': 0.1}, 'geometry': {
                    'type': 'path', 'path': [line((0, 0), (1, 0))]}}}}
        strokes, _ = check.neutral_drawings('b', data, check.DRAWING_LAYERS,
                                            check.user_layers(saved, data))
        self.assertEqual([stroke['layer'] for stroke in strokes], ['User.1'])
        self.assertEqual(check.compare_drawings((strokes, []), ([], []), losses()).result()
                         ['result'], 'wrong')

    def test_two_mechanical_layers_of_one_name_have_two_user_layers(self):
        saved = kicad('(layers (39 "User.1" user "Mill") (41 "User.2" user)'
                      ' (43 "User.3" user "Notes"))')
        data = {'layers': {name: {'kind': 'mechanical', 'side': 'none', 'name': title}
                           for name, title in (('a', 'Mill'), ('b', 'Mill'), ('c', 'Notes'),
                                               ('d', 'Lost'))}}
        self.assertEqual(check.user_layers(saved, data),
                         {'a': 'User.1', 'b': 'User.2', 'c': 'User.3'})

    def test_an_extra_opening_far_from_every_text_is_not_a_letter(self):
        outline = check.Outline()
        outline.line((20, 20), (21, 20))
        outline.line((21, 20), (21, 21))
        outline.line((21, 21), (20, 20))

        def found(at):
            plotted = {'F.Mask': [check.opening_of(outline)]}
            near_text = {'F.Mask': [(at, 5.0)]}
            return check.compare_openings([], [], plotted, check.Cell(), [], near_text,
                                          losses()).result()['result']
        self.assertEqual(found((20, 20)), 'right')
        self.assertEqual(found((0, 0)), 'wrong')


class RenamingTests(unittest.TestCase):
    def board(self):
        return {'nets': {'a': {'net_name': ''}, 'b/c': {'net_name': 'GND'},
                         'd': {'net_name': 'GND'}}}

    def note(self, said, *nets):
        return [{'message': check.RENAMED + said,
                 'paths': [f'/boards/b/nets/{net}/net_name' for net in nets]}]

    def names(self, board):
        return [net['net_name'] for net in board['nets'].values()]

    def test_the_stated_names_and_no_others_are_taken(self):
        board = self.board()
        said = 'a net with no name is now "Net-1"; "GND" is now "GND_2"'
        changes, problems = check.rename_nets('b', board, self.note(said, 'a', 'd'))
        self.assertEqual(problems, [])
        self.assertEqual(changes, [('', 'Net-1'), ('GND', 'GND_2')])
        self.assertEqual(self.names(board), ['Net-1', 'GND', 'GND_2'])

    def test_a_name_with_quotes_and_a_slash_in_the_id_are_read(self):
        board = {'nets': {'a/b': {'net_name': 'x"; y'}, 'c': {'net_name': 'x"; y'}}}
        said = '"x\\"; y" is now "x\\"; y_2"'
        _, problems = check.rename_nets('b', board, self.note(said, 'a~1b'))
        self.assertEqual(problems, [])
        self.assertEqual(self.names(board), ['x"; y_2', 'x"; y'])

    def test_a_wrong_note_changes_nothing(self):
        for said, nets in (
                ('"GND" is now "G"', ['a']),
                ('a net with no name is now "GND"', ['a']),
                ('"GND" is now "GND_2"; "GND" is now "GND_3"', ['b~1c', 'd']),
                ('a net with no name is now "N"; "GND" is now "N"', ['a', 'd']),
                ('a net with no name is now "N"', ['a', 'd']),
                ('a net with no name is now "N" and more', ['a'])):
            board = self.board()
            changes, problems = check.rename_nets('b', board, self.note(said, *nets))
            self.assertTrue(problems, said)
            self.assertEqual(changes, [], said)
            self.assertEqual(self.names(board), ['', 'GND', 'GND'], said)

    def test_another_note_changes_nothing(self):
        board = self.board()
        notes = [{'message': 'Something else', 'paths': ['/boards/b/nets/a/net_name']}]
        self.assertEqual(check.rename_nets('b', board, notes), ([], []))
        self.assertEqual(self.names(board), ['', 'GND', 'GND'])


class KeptTests(unittest.TestCase):
    """The title block, variants, tables, pictures, and barcodes that the document keeps."""

    @staticmethod
    def document(name, value, **more):
        return {'extensions': {f'board_neutral.{name}': {'value': value}}, **more}

    def test_a_table_stands_for_its_lines_and_texts(self):
        data = {**board(), 'texts': {'t': {'text': 'A'}, 'u': {'text': 'other'}},
                'graphics': {'a': {}, 'b': {}, 'c': {}}}
        pen = {'width': 0.2, 'style': 'solid', 'color': None}
        record = {'layer': 'silk', 'locked': False, 'lines': [{'graphic': 'a'}, {'graphic': 'b'}],
                  'texts': [{'id': 't'}], 'columns': 1, 'column_widths': [10], 'row_heights': [6],
                  'outer_border': True, 'header_line': False, 'row_lines': False,
                  'column_lines': False, 'border': pen, 'separators': pen,
                  'cells': [{'text': 'A', 'from': [5, -5], 'span': [1, 1]}]}
        text = ('(table (column_count 1) (layer "F.SilkS") (border (external yes) (header no) '
                '(stroke (width 0.2) (type solid))) (separators (rows no) (cols no) (stroke '
                '(width 0.2) (type solid))) (column_widths 10) (row_heights 6) (cells '
                '(table_cell "A" (start 5 5) (end 15 11) (span 1 1))))')

        def found(written):
            rest, cell = check.compare_tables(
                self.document('tables', {'tables': [record]}), data, parsed(written), {})
            return sorted(rest['graphics']), sorted(rest['texts']), cell.wrong
        self.assertEqual(found(text), (['c'], ['u'], []))
        self.assertEqual(found(''), (['a', 'b', 'c'], ['t', 'u'], []))
        for change, words in ((('"A"', '"B"'), 'cells'), (('(row_heights 6)', '(row_heights 7)'),
                                                         'row_heights'),
                              (('(external yes)', '(external no)'), 'border'),
                              (('(cells ', '(locked yes) (cells '), 'locked')):
            with self.subTest(change=change):
                wrong = found(text.replace(*change))[2]
                self.assertEqual(len(wrong), 1, wrong)
                self.assertIn(words, wrong[0])
        self.assertEqual(found(text + text)[2], ['table at (5, -5) is extra'])

    def test_pictures_and_barcodes(self):
        picture = {'resource': 'p', 'layer': 'silk', 'part': None, 'position': [3, -4],
                   'scale': 0.5, 'locked': True}
        resources = {'p': {'data': {'base64': 'AAAABBBB'}}}
        document = self.document('pictures', {'pictures': [picture]}, resources=resources)
        text = '(image (at 3 4) (layer "F.SilkS") (scale 0.5) (locked yes) (data "AAAA" "BBBB"))'

        def result(document, written, said=None):
            cell = check.Cell()
            check.compare_placed_things(cell, document, board(), parsed(written), {},
                                        said or losses())
            return cell.result()['text']
        self.assertEqual(result(document, text), 'right')
        self.assertIn('another data', result(document, text.replace('BBBB', 'BBBC')))
        self.assertIn('another scale', result(document, text.replace('(scale 0.5)', '')))
        self.assertIn('is missing', result(document, ''))
        path = '/extensions/board_neutral.pictures/value/pictures/0'
        self.assertIn('noted', result(document, '', losses(path)))
        self.assertIn('extra', result(document, text + text))
        code = {'symbology': 'microqr', 'layer': 'silk', 'part': None, 'position': [3, -4],
                'size': [6, 6], 'text': 'T', 'show_text': False, 'error_correction': 'M',
                'knockout': True, 'margins': [1, 0.5], 'locked': False}
        document = self.document('barcodes', {'barcodes': [code]})
        text = ('(barcode (at 3 4 90) (layer "F.SilkS") (size 6 6) (text "T") (type microqr) '
                '(ecc_level M) (hide yes) (knockout yes) (margins 1 0.5))')
        self.assertEqual(result(document, text), 'right')
        self.assertIn('settings', result(document, text.replace('(hide yes)', '(hide no)')))

    def test_the_title_block_and_the_variants(self):
        words = {'date': 'today', 'revision': 'B', 'company': '', 'comments': {'2': 'two'}}
        document = self.document('title_block', words)

        def titled(text):
            cell = check.Cell()
            check.compare_title_block(cell, document, parsed(text), losses())
            return cell.result()['result']
        text = '(title_block (title "T") (date "today") (rev "B") (comment 2 "two"))'
        self.assertEqual(titled(text), 'right')
        self.assertEqual(titled(text.replace('"two"', '"2"')), 'wrong')
        self.assertEqual(titled(''), 'wrong')

        part = {'part': 'c', 'exclude_from_bom': True, 'exclude_from_position_files': None,
                'fields': {'MPN': 'X'}}
        record = {'variant': 'v', 'description': 'cheap', 'parts': [part]}
        document = self.document('variants', {'variants': [record]})
        data = {'variants': {'v': {'name': 'LITE'}}, 'components': {'c': {'designator': 'R1'}}}
        text = ('(variants (variant (name "LITE") (description "cheap"))) (footprint "" '
                '(property "Reference" "R1") (variant (name "LITE") (exclude_from_bom yes) '
                '(field (name "MPN") (value "X"))))')

        def varied(text):
            cell = check.Cell()
            check.compare_variants(cell, document, data, parsed(text), losses())
            return cell.result()['result']
        self.assertEqual(varied(text), 'right')
        for change in (('cheap', 'dear'), ('"X"', '"Y"'), ('exclude_from_bom yes', 'dnp yes')):
            with self.subTest(change=change):
                self.assertEqual(varied(text.replace(*change)), 'wrong')


class SettingTests(unittest.TestCase):
    """What the `settings` column compares: each is right, noted, or wrong."""

    def judge(self, compare, wrong, path):
        """`compare` with its losses: right as it is, wrong with a change, noted with a note."""
        self.assertEqual(compare(None, losses())['result'], 'right', compare(None, losses()))
        self.assertGreater(compare(None, losses())['compared'], 0)
        self.assertEqual(compare(wrong, losses())['result'], 'wrong')
        self.assertEqual(compare(wrong, losses(path))['result'], 'noted')

    def test_locks(self):
        def tracks(change, said):
            data = {**board(), 'routes': {'r': {
                'layer': 'top', 'net': {'state': 'net', 'id': 'n1'}, 'locked': True,
                'width': {'type': 'fixed', 'width': 0.2}, 'path': [line((1, 1), (5, 1))]}}}
            text = ('(segment (start 5 -1) (end 1 -1) (width 0.2) (locked yes) (layer "F.Cu")'
                    ' (net "sig"))')
            read = check.file_tracks(parsed(change(text) if change else text))
            cell = check.Cell()
            found = check.compare_tracks(check.neutral_tracks('b', data), read, said,
                                         settings=cell)
            # The tracks themselves are the same.
            self.assertEqual(found.result()['text'], 'right')
            return cell.result()

        def unlocked(text):
            return text.replace('(locked yes)', '')
        self.judge(tracks, unlocked, '/boards/b/routes/r/locked')
        # A note on the whole track says that it is missing, not that its lock is.
        self.assertEqual(tracks(unlocked, losses('/boards/b/routes/r'))['result'], 'wrong')

        def pads(change, said):
            data = board()
            data['footprints']['f']['pads']['p']['locked'] = True
            text = PART.replace('(layers "*.Cu"', '(locked yes) (layers "*.Cu"')
            read = check.file_pads(parsed(change(text) if change else text))
            return check.compare_pads(check.neutral_pads('b', data), read, said).result()
        # KiCad drops the lock of a pad when it saves, and the writer says so.
        self.judge(pads, unlocked, '/boards/b/components/c/pads/p/locked')

        def parts(change, said):
            data = {'footprints': {'f': {}}, 'components': {'c': {
                'designator': 'R1', 'footprint': 'f', 'locked': True,
                'placement': {'position': {'x': 3.0, 'y': 4.0}, 'side': 'top'}}}}
            text = ('(footprint "" (locked yes) (layer "F.Cu") (at 3 -4)'
                    ' (property "Reference" "R1"))')
            return check.compare_parts('b', data, parsed(change(text) if change else text),
                                       said).result()
        self.judge(parts, unlocked, '/boards/b/components/c/locked')
        # What the document does not lock must not be locked.
        cell = check.Cell()
        check.compare_lock(cell, {'path': '/boards/b/vias/v'}, {'locked': True}, 'via v', losses())
        self.assertEqual(cell.wrong, ['via v: locked'])

    def test_line_styles(self):
        def drawings(change, said):
            data = {**board(), 'graphics': {'g': {
                'layer': 'silk', 'stroke': {'width': 0.2, 'style': 'dash_dot'},
                'geometry': {'type': 'path', 'path': [line((1, 1), (5, 1))]}}}}
            text = ('(gr_line (start 1 -1) (end 5 -1) (stroke (width 0.2) (type dash_dot))'
                    ' (layer "F.SilkS"))')
            read = check.file_drawings(parsed(change(text) if change else text))
            return check.compare_drawings(check.neutral_drawings('b', data), read,
                                          said).result()
        self.judge(drawings, lambda text: text.replace('dash_dot', 'dot'),
                   '/boards/b/graphics/g/stroke/style')
        self.assertIn('a dotted line, expected a dash_dot one', drawings(
            lambda text: text.replace('dash_dot', 'dot'), losses())['text'])

    def test_how_zones_join_a_pad(self):
        def pads(change, said):
            data = board()
            stack = data['footprints']['f']['pads']['p']['padstack']
            way = {'mode': 'relief', 'spoke_width': 0.4, 'spoke_angle': 45.0, 'gap': 0.3}
            stack.update(clearance=0.25, thermal={'top': way, 'bottom': way})
            words = ('(clearance 0.25) (zone_connect 1) (thermal_bridge_width 0.4)'
                     ' (thermal_bridge_angle 45) (thermal_gap 0.3)')
            text = PART.replace('(net "GND")', f'(net "GND") {words}')
            return check.compare_pads(check.neutral_pads('b', data),
                                      check.file_pads(parsed(change(text) if change else text)),
                                      said).result()
        stack = '/boards/b/components/c/pads/p/padstack'
        for old, new, field in [
                ('(zone_connect 1)', '(zone_connect 2)', 'thermal'),
                ('(zone_connect 1)', '', 'thermal'),
                ('(thermal_bridge_width 0.4)', '(thermal_bridge_width 0.5)', 'thermal'),
                # KiCad leaves out 90 degrees for a pad that is not round.
                ('(thermal_bridge_angle 45)', '', 'thermal'),
                ('(thermal_gap 0.3)', '(thermal_gap 0.2)', 'thermal'),
                ('(clearance 0.25)', '(clearance 0)', 'clearance')]:
            with self.subTest(old=old, new=new):
                self.judge(pads, lambda text, old=old, new=new: text.replace(old, new),
                           f'{stack}/{field}')

    def test_the_fill_of_a_zone(self):
        zone = {'fill_style': 'hatched', 'hatch': {'pitch': 1.1, 'width': 0.5, 'angle': 45.0},
                'island_removal': {'enabled': True, 'min_area': 2.0}, 'locked': True,
                'attributes': {'kicad.smoothing': 'fillet', 'kicad.radius': '1'}}
        text = ('(zone (locked yes) (fill yes (mode hatch) (smoothing fillet) (radius 1)'
                ' (island_removal_mode 2) (island_area_min 2) (hatch_thickness 0.5)'
                ' (hatch_gap 0.6) (hatch_orientation 45)))')
        path = '/boards/b/zones/z'

        def fill(change, said):
            [written] = check.children(parsed(change(text) if change else text), 'zone')
            cell = check.Cell()
            check.compare_zone_fill(cell, path, 'zone z', zone, written, said)
            return cell.result()
        for old, new, field in [
                ('(locked yes)', '', 'locked'), ('(mode hatch)', '', 'fill_style'),
                ('(hatch_gap 0.6)', '(hatch_gap 0.5)', 'hatch'),
                ('(hatch_orientation 45)', '', 'hatch'),
                ('(island_removal_mode 2)', '(island_removal_mode 1)', 'island_removal'),
                ('(island_area_min 2)', '(island_area_min 3)', 'island_removal'),
                ('(smoothing fillet)', '(smoothing chamfer)', 'attributes'),
                ('(radius 1)', '(radius 2)', 'attributes')]:
            with self.subTest(old=old):
                self.judge(fill, lambda text, old=old, new=new: text.replace(old, new),
                           f'{path}/{field}')

    def project(self, **changes):
        fast = {'name': 'Fast', 'clearance': 0.3, 'track_width': 0.4, 'priority': 1, **changes}
        return {'net_settings': {'classes': [{'name': 'Default', 'clearance': 0.2}, fast],
                                 'netclass_assignments': {'sig': ['Fast']}},
                'board': {'design_settings': {
                    'rules': {'min_clearance': 0.1, 'min_hole_to_hole': 0.25},
                    'rule_severities': {'clearance': 'error'},
                    'zones_allow_external_fillets': True}}}

    def test_net_classes(self):
        def classes(change, said):
            data = board()
            data['netclasses'] = {'c1': {'name': 'Fast', 'clearance': 0.3, 'track_width': 0.4,
                                         'attributes': {'kicad_priority': '1'}}}
            data['nets']['n1']['classes'] = ['c1']
            project = self.project()
            if change:
                change(project['net_settings'])
            cell = check.Cell()
            check.compare_classes(cell, 'b', data, project, said)
            return cell.result()
        one = '/boards/b/netclasses/c1'
        self.judge(classes, lambda s: s['classes'][1].update(clearance=0.2), f'{one}/clearance')
        self.judge(classes, lambda s: s['classes'][1].update(priority=2), f'{one}/priority')
        self.judge(classes, lambda s: (s['classes'].pop(), s['netclass_assignments'].clear()),
                   one)
        self.judge(classes, lambda s: s['netclass_assignments'].clear(),
                   '/boards/b/nets/n1/classes')
        extra = classes(lambda s: s['classes'].append({'name': 'Slow'}), losses())
        self.assertEqual(extra['wrong'], ['net class Slow is extra'])

    CUSTOM = """(version 1)
(rule "one net"
 (condition "A.NetName == 'sig'")
 (constraint track_width (min 0.2mm) (opt 0.3mm)))
"""

    def rules(self, change=None, said=None, custom=CUSTOM):
        data = board()
        whole = [{'type': 'all'}]
        data['rules'] = {
            'w': {'scope': whole, 'constraint': {'type': 'clearance', 'min': 0.1}},
            'h': {'scope': whole, 'constraint': {
                'type': 'opaque', 'language': 'board-minimum',
                'expression': 'hole_to_hole 0.25'}},
            'n': {'scope': [{'type': 'net', 'id': 'n1'}], 'constraint': {
                'type': 'track_width', 'min': 0.2, 'preferred': 0.3}}}
        project = self.project()
        if change:
            change(project['board']['design_settings']['rules'])
        cell = check.Cell()
        check.compare_rules(cell, 'b', data, project, check.custom_rules(custom),
                            said or losses())
        return cell.result()

    def test_design_rules(self):
        self.assertEqual(self.rules()['text'], 'right')
        self.assertEqual(self.rules()['compared'], 3)
        path = '/boards/b/rules'
        self.judge(self.rules, lambda r: r.update(min_clearance=0.05), f'{path}/w/constraint/min')
        self.judge(self.rules, lambda r: r.pop('min_hole_to_hole'),
                   f'{path}/h/constraint/expression')
        # The note that says the rule goes into the file does not excuse that it is not there.
        self.assertEqual(self.rules(custom='(version 1)', said=losses(f'{path}/n'))['result'],
                         'wrong')
        left_out = check.Losses([{'code': 'target.feature_dropped', 'paths': [f'{path}/n']}])
        self.assertEqual(self.rules(custom='(version 1)', said=left_out)['result'], 'noted')
        other = self.CUSTOM.replace('0.2mm', '0.25mm')
        self.assertEqual(self.rules(custom=other)['result'], 'wrong')

    def test_the_settings_of_a_kicad_project(self):
        key = 'kicad.design_rules'
        own = {'minimums': {'min_clearance': 0.1}, 'severities': {'clearance': 'error'},
               'zones_allow_external_fillets': True}

        def settings(change, said):
            project = self.project()
            if change:
                change(project['board']['design_settings'])
            cell = check.Cell()
            check.compare_project_rules(cell, {'extensions': {key: {'value': own}}}, project, said)
            return cell.result()
        self.judge(settings, lambda s: s['rules'].clear(),
                   f'/extensions/{key}/minimums/min_clearance')
        self.judge(settings, lambda s: s['rule_severities'].update(clearance='ignore'),
                   f'/extensions/{key}/severities/clearance')
        self.judge(settings, lambda s: s.pop('zones_allow_external_fillets'),
                   f'/extensions/{key}/zones_allow_external_fillets')

    def test_a_plated_pad_on_the_outer_layers_has_copper_on_all(self):
        found = {pad['number']: set(pad['copper']) for pad in check.file_pads(read('k10-pad-layers'))
                 if pad['kind'] == 'thru_hole'}
        every = {'F.Cu', 'In1.Cu', 'In2.Cu', 'B.Cu'}
        self.assertEqual(found['1'], every)
        self.assertEqual(found['3'], every)


class CommandTests(unittest.TestCase):
    NETLIST = '''P  UNITS CUST 0
317SIG              VIA        MD0157PA00X+003937Y+007874X0315Y0000R000 S3
317GND              R1    -2    D0394PA00X+011811Y+008268X1181Y0787R000 S3
999
'''
    DRILLS = '''M48
; #@! TF.FileFunction,Plated,1,2,PTH
METRIC
T1C0.400
T2C1.000
%
T1
X10.0Y20.0
T2
X30.0Y20.0G85X30.0Y22.0
M30
'''

    def run_script(self, names, netlist=NETLIST, options=()):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            program = folder / 'kicad-cli'
            program.write_text(FAKE.format(python=sys.executable, netlist=netlist,
                                           job=json.dumps(JOB), drills=self.DRILLS,
                                           mask=gerber('%ADD10O,2.200000X4.200000*%',
                                                       'D10*', 'X30000000Y21000000D03*')))
            program.chmod(program.stat().st_mode | stat.S_IXUSR)
            python = folder / 'python'
            python.write_text(PYTHON.format(python=sys.executable,
                                            count='{"total": 0, "nets": {}}'))
            python.chmod(python.stat().st_mode | stat.S_IXUSR)
            boards = folder / 'boards'
            boards.mkdir()
            for name in names:
                (boards / f'{name}.kicad_pcb').write_text(
                    f'(kicad_pcb {LAYERS} {STACK} {VIA} {PART})')
                (boards / f'{name}.neutral.json').write_text(
                    json.dumps({'boards': {'b': board()}}))
                (boards / f'{name}.notes.json').write_text(
                    json.dumps({'document': [], 'kicad': [], 'circuit_json': []}))
            # The real list names boards that are not here.
            known = folder / 'known.json'
            known.write_text('[]')
            out = folder / 'out'
            argv = [str(SCRIPT), str(boards), str(out), '--kicad-cli', str(program),
                    '--kicad-python', str(python), '--known', str(known), *options]
            with mock.patch.object(sys, 'argv', argv), \
                    contextlib.redirect_stdout(io.StringIO()), \
                    contextlib.redirect_stderr(io.StringIO()):
                code = check.main()
            if not names:
                return code, None, None
            return (code, json.loads((out / 'kicad-acceptance.json').read_text()),
                    (out / 'kicad-acceptance.md').read_text())

    def test_a_right_board(self):
        code, report, table = self.run_script(['good'])
        self.assertEqual(code, 0)
        self.assertEqual(report['kicad'], '10.0.9')
        self.assertEqual(report['boards'][0]['violations'], {'via_dangling': 1})
        self.assertIn('| good |' + ' right |' * 18 + ' 0 reading, 0 writing |',
                      table)

    def test_a_board_kicad_refuses_fails_and_does_not_hide_the_others(self):
        code, report, table = self.run_script(['good', 'refused'])
        self.assertEqual(code, 1)
        self.assertEqual(report['boards'][0]['cells']['nets']['text'], 'right')
        self.assertIn(r'wrong: Failed to load board: a \| reason (exit code 3)', table)
        self.assertIn('wrong: not measured, KiCad could not load the file', table)

    def test_a_board_that_is_only_opened_must_load(self):
        with tempfile.TemporaryDirectory() as folder:
            opens = Path(folder)
            (opens / 'good.kicad_pcb').write_text('(kicad_pcb)')
            code = self.run_script(['good'], options=['--opens', folder])[0]
            self.assertEqual(code, 0)
            (opens / 'refused.kicad_pcb').write_text('(kicad_pcb)')
            code = self.run_script(['good'], options=['--opens', folder])[0]
            self.assertEqual(code, 1)

    def test_a_wrong_net_fails_unless_the_board_is_only_measured(self):
        netlist = self.NETLIST.replace('317GND', '317SIG')
        code, report, table = self.run_script(['good'], netlist)
        self.assertEqual(code, 1)
        self.assertIn('net SIG, expected GND', table)
        self.assertEqual(self.run_script(['good'], netlist, ['--measure'])[0], 0)
        # A listed difference is expected, and one that no longer happens fails too.
        known = [{'board': 'good', 'column': 'nets', 'difference': text, 'reason': 'a test'}
                 for text in report['boards'][0]['cells']['nets']['wrong']]
        rows = report['boards']
        self.assertEqual(check.exit_code(rows, known), 0)
        stale = [*known, {**known[0], 'board': 'another'}]
        self.assertEqual(check.exit_code(rows, stale), 1)
        self.assertIn('no longer happens', check.failures(rows, stale)[0])
        self.assertEqual(check.exit_code(rows, []), 1)

    def test_an_export_that_fails_is_never_expected(self):
        cell = {'result': 'wrong', 'wrong': [f'{check.NO_EXPORT}: no plots']}
        rows = [{'board': 'a', 'cells': {'loads': {'result': 'right'}, 'mask': cell}}]
        self.assertEqual(check.exit_code(rows, []), 1)
        self.assertEqual(check.exit_code(rows), 0)

    def test_output_we_cannot_read_breaks_the_check(self):
        code, report, table = self.run_script(['good'], 'something else\n')
        self.assertEqual(code, 2)
        self.assertIn('unknown record', report['boards'][0]['error'])
        self.assertIn('the check broke', table)

    def test_no_boards_is_a_broken_check(self):
        self.assertEqual(self.run_script([])[0], 2)


class NetlistNameTests(unittest.TestCase):
    def test_a_cut_name_is_read_whole_from_the_board(self):
        name = '/' + 'A' * 40 + '{slash}' + 'B' * 30
        cut = check.net_key(name)[-check.NETLIST_NAME:]
        board = parsed(f'(via (at 1 1) (net "{name}"))')
        self.assertEqual(check.whole_names([{'net': cut}], board)[0]['net'], check.net_key(name))
        # Two nets that end alike cannot be told apart, and another name stays as it is.
        twin = parsed(f'(via (at 1 1) (net "{name}"))', f'(via (at 2 2) (net "/C{name}"))')
        self.assertEqual(check.whole_names([{'net': cut}], twin)[0]['net'], cut)
        self.assertEqual(check.whole_names([{'net': 'GND'}, {'net': None}], board),
                         [{'net': 'GND'}, {'net': None}])


class TextWidthTests(unittest.TestCase):
    def test_letters_are_as_wide_as_the_document_states(self):
        def result(width, written):
            data = board()
            data['texts'] = {'t': {'text': 'A', 'layer': 'silk', 'anchor': 'bottom_left',
                                   'position': {'x': 1.0, 'y': 2.0}, 'size': 1.0}}
            data['layers']['silk'] = {'kind': 'silkscreen', 'side': 'top'}
            if width is not None:
                data['texts']['t']['width'] = width
            saved = check.file_texts(kicad(
                f'(gr_text "A" (at 1 -2 0) (layer "F.SilkS") (effects (font (size 1 {written}) '
                '(thickness 0.15)) (justify left bottom)))'))
            return check.compare_texts(check.neutral_texts('b', data), saved, losses()).result()

        self.assertEqual(result(0.6, 0.6)['wrong'], [])
        self.assertEqual(result(None, 1)['wrong'], [])
        self.assertIn('0.6 mm wide', result(None, 0.6)['wrong'][0])
        self.assertIn('1 mm wide', result(0.6, 1)['wrong'][0])


class ViaOpeningTests(unittest.TestCase):
    def test_a_circle_over_a_tented_side_is_no_drawing(self):
        def circle(x, layer, fill='yes'):
            return (f'(gr_circle (center {x} 30) (end {x + 0.45} 30) '
                    f'(stroke (width 0) (type solid)) (fill {fill}) (layer "{layer}"))')

        via = ('(via (at 10 30) (size 0.6) (drill 0.3) (layers "F.Cu" "B.Cu") '
               '(tenting (front yes) (back no)))')
        # Over the tented top: the via's opening. Over the open bottom, and elsewhere: drawings.
        board = parsed(via, circle(10, 'F.Mask'), circle(10, 'B.Mask'), circle(20, 'F.Mask'))
        self.assertEqual(len(check.via_openings(board)), 1)
        _, fills = check.file_drawings(board)
        self.assertEqual([fill['layer'] for fill in fills], ['B.Mask', 'F.Mask'])
        # A circle that the document draws over a via is a drawing, whatever the via says.
        said = [{'layer': 'F.Mask', 'outline': check.file_drawings(
            parsed(circle(10, 'F.Mask')))[1][0]['outline']}]
        _, fills = check.file_drawings(board, said=said)
        self.assertEqual([fill['layer'] for fill in fills], ['F.Mask', 'B.Mask', 'F.Mask'])


class SourceTests(unittest.TestCase):
    """The texts and the 3D models against the source board. The numbers of the texts are those
    of the first stroke and the first TrueType frame of our CC0 text-frames board, with the ink
    that KiCad 10.0.9 draws where the command puts them."""

    def text(self, at, font, height, **more):
        return {'content': 'SAMPLE TEXT', 'at': {'x': at[0], 'y': at[1]}, 'height': height,
                'rotation_deg': 0.0, 'mirrored': False, 'knockout': False, 'line_pitch': None,
                'wrap_width': 6.0, 'anchor': {'horizontal': 'Left', 'vertical': 'Bottom'},
                'font': font, 'frame': {'lines': ['SAMPLE', 'TEXT'], 'extension': 0.0}, **more}

    def found(self, original, spot, box, words='SAMPLE\\nTEXT', pen='(thickness 0.15)',
              noted=()):
        size = 1.0 if 'Stroke' in original['font'] else 0.859571
        text = (f'(gr_text "{words}" (at {spot[0]} {-spot[1]} 0) (layer "F.SilkS") (effects '
                f'(font (size {size} {size}) {pen if "Stroke" in original["font"] else ""}) '
                f'(justify left bottom)))')
        saved = check.file_texts(kicad(text))
        wanted = [{**saved[0], 'path': '/boards/b/texts/text-0', 'label': 'text 0',
                   'text': saved[0]['text'], 'expression': False, 'part': ''}]
        ink = [{'text': saved[0]['text'], 'at': list(spot), **box}]
        return check.compare_texts(wanted, saved, losses(), {'board': {'texts': [original]}},
                                   ink, losses(*noted)).result()

    def test_the_lines_of_a_frame_and_where_its_letters_start(self):
        original = self.text((2.85, 19.85), {'Stroke': {'width': 0.15, 'font': 'Default'}}, 1.0)
        spot = 2.80608, 19.869822
        box = {'left': 0.118922, 'right': 5.64988, 'top': 2.815126, 'bottom': 0.05518}
        self.assertEqual(self.found(original, spot, box)['result'], 'right',
                         self.found(original, spot, box))
        # A frame that was not broken, and letters that start elsewhere.
        self.assertEqual(self.found(original, spot, box, 'SAMPLE TEXT')['result'], 'wrong')
        for moved in ((2.85, 19.869822), (2.80608, 19.85)):
            cell = self.found(original, moved, box)
            self.assertEqual(cell['result'], 'wrong', cell)
            noted = self.found(original, moved, box,
                               noted=['/boards/b/texts/text-0/position'])
            self.assertEqual(noted['result'], 'noted', noted)
        # Frame lines that lose a letter are no lines of the source.
        short = {**original, 'frame': {'lines': ['SAMPLE', 'TEX'], 'extension': 0.0}}
        self.assertEqual(self.found(short, spot, box, 'SAMPLE\\nTEX')['result'], 'wrong')

    def test_an_outline_font_is_placed_by_its_ink(self):
        original = self.text((2.999999, 7.98798), {'TrueType': {
            'name': 'DejaVu Sans Mono', 'bold': False, 'italic': False}}, 1.4)
        spot = 2.972399, 7.841843
        box = {'left': 0.027607, 'right': 4.266535, 'top': 2.090937, 'bottom': 0.146127}
        cell = self.found(original, spot, box)
        self.assertEqual(cell['result'], 'right', cell)
        low = self.found(original, (2.972399, 7.825), box)
        self.assertEqual(low['result'], 'wrong', low)

    def test_a_font_that_kicad_lacks_places_nothing(self):
        source = {'content': 'AB', 'frame': None}
        text = {'label': 'text 0', 'path': '/boards/b/texts/text-0', 'expression': False}
        cell = check.Cell(1)
        check.compare_source_text(cell, text, {'text': 'AB', 'face': 'Made Up'}, source, [],
                                  losses(), {'Made Up'})
        result = cell.result()
        self.assertEqual(result['result'], 'right', result)
        self.assertIn("1 not measured: KiCad has no font 'Made Up'", result['text'])
        # The spaces at the end of lines and the empty lines at the end show nothing.
        self.assertEqual(check.shown_lines('A \r\nB \n\n'), check.shown_lines('A\nB'))
        self.assertNotEqual(check.shown_lines(' A'), check.shown_lines('A'))

    def test_models(self):
        embedded = {'source': {'Embedded': {'id': 'a'}}}
        linked = {'source': {'External': {'file': 'x.step', 'checksum': None}}}
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            (folder / '3dmodels').mkdir()
            (folder / '3dmodels/a.step').write_bytes(b'ISO-10303-21;\n')
            (folder / '3dmodels/b.step').write_bytes(b'solid\n')

            def found(models, lines, stage=None, path=None, hidden=False):
                cell = check.Cell()
                path = path or ('/c/models/0' if stage == 'kicad' else '/of/source/models/0')
                notes = {stage: [{'code': 'target.feature_dropped', 'paths': [path]}]} \
                    if stage else {}
                check.compare_models(cell, '/c', '/of/source', 'part R1',
                                     {'models': models, 'models_hidden': hidden},
                                     [f'${{KIPRJMOD}}/3dmodels/{n}' for n in lines], folder, notes)
                return cell.result()['result']
            self.assertEqual(found([embedded], ['a.step']), 'right')
            self.assertEqual(found([embedded], []), 'wrong')
            self.assertEqual(found([embedded], ['b.step']), 'wrong')
            self.assertEqual(found([embedded], ['c.step']), 'wrong')
            self.assertEqual(found([linked], []), 'wrong')
            self.assertEqual(found([linked], [], 'kicad_document'), 'noted')
            self.assertEqual(found([embedded], [], 'kicad'), 'noted')
            self.assertEqual(found([embedded], [], 'kicad_document', '/of/source', hidden=True),
                             'noted')
            drawn = {'source': {'Extruded': {}}}
            self.assertEqual(found([drawn], [], 'kicad_document', '/of/source'), 'noted')
            self.assertEqual(found([drawn], [], 'kicad_document', '/c'), 'wrong')

            # A link that the KiCad board keeps, also a hidden one.
            def kept(part, lines):
                cell = check.Cell()
                check.compare_models(cell, '/c', '/of/source', 'part R1', part, lines, folder, {})
                return cell.result()['result']
            self.assertEqual(kept({'models': [linked]}, ['x.step']), 'right')
            self.assertEqual(kept({'models': [linked]}, ['${KIPRJMOD}/x.step']), 'right')
            self.assertEqual(kept({'models': [linked]}, ['y.step']), 'wrong')
            self.assertEqual(kept({'hidden_models': [linked]}, ['x.step']), 'right')
            self.assertEqual(kept({'hidden_models': [linked]}, []), 'wrong')
            # The second model is the document's first when the first is left out.
            self.assertEqual(found([linked, embedded], ['a.step'], 'kicad_document'), 'noted')


class SharperTests(unittest.TestCase):
    """What a note on a whole object, or no comparison at all, once let pass."""

    CROSSED = [(10, 10, 30, 30), (20, 20, 40, 40)]

    def outline(self, written, holes=CROSSED):
        def square(x0, y0, x1, y1):
            corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            return [line(a, b) for a, b in zip(corners, corners[1:] + corners[:1])]

        data = {**board(), 'boundary': [{'outer': square(0, 0, 100, 80), 'holes': [
            square(*hole) for hole in holes]}]}
        text = ' '.join(
            f'(gr_line (start {a} {-b}) (end {c} {-d}) (layer "Edge.Cuts"))'
            for loop in written for (a, b), (c, d) in zip(loop, loop[1:] + loop[:1]))
        noted = check.Losses([{'code': 'target.intent_flattened',
                               'paths': ['/boards/b/boundary/0/holes']}])
        return check.compare_outline('b', data, check.parse_board(f'(kicad_pcb {text})'),
                                     noted).result()

    def test_joined_cut_outs_excuse_no_other_outer_edge(self):
        outer = [(0, 0), (100, 0), (100, 80), (0, 80)]
        joined = [(10, 10), (30, 10), (30, 20), (40, 20), (40, 40), (20, 40), (20, 30), (10, 30)]
        self.assertEqual(self.outline([outer, joined])['result'], 'noted')
        smaller = [(0, 0), (60, 0), (60, 40), (0, 40)]
        self.assertEqual(self.outline([smaller, joined])['result'], 'wrong')
        # Nor a cut-out that is gone.
        self.assertEqual(self.outline([outer])['result'], 'wrong')

    def test_a_cut_out_across_the_outer_edge_takes_its_piece_exactly(self):
        # The ends lie between whole millimeters.
        notch = [(0, 0), (100, 0), (100, 80), (0, 80), (0, 12.12), (5, 12.12), (5, 10.37),
                 (0, 10.37)]
        hole = [(-1, 10.37, 5, 12.12)]
        self.assertEqual(self.outline([notch], hole)['result'], 'noted')
        # A gap in the edge that is 1 mm too long is a loss.
        wide = notch[:4] + [(0, 13.12), (5, 13.12), (5, 10.37), (0, 10.37)]
        self.assertEqual(self.outline([wide], hole)['result'], 'wrong')

    def test_a_model_stands_and_holds_what_the_document_says(self):
        step = b'ISO-10303-21;\n'
        resources = {'m': {'sha256': check.hashlib.sha256(step).hexdigest()}}
        # A quarter turn about Z, which KiCad writes negated, then a move.
        model = {'resource': 'm', 'transform': {
            'matrix': [0, -1, 0, 1, 1, 0, 0, 2, 0, 0, 1, 3]}}
        part = {'models': [{'source': {'Embedded': {'id': 'a'}}}]}
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            (folder / '3dmodels').mkdir()

            def judged(rotate, content=step):
                (folder / '3dmodels/a.step').write_bytes(content)
                name = '${KIPRJMOD}/3dmodels/a.step'
                node = check.parse_board(
                    f'(kicad_pcb (model "{name}" (offset (xyz 1 2 3)) (scale (xyz 1 1 1)) '
                    f'(rotate (xyz 0 0 {rotate}))))')[1]
                cell = check.Cell()
                check.compare_models(cell, '/c', '/of/source', 'part R1', part, [name], folder,
                                     {}, ([node], [model], resources))
                return cell.result()['text']
            self.assertEqual(judged(-90), 'right')
            self.assertIn('stands elsewhere', judged(90))

            # A linked model that keeps its link is held to its place and whether it shows.
            def link(rotate, hide='', visible=None, key='models'):
                node = check.parse_board(
                    f'(kicad_pcb (model "x.step" {hide} (offset (xyz 1 2 3)) '
                    f'(scale (xyz 1 1 1)) (rotate (xyz 0 0 {rotate}))))')[1]
                linked = {key: [{'source': {'External': {'file': 'x.step'}}}]}
                there = model if visible is None else {**model, 'visible': visible}
                cell = check.Cell()
                check.compare_models(cell, '/c', '/of/source', 'part R1', linked, ['x.step'],
                                     folder, {}, ([node], [there], resources))
                return cell.result()['text']
            self.assertEqual(link(-90), 'right')
            self.assertIn('stands elsewhere', link(90))
            self.assertIn('is hidden', link(-90, '(hide yes)'))
            self.assertIn('is shown', link(-90, visible=False))
            self.assertEqual(link(-90, '(hide yes)', visible=False), 'right')
            self.assertIn('is shown', link(-90, key='hidden_models'))
            self.assertIn('holds another model', judged(-90, step + b'other'))

            # A body that the source only draws has a file that we make, held to the same.
            part['models'] = [{'source': {'Extruded': {}}}]
            self.assertEqual(judged(-90), 'right')
            self.assertIn('stands elsewhere', judged(90))

    def test_the_paste_margin_of_the_board_counts_last(self):
        def margins(board, part, pad):
            [read] = check.file_pads(check.parse_board(
                f'(kicad_pcb (layers (0 "F.Cu" signal) (2 "B.Cu" signal)) (setup {board}) '
                f'(footprint "R" (layer "F.Cu") (at 0 0) {part} (pad "1" smd rect (at 0 0) '
                f'(size 1 1) (layers "F.Cu" "F.Paste") {pad})))'))
            return read['paste_margin'], read['paste_ratio']
        board = '(pad_to_paste_clearance -0.05) (pad_to_paste_clearance_ratio -0.1)'
        part = '(solder_paste_margin -0.02) (solder_paste_ratio -0.2)'
        pad = '(solder_paste_margin 0) (solder_paste_margin_ratio 0)'
        self.assertEqual(margins('', '', ''), (0, 0))
        self.assertEqual(margins(board, '', ''), (-0.05, -0.1))
        self.assertEqual(margins(board, part, ''), (-0.02, -0.2))
        self.assertEqual(margins(board, part, pad), (0, 0))

    def zone(self, thermal):
        square = {'outer': [line((0, 0), (4, 0)), line((4, 0), (4, 2)),
                            line((4, 2), (0, 2)), line((0, 2), (0, 0))]}
        return {**board(), 'copper_regions': {}, 'zones': {'z': {
            'net': {'state': 'net', 'id': 'n2'}, 'boundary': [square], 'layers': ['bottom'],
            'thermal': thermal}}}

    def test_how_pads_join_a_zone(self):
        def judged(mode, pads):
            written = check.parse_board(
                f'(kicad_pcb (zone (net "GND") (layer "B.Cu") (connect_pads {pads}) (fill yes) '
                '(polygon (pts (xy 0 0) (xy 4 0) (xy 4 -2) (xy 0 -2)))))')
            data = self.zone({'mode': mode})
            return check.compare_zones('b', data, check.zone_layers(written), [], losses(),
                                       written).result()['text']
        for mode, word in (('solid', 'yes'), ('none', 'no'), ('relief', '')):
            self.assertEqual(judged(mode, word), 'right')
        self.assertIn('pads join by spokes, expected solid', judged('solid', ''))
        self.assertIn('pads join yes, expected relief', judged('relief', 'yes'))

    def test_a_bare_hole_and_a_letter_open_only_so_much(self):
        def judged(size, holes=(), texts=()):
            plotted = {'F.Mask': [check.opening_of(self.square(size))]}
            return check.compare_openings([], list(holes), plotted, check.Cell(), [],
                                          dict(texts), losses()).result()['result']
        hole = [('F.Mask', (0.0, 0.0), (-0.5, -0.5, 0.5, 0.5))]
        self.assertEqual(judged(1.0, hole), 'right')
        self.assertEqual(judged(20.0, hole), 'wrong')
        texts = [('F.Mask', [((0.0, 0.0), 10.0, 2.0)])]
        self.assertEqual(judged(1.0, texts=texts), 'right')
        self.assertEqual(judged(4.0, texts=texts), 'wrong')

    def test_a_hole_of_the_board_opens_only_so_much(self):
        data = {**board(), 'drills': [{'offset': {'x': 0.0, 'y': 0.0}, 'plating': 'unplated',
                                       'profile': {'type': 'round', 'diameter': 1.0}}]}
        holes = check.neutral_openings('b', data)[1]

        def judged(size):
            plotted = {'F.Mask': [check.opening_of(self.square(size))]}
            return check.compare_openings([], holes, plotted, check.Cell(), [], {},
                                          losses()).result()['result']

        self.assertEqual(judged(1.0), 'right')
        self.assertEqual(judged(20.0), 'wrong')

    @staticmethod
    def square(size):
        outline = check.Outline()
        corners = [(-size / 2, -size / 2), (size / 2, -size / 2), (size / 2, size / 2),
                   (-size / 2, size / 2)]
        for a, b in zip(corners, corners[1:] + corners[:1]):
            outline.line(a, b)
        return outline


class RefillAdditionTests(unittest.TestCase):
    """We accept only the exact addition that an own-net refill note explains."""

    @staticmethod
    def rectangle(left, bottom, right, top):
        return [(left, bottom), (right, bottom), (right, top), (left, top)]

    @staticmethod
    def zone(outlines, boundary=None, net='GND', layer='F.Cu', priority=0):
        boundary = boundary or RefillAdditionTests.rectangle(0, 0, 12, 10)

        def polygon(kind, points):
            return f'({kind} (pts {" ".join(f"(xy {x} {-y})" for x, y in points)}))'

        return (f'(zone (net "{net}") (layer "{layer}") (priority {priority}) '
                f'(min_thickness 0.1) (fill yes) {polygon("polygon", boundary)} '
                f'{" ".join(polygon("filled_polygon", points) for points in outlines)})')

    @staticmethod
    def track(net='GND', layer='F.Cu'):
        return (f'(segment (start 10.12 0) (end 10.12 -10) (width 0.1) '
                f'(layer "{layer}") (net "{net}"))')

    def setUp(self):
        self.saved = [self.rectangle(0, 0, 10, 10)]
        self.grown = [self.rectangle(0, 0, 10.24, 10)]
        self.data = {**board(), 'zones': {'z': {
            'net': {'state': 'net', 'id': 'n2'}, 'layers': ['top'],
            'boundary': [square(0, 0, 12, 10)], 'fill': {}, 'clearance': 0.2, 'min_width': 0.127,
            'thermal': {'mode': 'relief', 'gap': 0.2}}}}
        self.note = {'message': check.OWN_NET_REFILL_NOTE, 'severity': 'info',
                     'paths': ['/boards/b/zones/z']}

    def compare(self, again=None, notes=None, items=None, before=None, extra=()):
        items = [self.track()] if items is None else items
        written = kicad(LAYERS, *items, before or self.zone(self.saved), *extra)
        refilled = kicad(LAYERS, *items, self.zone(self.grown) if again is None else again, *extra)
        notes = [self.note] if notes is None else notes
        additions = check.refill_additions('b', self.data, notes, written, refilled)

        def unasked():
            self.fail('an own-net refill must not ask for a finer fill')

        return check.compare_refill(written, refilled, unasked, additions=additions).result()

    def test_only_adds_beside_its_own_track(self):
        result = self.compare()
        self.assertEqual((result['result'], result['wrong']), ('noted', []))
        self.assertIn('102.400 mm2', result['noted'][0])
        self.assertIn('a note names z', result['noted'][0])
        self.assertEqual(check.Losses([self.note]).paths, set())

    def test_an_extra_half_square_millimeter_far_from_own_items_is_wrong(self):
        far = self.grown + [self.rectangle(11.2, 8, 11.7, 9)]
        result = self.compare(again=self.zone(far))
        self.assertEqual(result['result'], 'wrong')
        self.assertIn('beyond its own-net', result['wrong'][0])

    def test_losses_are_wrong_even_with_a_larger_total_or_a_narrow_copper_note(self):
        narrower = {'message': check.REFILL_NOTE, 'paths': ['/boards/b/zones/z']}
        for points in (self.rectangle(0.1, 0, 10, 10),
                       self.rectangle(0.1, 0, 10.24, 10),
                       self.rectangle(0.24, 0, 10.24, 10)):
            with self.subTest(points=points):
                result = self.compare(again=self.zone([points]), notes=[self.note, narrower])
                self.assertEqual(result['result'], 'wrong')
                self.assertIn('loses saved copper', result['wrong'][0])

    def test_the_exact_zone_and_cause_need_the_note(self):
        for notes in ([], [{**self.note, 'paths': ['/boards/b/zones/other']}],
                      [{**self.note, 'paths': ['/boards/other/zones/z']}],
                      [{**self.note, 'paths': ['/boards/b/zones/z/boundary']}],
                      [{**self.note, 'message': 'a refill changes the copper'}],
                      [{**self.note, 'message': check.REFILL_NOTE}]):
            with self.subTest(notes=notes):
                self.assertEqual(self.compare(notes=notes)['result'], 'wrong')
        # The note must also match the actual zone's outline and priority.
        self.data['zones']['z']['boundary'] = [square(20, 0, 32, 10)]
        self.assertEqual(self.compare()['result'], 'wrong')
        self.data['zones']['z']['boundary'] = [square(0, 0, 12, 10)]
        self.data['zones']['z']['priority'] = 1
        self.assertEqual(self.compare()['result'], 'wrong')

    def test_other_nets_layers_and_pads_authorize_no_addition(self):
        pad = ('(footprint "f" (at 10.12 -5) (layer "F.Cu") '
               '(pad "1" smd rect (at 0 0) (size 1 10) (layers "F.Cu") (net "GND")))')
        for items in ([], [self.track(net='sig')], [self.track(layer='B.Cu')], [pad]):
            with self.subTest(items=items):
                self.assertEqual(self.compare(items=items)['result'], 'wrong')

    def test_track_arcs_have_a_conservative_reach(self):
        arc = ('(arc (start 10.12 0) (mid 10.2 -5) (end 10.12 -10) '
               '(width 0.1) (layer "F.Cu") (net "GND"))')
        self.assertEqual(self.compare(items=[arc])['result'], 'noted')
        far = self.grown + [self.rectangle(10.55, 4, 10.65, 6)]
        self.assertEqual(self.compare(again=self.zone(far), items=[arc])['result'], 'wrong')

    def test_addition_must_stay_inside_the_outline(self):
        self.data['zones']['z']['boundary'] = [square(0, 0, 10, 10)]
        edge = self.rectangle(0, 0, 10, 10)
        result = self.compare(before=self.zone(self.saved, boundary=edge),
                              again=self.zone(self.grown, boundary=edge))
        self.assertEqual(result['result'], 'wrong')
        self.assertIn('outside the zone outline', result['wrong'][0])

    def test_another_zone_on_the_same_net_cannot_borrow_the_note_or_hide_a_loss(self):
        other_edge = self.rectangle(0, 20, 12, 30)
        other = self.zone([self.rectangle(0, 20, 10, 30)], boundary=other_edge)
        items = [self.track(), self.track().replace(' 0)', ' -20)').replace(' -10)', ' -30)')]
        written = kicad(LAYERS, *items, self.zone(self.saved), other)
        for other_fill in (self.rectangle(0, 20, 10.24, 30),
                           self.rectangle(0, 20, 9.76, 30)):
            refilled = kicad(LAYERS, *items, self.zone(self.grown),
                             self.zone([other_fill], boundary=other_edge))
            additions = check.refill_additions('b', self.data, [self.note], written, refilled)
            result = check.compare_refill(written, refilled, additions=additions).result()
            self.assertEqual(result['result'], 'wrong')
        # A second zone that stays unchanged needs no note.
        self.assertEqual(self.compare(extra=[other])['result'], 'noted')
        # Identical boundaries cannot identify which zone the note covers.
        self.assertEqual(self.compare(extra=[self.zone(self.saved)])['result'], 'wrong')
        self.data['zones']['other'] = dict(self.data['zones']['z'])
        self.assertEqual(self.compare()['result'], 'wrong')

    def test_a_hole_in_the_zone_outline_authorizes_no_addition(self):
        hole = self.rectangle(10.02, 4.8, 10.2, 5.2)
        self.data['zones']['z']['boundary'][0]['holes'] = [
            [line(a, b) for a, b in zip(hole, hole[1:] + hole[:1])]]
        polygon = f'(polygon (pts {" ".join(f"(xy {x} {-y})" for x, y in hole)}))'

        def holed(outlines):
            return self.zone(outlines)[:-1] + polygon + ')'

        result = self.compare(before=holed(self.saved), again=holed(self.grown))
        self.assertEqual(result['result'], 'wrong')
        self.assertIn('outside the zone outline', result['wrong'][0])
        beside = self.saved + [self.rectangle(10, 0, 10.24, 1)]
        self.assertEqual(self.compare(before=holed(self.saved), again=holed(beside))['result'],
                         'noted')

    def test_a_via_uses_its_thermal_gap_size_and_layer_span(self):
        patch = self.rectangle(10, 4.5, 10.24, 5.5)
        via = ('(via (at 10.12 -5) (size 0.8) (drill 0.3) '
               '(layers "F.Cu" "B.Cu") (net "GND"))')
        again = self.zone(self.saved + [patch])
        self.assertEqual(self.compare(again=again, items=[via])['result'], 'noted')
        for item in (via.replace('"GND"', '"sig"'),
                     via.replace('"F.Cu" "B.Cu"', '"B.Cu" "B.Cu"'),
                     via[:-1] + ' (padstack (layer "F.Cu" (size 0.2))))'):
            self.assertEqual(self.compare(again=again, items=[item])['result'], 'wrong')
        # No thermal gap is known: the via's disc is the strictest available bound.
        self.data['zones']['z']['thermal'] = {'mode': 'relief'}
        self.assertEqual(self.compare(again=again, items=[via])['result'], 'wrong')

    def test_unchanged_geometry_keeps_its_result(self):
        self.assertEqual(self.compare(again=self.zone(self.saved))['result'], 'right')
        self.assertEqual(self.compare(again=self.zone(self.saved),
                                      extra=[self.zone(self.saved)])['result'], 'right')
        split = [self.rectangle(0, 0, 5, 10), self.rectangle(5, 0, 10, 10)]
        self.assertEqual(self.compare(again=self.zone(split))['result'], 'right')
        unfilled = self.zone([], boundary=self.rectangle(20, 0, 30, 10)).replace(
            '(fill yes)', '(fill)')
        self.assertEqual(self.compare(extra=[unfilled])['result'], 'noted')
        # Own-net additions are checked even below the older area-share tolerance.
        tiny = self.zone([self.rectangle(0, 0, 10.004, 10)])
        self.assertEqual(self.compare(again=tiny)['result'], 'noted')

    def test_geometry_checks_holes_crossings_and_small_unsampled_additions(self):
        def edges(points):
            return list(zip(points, points[1:] + points[:1]))

        outer = edges(self.rectangle(0, 0, 10, 10))
        # A slit joins a clockwise hole to its outer contour.
        ring = edges([(0, 0), (10, 0), (10, 10), (0, 10), (0, 5),
                      (4, 5), (4, 6), (6, 6), (6, 4), (4, 4), (4, 5), (0, 5)])
        problem, _ = check.addition_only([ring], [outer], [ring], [outer])
        self.assertIn('outside the zone outline', problem)
        # The uncovered wedge crosses a reach edge halfway between its endpoints.
        triangle = edges([(0, 0), (10, 0), (5, 10)])
        shifted = edges([(2, 0), (12, 0), (7, 10)])
        self.assertIn('beyond its own-net', check.addition_only(
            [], [triangle], [outer], [shifted])[0])
        trapezoid = edges([(-5, 0), (15, 0), (5, 10), (-5, 10)])
        self.assertIn('beyond its own-net', check.addition_only(
            [], [outer], [outer], [trapezoid])[0])
        small = edges(self.rectangle(8.001, 8.001, 8.002, 8.002))
        self.assertIn('beyond its own-net', check.addition_only(
            [outer], [outer, [(tuple(a + 4 for a in p), tuple(a + 4 for a in q))
                             for p, q in small]],
            [edges(self.rectangle(0, 0, 20, 20))], [outer])[0])

    def test_spoke_end_under_a_pad_is_still_copper(self):
        # We keep a spoke to the pad center before refill, and to its edge afterward.
        self.saved = [self.rectangle(0, 0, 4, 4), self.rectangle(4, 1.8, 5, 2.2)]
        again = self.zone([self.rectangle(0, 0, 4, 4)])
        pad = ('(footprint "f" (at 5 -2 90) (layer "F.Cu") '
               '(pad "1" thru_hole rect (at 0 0 90) (size 1 2) (drill 0.8) '
               '(layers "*.Cu") (net "GND")))')
        self.assertEqual(self.compare(again=again, items=[pad])['result'], 'noted')
        for items in ([], [pad.replace('"GND"', '"sig"')],
                      [pad.replace('"*.Cu"', '"B.Cu"')],
                      [pad.replace('rect', 'unknown')]):
            with self.subTest(items=items):
                self.assertEqual(self.compare(again=again, items=items)['result'], 'wrong')

    def test_spoke_end_under_a_via_uses_only_its_own_disc(self):
        self.saved = [self.rectangle(0, 0, 4, 4), self.rectangle(4, 1.9, 4.5, 2.1)]
        again = self.zone([self.rectangle(0, 0, 4, 4)])
        via = ('(via (at 4.5 -2) (size 1.2) (drill 0.8) '
               '(layers "F.Cu" "B.Cu") (net "GND"))')
        self.assertEqual(self.compare(again=again, items=[via])['result'], 'noted')
        for item in (via.replace('"GND"', '"sig"'),
                     via.replace('"F.Cu" "B.Cu"', '"B.Cu" "B.Cu"'),
                     via.replace('(size 1.2)', '(size 0.2)')):
            self.assertEqual(self.compare(again=again, items=[item])['result'], 'wrong')

    def rounded_corner(self, radius):
        outline = check.Outline()
        outline.line((0, 0), (10, 0))
        outline.line((10, 0), (10, 10 - radius))
        outline.arc((10 - radius, 10 - radius), radius, 0, math.pi / 2)
        outline.line((10 - radius, 10), (0, 10))
        outline.line((0, 10), (0, 0))
        return self.zone([[a for a, _ in outline.chords]])

    def test_a_fill_corner_rounds_by_half_the_minimum_width_only(self):
        for width in (0.127, 0.254):
            again = self.rounded_corner(width / 2)
            for stated, expected in ((width, 'noted'), (width / 2, 'wrong'), (None, 'wrong')):
                with self.subTest(width=width, stated=stated):
                    self.data['zones']['z']['min_width'] = stated
                    result = self.compare(again=again, items=[])
                    self.assertEqual(result['result'], expected)
                    if expected == 'wrong':
                        self.assertIn('loses saved copper', result['wrong'][0])

    def test_each_edge_distance_follows_its_own_setting(self):
        # Clearance 0.2 allows 0.0636 of added copper; minimum width 0.127 allows 0.0313 of loss.
        for left, right, expected in ((0, 10.06, 'noted'), (0, 10.068, 'wrong'),
                                      (0.03, 10, 'noted'), (0.034, 10, 'wrong')):
            with self.subTest(left=left, right=right):
                again = self.zone([self.rectangle(left, 0, right, 10)])
                self.assertEqual(self.compare(again=again, items=[])['result'], expected)

    def test_unknown_settings_allow_only_the_difference_between_chords(self):
        for name in ('clearance', 'min_width'):
            for value in (None, math.nan, -1):
                self.data['zones']['z'][name] = value
                lost = name == 'min_width'
                for distance, expected in ((0.004, 'noted'), (0.007, 'wrong')):
                    with self.subTest(name=name, value=value, distance=distance):
                        points = (self.rectangle(distance, 0, 10, 10) if lost
                                  else self.rectangle(0, 0, 10 + distance, 10))
                        self.assertEqual(self.compare(again=self.zone([points]), items=[])['result'],
                                         expected)

    def test_a_vanished_thin_neck_stays_wrong(self):
        self.saved = [self.rectangle(0, 0, 4, 4), self.rectangle(4, 1.98, 6, 2.02),
                      self.rectangle(6, 0, 10, 4)]
        again = self.zone([self.saved[0], self.saved[2]])
        result = self.compare(again=again, items=[])
        self.assertEqual(result['result'], 'wrong')
        self.assertIn('loses saved copper', result['wrong'][0])

    def test_turned_thermal_spokes_stay_wrong(self):
        self.saved = [self.rectangle(0, 0, 4, 10), self.rectangle(6, 0, 10, 10),
                      self.rectangle(4, 4.9, 6, 5.1)]
        diagonal = [(4, 3.9), (6, 5.9), (6, 6.1), (4, 4.1)]
        again = self.zone([self.saved[0], self.saved[1], diagonal])
        result = self.compare(again=again, items=[])
        self.assertEqual(result['result'], 'wrong')

    def test_nanometer_rounding_matches_even_across_a_rounding_boundary(self):
        old_edge = self.rectangle(0.5999988, 0, 12, 10)
        new_edge = self.rectangle(0.599999, 0, 12, 10)
        self.data['zones']['z']['boundary'] = [square(0.5999988, 0, 12, 10)]
        self.saved = [self.rectangle(0.5999988, 0, 10, 10)]
        self.grown = [self.rectangle(0.599999, 0, 10.24, 10)]
        self.assertEqual(self.compare(before=self.zone(self.saved, boundary=old_edge),
                                      again=self.zone(self.grown, boundary=new_edge))['result'],
                         'noted')
        # Both corner sequences and their reversed order still match at half a grid step.
        before = self.zone([self.rectangle(0.59999849, 0, 10, 10)], boundary=old_edge)
        again = self.zone([list(reversed(self.rectangle(0.59999851, 0, 10, 10)))],
                          boundary=list(reversed(new_edge)))
        self.assertEqual(self.compare(before=before, again=again, items=[])['result'], 'right')
        # Moving any corner beyond the grid allowance changes the identity.
        moved = self.rectangle(0.60001, 0, 12, 10)
        self.assertEqual(self.compare(before=self.zone(self.saved, boundary=old_edge),
                                      again=self.zone(self.grown, boundary=moved))['result'],
                         'wrong')

    def test_two_nearly_equal_zone_matches_are_refused(self):
        edge = self.rectangle(0.0000006, 0, 12, 10)
        duplicate = self.zone(self.saved, boundary=edge)
        result = self.compare(extra=[duplicate])
        self.assertEqual(result['result'], 'wrong')
        self.assertIn('ambiguous', result['wrong'][0])

    def test_even_a_small_addition_outside_the_outline_stays_wrong(self):
        edge = self.rectangle(0, 0, 10, 10)
        self.data['zones']['z']['boundary'] = [square(0, 0, 10, 10)]
        again = self.zone([self.rectangle(0, 0, 10.00001, 10)], boundary=edge)
        result = self.compare(before=self.zone(self.saved, boundary=edge), again=again)
        self.assertEqual(result['result'], 'wrong')
        self.assertIn('outside the zone outline', result['wrong'][0])

    def test_edge_proof_splits_in_both_directions_and_never_samples(self):
        import kicad_refill as refill

        def chords(points):
            return list(zip(points, points[1:] + points[:1]))

        # A long strip needs different segments along both its height and width.
        edge = chords([(0, 0), (1, 0), (1, 1), (0, 1)])
        near = refill.Near([edge], refill.Work(), 0.05)
        self.assertTrue(near.covers((0, 0.04, 0, 0.04, 0, 1)))
        self.assertTrue(near.covers((0, 1, 0, 1, 0, 0.04)))
        # Corners and center each near some edge cannot prove the whole piece.
        dots = [[(p, p)] for p in ((0, 0), (1, 0), (0, 1), (1, 1), (0.5, 0.5))]
        self.assertFalse(refill.Near(dots, refill.Work(), 0.05).covers((0, 1, 0, 1, 0, 1)))
        with mock.patch.object(refill, 'MOST_WORK', 1):
            result = self.compare(again=self.zone([self.rectangle(0.03, 0, 10, 10)]))
        self.assertEqual(result['result'], 'wrong')

    def test_a_proof_limit_keeps_the_result_wrong(self):
        import kicad_refill
        with mock.patch.object(kicad_refill, 'MOST_EDGES', 1):
            # A proof limit must also reject a change below the older area tolerance.
            result = self.compare(again=self.zone([self.rectangle(0, 0, 10.00002, 10)]))
        self.assertEqual(result['result'], 'wrong')
        self.assertIn('not measured, too many edges', result['wrong'][0])


if __name__ == '__main__':
    unittest.main()
