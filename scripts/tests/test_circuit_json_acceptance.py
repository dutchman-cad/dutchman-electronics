"""We check the Circuit JSON comparison on one small hand-written board and on faults in it."""

import contextlib
import importlib
import io
import json
import math
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
with mock.patch.object(sys, 'path', [str(SCRIPTS), *sys.path]):
    check = importlib.import_module('circuit_json_acceptance')

PAD = '/boards/board/components/component-0/pads/pad-1'


def corners(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


def points(pairs):
    return [{'x': x, 'y': y} for x, y in pairs]


def lines(pairs):
    ends = points(pairs)
    return {'segments': [{'Line': {'from': a, 'to': b}} for a, b in zip(ends, ends[1:] + ends[:1])]}


def ring(x, y, radius):
    return {'segments': [{'Arc': {'center': {'x': x, 'y': y}, 'radius': radius, 'start_deg': 0.0,
                                  'end_deg': 0.0, 'clockwise': False}}]}


def layer(kind, side=None, depth=None):
    return {'kind': kind, 'side': side,
            'position': None if depth is None else {'depth': depth, 'thickness': 0.035}}


def pad(number, x, y, shape, width, height, at_layer, **more):
    return {'Pad': {'number': number, 'net': 'GND', 'inner': [], 'layer': at_layer,
                    'at': {'x': x, 'y': y}, 'shape': shape, 'size_x': width, 'size_y': height,
                    'bottom': None, 'rotation_deg': 0.0, 'hole': None, 'plated': False,
                    'owner': 'R1', **more}}


def source():
    """A 40 x 20 mm board, 1.6 mm thick, with a round cutout of 4 mm at (35, 15). Its inner layer
    is a plane on GND with two overlapping gaps of 2 mm at (20, 5) and (21, 5)."""
    return {'nets_stated': True, 'board': {
        'thickness': 1.6, 'texts': [],
        'layers': [layer('Plane', None, 0.8), layer('Copper', 'Top', 0.0),
                   layer('Copper', 'Bottom', 1.6), layer('Copper')],
        'outline': {'outer': lines(corners(0, 0, 40, 20)), 'cutouts': [ring(35, 15, 2.0)]},
        'copper': [
            {'Via': {'net': 'GND', 'at': {'x': 10.0, 'y': 5.0}, 'diameter': 0.6, 'drill': 0.3,
                     'layers': None}},
            pad('1', 5.0, 10.0, {'RoundedRectangle': {'radius_ratio': 0.25}}, 2.0, 1.0, 1,
                rotation_deg=30.0),
            pad('2', 8.0, 10.0, 'Oval', 3.0, 1.5, 3, rotation_deg=90.0, plated=True,
                hole={'Slot': {'width': 0.5, 'length': 2.0, 'rotation_deg': 0.0}}),
            # A mounting hole: its pad lies inside it, so no copper is left.
            pad(None, 30.0, 5.0, 'Round', 3.0, 3.0, 3, net=None, owner=None,
                hole={'Round': {'diameter': 3.0}}),
            {'Region': {'net': 'GND', 'layer': 0, 'contour': lines(corners(1, 1, 33, 19)),
                        'holes': [ring(20, 5, 1.0), ring(21, 5, 1.0)]}},
        ]}}


def merged_gaps():
    """The edge of the two gaps together, counterclockwise: four arcs of 120 degrees."""
    y, turn = math.sqrt(0.75), math.tan(math.radians(30))
    return [{'x': 20.5, 'y': 5 + y, 'bulge': turn}, {'x': 19.0, 'y': 5.0, 'bulge': turn},
            {'x': 20.5, 'y': 5 - y, 'bulge': turn}, {'x': 22.0, 'y': 5.0, 'bulge': turn}]


def written():
    """The Circuit JSON of that board, by hand."""
    return [
        {'type': 'pcb_board', 'shape': 'polygon', 'outline': points(corners(0, 0, 40, 20)),
         'width': 40, 'height': 20, 'center': {'x': 20, 'y': 10}, 'thickness': 1.6,
         'num_layers': 3},
        {'type': 'pcb_cutout', 'pcb_cutout_id': 'c', 'shape': 'circle',
         'center': {'x': 35, 'y': 15}, 'radius': 2},
        {'type': 'source_net', 'source_net_id': 'n', 'name': 'GND'},
        {'type': 'source_component', 'source_component_id': 's', 'name': 'R1'},
        {'type': 'pcb_component', 'pcb_component_id': 'p', 'source_component_id': 's'},
        {'type': 'source_port', 'source_port_id': 's1'},
        {'type': 'source_port', 'source_port_id': 's2'},
        {'type': 'pcb_port', 'pcb_port_id': 'p1', 'source_port_id': 's1'},
        {'type': 'pcb_port', 'pcb_port_id': 'p2', 'source_port_id': 's2'},
        {'type': 'source_trace', 'source_trace_id': 't', 'connected_source_net_ids': ['n'],
         'connected_source_port_ids': ['s1', 's2']},
        {'type': 'pcb_via', 'pcb_via_id': 'v', 'x': 10, 'y': 5, 'outer_diameter': 0.6,
         'hole_diameter': 0.3, 'layers': ['top', 'bottom'], 'through_hole': True,
         'source_net_id': 'n'},
        {'type': 'pcb_smtpad', 'pcb_smtpad_id': '1', 'shape': 'rotated_rect', 'x': 5, 'y': 10,
         'width': 2, 'height': 1, 'corner_radius': 0.25, 'ccw_rotation': 210, 'layer': 'top',
         'pcb_component_id': 'p', 'pcb_port_id': 'p1', 'port_hints': ['1']},
        {'type': 'pcb_plated_hole', 'pcb_plated_hole_id': '2', 'shape': 'pill', 'x': 8, 'y': 10,
         'outer_width': 3, 'outer_height': 1.5, 'hole_width': 2, 'hole_height': 0.5,
         'ccw_rotation': 90, 'layers': ['top', 'bottom'], 'pcb_component_id': 'p',
         'pcb_port_id': 'p2', 'port_hints': ['2']},
        {'type': 'pcb_hole', 'pcb_hole_id': 'h', 'hole_shape': 'circle', 'x': 30, 'y': 5,
         'hole_diameter': 3},
        {'type': 'pcb_copper_pour', 'pcb_copper_pour_id': 'a', 'shape': 'brep', 'layer': 'inner1',
         'source_net_id': 'n', 'brep_shape': {
             'outer_ring': {'vertices': points(corners(1, 1, 33, 19)[::-1])},
             'inner_rings': [{'vertices': merged_gaps()}]}},
    ]


def cells(board, elements, *paths):
    """The cells of one board, with a note of the writer on each path."""
    notes = {'document': [], 'circuit_json': [{'paths': [path]} for path in paths]}
    return check.compare(check.source_board(board), elements, check.adapted_notes(notes))


def by_type(elements, kind):
    return next(e for e in elements if e['type'] == kind)


class ComparisonTests(unittest.TestCase):
    def results(self, *args):
        return {name: cell['result'] for name, cell in cells(*args).items()}

    def test_a_right_board(self):
        found = cells(source(), written())
        self.assertEqual({name: c['result'] for name, c in found.items()},
                         {**dict.fromkeys(check.COLUMNS, 'right'), 'tracks': 'nothing to compare'}, found)
        self.assertEqual({name: c['compared'] for name, c in found.items()},
                         {'nets': 3, 'drills': 3, 'pads': 3, 'areas': 1, 'outline': 2, 'tracks': 0})

    def test_nothing_to_compare_is_not_right(self):
        board, elements = source(), written()
        board['board']['copper'] = []
        self.assertEqual(self.results(board, elements[:3]), {
            'nets': 'nothing to compare', 'drills': 'nothing to compare',
            'pads': 'nothing to compare', 'areas': 'nothing to compare', 'outline': 'right',
            'tracks': 'nothing to compare'})

    def test_each_fault_is_wrong_in_its_own_columns(self):
        def change(kind, **fields):
            return lambda elements: by_type(elements, kind).update(fields)

        def drop(kind):
            return lambda elements: elements.remove(by_type(elements, kind))

        def shift_gap(elements):
            gap = by_type(elements, 'pcb_copper_pour')['brep_shape']['inner_rings'][0]
            for vertex in gap['vertices']:
                vertex['x'] += 0.05

        def turn_back(elements):
            gap = by_type(elements, 'pcb_copper_pour')['brep_shape']['inner_rings'][0]
            for vertex in gap['vertices']:
                vertex['bulge'] *= -1

        def forget_port(elements):
            by_type(elements, 'source_trace')['connected_source_port_ids'].pop()

        def second_net(elements):
            forget_port(elements)
            elements += [{'type': 'source_net', 'source_net_id': 'm', 'name': 'GND'},
                         {'type': 'source_trace', 'source_trace_id': 'u',
                          'connected_source_net_ids': ['m'], 'connected_source_port_ids': ['s2']}]

        for name, fault, wrong in [
            ('a via 0.002 mm away', change('pcb_via', x=10.002), ('nets', 'drills', 'pads')),
            ('a hole 0.002 mm wider', change('pcb_via', hole_diameter=0.302), ('drills',)),
            ('a ring 0.002 mm wider', change('pcb_via', outer_diameter=0.602), ('pads',)),
            ('a via on one layer', change('pcb_via', layers=['top']), ('pads',)),
            ('a via on no net', change('pcb_via', source_net_id=None), ('nets',)),
            ('a blind via', change('pcb_via', through_hole=False, topmost_drill_layer='top',
                                   bottommost_drill_layer='inner1'), ('drills',)),
            ('no via', drop('pcb_via'), ('nets', 'drills', 'pads')),
            ('a pad on the other side', change('pcb_smtpad', layer='bottom'), ('pads',)),
            ('a pad turned the other way', change('pcb_smtpad', ccw_rotation=-30), ('pads',)),
            ('a pad with sharp corners', change('pcb_smtpad', corner_radius=0), ('pads',)),
            ('a pad of another part', change('pcb_smtpad', pcb_component_id=None), ('nets',)),
            ('a pad of another number', change('pcb_smtpad', port_hints=['2']), ('nets',)),
            ('a pad without its net', forget_port, ('nets',)),
            ('two nets of one name', second_net, ('nets',)),
            ('a slot across', change('pcb_plated_hole', hole_width=0.5, hole_height=2),
             ('drills',)),
            ('no mounting hole', drop('pcb_hole'), ('drills',)),
            ('a moved gap', shift_gap, ('areas',)),
            ('arcs that bend inward', turn_back, ('areas',)),
            ('an area on another layer', change('pcb_copper_pour', layer='top'), ('areas',)),
            ('an area on no net', change('pcb_copper_pour', source_net_id=None), ('areas',)),
            ('no area', drop('pcb_copper_pour'), ('areas',)),
            ('no cutout', drop('pcb_cutout'), ('outline',)),
            ('a smaller cutout', change('pcb_cutout', radius=1.99), ('outline',)),
            ('a longer board', change('pcb_board', outline=points(corners(0, 0, 40.003, 20))),
             ('outline',)),
            ('a thinner board', change('pcb_board', thickness=1.59), ('outline',)),
            ('a board with two layers', change('pcb_board', num_layers=2), ('outline',)),
            ('no board', drop('pcb_board'), ('outline',)),
        ]:
            with self.subTest(name):
                elements = written()
                fault(elements)
                found = cells(source(), elements)
                self.assertEqual(tuple(n for n, c in found.items() if c['result'] == 'wrong'),
                                 wrong, found)

    def test_a_note_explains_only_what_it_names(self):
        def without(kind):
            return [e for e in written() if e['type'] != kind]
        # The path of a pad explains that it is missing.
        self.assertEqual(self.results(source(), without('pcb_smtpad'), PAD)['pads'], 'noted')
        self.assertEqual(self.results(source(), without('pcb_smtpad'), PAD + '/padstack')['pads'],
                         'wrong')
        # It explains nothing about a pad that is there.
        elements = written()
        by_type(elements, 'pcb_smtpad')['width'] = 1.9
        self.assertEqual(self.results(source(), elements, PAD, PAD + '/padstack')['pads'], 'wrong')

    def test_the_layers_note_explains_a_layer_too_many_and_never_one_too_few(self):
        path = '/boards/board/vias/copper-0/padstack/layers'
        for layers, noted, plain in ((['top', 'bottom', 'inner1'], 'noted', 'wrong'),
                                     (['top', 'inner1'], 'wrong', 'wrong')):
            elements = written()
            by_type(elements, 'pcb_via')['layers'] = layers
            self.assertEqual(self.results(source(), elements, path)['pads'], noted)
            self.assertEqual(self.results(source(), elements)['pads'], plain)

    def test_a_net_the_source_does_not_state_needs_a_note(self):
        board, elements = source(), written()
        board['nets_stated'] = False
        board['board']['copper'][0]['Via']['net'] = None
        by_type(elements, 'pcb_via')['source_net_id'] = None
        self.assertEqual(self.results(board, elements)['nets'], 'wrong')
        self.assertEqual(self.results(board, elements, '/boards/board/vias/copper-0')['nets'],
                         'wrong')
        self.assertEqual(self.results(board, elements, '/boards/board/vias/copper-0/net')['nets'],
                         'noted')

    def test_letters_on_copper(self):
        board, elements = source(), written()
        board['board']['texts'] = [{'layer': 1, 'content': 'I', 'height': 2.0,
                                    'at': {'x': 25.0, 'y': 10.0}}]
        self.assertEqual(self.results(board, elements)['areas'], 'wrong')
        letter = {'type': 'pcb_copper_pour', 'pcb_copper_pour_id': 'i', 'shape': 'polygon',
                  'layer': 'top', 'points': points(corners(25, 10, 25.3, 12))}
        self.assertEqual(self.results(board, elements + [letter])['areas'], 'wrong')
        self.assertEqual(self.results(board, elements + [letter], '/texts/0')['areas'], 'noted')
        # Copper far from the text is not one of its letters.
        far = {**letter, 'points': points(corners(5, 15, 5.3, 17))}
        self.assertEqual(self.results(board, elements + [far], '/texts/0')['areas'], 'wrong')
        text = {'type': 'pcb_copper_text', 'text': 'I', 'layer': 'top',
                'anchor_position': {'x': 25, 'y': 10}}
        self.assertEqual(self.results(board, elements + [text])['areas'], 'right')

    def test_a_plated_pad_may_differ_only_on_a_layer_with_its_own_note(self):
        # 2 mm round on top and 2.4 x 1.6 mm below, with a hole of 0.8 mm. Layer 1 is the top.
        board, elements = source(), written()
        board['board']['copper'][2] = pad(
            '2', 8.0, 10.0, 'Round', 2.0, 2.0, 3, plated=True, hole={'Round': {'diameter': 0.8}},
            bottom=['Rectangle', 2.4, 1.6])
        by_type(elements, 'pcb_plated_hole').update(
            shape='circle', outer_diameter=2, hole_diameter=0.8)
        path = '/boards/board/components/component-0/pads/pad-2'
        layers = f'{path}/padstack/layers'
        for paths, expected in (([], 'wrong'), ([path], 'wrong'), ([layers], 'wrong'),
                                ([f'{layers}/layer-1'], 'wrong'),
                                ([f'{layers}/layer-2'], 'noted')):
            with self.subTest(paths):
                found = self.results(board, elements, *paths)
                self.assertEqual(found['pads'], expected)
                self.assertEqual(found['drills'], 'right')
        # The document turns the layers of a part on the bottom side over.
        board['board']['components'] = [{'designator': 'R1', 'side': 'Bottom'}]
        self.assertEqual(self.results(board, elements, f'{layers}/layer-1')['pads'], 'noted')
        self.assertEqual(self.results(board, elements, f'{layers}/layer-2')['pads'], 'wrong')

    def test_copper_around_an_unplated_slot(self):
        board, elements = source(), written()
        slot = {'Slot': {'width': 0.8, 'length': 2.2, 'rotation_deg': 0.0}}
        hole = {'type': 'pcb_hole', 'pcb_hole_id': 'slot', 'hole_shape': 'rotated_pill',
                'x': 8, 'y': 10, 'hole_width': 2.2, 'hole_height': 0.8, 'ccw_rotation': 0}
        faces = [{'type': 'pcb_smtpad', 'pcb_smtpad_id': side, 'shape': 'rotated_pill', 'x': 8,
                  'y': 10, 'width': 3, 'height': 1.6, 'radius': 0.8, 'ccw_rotation': 0,
                  'layer': side, 'pcb_component_id': 'p', 'pcb_port_id': 'p2',
                  'port_hints': ['2']} for side in ('top', 'inner1', 'bottom')]
        elements = [e for e in elements if e['type'] != 'pcb_plated_hole'] + [hole]
        ring = pad('2', 8.0, 10.0, 'Oval', 3.0, 1.6, 3, hole=slot)
        board['board']['copper'][2] = ring
        found = self.results(board, elements + faces)
        self.assertEqual((found['drills'], found['pads'], found['nets']), ('right',) * 3)
        self.assertEqual(self.results(board, elements + faces[:2])['pads'], 'wrong')
        # A slot of the size of its pad leaves no copper.
        ring['Pad'].update(size_x=2.2, size_y=0.8)
        found = self.results(board, elements)
        self.assertEqual((found['drills'], found['pads']), ('right', 'right'))

    def test_a_polygon_pad_turns_with_its_hole(self):
        # A slot at 30 degrees in a square of 3 mm. The outline is turned back by 30 degrees.
        board, elements = source(), written()
        contour = lines(corners(6.5, 8.5, 9.5, 11.5))
        board['board']['copper'][2] = {'PolygonPad': {
            'number': '2', 'net': 'GND', 'inner': [], 'layer': 3, 'at': {'x': 8.0, 'y': 10.0},
            'shapes': [contour], 'bottom': None, 'plated': True, 'owner': 'R1',
            'hole': {'Slot': {'width': 0.5, 'length': 2.0, 'rotation_deg': 30.0}}}}
        element = by_type(elements, 'pcb_plated_hole')
        element.update(shape='hole_with_polygon_pad', hole_shape='rotated_pill', ccw_rotation=30,
                       pad_outline=points(check.turned(x, y, -30)
                                          for x, y in corners(-1.5, -1.5, 1.5, 1.5)))
        found = self.results(board, elements)
        self.assertEqual((found['drills'], found['pads']), ('right', 'right'))
        element['ccw_rotation'] = 0
        found = self.results(board, elements)
        self.assertEqual((found['drills'], found['pads']), ('wrong', 'wrong'))

    def test_a_pad_of_separate_pieces(self):
        # A square of 1 mm and, 1 mm to its right, a square of 2 mm.
        board = source()
        shapes = [corners(4.5, 9.5, 5.5, 10.5), corners(6.5, 9, 8.5, 11)]
        board['board']['copper'][1] = {'PolygonPad': {
            'number': '1', 'net': 'GND', 'inner': [], 'layer': 1, 'at': {'x': 5.0, 'y': 10.0},
            'shapes': [lines(s) for s in shapes], 'bottom': None, 'plated': False,
            'owner': 'R1', 'hole': None}}

        def pieces(*outlines):
            elements = written()
            first = by_type(elements, 'pcb_smtpad')
            elements.remove(first)
            for i, outline in enumerate(outlines):
                elements.append({
                    'type': 'pcb_smtpad', 'pcb_smtpad_id': f'1/{i}', 'shape': 'polygon',
                    'points': points(outline), 'layer': 'top',
                    **{k: first[k] for k in ('pcb_component_id', 'pcb_port_id', 'port_hints')}})
            return elements
        layers = PAD + '/padstack/layers'
        self.assertEqual(self.results(board, pieces(*shapes), layers)['pads'], 'noted')
        self.assertEqual(self.results(board, pieces(*shapes), layers)['nets'], 'right')
        for paths in ((), (PAD,), (layers + '/layer-1',)):
            self.assertEqual(self.results(board, pieces(*shapes), *paths)['pads'], 'wrong')
        # A piece is missing, or is not on the net, or is larger.
        self.assertEqual(self.results(board, pieces(shapes[0]), layers)['pads'], 'wrong')
        self.assertEqual(self.results(board, pieces(shapes[1]), layers)['pads'], 'wrong')
        elements = pieces(*shapes)
        del elements[-1]['pcb_port_id']
        found = self.results(board, elements, layers)
        self.assertEqual((found['pads'], found['nets']), ('wrong', 'wrong'))
        larger = corners(6.5, 9, 8.51, 11)
        self.assertEqual(self.results(board, pieces(shapes[0], larger), layers)['pads'], 'wrong')

    def test_a_gap_in_a_pad(self):
        # Two U shapes around a gap of 1 x 2 mm, 3 x 4 mm outside.
        left = [(4, 8), (5.5, 8), (5.5, 9), (5, 9), (5, 11), (5.5, 11), (5.5, 12), (4, 12)]
        right = [(11 - x, y) for x, y in left]
        whole = corners(4, 8, 7, 12)
        # From the right side straight to the gap, around it clockwise, and back.
        cut = [whole[0], whole[1], (7, 11), (6, 11), (6, 9), (5, 9), (5, 11), (6, 11), (7, 11),
               whole[2], whole[3]]
        self.assertTrue(check.same_shape([left, right], [cut]))
        self.assertAlmostEqual(check.area_of([cut]), 10, delta=0.001)
        self.assertFalse(check.same_shape([left, right], [whole]))
        self.assertFalse(check.same_shape([left], [cut]))

    def test_the_wall_of_a_plated_hole_without_copper(self):
        board, elements = source(), written()
        board['board']['copper'][2] = {'PolygonPad': {
            'number': '2', 'net': 'GND', 'inner': [], 'layer': 3, 'at': {'x': 8.0, 'y': 10.0},
            'shapes': [], 'bottom': None, 'plated': True, 'owner': 'R1',
            'hole': {'Round': {'diameter': 0.8}}}}
        by_type(elements, 'pcb_plated_hole').update(
            shape='circle', outer_diameter=0.8, hole_diameter=0.8)
        path = '/boards/board/components/component-0/pads/pad-2'
        self.assertEqual(self.results(board, elements, path + '/padstack/layers')['pads'], 'noted')
        for paths in ((), (path,)):
            self.assertEqual(self.results(board, elements, *paths)['pads'], 'wrong')
        by_type(elements, 'pcb_plated_hole')['outer_diameter'] = 1.2
        self.assertEqual(self.results(board, elements, path + '/padstack/layers')['pads'], 'wrong')

    def test_what_we_do_not_know_breaks_the_check(self):
        for kind, fields in [('pcb_smtpad', {'shape': 'star'}),
                             ('pcb_hole', {'hole_shape': 'oval'}),
                             ('pcb_plated_hole', {'hole_offset_x': 1}),
                             ('pcb_copper_pour', {'shape': 'rect'})]:
            elements = written()
            by_type(elements, kind).update(fields)
            with self.subTest(kind), self.assertRaises(check.ParseError):
                cells(source(), elements)
        with self.assertRaisesRegex(check.ParseError, 'two elements'):
            cells(source(), written() + [by_type(written(), 'pcb_via')])


class TrackTests(unittest.TestCase):
    def fixture(self):
        # CC0: this original test board is dedicated to the public domain.
        # Two 3 mm segments, 0.5 mm wide, meeting at (4, 2).
        board, elements = source(), written()
        for a, b in [((1, 2), (4, 2)), ((4, 2), (4, 5))]:
            board['board']['copper'].append({'Track': {
                'from': dict(zip(('x', 'y'), a)), 'to': dict(zip(('x', 'y'), b)),
                'layer': 1, 'width': 0.5, 'net': 'GND'}})
        elements.append({'type': 'pcb_trace', 'source_trace_id': 't', 'route': [
            {'route_type': 'wire', 'x': x, 'y': y, 'layer': 'top', 'width': 0.5}
            for x, y in [(1, 2), (4, 2), (4, 5)]]})
        return board, elements

    def test_tracks_and_each_fault(self):
        board, elements = self.fixture()
        self.assertEqual(cells(board, elements)['tracks']['result'], 'right')
        for field, value in [('layer', 'inner8'), ('width', 0.502), ('x', 1.002)]:
            board, elements = self.fixture()
            elements[-1]['route'][0][field] = value
            if field == 'layer':
                for point in elements[-1]['route']:
                    point[field] = value
            self.assertEqual(cells(board, elements)['tracks']['result'], 'wrong')
        board, elements = self.fixture()
        elements[-1]['source_trace_id'] = None
        self.assertEqual(cells(board, elements)['tracks']['result'], 'wrong')
        board, elements = self.fixture()
        self.assertEqual(cells(board, elements[:-1])['tracks']['result'], 'wrong')
        self.assertEqual(cells(board, elements + [elements[-1]])['tracks']['result'], 'wrong')
        board['board']['copper'] += board['board']['copper'][-2:]
        self.assertEqual(cells(board, elements + [elements[-1]])['tracks']['result'], 'right')

    def test_arc_chords_and_missing_chord(self):
        board, elements = self.fixture()
        board['board']['copper'] = board['board']['copper'][:-2] + [{'TrackArc': {
            'center': {'x': 1, 'y': 2}, 'radius': 3, 'start_deg': 0, 'end_deg': 90,
            'layer': 1, 'width': 0.5, 'net': 'GND'}}]
        elements[-1]['route'] = [dict(route_type='wire', x=x, y=y, layer='top', width=0.5)
                                  for x, y in check.arc(1, 2, 3, 0, 90)]
        self.assertEqual(cells(board, elements)['tracks']['result'], 'right')
        elements[-1]['route'] = elements[-1]['route'][::10]
        self.assertEqual(cells(board, elements)['tracks']['result'], 'wrong')

    def test_tracks_shorter_than_the_tolerance_keep_their_own_edges(self):
        # At (4, 2), where two tracks meet: one of 0.0008 mm, and one without a length.
        def add(board, elements, end):
            board['board']['copper'].append({'Track': {
                'from': {'x': 4, 'y': 2}, 'to': {'x': end, 'y': 2},
                'layer': 1, 'width': 0.5, 'net': 'GND'}})
            elements.append({'type': 'pcb_trace', 'source_trace_id': 't', 'route': [
                {'route_type': 'wire', 'x': x, 'y': 2, 'layer': 'top', 'width': 0.5}
                for x in (4, end)]})
        for first in (False, True):
            board, elements = self.fixture()
            add(board, elements, 4.0008)
            add(board, elements, 4)
            if first:
                board['board']['copper'].reverse()
                elements[-3:] = elements[-3:][::-1]
            found = cells(board, elements)['tracks']
            self.assertEqual((found['result'], found['compared']), ('right', 4), found)
            for i in (-1, -2, -3):
                less = elements[:len(elements) + i] + elements[len(elements) + i + 1:]
                self.assertEqual(cells(board, less)['tracks']['result'], 'wrong', i)

    def test_only_an_exact_missing_object_note_applies(self):
        board, elements = self.fixture()
        paths = ['/copper/5', '/copper/6']
        self.assertEqual(cells(board, elements[:-1], *paths)['tracks']['result'], 'noted')
        self.assertEqual(cells(board, elements[:-1], '/copper')['tracks']['result'], 'wrong')


class AreaTests(unittest.TestCase):
    def test_area_of_gaps_that_overlap_and_leave_the_outline(self):
        # 10 x 10 with gaps of 4 x 4 and 4 x 4 that share 2 x 4, and one half outside.
        area = [corners(0, 0, 10, 10), corners(1, 1, 5, 5), corners(3, 1, 7, 5)[::-1],
                corners(8, 6, 12, 8)]
        self.assertAlmostEqual(check.area_of(area), 100 - 24 - 4, delta=0.001)

    def test_edges_that_cross_inside_a_strip(self):
        # Two triangles, 2 high, whose long edges cross at half height.
        left, right = [(0, 0), (4, 0), (0, 4)], [(4, 4), (0, 4), (4, 0)]
        self.assertAlmostEqual(check.uncovered([[left], [right]], 1)[0], 8, delta=0.001)
        steep, flat = [(0, 0), (4, 0), (4, 4)], [(0, 0), (4, 0), (0, 4)]
        self.assertAlmostEqual(check.uncovered([[steep], [flat]], 1)[0], 4, delta=0.001)

    def test_a_circle_drawn_in_two_ways(self):
        circle = check.drawing(check.circle(3.0, 4.0, 2.0))
        self.assertAlmostEqual(check.area_of(circle), math.pi, delta=0.001)
        half = math.tan(math.radians(45))
        rings = [check.bulged({'vertices': [{'x': 2, 'y': 4, 'bulge': half},
                                            {'x': 4, 'y': 4, 'bulge': half}]})]
        self.assertTrue(check.same_shape(circle, rings))
        self.assertFalse(check.same_shape(check.circle(3.003, 4.0, 2.0), rings))


class HandWrittenTests(unittest.TestCase):
    def test_the_examples_give_their_recorded_numbers(self):
        examples = SCRIPTS.parent / 'board-format/examples/valid'

        def read(name):
            return check.neutral_source(json.loads((examples / f'{name}.json').read_text()))
        # The numbers of board-format/examples/README.md.
        areas = {(a['layer'], a['net']): check.area_of(a['contours'])
                 for a in read('copper-areas')['areas']}
        for key, expected in [(('bottom', 'GND'), 800), (('top', 'SIG'), 300), (('top', None), 42)]:
            self.assertAlmostEqual(areas[key], expected, delta=0.001)
        self.assertEqual(
            sorted((h['shape']['x'], h['shape']['y'], h['shape']['w'], h['span'])
                   for h in read('four-layer-vias')['holes']),
            [(130, -150, 0.2, ('top', 'inner1')), (130, -115, 0.4, ('top', 'inner1')),
             (135, -115, 0.4, ('inner1', 'inner2'))])
        pads = {land['at'][0]: land for land in read('tscircuit-shapes')['lands']
                if not land['via'] and land['at'][1] == 3}
        self.assertEqual(sorted(pads), [-4, -2, 0, 2])
        self.assertEqual(pads[-4]['copper'], {'top': check.box(-4, 3, 2, 1, 0.2)})
        self.assertEqual(pads[-2]['copper'], {'top': [[(-3, 2), (-1, 2), (-2, 4)]]})


class ReportTests(unittest.TestCase):
    def run_script(self, elements, known):
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            boards = folder / 'ours'
            boards.mkdir()
            (boards / 'one.circuit.json').write_text(json.dumps(elements))
            (boards / 'one.source.json').write_text(json.dumps(source()))
            (boards / 'one.notes.json').write_text(json.dumps({'document': [], 'circuit_json': []}))
            (folder / 'known.json').write_text(json.dumps(known))
            argv = ['script', str(folder / 'out'), str(boards), '--jobs', '1',
                    '--known', str(folder / 'known.json')]
            errors = io.StringIO()
            with mock.patch.object(sys, 'argv', argv), contextlib.redirect_stderr(errors), \
                    contextlib.redirect_stdout(io.StringIO()):
                code = check.main()
            return (code, (folder / 'out/circuit-json-acceptance.md').read_text(),
                    errors.getvalue())

    def test_new_known_and_gone_differences(self):
        broken = written()
        by_type(broken, 'pcb_board')['thickness'] = 1.5
        entry = {'board': 'ours/one', 'column': 'outline', 'reason': 'a sample',
                 'difference': 'thickness 1.500 mm, expected 1.600 mm'}
        self.assertEqual(self.run_script(written(), [])[0], 0)
        code, table, errors = self.run_script(broken, [])
        self.assertEqual(code, 1)
        self.assertIn('New differences', table)
        self.assertIn(entry['difference'], errors)
        code, table, _ = self.run_script(broken, [entry])
        self.assertEqual(code, 0)
        self.assertIn('wrong, all known: thickness 1.500 mm', table)
        code, table, errors = self.run_script(written(), [entry])
        self.assertEqual(code, 1)
        self.assertIn('Known differences that are gone', table)
        self.assertIn('take it off the list', errors)

    def test_a_file_we_cannot_read_breaks_the_check(self):
        elements = written()
        by_type(elements, 'pcb_smtpad')['shape'] = 'star'
        code, table, _ = self.run_script(elements, [])
        self.assertEqual(code, 2)
        self.assertIn('the check broke: ParseError: unknown shape star', table)

    def test_every_known_difference_has_a_reason(self):
        for entry in json.loads(check.KNOWN.read_text()):
            self.assertEqual(sorted(entry), ['board', 'column', 'difference', 'reason'])
            self.assertTrue(entry['reason'])


if __name__ == '__main__':
    unittest.main()
