"""We check the KiCad acceptance script on small hand-written samples, without KiCad."""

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
SPEC.loader.exec_module(check)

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


def board():
    """A via at (10, 20) on SIG, and R1 at (30, 20) turned 90 degrees with a slotted pad."""
    return {
        'layers': {'top': {'kind': 'copper', 'side': 'top'},
                   'bottom': {'kind': 'copper', 'side': 'bottom'}},
        'stackup': {'nominal_thickness': 1.6, 'strata': [
            {'id': 'a', 'layer': 'top', 'thickness': 0.035},
            {'id': 'b', 'thickness': 1.53},
            {'id': 'c', 'layer': 'bottom', 'thickness': 0.035}]},
        'nets': {'n1': {'net_name': 'sig'}, 'n2': {'net_name': 'GND'}},
        'footprints': {'f': {'pads': {'p': {
            'number': '2', 'position': {'x': 1.0, 'y': 0.0}, 'rotation': 0.0,
            'drills': [{'profile': {'type': 'slot', 'width': 1.0, 'length': 3.0},
                        'plating': 'plated'}]}}}},
        'components': {'c': {'footprint': 'f', 'designator': 'R1',
                             'placement': {'position': {'x': 30.0, 'y': 20.0}, 'rotation': 90.0,
                                           'side': 'top'},
                             'pad_nets': {'p': {'state': 'net', 'id': 'n2'}}}},
        'vias': {'v': {'net': {'state': 'net', 'id': 'n1'}, 'position': {'x': 10.0, 'y': 20.0},
                       'drills': [{'profile': {'type': 'round', 'diameter': 0.4},
                                   'plating': 'plated'}]}},
    }


def losses(*paths):
    return check.Losses([{'paths': [path]} for path in paths])


def record(net, ref, pin, x, y):
    return {'net': net, 'ref': ref, 'pin': pin, 'x': x, 'y': y}


def hole(diameter, start, end=None, plated=True):
    return {'plated': plated, 'diameter': diameter, 'start': start, 'end': end or start}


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
            hole(0.4, (10.0, 20.0)), hole(0.4, (12.5, 20.0)),
            hole(1.0, (20.0, 5.0), (21.0, 5.0), plated=False)])

    def test_a_tool_without_its_own_plating_uses_the_files(self):
        text = DRILLS.replace('; #@! TA.AperFunction,Plated,PTH,ViaDrill\n', '')
        self.assertRaises(check.ParseError, check.parse_excellon, text)
        text = text.replace('MixedPlating', 'NonPlated')
        self.assertFalse(check.parse_excellon(text)[0]['plated'])

    def test_refuses_what_it_does_not_know(self):
        for old, new in [('METRIC', 'INCH'), ('METRIC\n', ''), ('M30\n', ''), ('T2\n', 'T3\n'),
                         ('X12.5', 'G00X12.5'), ('X10.0Y20.0', 'X10.0'),
                         ('MixedPlating', 'Other')]:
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

    def test_reads_zones_without_rule_areas(self):
        text = r'''(kicad_pcb (zone (net "A \"(1)\"")) (zone (keepout)) (zone (layer "F.Cu"))
            (footprint "f" (zone (net "B"))))'''
        self.assertEqual(check.zone_nets(check.parse_board(text)), ['A "(1)"', ''])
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

    def test_stackup(self):
        self.assertEqual(self.stackup(board())['text'], 'right')
        self.assertEqual(self.stackup(board(), written=False)['text'], 'not written')
        thicker = board()
        thicker['stackup']['strata'][1]['thickness'] = 1.55
        self.assertEqual(self.stackup(thicker)['text'],
                         'wrong: Dielectric 1 is 1.53 mm, expected 1.55 mm')
        thicker['stackup']['nominal_thickness'] = 1.62
        self.assertIn('board thickness 1.6 mm, expected 1.62 mm',
                      self.stackup(thicker, written=False)['text'])
        fewer = {**JOB, 'MaterialStackup': JOB['MaterialStackup'][:3]}
        self.assertIn('2 layers (Copper, Dielectric), expected 3',
                      self.stackup(board(), job=fewer)['text'])

    def test_zones(self):
        data = board()
        compare = lambda nets: check.compare_zones('b', data, nets, [], losses()).result()['text']
        self.assertEqual(compare([]), 'right')
        data['zones'] = {'z': {'net': {'state': 'net', 'id': 'n1'}}}
        self.assertEqual(compare([]), 'not written')
        self.assertEqual(compare(['sig']), 'right')
        self.assertEqual(compare(['GND']),
                         'wrong: zone z on sig is missing; a zone on GND is extra')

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

    def test_filled_copper(self):
        right = self.copper(self.PLATE, self.HALF)
        self.assertEqual((right['text'], right['compared']), ('right', 2))
        self.assertEqual(self.copper()['text'], 'not written')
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
            self.assertEqual(self.copper(self.HALF, paths=paths)['text'],
                             'noted: copper r on F.Cu at (30, 20) is missing')
        # The note on a bridge says that no copper is lost.
        self.assertEqual(self.copper(self.HALF, paths=(f'{path}/regions/0/holes',))['result'],
                         'wrong')

    def test_copper_of_a_drawing_is_not_extra(self):
        circle = '(gr_circle (center 5 -5) (end 6 -5) (fill yes) (layer "F.Cu"))'
        shapes = self.PLATE, self.HALF, circle
        self.assertEqual(self.copper(*shapes)['text'], 'wrong: copper on F.Cu at (4, 4) is extra')
        self.assertEqual(self.copper(*shapes, graphics={'g': {'layer': 'top'}})['text'], 'right')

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
elif args[2] == 'gerbers':
    out.mkdir()
    (out / (name + '-job.gbrjob')).write_text({job!r})
else:
    out.mkdir()
    (out / 'a.drl').write_text({drills!r})
'''


@unittest.skipIf(sys.platform == 'win32', 'the stand-in program needs a #! line')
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

    def run_script(self, names, netlist=NETLIST):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            program = folder / 'kicad-cli'
            program.write_text(FAKE.format(python=sys.executable, netlist=netlist,
                                           job=json.dumps(JOB), drills=self.DRILLS))
            program.chmod(program.stat().st_mode | stat.S_IXUSR)
            boards = folder / 'boards'
            boards.mkdir()
            for name in names:
                (boards / f'{name}.kicad_pcb').write_text(f'(kicad_pcb {STACK})')
                (boards / f'{name}.neutral.json').write_text(
                    json.dumps({'boards': {'b': board()}}))
                (boards / f'{name}.notes.json').write_text(
                    json.dumps({'document': [], 'kicad': [], 'circuit_json': []}))
            out = folder / 'out'
            argv = [str(SCRIPT), str(boards), str(out), '--kicad-cli', str(program)]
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
        self.assertIn('| good | right | right | right | right | right | 0 reading, 0 writing |',
                      table)

    def test_a_board_kicad_refuses_fails_and_does_not_hide_the_others(self):
        code, report, table = self.run_script(['good', 'refused'])
        self.assertEqual(code, 1)
        self.assertEqual(report['boards'][0]['cells']['nets']['text'], 'right')
        self.assertIn(r'wrong: Failed to load board: a \| reason (exit code 3)', table)
        self.assertIn('wrong: not measured, KiCad could not load the file', table)

    def test_a_wrong_cell_is_a_result(self):
        code, _, table = self.run_script(['good'], self.NETLIST.replace('317GND', '317SIG'))
        self.assertEqual(code, 0)
        self.assertIn('net SIG, expected GND', table)

    def test_output_we_cannot_read_breaks_the_check(self):
        code, report, table = self.run_script(['good'], 'something else\n')
        self.assertEqual(code, 2)
        self.assertIn('unknown record', report['boards'][0]['error'])
        self.assertIn('the check broke', table)

    def test_no_boards_is_a_broken_check(self):
        self.assertEqual(self.run_script([])[0], 2)


if __name__ == '__main__':
    unittest.main()
