"""We check the Circuit JSON comparison on one small hand-written board and on faults in it."""

import contextlib
import hashlib
import importlib
import io
import json
import math
from pathlib import Path
import sys
import tempfile
import time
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
        {'type': 'pcb_board', 'pcb_board_id': 'b', 'shape': 'polygon',
         'outline': points(corners(0, 0, 40, 20)), 'width': 40, 'height': 20,
         'center': {'x': 20, 'y': 10}, 'thickness': 1.6, 'num_layers': 3},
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
    notes = {'document': [], 'circuit_json': [
        {'code': 'target.feature_dropped', 'paths': [path]} for path in paths]}
    return check.compare(check.source_board(board), elements, check.adapted_notes(notes))


def by_type(elements, kind):
    return next(e for e in elements if e['type'] == kind)


class ShortTests(unittest.TestCase):
    BOARD = {'boards': {'b': {'layers': {'layer-0': {'kind': 'copper', 'side': 'top'}}}}}

    def shorts(self, other, *own):
        def trace(number, a, b):
            return [{'type': 'source_net', 'source_net_id': f'n{number}', 'name': f'N{number}'},
                    {'type': 'source_trace', 'source_trace_id': f't{number}',
                     'connected_source_net_ids': [f'n{number}'],
                     'connected_source_port_ids': []},
                    {'type': 'pcb_trace', 'source_trace_id': f't{number}', 'route': [
                        {'route_type': 'wire', 'x': x, 'y': y, 'width': 0.2, 'layer': 'top'}
                        for x, y in (a, b)]}]
        elements = [*trace(1, (0, 0), (4, 0)), *other(trace)]
        raw = {'board': {'copper': [
            {'Track': {'from': {'x': a[0], 'y': a[1]}, 'to': {'x': b[0], 'y': b[1]},
                       'layer': 0, 'net': net, 'width': 0.2}} for net, a, b in own],
            'graphics': []}}
        return check.compare_shorts(raw, self.BOARD, elements, {}).result()

    def test_a_track_or_an_area_on_a_track_of_another_net_is_wrong(self):
        def area(trace):
            net = trace(2, (8, 8), (9, 8))[:1]
            return [*net, {'type': 'pcb_copper_pour', 'shape': 'polygon', 'layer': 'top',
                           'source_net_id': 'n2', 'points': [
                               {'x': x, 'y': y} for x, y in ((1, -1), (3, -1), (3, 1), (1, 1))]}]

        for other in (lambda trace: trace(2, (2, -2), (2, 2)), area):
            cell = self.shorts(other)
            self.assertEqual(cell['result'], 'wrong')
            self.assertIn('N1 and N2 on top at', cell['wrong'][0])

    def test_a_saved_kicad_fill_is_the_sources_own_copper(self):
        def area(trace):
            net = trace(2, (8, 8), (9, 8))[:1]
            return [*net, {'type': 'pcb_copper_pour', 'shape': 'polygon', 'layer': 'top',
                           'source_net_id': 'n2', 'points': [
                               {'x': x, 'y': y} for x, y in ((1, -1), (3, -1), (3, 1), (1, 1))]}]
        ends = [{'x': x, 'y': y} for x, y in ((1, -1), (3, -1), (3, 1), (1, 1))]
        outer = [{'curve': {'type': 'line', 'start': a, 'end': b}}
                 for a, b in zip(ends, ends[1:] + ends[:1])]
        zone = {'attributes': {'kicad.zone': 'yes'}, 'net': {'state': 'net', 'id': 'net-N2'},
                'fill': {'validity': 'current', 'regions': {'layer-0': [{'outer': outer}]}}}
        own = ('N1', (0, 0), (4, 0))
        for said, expected in ((zone, 'noted'), ({**zone, 'attributes': {}}, 'wrong'),
                               ({**zone, 'fill': {**zone['fill'], 'validity': 'stale'}}, 'wrong')):
            board = {**self.BOARD['boards']['b'], 'nets': {'net-N2': {'net_name': 'N2'}},
                     'zones': {'z': said}}
            with mock.patch.object(self, 'BOARD', {'boards': {'b': board}}):
                self.assertEqual(self.shorts(area, own)['result'], expected, said)

    def test_none_and_the_sources_own(self):
        self.assertEqual(self.shorts(lambda trace: trace(2, (0, 1), (4, 1)))['result'], 'right')
        cell = self.shorts(lambda trace: trace(2, (2, -2), (2, 2)), ('N1', (0, 0), (4, 0)),
                           ('N2', (2, -2), (2, 2)))
        self.assertEqual((cell['result'], cell['wrong']), ('noted', []))


class ComparisonTests(unittest.TestCase):
    def results(self, *args):
        return {name: cell['result'] for name, cell in cells(*args).items()}

    def test_a_right_board(self):
        found = cells(source(), written())
        self.assertEqual({name: c['result'] for name, c in found.items()},
                         {**dict.fromkeys(check.COLUMNS, 'right'), **dict.fromkeys(
                             ('tracks', 'silkscreen', 'drawings', 'paste', 'parts', 'mask',
                              'connections', 'shorts', 'keepouts', 'models'),
                             'nothing to compare')},
                         found)
        self.assertEqual({name: c['compared'] for name, c in found.items()},
                         {'nets': 3, 'drills': 3, 'pads': 3, 'areas': 1, 'outline': 2, 'tracks': 0,
                          'silkscreen': 0, 'drawings': 0, 'paste': 0, 'parts': 0, 'mask': 0,
                          'connections': 0, 'shorts': 0, 'keepouts': 0, 'models': 0,
                          'references': 12})

    def test_nothing_to_compare_is_not_right(self):
        board, elements = source(), written()
        board['board']['copper'] = []
        self.assertEqual(self.results(board, elements[:3]), {
            'nets': 'nothing to compare', 'drills': 'nothing to compare',
            'pads': 'nothing to compare', 'areas': 'nothing to compare', 'outline': 'right',
            'tracks': 'nothing to compare', 'silkscreen': 'nothing to compare',
            'drawings': 'nothing to compare', 'paste': 'nothing to compare',
            'parts': 'nothing to compare',
            'mask': 'nothing to compare', 'connections': 'nothing to compare',
            'shorts': 'nothing to compare', 'keepouts': 'nothing to compare',
            'models': 'nothing to compare', 'references': 'nothing to compare'})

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
        # A pad with copper that Circuit JSON can hold is wrong when it is missing, whatever
        # note names it.
        for path in (PAD, PAD + '/padstack', PAD + '/padstack/layers/layer-1',
                     PAD + '/padstack/layers/mask', PAD + '/number'):
            found = self.results(source(), without('pcb_smtpad'), path)
            self.assertEqual((found['pads'], found['nets']), ('wrong', 'wrong'), path)
        # It explains nothing about a pad that is there.
        elements = written()
        by_type(elements, 'pcb_smtpad')['width'] = 1.9
        self.assertEqual(self.results(source(), elements, PAD, PAD + '/padstack')['pads'], 'wrong')

    def test_a_pad_is_noted_only_when_no_element_can_hold_it(self):
        board = source()
        elements = [e for e in written() if e['type'] != 'pcb_plated_hole']
        path = '/boards/board/components/component-0/pads/pad-2'
        # No plated pad has a square hole; a slot can be written.
        for hole, word in (({'Square': {'side': 0.5, 'rotation_deg': 0.0}}, 'noted'),
                           ({'Slot': {'width': 0.5, 'length': 1.0, 'rotation_deg': 0.0}},
                            'wrong')):
            board['board']['copper'][2] = pad('2', 8.0, 10.0, 'Oval', 3.0, 1.5, 3, plated=True,
                                              hole=hole)
            self.assertEqual(self.results(board, elements, path)['pads'], word)
            self.assertEqual(self.results(board, elements)['pads'], 'wrong')

    def test_which_holes_of_a_neutral_pad_have_no_element(self):
        def drill(plating, span='through'):
            return {'plating': plating, 'span': {'type': span}}
        for drills, none in (([], False), ([drill('plated')], False),
                             ([drill('unplated'), drill('unplated')], False),
                             ([drill('unknown')], True),
                             ([drill('plated'), drill('plated')], True),
                             ([drill('plated', 'layers')], True)):
            self.assertEqual(check.no_element_for(drills), none, drills)

    def test_the_layers_note_explains_a_layer_too_many_and_never_one_too_few(self):
        path = '/boards/board/vias/copper-0/padstack/layers'
        # The plane ends 0.2 mm right of the via's middle, across its ring of 0.3 mm radius.
        board = source()
        board['board']['copper'][4]['Region']['contour'] = lines(corners(1, 1, 10.2, 19))
        for layers, noted, plain in ((['top', 'bottom', 'inner1'], 'noted', 'wrong'),
                                     (['top', 'inner1'], 'wrong', 'wrong')):
            elements = written()
            by_type(elements, 'pcb_via')['layers'] = layers
            self.assertEqual(self.results(board, elements, path)['pads'], noted)
            self.assertEqual(self.results(board, elements)['pads'], plain)
        # Where the plane holds the whole ring, listing its layer adds no copper.
        elements = written()
        by_type(elements, 'pcb_via')['layers'] = ['top', 'bottom', 'inner1']
        self.assertEqual(self.results(source(), elements)['pads'], 'right')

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
                'anchor_position': {'x': 25, 'y': 10}, 'font_size': 2.0}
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
                  'port_hints': ['2']} for side in ('top', 'bottom', 'inner1')]
        elements = [e for e in elements if e['type'] != 'pcb_plated_hole'] + [hole]
        ring = pad('2', 8.0, 10.0, 'Oval', 3.0, 1.6, 3, hole=slot)
        board['board']['copper'][2] = ring
        # inner1 is a plane, where the pad has no ring.
        found = self.results(board, elements + faces[:2])
        self.assertEqual((found['drills'], found['pads'], found['nets']), ('right',) * 3)
        self.assertEqual(self.results(board, elements + faces[:1])['pads'], 'wrong')
        self.assertEqual(self.results(board, elements + faces)['pads'], 'wrong')
        # A slot of the size of its pad leaves no copper.
        ring['Pad'].update(size_x=2.2, size_y=0.8)
        found = self.results(board, elements)
        self.assertEqual((found['drills'], found['pads']), ('right', 'right'))

    def test_no_pad_with_a_hole_has_a_ring_on_a_plane(self):
        layers = source()['board']['layers']
        order = check.layer_order(layers)
        names = check.layer_names(order)

        def copper(**more):
            item = pad('3', 12.0, 10.0, 'Round', 2.0, 2.0, 3,
                       hole={'Round': {'diameter': 1.0}}, **more)['Pad']
            return set(check.source_pad(item, True, layers, order, names, {0})['copper'])

        for plated in (False, True):
            self.assertEqual(copper(plated=plated), {'top', 'bottom'}, plated)
            # Copper that the source draws on the plane layer stays.
            own = [[0, [lines(corners(11, 9, 13, 11))]]]
            self.assertIn(names[0], copper(plated=plated, inner=own), plated)

    def test_an_unplated_pad_given_for_each_face_has_one_hole(self):
        def half(face, **more):
            return pad(None, 30.0, 12.0, 'Round', 2.0, 2.0, face, net=None,
                       hole={'Round': {'diameter': 2.0}}, **{'owner': 'H1', **more})
        hole = {'type': 'pcb_hole', 'pcb_hole_id': 'h1', 'hole_shape': 'circle', 'x': 30,
                'y': 12, 'hole_diameter': 2}

        def drills(halves, holes):
            board = source()
            board['board']['copper'] += halves
            elements = [*written(), *({**hole, 'pcb_hole_id': f'h{n}'} for n in range(holes))]
            return cells(board, elements)['drills']
        for holes, expected in ((0, 'wrong'), (1, 'right'), (2, 'right'), (3, 'wrong')):
            found = drills([half(1), half(2)], holes)
            self.assertEqual(found['result'], expected, (holes, found))
        # Two holes at one place stay two: both on one face, of two parts, or each in two halves.
        for halves in ([half(1), half(1)], [half(1), half(2, owner='H2')],
                       [half(1), half(2), half(1), half(2)]):
            self.assertEqual(drills(halves, 1)['result'], 'wrong', halves)
            self.assertEqual(drills(halves, 2)['result'], 'right', halves)

    def test_the_note_on_one_face_of_an_unplated_pad_is_for_both(self):
        board = source()
        board['nets_stated'] = False
        board['board']['copper'] += [
            pad(None, 30.0, 12.0, 'Round', 3.0, 3.0, face, net=None, owner='H1',
                hole={'Round': {'diameter': 2.0}}) for face in (1, 2)]
        lands = check.source_board(board)['lands'][-2:]
        first, second = lands
        self.assertEqual((first['twin'], second['twin']), (None, first['key']))
        notes = check.adapted_notes({'document': [], 'circuit_json': [
            {'code': 'target.feature_dropped', 'paths': [first['key'] + '/net']}]})
        read = {'ref': 'H1', 'pin': None, 'names': [], 'net': None}
        cell = check.compare_nets([((land, None), read) for land in lands], [], [], notes)
        self.assertEqual(cell.result()['result'], 'noted', cell.result())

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

    def test_a_plated_pad_with_more_copper_on_one_layer(self):
        # A disk of 2 mm on both faces but 3 mm square on top, around a hole of 1 mm.
        disk, square = check.circle(8, 10, 2), check.box(8, 10, 3, 3)
        land = {'copper': {'top': square, 'bottom': disk}, 'drilled': True, 'via': False,
                'ref': 'R1', 'pin': '2', 'net': 'GND', 'known': True, 'key': 'p', 'label': 'pad',
                'ids': {}, 'hole': check.circle(8, 10, 1), 'at': (8, 10)}
        hole = {'drilled': True, 'via': False, 'ref': 'R1', 'pin': '2', 'port': 'p2',
                'names': ['GND'], 'net': 'n', 'layers': ['top', 'bottom'], 'shape': disk}
        over = {**hole, 'drilled': False, 'layers': ['top'], 'shape': square}
        notes = check.adapted_notes({'document': [], 'circuit_json': []})

        def pads(*elements):
            found = check.pair_lands([land], list(elements))
            return check.compare_pads(*found, notes).result()['result']
        self.assertEqual(pads(hole, over), 'right')
        # The surface pad or the hole is missing, or the pad is on another layer or port.
        self.assertEqual(pads(hole), 'wrong')
        self.assertEqual(pads(over), 'wrong')
        self.assertEqual(pads(hole, {**over, 'layers': ['bottom']}), 'wrong')
        self.assertEqual(pads(hole, {**over, 'port': None}), 'wrong')
        # A second surface pad is one pad too many.
        self.assertEqual(pads(hole, over, dict(over)), 'wrong')
        # A hole's element with more copper than a layer has is not hidden by the pad over it.
        small = check.box(8, 10, 1.5, 1.5)
        land['copper']['top'] = small
        self.assertEqual(pads(hole, {**over, 'shape': small}), 'wrong')

    def test_a_ring_listed_where_the_source_has_none(self):
        # A via of 0.8 mm at (8, 10) lists inner1, where only a plane reaches its hole.
        ring = check.circle(8, 10, 0.8)
        land = {'copper': {'top': ring, 'bottom': ring}, 'drilled': True, 'via': True, 'ref': None,
                'pin': None, 'net': 'GND', 'known': True, 'key': 'v', 'label': 'via', 'ids': {},
                'hole': True, 'at': (8, 10)}
        via = {'drilled': True, 'via': True, 'ref': None, 'pin': None, 'names': ['GND'], 'net': 'n',
               'layers': ['top', 'inner1', 'bottom'], 'shape': ring}

        def pads(outer, holes=(), net='GND', noted=False):
            area = {'layer': 'inner1', 'net': net, 'contours': [outer, *holes]}
            paths = [{'code': 'target.intent_flattened', 'paths': ['v/padstack/layers']}]
            notes = check.adapted_notes({'document': [],
                                         'circuit_json': paths if noted else []})
            found = check.pair_lands([land], [via])
            return check.compare_pads(*found, notes, [area]).result()['result']
        plane = corners(0, 0, 20, 20)
        self.assertEqual(pads(plane), 'right')
        self.assertEqual(pads(plane, [corners(9, 9, 10, 11)]), 'right')
        # An edge across the ring, a clearance into it, and the plane of another net.
        for outer, holes in ((corners(0, 0, 8.2, 20), ()),
                             (plane, [corners(8.3, 9, 10, 11)])):
            self.assertEqual(pads(outer, holes), 'wrong')
            self.assertEqual(pads(outer, holes, noted=True), 'noted')
        self.assertEqual(pads(plane, net='VCC'), 'wrong')

    def test_the_pieces_of_a_pad_of_no_part(self):
        # Neither side gives such a pad a part, and its two pieces are still one pad.
        shapes = [corners(0, 0, 1, 1), corners(2, 0, 3, 1)]
        land = {'copper': {'top': shapes}, 'drilled': False, 'via': False, 'ref': None,
                'pin': '1', 'net': 'GND'}
        pieces = [{'drilled': False, 'layers': ['top'], 'shape': [shape], 'ref': None,
                   'pin': '1', 'names': ['GND'], 'port': 'p'} for shape in shapes]
        [joined] = check.join_pieces([land], pieces)
        self.assertEqual((joined['pieces'], joined['shape']), (2, shapes))
        for change in ({'ref': 'R1'}, {'pin': '2'}, {'net': 'VCC'}):
            self.assertEqual(len(check.join_pieces([{**land, **change}], pieces)), 2, change)

    def test_an_empty_pad_number_is_a_value(self):
        self.assertEqual([check.named(n) for n in (None, '', '7')], ['missing', 'empty', '7'])
        land = {'key': '0', 'label': 'pad', 'copper': {}, 'ref': None, 'pin': '', 'net': None,
                'known': True}
        written = {'ref': None, 'names': [], 'net': None}
        for pin, wrong in [('', False), ('2', True), (None, True)]:
            cell = check.compare_nets([((land, None), {**written, 'pin': pin})], [], [],
                                      check.Notes([], False))
            self.assertEqual(bool(cell.wrong), wrong, pin)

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


class ReferenceTests(unittest.TestCase):
    """The elements of `written`, with ports that name their part, their layers, and their number
    as our writer states them, and one fault at a time."""

    def elements(self):
        elements = written()
        for e in elements:
            if e['type'] == 'source_port':
                e.update(source_component_id='s', name=e['source_port_id'][1:])
            if e['type'] == 'pcb_port':
                first = e['pcb_port_id'] == 'p1'
                e.update(pcb_component_id='p', layers=['top'] if first else ['top', 'bottom'],
                         x=5 if first else 8, y=10)
        return elements

    def wrong(self, elements):
        return check.compare_references(elements).wrong

    def test_a_file_that_agrees_with_itself(self):
        cell = check.compare_references(self.elements())
        self.assertEqual((cell.wrong, cell.compared), ([], 16))

    def test_each_fault_is_named(self):
        def change(kind, at=0, **fields):
            return lambda elements: [e for e in elements if e['type'] == kind][at].update(fields)

        def add(**fields):
            return lambda elements: elements.append(fields)

        def second_part(elements):
            elements += [{'type': 'source_component', 'source_component_id': 's9', 'name': 'R9'},
                         {'type': 'pcb_component', 'pcb_component_id': 'p9',
                          'source_component_id': 's9', 'center': {'x': 1, 'y': 1},
                          'layer': 'top'}]

        def other_part(kind, **fields):
            def fault(elements):
                second_part(elements)
                change(kind, **fields)(elements)
            return fault

        for name, fault, words in [
            ('a port that is not there', change('pcb_smtpad', pcb_port_id='p7'),
             "pcb_smtpad 1 at (5, 10) on top: pcb_port_id is 'p7', and no pcb_port has that ID"),
            ('a net that is not there', change('pcb_via', source_net_id='m'),
             "source_net_id is 'm', and no source_net has that ID"),
            ('a part that is not there', change('pcb_component', source_component_id='x'),
             "source_component_id is 'x', and no source_component has that ID"),
            ('a port of a trace that is not there',
             change('source_trace', connected_source_port_ids=['s1', 's2', 's3']),
             "connected_source_port_ids is 's3', and no source_port has that ID"),
            ('a pad on an empty part', change('pcb_smtpad', pcb_component_id=''),
             "pcb_component_id is '', and no pcb_component has that ID"),
            ('one ID twice', add(type='pcb_hole', pcb_hole_id='h', hole_shape='circle', x=1, y=2,
                                 hole_diameter=1),
             '2 elements have the pcb_hole_id h: at (30, 5) and at (1, 2)'),
            ('a net without an ID', add(type='source_net', name='VCC'),
             'source_net VCC: no source_net_id'),
            ('a pad on another part than its port', other_part('pcb_smtpad',
                                                              pcb_component_id='p9'),
             'pcb_smtpad 1 at (5, 10) on top: on part R9, and its port on part R1'),
            ('a port on another part than its source_port',
             other_part('source_port', source_component_id='s9'),
             'pcb_port p1 at (5, 10) on top: on part R1, and its source_port on part R9'),
            ('a pad of another number than its port', change('source_port', name='7'),
             'number 1, and its port is named 7'),
            ('a port on another layer than its pad', change('pcb_port', layers=['bottom']),
             'pcb_port p1 at (5, 10) on bottom: its pad is on top'),
            ('a port without a pad', change('pcb_smtpad', pcb_port_id=None),
             'pcb_port p1 at (5, 10) on top: no pad names it'),
            ('two ports of one source_port', change('pcb_port', at=1, source_port_id='s1'),
             '2 pcb_port elements have the source_port s1: at (5, 10) on top and at (8, 10)'),
            ('a part placed twice', add(type='pcb_component', pcb_component_id='p2',
                                        source_component_id='s', center={'x': 1, 'y': 2},
                                        layer='bottom'),
             'source_component R1: placed 2 times, expected once'),
            ('a part placed nowhere', add(type='source_component', source_component_id='s9',
                                          name='R9'),
             'source_component R9: placed 0 times, expected once'),
            ('a body of two parts', add(type='cad_component', cad_component_id='c',
                                        pcb_component_id='p', source_component_id='x'),
             'its pcb_component and its source_component are two parts'),
            ('a port listed twice', change('source_trace',
                                           connected_source_port_ids=['s1', 's2', 's2']),
             'lists the port s2 twice'),
            ('a trace on no net', change('source_trace', connected_source_net_ids=[]),
             'source_trace t: on 0 nets, expected 1'),
        ]:
            with self.subTest(name):
                elements = self.elements()
                fault(elements)
                found = self.wrong(elements)
                self.assertTrue(any(words in text for text in found), (words, found))

    def test_a_drawing_of_the_board_names_an_empty_part(self):
        line = {'type': 'pcb_silkscreen_line', 'pcb_component_id': '', 'layer': 'top', 'x1': 0,
                'y1': 0, 'x2': 1, 'y2': 0, 'stroke_width': 0.1}
        self.assertEqual(self.wrong(self.elements() + [line]), [])
        self.assertEqual(len(self.wrong(self.elements() + [{**line, 'pcb_component_id': 'q'}])), 1)

    def test_the_other_columns_are_still_compared(self):
        elements = self.elements()
        by_type(elements, 'pcb_smtpad')['pcb_port_id'] = 'p7'
        by_type(elements, 'pcb_copper_pour')['source_net_id'] = 'm'
        found = cells(source(), elements)
        self.assertEqual({name for name, cell in found.items() if cell['result'] == 'wrong'},
                         {'nets', 'areas', 'references'}, found)
        # Two elements of one ID are both compared.
        found = cells(source(), written() + [by_type(written(), 'pcb_via')])
        self.assertEqual({name for name, cell in found.items() if cell['result'] == 'wrong'},
                         {'nets', 'drills', 'pads', 'references'}, found)


class OutlineTests(unittest.TestCase):
    def test_the_note_on_a_cutout_of_the_document_explains_that_of_the_source(self):
        outline = corners(0, 0, 20, 10)
        source = {'board': '/boards/board', 'outline': outline, 'thickness': 1.6, 'layers': 2,
                  'cutouts': [{'key': f'/boards/board/boundary/holes/{i}',
                               'contour': corners(x, 2, x + 1, 5)}
                              for i, x in enumerate((30, 40))]}
        board = {'shape': 'polygon', 'outline': [xy(*p) for p in outline], 'width': 20,
                 'height': 10, 'center': xy(10, 5), 'thickness': 1.6, 'num_layers': 2}
        note = {'code': 'target.feature_dropped', 'paths': ['/boards/board/boundary/0/holes/1']}
        notes = check.adapted_notes({'document': [note], 'circuit_json': []})
        cell = check.compare_outline(source, {'board': board, 'cutouts': []}, notes).result()
        # The note names the second cutout only.
        self.assertEqual((cell['result'], len(cell['noted']), len(cell['wrong'])),
                         ('wrong', 1, 1), cell)
        self.assertIn('(30.5, 3.5)', cell['wrong'][0])


class SettingTests(unittest.TestCase):
    """The colors, material, plugged vias, stack, and rules of a board with a document."""

    AT = '/boards/b'

    def document(self):
        def color(*rgba):
            return {'rgba': [*rgba, 1.0]}
        via = {'position': xy(3, 4), 'fill': 'plugged'}
        return {'boards': {'b': {
            'layers': {'top': {'kind': 'copper', 'side': 'top'}, 'core': {'kind': 'dielectric'}},
            'appearance': {'solder_mask': {'top': color(0, 0.5, 0), 'bottom': color(0, 0.5, 0)},
                           'silkscreen': {'top': {'source': 'White'}}},
            'stackup': {'strata': [{'layer': 'top', 'material': 'Copper'},
                                   {'layer': 'core', 'material': 'FR-4'}]},
            'vias': {'v1': via, 'v2': {**via, 'position': xy(6, 4)}},
            'rules': {'usual': {'scope': [{'type': 'all'}],
                                'constraint': {'type': 'track_width', 'preferred': 0.2}}}}}}

    @staticmethod
    def element(**more):
        # 0.5 of 255 steps is 127.5, and the half goes up to 128, which is 80 in hex.
        return {'type': 'pcb_board', 'solder_mask_color': '#008000', 'silkscreen_color': 'White',
                'material': 'fr4', 'default_via_plugged': True,
                'default_nominal_trace_width': 0.2, **more}

    def cell(self, document=None, element=None, *paths):
        cell = check.Cell()
        check.compare_settings(cell, document or self.document(),
                               [self.element() if element is None else element], noted(*paths))
        return cell

    def test_a_board_that_says_the_same(self):
        cell = self.cell()
        self.assertEqual((cell.wrong, cell.noted), ([], []))
        # Three colors, one material, two vias, and one rule.
        self.assertEqual(cell.compared, 7)

    def test_each_wrong_field_is_told_with_both_values(self):
        for field, value, text in (
                ('solder_mask_color', '#ff0000', 'the color of the solder mask on side top is '
                 '#ff0000, expected #008000'),
                ('silkscreen_color', None, 'the color of the silkscreen on side top is not in the '
                 'file, expected White'),
                ('material', 'flex', "the material of sheet 2 of the stack is 'FR-4', and the "
                 'file has flex'),
                ('default_via_plugged', None, '2 via(s) are filled, one at (3, 4) is plugged: not '
                 'in the file'),
                ('default_nominal_trace_width', 0.3, '1 rule(s) for track widths, one is usual '
                 '(preferred 0.200 mm): not in the file')):
            with self.subTest(field):
                self.assertIn(text, self.cell(None, self.element(**{field: value})).wrong)

    def test_a_field_that_the_board_does_not_state_is_wrong(self):
        bare = {'boards': {'b': {'layers': {}}}}
        self.assertEqual(self.cell(bare).wrong, [
            'the color of the solder mask is #008000, which the board does not state',
            'the color of the silkscreen is White, which the board does not state',
            'the material of the board is fr4, which no sheet of its stack states',
            'the file says that every via is plugged, and the board has none',
            'the usual track width is 0.200 mm, and no rule for all tracks states it alone'])
        self.assertEqual(self.cell(bare, {'type': 'pcb_board'}).wrong, [])

    def test_a_note_explains_only_what_it_names(self):
        document = self.document()
        board = document['boards']['b']
        board['appearance']['solder_mask']['bottom'] = {'rgba': [0, 0, 1, 0.5]}
        board['appearance']['surface_finish'] = {'source': 'ENIG'}
        board['stackup']['strata'][1].update(thickness=1.5, dielectric_constant=4.5)
        board['rules']['gap'] = {'scope': [{'type': 'all'}],
                                 'constraint': {'type': 'clearance', 'min': 0.15}}
        board['rules']['usual']['constraint']['min'] = 0.1
        board['netclasses'] = {'power': {'track_width': 1.0}}
        board['differential_pairs'] = {'usb': {'positive': 'p', 'negative': 'n'}}
        losses = {
            'appearance/solder_mask/bottom': 'the color of the solder mask on side bottom is '
                                             '#008000, expected #0000ff80',
            'appearance/surface_finish': 'the surface finish is not in the file',
            'stackup/strata/1/thickness': 'sheet 2 of the stack: thickness 1.5 not in the file',
            'stackup/strata/1/dielectric_constant': 'sheet 2 of the stack: dielectric constant 4.5 '
                                                    'not in the file',
            'rules/gap': '1 rule(s) for clearance, one is gap (min 0.150 mm): not in the file',
            'rules/usual/constraint/min': 'the rule usual for track widths: min 0.100 mm not in '
                                          'the file',
            'netclasses': '1 net class(es), one is power: not in the file',
            'differential_pairs': '1 differential pair(s), one is usb: not in the file'}
        every = [f'{self.AT}/{path}' for path in losses]
        cell = self.cell(document, None, *every)
        # The two fields of the sheet are one difference.
        self.assertEqual((cell.wrong, len(cell.noted)), ([], 7), cell.noted)
        for path, text in losses.items():
            with self.subTest(path):
                rest = [p for p in every if p != f'{self.AT}/{path}']
                self.assertEqual(self.cell(document, None, *rest).wrong, [text])
        # A note on the whole board, its rules, or its look names none of them.
        broad = [self.AT, f'{self.AT}/rules', f'{self.AT}/appearance', f'{self.AT}/stackup']
        self.assertEqual(len(self.cell(document, None, *broad).wrong), 7)

    def test_vias_that_are_not_all_plugged(self):
        document = self.document()
        vias = document['boards']['b']['vias']
        del vias['v2']['fill']
        self.assertEqual(self.cell(document).wrong, [
            'the file says that every via is plugged, and the one at (6, 4) is not'])
        silent = self.element(default_via_plugged=None)
        self.assertEqual(self.cell(document, silent).wrong, [
            '1 via(s) are filled, one at (3, 4) is plugged: not in the file'])
        for path in ('vias/v1/fill', 'vias/v1'):
            cell = self.cell(document, silent, f'{self.AT}/{path}')
            self.assertEqual((cell.wrong, len(cell.noted)), ([], 1), path)

    def test_two_rules_for_the_usual_width(self):
        document = self.document()
        rules = document['boards']['b']['rules']
        rules['other'] = rules['usual']
        self.assertEqual(self.cell(document).wrong, [
            'the usual track width is 0.200 mm, and 2 rules state it'])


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

    def test_drawings_on_copper_are_tracks_and_areas_on_no_net(self):
        # CC0: this original test board is dedicated to the public domain.
        # A 3 mm line, 0.5 mm wide, and a 2 x 2 mm square, both drawn on the top.
        def drawn():
            board, elements = source(), written()
            board['board']['graphics'] = [
                {'Line': {'layer': 1, 'from': {'x': 1, 'y': 2}, 'to': {'x': 4, 'y': 2},
                          'width': 0.5, 'owner': None}},
                {'Area': {'layer': 1, 'contour': lines(corners(36, 1, 38, 3)), 'holes': [],
                          'owner': None}}]
            elements.append({'type': 'pcb_trace', 'route': [
                {'route_type': 'wire', 'x': x, 'y': 2, 'layer': 'top', 'width': 0.5}
                for x in (1, 4)]})
            elements.append({'type': 'pcb_copper_pour', 'pcb_copper_pour_id': 'g',
                             'shape': 'polygon', 'layer': 'top',
                             'points': points(corners(36, 1, 38, 3))})
            return board, elements

        board, elements = drawn()
        found = cells(board, elements)
        self.assertEqual(found['tracks']['result'], 'right')
        self.assertEqual(found['areas']['result'], 'right')
        self.assertEqual(cells(board, elements[:-2] + elements[-1:])['tracks']['result'], 'wrong')
        self.assertEqual(cells(board, elements[:-1])['areas']['result'], 'wrong')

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

    def test_two_equal_lines_each_have_their_own_edges(self):
        # At every corner, the edges of the other line lead back too.
        points = [(0, 0), (3, 0), (3, 1), (5, 1), (5, 4)]
        edges = [(a, b, 'top', 0.2, None) for a, b in zip(points, points[1:])] * 2
        lines = [{'points': points, 'layer': 'top'}] * 2
        found, left = check.match_edges(lines, edges, lambda edge, line: True)
        self.assertEqual(([state for _, state in found], left), (['whole'] * 2, []))
        found, left = check.match_edges(lines, edges[1:], lambda edge, line: True)
        self.assertEqual(sorted(state for _, state in found), ['missing', 'whole'])
        # A line that turns around goes back over its own edges.
        there = {'points': [(0, 0), (3, 0), (0, 0)], 'layer': 'top'}
        found, left = check.match_edges([there], [((0, 0), (3, 0), 'top', 0.2, None)] * 2,
                                        lambda edge, line: True)
        self.assertEqual(left, [])

    def test_tracks_shorter_than_the_tolerance_keep_their_own_edges(self):
        # At (4, 2), where two tracks meet: one of 0.0008 mm, and one of nearly no
        # length. (One of no length at all is a dot, not a track.)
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
            add(board, elements, 4.0000001)
            if first:
                board['board']['copper'].reverse()
                elements[-3:] = elements[-3:][::-1]
            found = cells(board, elements)['tracks']
            self.assertEqual((found['result'], found['compared']), ('right', 4), found)
            for i in (-1, -2, -3):
                less = elements[:len(elements) + i] + elements[len(elements) + i + 1:]
                self.assertEqual(cells(board, less)['tracks']['result'], 'wrong', i)

    def test_a_track_that_a_note_leaves_out_takes_no_edge_first(self):
        board, elements = self.fixture()
        at = len(board['board']['copper'])
        for end in (4.0000001, 4.000001):
            board['board']['copper'].append({'Track': {
                'from': {'x': 4, 'y': 2}, 'to': {'x': end, 'y': 2},
                'layer': 1, 'width': 0.5, 'net': 'GND'}})
        elements.append({'type': 'pcb_trace', 'source_trace_id': 't', 'route': [
            {'route_type': 'wire', 'x': x, 'y': 2, 'layer': 'top', 'width': 0.5}
            for x in (4, 4.000001)]})
        for left_out in (at, at + 1):
            found = cells(board, elements, f'/copper/{left_out}')['tracks']
            self.assertEqual(found['result'], 'noted', found)
        self.assertEqual(cells(board, elements)['tracks']['result'], 'wrong')

    def test_two_arcs_that_meet_keep_their_own_chords(self):
        # Quarter circles of 0.4 mm, both down from (4, 2). Their first chords are equally long
        # and end 0.0008 mm apart.
        board, elements = self.fixture()
        del board['board']['copper'][-2:], elements[-1]
        for x, start, end in ((4.4, 180, 270), (3.6, 270, 360)):
            board['board']['copper'].append({'TrackArc': {
                'center': {'x': x, 'y': 2}, 'radius': 0.4, 'start_deg': start, 'end_deg': end,
                'layer': 1, 'width': 0.5, 'net': 'GND'}})
            elements.append({'type': 'pcb_trace', 'source_trace_id': 't', 'route': [
                {'route_type': 'wire', 'x': a, 'y': b, 'layer': 'top', 'width': 0.5}
                for a, b in check.arc(x, 2, 0.4, start, 90)]})
        for _ in range(2):
            self.assertEqual(cells(board, elements)['tracks']['result'], 'right')
            elements[-2:] = elements[-2:][::-1]

    def test_only_an_exact_missing_object_note_applies(self):
        board, elements = self.fixture()
        paths = ['/copper/5', '/copper/6']
        self.assertEqual(cells(board, elements[:-1], *paths)['tracks']['result'], 'noted')
        self.assertEqual(cells(board, elements[:-1], '/copper')['tracks']['result'], 'wrong')

    def test_a_line_that_is_found_by_its_place_alone_is_wrong_only_when_it_differs(self):
        line = {'layer': 'top', 'width': 0.2, 'net': None, 'points': [(0, 0), (3, 0)]}
        edge = ((0, 0), (3, 0), 'top', 0.2, [])
        self.assertIsNone(check.loose_text(line, [edge]))
        self.assertEqual(check.loose_text(line, [edge, (*edge[:3], 0.3, [])]),
                         '0.3 mm wide, expected 0.2 mm wide')
        board, elements = self.fixture()
        match, calls = check.match_edges, []

        def nothing_at_first(lines, edges, same, matched=None):
            calls.append(len(lines))
            if len(calls) == 1:
                return [(line, 'missing') for line in lines], list(range(len(edges)))
            return match(lines, edges, same, matched)
        for width, wrong in ((0.5, []), (0.6, [
                f'track on top from ({x}, 2) to (4, {y}), 0.5 mm wide, on net GND: 0.6 mm wide, '
                'expected 0.5 mm wide' for x, y in ((1, 2), (4, 5))])):
            calls.clear()
            for point in elements[-1]['route']:
                point['width'] = width
            with mock.patch.object(check, 'match_edges', nothing_at_first):
                cell = check.compare_tracks(check.source_board(board)['tracks'], elements,
                                            check.Notes([], True))
            self.assertEqual((sorted(cell.wrong), calls), (wrong, [2, 2]))

    def test_the_style_of_a_line_on_copper_needs_its_note(self):
        line = {'key': '/graphics/0', 'layer': 'top', 'net': None, 'known': True, 'width': 0.5,
                'points': [(1, 2), (4, 2)], 'style': 'dotted'}
        trace = {'type': 'pcb_trace', 'route': [
            {'route_type': 'wire', 'x': x, 'y': 2, 'layer': 'top', 'width': 0.5} for x in (1, 4)]}
        for path, wrong in (
                ('/graphics/0/stroke/style', []),
                ('/graphics/0/owner', ['track on top from (1, 2) to (4, 2), 0.5 mm wide, on net '
                                       'none: solid, expected dotted lines'])):
            notes = check.Notes([('target.feature_dropped', path)], True)
            self.assertEqual(check.compare_tracks([line], [trace], notes).wrong, wrong)


class SilkscreenTests(unittest.TestCase):
    """The shapes are those of our CC0 board `overlay-region-fill` on the top, with the numbers of
    its README.txt, and a line, a quarter circle, a circle, and a text."""
    TURNED = [(35 + a, 21 + b) for a, b in
              (check.turned(x, y, 30) for x, y in corners(-3, -2, 3, 2))]
    DRAWN = '/boards/board/graphics/graphic-'

    def fixture(self):
        board, elements = source(), written()
        layers = board['board']['layers']
        layers += [layer('Silkscreen', 'Top'), layer('Silkscreen', 'Bottom'),
                   layer('SolderMask', 'Top')]

        def area(contour, on=4):
            return {'Area': {'layer': on, 'contour': contour, 'holes': [], 'owner': None}}

        def around(start, end):
            return {'Arc': {'layer': 5, 'center': {'x': 8, 'y': 8}, 'radius': 2.0, 'width': 0.2,
                            'start_deg': start, 'end_deg': end, 'owner': None}}
        board['board']['graphics'] = [
            area(lines([(5, 18), (15, 18), (13, 25), (7, 25)])),
            area(lines(corners(20, 19, 26, 23))),
            area(lines(self.TURNED)),
            {'Line': {'layer': 4, 'from': {'x': 1, 'y': 2}, 'to': {'x': 4, 'y': 2}, 'width': 0.5,
                      'owner': None}},
            around(0.0, 90.0),
            around(0.0, 0.0),
            # Not a silkscreen layer.
            area(lines(corners(0, 0, 1, 1)), 6)]
        board['board']['texts'] = [{'layer': 5, 'content': 'R1', 'height': 1.5,
                                    'at': {'x': 25.0, 'y': 10.0}},
                                   {'layer': 4, 'content': ' ', 'height': 1.5,
                                    'at': {'x': 2.0, 'y': 2.0}}]

        def rect(x, y, turn):
            return {'type': 'pcb_silkscreen_rect', 'layer': 'top', 'center': {'x': x, 'y': y},
                    'width': 6, 'height': 4, 'ccw_rotation': turn, 'stroke_width': 0,
                    'is_filled': True, 'has_stroke': False}
        elements += [
            rect(23, 21, 0), rect(35, 21, 30),
            {'type': 'pcb_silkscreen_line', 'layer': 'top', 'x1': 4, 'y1': 2, 'x2': 1, 'y2': 2,
             'stroke_width': 0.5},
            {'type': 'pcb_silkscreen_path', 'layer': 'bottom', 'stroke_width': 0.2,
             'route': points(check.arc(8, 8, 2, 0, 90))},
            {'type': 'pcb_silkscreen_circle', 'layer': 'bottom', 'center': {'x': 8, 'y': 8},
             'radius': 2, 'stroke_width': 0.2, 'is_filled': False},
            {'type': 'pcb_silkscreen_text', 'layer': 'bottom', 'text': 'R1', 'font_size': 1.5,
             'anchor_position': {'x': 25, 'y': 10}}]
        return board, elements

    def silk(self, board, elements, *paths):
        return cells(board, elements, *paths)['silkscreen']

    def test_every_drawing_is_there_or_noted(self):
        found = self.silk(*self.fixture(), self.DRAWN + '0')
        self.assertEqual((found['result'], found['compared']), ('noted', 7), found)
        self.assertEqual(found['noted'], ['area on top at (10, 21.5) is missing: '
                                          'a drawn shape of 10.000 x 7.000 mm'])
        # Only the note at the drawing itself explains it, and only when it says "left out".
        for path in ('/graphics', self.DRAWN + '0/filled', self.DRAWN + '1'):
            self.assertEqual(self.silk(*self.fixture(), path)['result'], 'wrong', path)
        board, elements = self.fixture()
        notes = {'document': [], 'circuit_json': [
            {'code': 'geometry.approximated', 'paths': [self.DRAWN + '0']}]}
        found = check.compare(check.source_board(board), elements, check.adapted_notes(notes))
        self.assertEqual(found['silkscreen']['result'], 'wrong')

    def test_each_fault_is_wrong(self):
        def change(kind, **fields):
            return lambda elements: by_type(elements, 'pcb_silkscreen_' + kind).update(fields)

        def remove(kind):
            return lambda elements: elements.remove(by_type(elements, 'pcb_silkscreen_' + kind))

        def double(kind):
            return lambda elements: elements.append(by_type(elements, 'pcb_silkscreen_' + kind))

        def shorten(elements):
            by_type(elements, 'pcb_silkscreen_path')['route'].pop()

        def outline(elements):
            # The edge of the area without a fill, as a stroke of no width.
            elements.append({'type': 'pcb_silkscreen_path', 'layer': 'top', 'stroke_width': 0,
                             'route': points([(5, 18), (15, 18)])})
        place = {'x': 25.002, 'y': 10}
        faults = {
            'line side': change('line', layer='bottom'),
            'line width': change('line', stroke_width=0.502),
            'line place': change('line', y1=2.002),
            'no line': remove('line'),
            'two lines': double('line'),
            'arc side': change('path', layer='top'),
            'arc width': change('path', stroke_width=0.198),
            'arc end': shorten,
            'no arc': remove('path'),
            'two arcs': double('path'),
            'circle side': change('circle', layer='top'),
            'circle size': change('circle', radius=2.002),
            'circle width': change('circle', stroke_width=0.202),
            'circle fill': change('circle', is_filled=True),
            'no circle': remove('circle'),
            'two circles': double('circle'),
            'area side': change('rect', layer='bottom'),
            'area size': change('rect', width=6.003),
            'area turn': change('rect', ccw_rotation=0.1),
            'area fill': change('rect', is_filled=False),
            'area edge': change('rect', has_stroke=True),
            'no area': remove('rect'),
            'two areas': double('rect'),
            'outline': outline,
            'text side': change('text', layer='top'),
            'text place': change('text', anchor_position=place),
            'text height': change('text', font_size=1.502),
            'text words': change('text', text='R2'),
            'no text': remove('text'),
            'two texts': double('text'),
        }
        for name, fault in faults.items():
            with self.subTest(name):
                board, elements = self.fixture()
                fault(elements)
                found = self.silk(board, elements, self.DRAWN + '0')
                self.assertEqual(found['result'], 'wrong', found)

    def test_a_note_about_something_that_is_there_is_wrong(self):
        for path in [self.DRAWN + str(i) for i in range(1, 6)] + ['/boards/board/texts/text-0']:
            with self.subTest(path):
                found = self.silk(*self.fixture(), self.DRAWN + '0', path)
                self.assertEqual(len(found['wrong']), 1, found)
                self.assertIn('is there, but a note says that it is left out', found['wrong'][0])
        # A field that is lost does not make the drawing untrue.
        found = self.silk(*self.fixture(), self.DRAWN + '0', self.DRAWN + '3/owner')
        self.assertEqual(found['result'], 'noted')

    def test_equal_drawings_count_one_by_one(self):
        board, elements = self.fixture()
        graphics = board['board']['graphics']
        graphics += graphics[1:6]
        self.assertEqual(self.silk(board, elements, self.DRAWN + '0')['result'], 'wrong')
        elements += [e for e in elements if e['type'].startswith('pcb_silkscreen_')
                     and e['type'] != 'pcb_silkscreen_text' and e['type'] != 'pcb_silkscreen_rect']
        elements += [e for e in elements if e['type'] == 'pcb_silkscreen_rect']
        self.assertEqual(self.silk(board, elements, self.DRAWN + '0')['result'], 'noted')

    def holed(self):
        """A square of 10 mm with a square hole of 6 mm, and the four rectangles around it."""
        board, elements = self.fixture()
        board['board']['graphics'].append({'Area': {
            'layer': 4, 'contour': lines(corners(0, 30, 10, 40)),
            'holes': [lines(corners(2, 32, 8, 38))], 'owner': None}})

        def rect(x, y, width, height):
            return {'type': 'pcb_silkscreen_rect', 'layer': 'top', 'center': {'x': x, 'y': y},
                    'width': width, 'height': height, 'stroke_width': 0, 'is_filled': True,
                    'has_stroke': False}
        around = [rect(5, 31, 10, 2), rect(1, 35, 2, 6), rect(9, 35, 2, 6), rect(5, 39, 10, 2)]
        return board, elements, around, rect

    def test_rectangles_around_a_hole_are_the_area(self):
        board, elements, around, _ = self.holed()
        found = self.silk(board, elements + around, self.DRAWN + '0')
        self.assertEqual((found['result'], found['compared']), ('noted', 8), found)
        self.assertEqual(found['noted'], ['area on top at (10, 21.5) is missing: '
                                          'a drawn shape of 10.000 x 7.000 mm'])

    def test_a_filled_hole_is_wrong(self):
        board, elements, around, rect = self.holed()
        for name, drawn in (('one square', [rect(5, 35, 10, 10)]),
                            ('a filled hole', around + [rect(5, 35, 6, 6)])):
            with self.subTest(name):
                found = self.silk(board, elements + drawn, self.DRAWN + '0')
                self.assertEqual(found['result'], 'wrong', found)

    def test_a_missing_area_with_a_hole_needs_its_note(self):
        board, elements, around, _ = self.holed()
        for drawn in ([], around[:3]):
            found = self.silk(board, elements + drawn, self.DRAWN + '0')
            self.assertEqual(found['result'], 'wrong', found)
        found = self.silk(board, elements, self.DRAWN + '0', self.DRAWN + '7')
        self.assertEqual(found['result'], 'noted', found)

    def strips(self, bound, narrower=0.0):
        """The trapezoid of the fixture, 7 mm high, as 100 level strips, with a note of `bound`."""
        board, elements = self.fixture()
        for i in range(100):
            y = 18 + 0.07 * (i + 0.5)
            width = 10 - 4 * (y - 18) / 7 - narrower
            elements.append({'type': 'pcb_silkscreen_rect', 'layer': 'top',
                             'center': {'x': 10, 'y': y}, 'width': width, 'height': 0.07,
                             'stroke_width': 0, 'is_filled': True, 'has_stroke': False})
        said = [] if bound is None else [{'code': 'geometry.approximated',
                                          'paths': [self.DRAWN + '0'], 'error_bound': bound}]
        notes = {'document': [], 'circuit_json': said}
        found = check.compare(check.source_board(board), elements, check.adapted_notes(notes))
        return found['silkscreen']

    def test_strips_within_the_bound_of_their_note_are_right(self):
        found = self.strips(0.035)
        self.assertEqual((found['result'], found['compared']), ('right', 7), found)

    def test_strips_beyond_the_bound_of_their_note_are_wrong(self):
        # A bound that is smaller than the strips are, and strips that are 0.2 mm too narrow.
        for bound, narrower in ((0.001, 0.0), (0.035, 0.2)):
            with self.subTest(bound=bound, narrower=narrower):
                found = self.strips(bound, narrower)
                self.assertEqual(found['result'], 'wrong', found)

    def test_strips_without_a_note_are_wrong(self):
        found = self.strips(None)
        self.assertEqual(found['result'], 'wrong', found)

    def test_a_path_written_in_part_names_the_missing_piece(self):
        board, elements = self.fixture()
        corner = {'segments': lines([(1, 5), (4, 5), (4, 7)])['segments'][:2]}
        board['board']['graphics'] = [{'Path': {'layer': 4, 'contour': corner, 'width': 0.5,
                                                'owner': None}}]
        board['board']['texts'] = []
        elements = written() + [
            {'type': 'pcb_silkscreen_path', 'layer': 'top', 'stroke_width': 0.5,
             'route': points(ends)} for ends in ([(1, 5), (4, 5)], [(4, 5), (4, 7)])]
        self.assertEqual(self.silk(board, elements)['result'], 'right')
        piece = self.DRAWN + '0/geometry/path/1'
        self.assertEqual(self.silk(board, elements[:-1], piece)['result'], 'noted')
        for path in (self.DRAWN + '0', self.DRAWN + '0/geometry/path/0'):
            self.assertEqual(self.silk(board, elements[:-1], path)['result'], 'wrong', path)
        self.assertEqual(self.silk(board, elements[:-2], self.DRAWN + '0')['result'], 'noted')

    def test_a_circle_may_be_drawn_in_other_ways(self):
        board, elements = self.fixture()
        halves = [{'Arc': {'center': {'x': 8, 'y': 8}, 'radius': 2.0, 'start_deg': a, 'end_deg': b,
                           'clockwise': True}} for a, b in ((180.0, 0.0), (0.0, 180.0))]
        board['board']['graphics'][5] = {'Path': {'layer': 5, 'contour': {'segments': halves},
                                                  'width': 0.2, 'owner': None}}
        self.assertEqual(self.silk(board, elements, self.DRAWN + '0')['result'], 'noted')
        ring = by_type(elements, 'pcb_silkscreen_circle')
        elements.remove(ring)
        elements += [{'type': 'pcb_silkscreen_path', 'layer': 'bottom', 'stroke_width': 0.2,
                      'route': points(check.arc(8, 8, 2, start, 180))} for start in (0, 180)]
        self.assertEqual(self.silk(board, elements, self.DRAWN + '0')['result'], 'noted')

    def test_an_area_given_as_several_drawings(self):
        # Two squares that touch at (12, 2), as one contour, and only the first one is written.
        board, elements = self.fixture()
        both = lines([(10, 0), (12, 0), (12, 4), (14, 4), (14, 2), (10, 2)])
        board['board']['graphics'], board['board']['texts'] = [
            {'Area': {'layer': 4, 'contour': both, 'holes': [], 'owner': None}}], []

        def square(x, y):
            return {'type': 'pcb_silkscreen_rect', 'layer': 'top', 'center': {'x': x, 'y': y},
                    'width': 2, 'height': 2, 'stroke_width': 0, 'is_filled': True}
        first, second = square(11, 1), square(13, 3)
        self.assertEqual(self.silk(board, written() + [first, second])['result'], 'right')
        part = self.DRAWN + '0-part-2'
        self.assertEqual(self.silk(board, written() + [first], part)['result'], 'noted')
        self.assertEqual(self.silk(board, written() + [first])['result'], 'wrong')
        self.assertEqual(self.silk(board, written(), part)['result'], 'wrong')

    def test_what_we_do_not_know_breaks_the_check(self):
        board, elements = self.fixture()
        with self.assertRaises(check.ParseError):
            self.silk(board, elements + [{'type': 'pcb_silkscreen_star', 'layer': 'top'}])


def table(tag, words):
    """A font table that holds these 16-bit numbers at these places, and nothing else."""
    data = bytearray(78)
    for at, number in words.items():
        data[at:at + 2] = number.to_bytes(2, 'big')
    return tag, bytes(data)


def font_file(units, ascent, descent):
    tables = [table(b'head', {18: units}), table(b'OS/2', {74: ascent, 76: descent})]
    directory, body = b'', b''
    for tag, data in tables:
        at = 12 + 16 * len(tables) + len(body)
        directory += tag + bytes(4) + at.to_bytes(4, 'big') + len(data).to_bytes(4, 'big')
        body += data
    return b'\0\1\0\0' + len(tables).to_bytes(2, 'big') + bytes(6) + directory + body


class TrueTypeTextTests(unittest.TestCase):
    """The rule of docs/neutral-format/adapters.md: a height is the font's Windows cell."""
    TEXT = {'at': {'x': 10.0, 'y': 10.0}, 'height': 1.0, 'rotation_deg': 0.0, 'content': 'RB',
            'line_pitch': None, 'anchor': {'horizontal': 'Left', 'vertical': 'Baseline'},
            'font': {'TrueType': {'name': 'DejaVu Sans Mono', 'bold': False, 'italic': False}}}
    # The numbers of DejaVu Sans Mono.
    FONTS = [{'family': 'dejavu sans mono', 'bold': False, 'italic': False,
              'data': list(font_file(2048, 1901, 483))}]

    def test_size_and_place(self):
        size = 2048 / 2384 / check.KICAD_EM_PER_SIZE
        # R and B stand on the line at the bottom of their ink, so the anchor is the place.
        found = check.placed_text(self.TEXT, self.FONTS)
        self.assertAlmostEqual(found['height'], 0.614043, delta=0.000001)
        self.assertEqual(found['at'], (10.0, 10.0))
        # The g of Circuit JSON's font reaches 0.211631 of its size under that line.
        low = {**self.TEXT, 'content': 'Rg'}
        found = check.placed_text(low, self.FONTS)
        self.assertAlmostEqual(found['at'][1], 10.0 - 0.211631 * size)
        turned = check.placed_text({**low, 'rotation_deg': 90.0}, self.FONTS)
        self.assertAlmostEqual(turned['at'][0], 10.0 + 0.211631 * size)
        self.assertAlmostEqual(turned['at'][1], 10.0)

    def test_a_knockout_keeps_the_place_by_its_bottom(self):
        size = 2048 / 2384 / check.KICAD_EM_PER_SIZE
        found = check.placed_text({**self.TEXT, 'knockout': True}, self.FONTS)
        self.assertAlmostEqual(found['at'][1], 10.0 - 0.17 * size)

    def test_a_stroke_text_stands_on_its_pen_line(self):
        text = {**self.TEXT, 'content': 'TEST', 'height': 2.0,
                'font': {'Stroke': {'width': 0.2, 'font': 'Default'}}}
        # README.txt of one-text: half a pen of 0.09 left, and the S reaches 0.012244 lower.
        found = check.placed_text(text, [])
        self.assertAlmostEqual(found['at'][0], 9.91)
        self.assertAlmostEqual(found['at'][1], 9.885512)
        mirrored = check.placed_text({**text, 'mirrored': True}, [])
        self.assertAlmostEqual(mirrored['at'][0], 10.09)
        for unmoved in ({'content': ' T'}, {'content': 'T\nT'}, {'content': 'T\u03a9'}):
            self.assertEqual(check.placed_text({**text, **unmoved}, [])['at'], (10.0, 10.0))
        drawn = check.placed_text({**text, 'rotation_deg': 90.0}, [], ('mechanical', 'top'))
        self.assertEqual(drawn['at'], (10.0, 10.0))

    def test_the_old_place_is_reported(self):
        stroke = {**self.TEXT, 'font': {'Stroke': {'width': 0.1, 'font': 'Default'}}}
        for text in (stroke, {**self.TEXT, 'content': 'Rg'}):
            placed = check.placed_text(text, self.FONTS)
            source = {'key': '/boards/board/texts/text-0', 'group': 0, 'part': '',
                      'side': 'top', 'text': text['content'], **placed}
            # The converter used to write a stroke text at the source's point, and a TrueType
            # text 0.17 of its size below it.
            old = (10.0, 10.0 if 'Stroke' in text['font'] else 10.0 - 0.17 * placed['height'])
            for at, clean in ((placed['at'], True), (old, False)):
                element = {'type': 'pcb_silkscreen_text', 'layer': 'top', 'text': text['content'],
                           'anchor_position': {'x': at[0], 'y': at[1]},
                           'font_size': placed['height']}
                cell = check.compare_silk([], [source], [element], check.Notes([], False))
                self.assertEqual(not cell.wrong, clean, cell.wrong)

    def test_without_the_file(self):
        found = check.placed_text(self.TEXT, [])
        self.assertAlmostEqual(found['height'], 0.819 / check.KICAD_EM_PER_SIZE, delta=0.000001)
        self.assertIsNone(check.em_per_height(b'no font'))

    def test_what_does_not_move(self):
        lines_ = check.placed_text({**self.TEXT, 'content': 'R\nB'}, self.FONTS)
        self.assertEqual(lines_['at'], (10.0, 10.0))
        kicad = check.placed_text({**self.TEXT, 'line_pitch': 1.61}, self.FONTS)
        self.assertEqual((kicad['at'], kicad['height']), ((10.0, 10.0), 1.0))


class LetterSizeTests(unittest.TestCase):
    """The rule of docs/neutral-format/adapters.md, "How large a text is in Circuit JSON"."""

    def size(self, content, capital, length, today, truetype=False, block=None):
        letters = {'capital': capital, 'length': length, 'block': block}
        return check.letter_size(today, truetype, letters, content)

    def test_default_keeps_the_height(self):
        # one-text: "TEST", 2 mm high, its pen lines 7.331 long.
        self.assertAlmostEqual(self.size('TEST', 2.0, 7.331, 2.0), 2.949966, delta=0.000001)

    def test_sans_serif_keeps_the_length(self):
        # all-features: "Sans", 0.7 mm high and 2.1262 long in Altium's Gerber.
        self.assertAlmostEqual(self.size('Sans', 0.7, 2.1262, 0.7), 2.1262 * 1.095 / 2.509751,
                               delta=0.000001)

    def test_truetype_is_measured_ink_to_ink(self):
        # one-dejavu-text: capitals 1.252517 high, the ink 5.936 long.
        found = self.size('DejaVu', 1.252517, 5.936, 1.228086, truetype=True)
        self.assertAlmostEqual(found, 5.936 * 1.095 / (3.905817 + 0.09), delta=0.000001)

    def test_kicad_stroke(self):
        # docs/kicad-text-metrics.md: an H 1 mm high is 0.5714 wide.
        self.assertAlmostEqual(self.size('H', 1.0, 0.5714, 1.0), 0.5714 * 1.095 / 0.468262,
                               delta=0.000001)

    def test_without_widths_and_never_smaller(self):
        self.assertAlmostEqual(self.size('T\u03a9', 2.0, None, 2.0), 2.949966, delta=0.000001)
        self.assertEqual(self.size('Sans', 0.7, 0.5, 0.7), 0.7)
        self.assertAlmostEqual(self.size('E\nTE', 1.0, None, 1.0, block=2.6),
                               2.6 / (0.677974 + 1.152), delta=0.000001)

    def test_a_source_text_with_measures_gets_that_size(self):
        text = {'at': {'x': 10.0, 'y': 10.0}, 'height': 2.0, 'rotation_deg': 0.0,
                'content': 'TEST', 'anchor': {'horizontal': 'Left', 'vertical': 'Baseline'},
                'font': {'Stroke': {'width': 0.2, 'font': 'Default'}},
                'letters': {'capital': 2.0, 'length': 7.331, 'block': None}}
        found = check.placed_text(text, [])
        self.assertAlmostEqual(found['height'], 2.949966, delta=0.000001)
        self.assertAlmostEqual(found['at'][0], 9.867252, delta=0.000001)
        self.assertAlmostEqual(found['at'][1], 9.831132, delta=0.000001)


class CornerTests(unittest.TestCase):
    """Two square holes of one area that cross, in a plane of 10 x 10."""

    OUTLINE = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
    FIRST = [(2.0, 2.0), (2.0, 4.0), (4.0, 4.0), (4.0, 2.0)]
    # Its corner (3.999, 3.0) lies 0.001 inside the first hole.
    SECOND = [(3.999, 3.0), (3.999, 5.0), (6.0, 5.0), (6.0, 3.0)]
    # The two as one hole: the corners are those where they cross.
    JOINED = [(2.0, 2.0), (2.0, 4.0), (3.999, 4.0), (3.999, 5.0), (6.0, 5.0), (6.0, 3.0),
              (4.0, 3.0), (4.0, 2.0)]

    def test_a_corner_inside_another_hole_is_no_corner_of_the_copper(self):
        crossing = [{'contours': [self.OUTLINE, self.FIRST, self.SECOND]}]
        joined = [{'contours': [self.OUTLINE, self.JOINED]}]
        self.assertIsNone(check.lost_corner(crossing, joined, 0.0005))
        self.assertTrue(check.buried((3.999, 3.0), check.Rings(crossing[0]['contours']), 2))
        self.assertFalse(check.buried((6.0, 3.0), check.Rings(crossing[0]['contours']), 2))

    def test_a_missing_corner_is_still_found(self):
        crossing = [{'contours': [self.OUTLINE, self.FIRST, self.SECOND]}]
        first_only = [{'contours': [self.OUTLINE, self.FIRST]}]
        self.assertEqual(check.lost_corner(crossing, first_only, 0.0005), (3.999, 5.0))

    def test_a_hole_past_the_outline(self):
        past = [(9.0, 4.0), (9.0, 6.0), (11.0, 6.0), (11.0, 4.0)]
        contours = [self.OUTLINE, past]
        self.assertTrue(check.buried((11.0, 4.0), check.Rings(contours), 1))
        self.assertFalse(check.buried((9.0, 4.0), check.Rings(contours), 1))


class IndexTests(unittest.TestCase):
    """The indexes only spare comparisons: they answer as a look at everything does."""

    def test_rings_answer_as_every_contour_does(self):
        def star(x, y, radius, points):
            return [(x + radius * (1 if k % 2 else 0.6) * math.cos(math.tau * k / points),
                     y + radius * (1 if k % 2 else 0.6) * math.sin(math.tau * k / points))
                    for k in range(points)]
        # Holes in many cells, one over many cells, and contours with many bands of edges.
        contours = [star(10, 10, 12, 400), *(star(3 + 2 * k, 4 + k, 0.7, 60) for k in range(8)),
                    star(10, 12, 7, 90)]
        rings = check.Rings(contours)
        points = [(x / 7 - 3, y / 7 - 3) for x in range(0, 190, 3) for y in range(0, 190, 3)]
        points += [corner for contour in contours for corner in contour[::5]]
        for point in points:
            for i, contour in enumerate(contours):
                self.assertEqual(rings.inside(i, point), check.inside(point, contour))
                if i and check.inside(point, contour):
                    self.assertIn(i, list(rings.holes_at(point)))

    def test_leftovers_hold_what_lies_in_a_box(self):
        areas = [{'side': side, 'shape': check.box(x * 0.9, y * 0.9, 0.5, 0.2)}
                 for side in ('top', 'bottom') for x in range(6) for y in range(6)]
        left_over = check.Leftovers(areas)
        window = [[(0.6, 0.7), (3.0, 0.7), (3.0, 2.0), (0.6, 2.0)]]

        def expected(rest):
            return [a for a in rest if a['side'] == 'bottom'
                    and all(0.5 <= x <= 3.1 and 0.6 <= y <= 2.1
                            for c in check.drawing(a['shape']) for x, y in c)]
        found = left_over.within('bottom', window, 0.1)
        self.assertTrue(found)
        self.assertEqual(found, expected(areas))
        left_over.take(found[:2])
        rest = [a for a in areas if not any(a is taken for taken in found[:2])]
        self.assertEqual(left_over.rest(), rest)
        self.assertEqual(left_over.within('bottom', window, 0.1), expected(rest))


class PasteTests(unittest.TestCase):
    """The pads A, B, and C of our CC0 board `paste`, with the numbers of its README.txt: 2 x 1 mm,
    with paste 0.05 mm inside the pad, 0.1 mm outside it, and none."""

    def fixture(self):
        board, elements = source(), written()
        copper = board['board']['copper']
        first = len(copper)
        for x in (15.0, 25.0, 35.0):
            copper.append(pad(None, x, 22.0, 'Rectangle', 2.0, 1.0, 1, owner=None, net=None))
        board['board']['pad_paste'] = {str(first): {'Rule': -0.05}, str(first + 1): {'Own': 0.1},
                                       str(first + 2): 'Off'}
        for x, width, height in ((15, 1.9, 0.9), (25, 2.2, 1.2)):
            elements.append({'type': 'pcb_solder_paste', 'shape': 'rotated_rect', 'x': x, 'y': 22,
                             'width': width, 'height': height, 'ccw_rotation': 0, 'layer': 'top'})
        return board, elements, first

    def paste(self, board, elements, *paths):
        return cells(board, elements, *paths)['paste']

    def test_paste_and_each_fault(self):
        board, elements, _ = self.fixture()
        found = self.paste(board, elements)
        self.assertEqual((found['result'], found['compared']), ('right', 3), found)
        for field, value in {'layer': 'bottom', 'x': 15.002, 'width': 1.902, 'height': 0.898,
                             'ccw_rotation': 1, 'shape': 'rotated_pill'}.items():
            board, elements, _ = self.fixture()
            elements[-2][field] = value
            self.assertEqual(self.paste(board, elements)['result'], 'wrong', field)
        board, elements, _ = self.fixture()
        self.assertEqual(self.paste(board, elements + elements[-1:])['result'], 'wrong')
        # Pad C gets none.
        more = {**elements[-1], 'x': 35}
        self.assertEqual(self.paste(board, elements + [more])['result'], 'wrong')

    def test_drawn_paste_is_paste_too(self):
        board, elements, _ = self.fixture()
        layers = board['board']['layers']
        layers.append({**layers[0], 'kind': 'Paste', 'side': 'Top'})
        layer = len(layers) - 1
        corners = [{'x': 50, 'y': 0}, {'x': 52, 'y': 0}, {'x': 52, 'y': 1}, {'x': 50, 'y': 1}]
        edges = [{'Line': {'from': a, 'to': b}} for a, b in zip(corners, corners[1:] + corners[:1])]
        board['board']['graphics'] = [
            {'Area': {'contour': {'segments': edges}, 'holes': [], 'layer': layer, 'owner': None}},
            {'Line': {'from': {'x': 60, 'y': 0}, 'to': {'x': 62, 'y': 0}, 'width': 0.5,
                      'layer': layer, 'owner': None}}]
        drawn = [{**elements[-1], 'shape': 'rect', 'x': 51, 'y': 0.5, 'width': 2, 'height': 1,
                  'layer': 'top'},
                 {**elements[-1], 'shape': 'rotated_pill', 'x': 61, 'y': 0, 'width': 2.5,
                  'height': 0.5, 'ccw_rotation': 0, 'layer': 'top'}]
        found = self.paste(board, elements + drawn)
        self.assertEqual((found['result'], found['compared']), ('right', 5), found)
        self.assertEqual(self.paste(board, elements + drawn[:1])['result'], 'wrong')

    def test_other_paste_inside_a_whole_element_is_no_piece_of_it(self):
        board, elements, _ = self.fixture()
        layers = board['board']['layers']
        layers.append({**layers[0], 'kind': 'Paste', 'side': 'Top'})
        layer = len(layers) - 1
        square = [{'x': 50, 'y': 0}, {'x': 52, 'y': 0}, {'x': 52, 'y': 1}, {'x': 50, 'y': 1}]
        edges = [{'Line': {'from': a, 'to': b}} for a, b in zip(square, square[1:] + square[:1])]
        area = {'Area': {'contour': {'segments': edges}, 'holes': [], 'layer': layer,
                         'owner': None}}
        thin = {'Line': {'from': {'x': 50, 'y': 0}, 'to': {'x': 52, 'y': 0}, 'width': 0.001,
                         'layer': layer, 'owner': None}}
        rect = {**elements[-1], 'shape': 'rect', 'x': 51, 'y': 0.5, 'width': 2, 'height': 1}
        pill = {**elements[-1], 'shape': 'rotated_pill', 'x': 51, 'y': 0, 'width': 2.001,
                'height': 0.001, 'ccw_rotation': 0}
        # A drawing with its outline drawn over it, and one area given twice.
        for graphics, drawn in (([area, thin], [rect, pill]), ([area, area], [rect, rect])):
            board['board']['graphics'] = graphics
            found = self.paste(board, elements + drawn)
            self.assertEqual((found['result'], found['compared']), ('right', 5), found)
            self.assertEqual(self.paste(board, elements + drawn[:1])['result'], 'wrong')

    def test_missing_paste_needs_its_own_note(self):
        board, elements, first = self.fixture()
        path = f'/boards/board/components/loose-pad-{first + 1}/pads/pad-{first + 1}'
        for field, expected in (('/padstack', 'noted'), ('', 'noted'), ('/net', 'wrong'),
                                ('/padstack/layers/layer-1', 'noted'),
                                ('/padstack/layers/layer-2', 'wrong')):
            found = self.paste(board, elements[:-1], path + field)
            self.assertEqual(found['result'], expected, field)
        # Nothing explains a note about paste that is there.
        self.assertEqual(self.paste(board, elements, path + '/padstack')['result'], 'wrong')

    def test_paste_the_source_does_not_know_is_not_compared(self):
        board, elements, _ = self.fixture()
        board['board']['pad_paste'] = {}
        self.assertEqual(self.paste(board, elements[:-2])['result'], 'nothing to compare')
        self.assertEqual(self.paste(board, elements)['result'], 'wrong')

    def test_paste_that_shrinks_to_nothing_and_paste_of_other_shapes(self):
        half = {'RoundedRectangle': {'radius_ratio': 0.25}}
        for shape, margin, expected in ((half, -0.5, 'right'), (half, -0.1, 'wrong'),
                                        ('Oval', -0.1, 'wrong'), ('Rectangle', -0.5, 'right')):
            board, elements, first = self.fixture()
            board['board']['copper'][first + 1]['Pad']['shape'] = shape
            board['board']['pad_paste'][str(first + 1)] = {'Own': margin}
            self.assertEqual(self.paste(board, elements[:-1])['result'], expected, (shape, margin))
        # An oval of 1.8 x 0.8 mm.
        board['board']['copper'][first + 1]['Pad']['shape'] = 'Oval'
        board['board']['pad_paste'][str(first + 1)] = {'Own': -0.1}
        elements[-1].update(shape='rotated_pill', width=1.8, height=0.8, radius=0.4)
        self.assertEqual(self.paste(board, elements)['result'], 'right')

    def test_paste_on_a_pad_of_two_pieces(self):
        # Two squares of 1 mm, 1 mm apart, with paste as large as the pad.
        board, elements, first = self.fixture()
        squares = corners(24, 21, 25, 22), corners(26, 21, 27, 22)
        board['board']['copper'][first + 1] = {'PolygonPad': {
            'number': None, 'net': None, 'inner': [], 'layer': 1, 'at': {'x': 25.5, 'y': 21.5},
            'shapes': [lines(c) for c in squares], 'bottom': None, 'hole': None, 'plated': False,
            'owner': None}}
        board['board']['pad_paste'][str(first + 1)] = {'Own': 0.0}
        elements[-1:] = [{'type': 'pcb_solder_paste', 'shape': 'polygon', 'layer': 'top',
                          'points': points(c)} for c in squares]
        self.assertEqual(self.paste(board, elements)['result'], 'right')
        self.assertEqual(self.paste(board, elements[:-1])['result'], 'wrong')
        # A square with four round it, all with one center: the middle one is not the whole pad.
        around = [corners(x, y, x + 1, y + 1) for x, y in
                  ((25, 21), (23, 19), (27, 19), (23, 23), (27, 23))]
        pasted = [{'type': 'pcb_solder_paste', 'shape': 'polygon', 'layer': 'top',
                   'points': points(c)} for c in around]
        polygon = board['board']['copper'][first + 1]['PolygonPad']
        two = polygon['shapes']
        polygon['shapes'] = [lines(c) for c in around]
        self.assertEqual(self.paste(board, elements[:-2] + pasted)['result'], 'right')
        self.assertEqual(self.paste(board, elements[:-2] + pasted[1:])['result'], 'wrong')
        self.assertEqual(self.paste(board, elements[:-2] + pasted[:1])['result'], 'wrong')
        polygon['shapes'] = two
        # We do not know the shape of paste that is smaller than a drawn pad.
        board['board']['pad_paste'][str(first + 1)] = {'Own': -0.1}
        self.assertEqual(self.paste(board, elements)['result'], 'wrong')


class PinInPasteTests(unittest.TestCase):
    """The plated pad of the source, with paste 0.1 mm inside its copper on the top alone."""

    def fixture(self):
        board, elements = source(), written()
        first = next(i for i, item in enumerate(board['board']['copper'])
                     if 'Pad' in item and item['Pad']['number'] == '2')
        board['board']['copper'][first]['Pad'].update(shape='Round', size_x=3.0, size_y=3.0)
        board['board']['hole_paste'] = {str(first): [{'Own': -0.1}, None]}
        lands = [{'key': f'/copper/{first}', 'label': 'pad 2', 'ids': {},
                  'copper': {'top': {'w': 3.0, 'h': 3.0, 'r': 1.5, 'x': 8.0, 'y': 10.0},
                             'bottom': {'w': 3.0, 'h': 3.0, 'r': 1.5, 'x': 8.0, 'y': 10.0}}}]
        return board, first, {land['key']: land for land in lands}

    def test_only_the_side_that_states_paste_has_it(self):
        board, _, lands = self.fixture()
        found = check.source_paste({}, board['board']['hole_paste'], lands)
        self.assertEqual([(p['layer'], p['shape']['w']) for p in found], [('top', 2.8)])
        both = {key: [{'Rule': 0.0}, 'Off'] for key in board['board']['hole_paste']}
        found = check.source_paste({}, both, lands)
        self.assertEqual([(p['layer'], p['shape'] is None) for p in found],
                         [('top', False), ('bottom', True)])


class PasteMarginTests(unittest.TestCase):
    """Paste of pad A of the fixture of `PasteTests`, 2 x 1 mm at (15, 22), with a margin."""

    def paste(self, shape, margin, element):
        board, elements, first = PasteTests.fixture(self)
        board['board']['copper'][first]['Pad']['shape'] = shape
        board['board']['pad_paste'] = {str(first): {'Own': margin}}
        written = elements[:-2]
        if element:
            written.append({'type': 'pcb_solder_paste', 'layer': 'top', 'x': 15, 'y': 22,
                            'ccw_rotation': 0, **element})
        return cells(board, written)['paste']['result']

    def test_a_rounded_rectangle_keeps_its_corners_round(self):
        half = {'RoundedRectangle': {'radius_ratio': 0.2}}
        for margin, width, height, radius in ((0.0, 2.0, 1.0, 0.2), (0.1, 2.2, 1.2, 0.3),
                                              (-0.1, 1.8, 0.8, 0.1), (-0.3, 1.4, 0.4, 0.0)):
            element = {'shape': 'rotated_rect', 'width': width, 'height': height,
                       'corner_radius': radius}
            self.assertEqual(self.paste(half, margin, element), 'right', margin)
            element['corner_radius'] = radius + 0.01
            self.assertEqual(self.paste(half, margin, element), 'wrong', margin)
        self.assertEqual(self.paste(half, -0.5, None), 'right')

    def test_a_polygon_moves_its_edges(self):
        square = [(0, 0), (2, 0), (2, 2), (0, 2)]
        angle = [(0, 0), (2, 0), (2, 1), (1, 1), (1, 2), (0, 2)]
        self.assertEqual(check.offset(square, 0.5),
                         (True, [(-0.5, -0.5), (2.5, -0.5), (2.5, 2.5), (-0.5, 2.5)]))
        self.assertEqual(check.offset(square, -1.0), (True, None))
        known, inside = check.offset(square[::-1], -0.5)
        self.assertTrue(known)
        self.assertEqual(sorted(inside), [(0.5, 0.5), (0.5, 1.5), (1.5, 0.5), (1.5, 1.5)])
        self.assertEqual(check.offset(angle, 0.5)[1][3], (1.5, 1.5))
        self.assertEqual(check.offset(angle, -0.6), (False, None))


class AreaTests(unittest.TestCase):
    def test_an_area_takes_one_copy_of_each_drawing(self):
        # Two source areas alike, each written as the same two halves.
        halves = [{'shape': check.box(x, 1, 2, 2, 0.0, 0.0)} for x in (1, 3, 1, 3)]
        found = check.as_close_as([corners(0, 0, 4, 2)], halves, 0.01)
        self.assertEqual([part['shape']['x'] for part in found], [1, 3])
        rest = [part for part in halves if not any(part is taken for taken in found)]
        self.assertEqual(len(check.as_close_as([corners(0, 0, 4, 2)], rest, 0.01)), 2)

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


class SharperTests(unittest.TestCase):
    """What a note on an object, or no note at all, once let pass."""

    @staticmethod
    def square(size):
        return [(0.0, 0.0), (size, 0.0), (size, size), (0.0, size)]

    def test_an_approximation_excuses_no_more_than_its_bound(self):
        area = {'layer': 'top', 'net': 'GND', 'contours': [self.square(10.0)], 'key': '/a',
                'known': True}
        noted = check.Notes([('geometry.approximated', '/a', 0.001)], False)
        cell = check.compare_areas([area], [], [], [], noted)
        self.assertIn('100.000 of 100.000 mm2 missing', ' '.join(cell.wrong))

    def test_a_block_is_no_letters(self):
        text = {'key': '/t', 'layer': 'top', 'at': (0.0, 0.0), 'text': 'HELLO', 'height': 1.0}
        noted = check.Notes([('target.feature_dropped', '/t')], False)

        def judged(size):
            block = {'layer': 'top', 'net': None, 'names': [], 'backward': False,
                     'contours': [self.square(size)]}
            return check.compare_areas([], [block], [text], [], noted).result()['result']
        self.assertEqual(judged(1.0), 'noted')
        self.assertEqual(judged(6.0), 'wrong')

    def test_paste_by_ratio_that_is_not_written_needs_its_note(self):
        lands = {'/copper/0': {'key': '/copper/0', 'label': 'pad 1', 'ids': {},
                               'copper': {'top': {'w': 1.0, 'h': 1.0, 'r': 0.0}}}}
        pastes = check.source_paste({'0': {'Scaled': {'margin': 0, 'ratio': -0.1}}}, {}, lands)
        silent = check.compare_paste(pastes, [], check.Notes([], False))
        self.assertIn('paste by ratio is not written', ' '.join(silent.wrong))
        said = check.Notes([('target.feature_dropped', '/copper/0/padstack')], False)
        self.assertEqual(check.compare_paste(pastes, [], said).result()['result'], 'noted')
        for path in ('/copper/0', '/copper/0/padstack/layers/f'):
            lands['/copper/0']['ids'] = {'top': 'f'}
            pastes = check.source_paste({'0': {'Scaled': {'margin': 0, 'ratio': -0.1}}}, {}, lands)
            said = check.Notes([('target.feature_dropped', path)], False)
            self.assertEqual(check.compare_paste(pastes, [], said).result()['result'], 'noted')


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
        # A line, a circle of radius 2 at (3, 6), the edge of the board, and two of its sides, all
        # 0.1 mm wide, and eight labels 1 mm high.
        found = read('tscircuit-connectivity')
        self.assertEqual([d['circle'] for d in found['silk']], [None, (3, 6, 2), None, None])
        self.assertEqual([len(d['lines']) for d in found['silk']], [1, 1, 4, 2])
        self.assertEqual({d['width'] for d in found['silk']}, {0.1})
        self.assertEqual(
            [(t['text'], t['at'], t['height'], t['side']) for t in found['silk_texts']],
            [(f'Label{i}', (i, 4), 1, 'top') for i in range(8)])


def xy(x, y):
    return {'x': x, 'y': y}


def disc(diameter):
    return {'state': 'shape', 'shape': {'type': 'circle', 'diameter': diameter}}


ON_GND = {'state': 'net', 'id': 'gnd'}
BOARD = '/boards/b'
SMT = f'{BOARD}/components/c/pads/smt'
THROUGH = f'{BOARD}/components/c/pads/through'
VIA = f'{BOARD}/vias/v'


def line_on(layer, start, end):
    return {'layer': layer, 'width': {'type': 'fixed', 'width': 0.2}, 'net': ON_GND,
            'path': [{'curve': {'type': 'line', 'start': xy(*start), 'end': xy(*end)}}]}


def neutral_board():
    """A surface pad of 1 mm at (0, 0) and a plated pad of 1 mm with a 0.5 mm hole at (5, 0),
    both with a mask margin of 0.1 mm, joined on top. A tented via of 0.6 mm at (8, 0) is joined
    to the plated pad on the bottom. All are on GND."""
    drill = {'profile': {'type': 'round', 'diameter': 0.5}, 'span': {'type': 'through'},
             'plating': 'plated'}
    margin = {'absolute': 0.1}
    pads = {
        'smt': {'number': '1', 'position': xy(0, 0), 'drills': [], 'padstack': {
            'layers': {'top': disc(1.0)}, 'margins': {'mask_top': margin}}},
        'through': {'number': '2', 'position': xy(5, 0), 'drills': [drill], 'padstack': {
            'layers': {'top': disc(1.0), 'bottom': disc(1.0)},
            'margins': {'mask_top': margin, 'mask_bottom': margin}}}}
    via = {'position': xy(8, 0), 'via_type': 'through', 'net': ON_GND, 'drills': [drill],
           'padstack': {'layers': {'top': disc(0.6), 'bottom': disc(0.6)},
                        'tenting': {'mask_top': True, 'mask_bottom': True}}}
    board = {
        'layers': {'top': {'kind': 'copper', 'side': 'top'},
                   'bottom': {'kind': 'copper', 'side': 'bottom'},
                   'mask_top': {'kind': 'solder_mask', 'side': 'top'},
                   'mask_bottom': {'kind': 'solder_mask', 'side': 'bottom'}},
        'stackup': {'strata': [{'layer': 'top'}, {'layer': 'bottom'}]},
        'nets': {'gnd': {'net_name': 'GND'}},
        'footprints': {'fp': {'pads': pads}},
        'components': {'c': {'designator': 'U1', 'footprint': 'fp',
                             'placement': {'position': xy(0, 0), 'side': 'top'},
                             'pad_nets': {'smt': ON_GND, 'through': ON_GND}}},
        'routes': {'r1': line_on('top', (0, 0), (5, 0)), 'r2': line_on('bottom', (5, 0), (8, 0))},
        'vias': {'v': via}}
    return {'boards': {'b': board}}


def wire(layer, start, end):
    return {'type': 'pcb_trace', 'source_trace_id': 't', 'route': [
        {'route_type': 'wire', 'layer': layer, 'width': 0.2, **xy(*point)}
        for point in (start, end)]}


def circuit():
    """The elements of `neutral_board`: the surface pad, the plated pad, the via, two traces."""
    covered = {'is_covered_with_solder_mask': True, 'soldermask_margin': 0.1}
    elements = [
        {'type': 'pcb_smtpad', 'shape': 'circle', 'radius': 0.5, 'layer': 'top',
         'pcb_port_id': 'p1', **xy(0, 0), **covered},
        {'type': 'pcb_plated_hole', 'shape': 'circle', 'outer_diameter': 1.0,
         'hole_diameter': 0.5, 'layers': ['top', 'bottom'], 'pcb_port_id': 'p2', **xy(5, 0),
         **covered},
        {'type': 'pcb_via', 'outer_diameter': 0.6, 'hole_diameter': 0.5, 'source_net_id': 'gnd',
         'layers': ['top', 'bottom'], 'tented_on_top': True, 'tented_on_bottom': True,
         **xy(8, 0)},
        wire('top', (0, 0), (5, 0)), wire('bottom', (5, 0), (8, 0)),
        {'type': 'source_net', 'source_net_id': 'gnd', 'name': 'GND'},
        {'type': 'source_trace', 'source_trace_id': 't', 'connected_source_net_ids': ['gnd'],
         'connected_source_port_ids': ['s1', 's2']}]
    for port, x in (('1', 0), ('2', 5)):
        elements += [{'type': 'source_port', 'source_port_id': f's{port}'},
                     {'type': 'pcb_port', 'pcb_port_id': f'p{port}',
                      'source_port_id': f's{port}', **xy(x, 0)}]
    return elements


def noted(*paths):
    return check.Notes([('target.feature_dropped', path) for path in paths], False)


class NotePathTests(unittest.TestCase):
    def test_a_pad_is_the_same_copper_in_its_footprint_and_at_its_part(self):
        for path, own in (
                ('/boards/board/footprints/footprint-0/pads/pad-7', '/copper/7'),
                ('/boards/board/footprints/loose-footprint-7/pads/pad-7/padstack',
                 '/copper/7/padstack'),
                ('/boards/board/components/component-0/pad_nets/pad-7', '/copper/7/net'),
                ('/boards/board/components/component-0/pads/pad-7/number', '/copper/7/number'),
                ('/boards/board/footprints/footprint-3/name',
                 '/boards/board/components/component-3/footprint/name')):
            self.assertEqual(check.Notes.source_path(path, True), own)

    def test_a_note_in_the_footprint_explains_the_pad_at_the_part(self):
        document = neutral_board()
        report = [{'field_paths': [f'{BOARD}/footprints/fp/pads/smt/padstack/margins/mask_top',
                                   f'{BOARD}/components/c/pad_nets/through']}]
        [placed] = check.at_parts(report, document['boards']['b'])
        self.assertEqual(placed['field_paths'], [f'{SMT}/padstack/margins/mask_top',
                                                 f'{THROUGH}/net'])
        changed = circuit()
        changed[0]['soldermask_margin'] = 0.2
        said = noted(*placed['field_paths'])
        self.assertEqual(check.compare_mask(document, changed, said).result()['result'], 'noted')
        self.assertEqual(check.compare_mask(document, changed, noted()).result()['result'],
                         'wrong')


class RenamedSourceTests(unittest.TestCase):
    def source(self):
        return {'tracks': [{'net': ''}], 'lands': [{'net': 'GND'}, {'net': ''}],
                'areas': [{'net': None}], 'texts': []}

    def test_the_one_net_without_a_name_takes_its_new_name(self):
        source = self.source()
        check.renamed_source(source, [('', 'Net-1')])
        self.assertEqual(source, {'tracks': [{'net': 'Net-1'}],
                                  'lands': [{'net': 'GND'}, {'net': 'Net-1'}],
                                  'areas': [{'net': None}], 'texts': []})

    def test_two_nets_without_a_name_cannot_be_told_apart(self):
        source = self.source()
        check.renamed_source(source, [('', 'Net-1'), ('', 'Net-2')])
        self.assertEqual(source, self.source())


class MaskTests(unittest.TestCase):
    def cell(self, change=lambda elements: None, notes=(), document=None):
        elements = circuit()
        change(elements)
        return check.compare_mask(document or neutral_board(), elements,
                                  noted(*notes)).result()

    def test_every_opening_agrees(self):
        cell = self.cell()
        # The surface pad has no side below, so it is three pads' faces less one.
        self.assertEqual((cell['result'], cell['compared']), ('right', 5), cell)

    def test_each_wrong_opening_needs_its_note(self):
        def margin(value):
            return lambda e: e[0].update(soldermask_margin=value)
        cases = [
            (margin(0.102), 1, f'{SMT}/padstack/margins'),
            (lambda e: e[0].pop('soldermask_margin'), 1, f'{SMT}/padstack/margins/mask_top'),
            (lambda e: e[1].update(is_covered_with_solder_mask=False), 2,
             f'{THROUGH}/padstack/margins'),
            (lambda e: e[2].update(tented_on_top=False), 1, f'{VIA}/padstack/tenting'),
        ]
        for change, faces, path in cases:
            cell = self.cell(change)
            self.assertEqual((cell['result'], len(cell['wrong'])), ('wrong', faces), cell)
            self.assertEqual(self.cell(change, [path])['result'], 'noted', path)
        # A note about another pad explains nothing.
        self.assertEqual(self.cell(margin(0.2), [f'{THROUGH}/padstack/margins'])['result'],
                         'wrong')

    def test_a_margin_within_the_tolerance_is_right(self):
        cell = self.cell(lambda e: e[0].update(soldermask_margin=0.1004))
        self.assertEqual(cell['result'], 'right', cell)

    def test_a_drawing_on_a_mask_layer_needs_a_note_that_counts_it(self):
        document = neutral_board()
        document['boards']['b']['graphics'] = {
            f'g{i}': {'layer': 'mask_top'} for i in range(3)}
        paths = [f'/boards/b/graphics/g{i}' for i in range(3)]
        self.assertEqual(self.cell(document=document)['result'], 'wrong')
        self.assertEqual(self.cell(notes=paths, document=document)['result'], 'noted')
        self.assertEqual(self.cell(notes=paths[:2], document=document)['result'], 'wrong')
        # A counted note lists one path and counts the three.
        notes = check.Notes([('target.feature_dropped', paths[0])], False, [(3, paths[:1])])
        cell = check.compare_mask(document, circuit(), notes).result()
        self.assertEqual((cell['result'], cell['compared']), ('noted', 8), cell)

    def test_a_pour_with_no_mask_says_an_opening_with_its_outline(self):
        def square(size):
            points = [(20, 20), (20 + size, 20), (20 + size, 20 + size), (20, 20 + size)]
            return [{'curve': {'type': 'line', 'start': xy(*a), 'end': xy(*b)}}
                    for a, b in zip(points, points[1:] + points[:1])]
        document = neutral_board()
        document['boards']['b']['graphics'] = {'open': {
            'layer': 'mask_top', 'filled': True,
            'geometry': {'type': 'area', 'region': {'outer': square(4)}}}}

        def pour(size, **more):
            points = [xy(20, 20), xy(20 + size, 20), xy(20 + size, 20 + size), xy(20, 20 + size)]
            return lambda elements: elements.append(
                {'type': 'pcb_copper_pour', 'shape': 'polygon', 'layer': 'top',
                 'points': points, **more})
        cell = self.cell(pour(4, covered_with_solder_mask=False), document=document)
        self.assertEqual((cell['result'], cell['compared']), ('right', 6), cell)
        # A covered pour opens nothing, so the opening still needs its note.
        self.assertEqual(self.cell(pour(4), document=document)['result'], 'wrong')
        # A bare pour of another size is not the opening, and no opening asks for it.
        note = ['/boards/b/graphics/open']
        cell = self.cell(pour(5, covered_with_solder_mask=False), note, document)
        self.assertEqual((cell['result'], len(cell['wrong'])), ('wrong', 1), cell)
        self.assertIn('has no opening', cell['wrong'][0])

    def test_an_opening_on_a_hole_without_copper(self):
        document = neutral_board()
        pad = document['boards']['b']['footprints']['fp']['pads']['through']
        pad['padstack']['layers'] = {}
        pad['drills'][0]['plating'] = 'unplated'
        hole = {'type': 'pcb_hole', 'hole_shape': 'circle', 'hole_diameter': 0.5, **xy(5, 0)}

        def bare(elements):
            elements[1] = dict(hole)

        def covered(elements):
            elements[1] = {**hole, 'is_covered_with_solder_mask': True, 'soldermask_margin': 0.1}
        self.assertEqual(len(self.cell(bare, document=document)['wrong']), 2)
        self.assertEqual(self.cell(covered, document=document)['result'], 'right')
        # Copper of 0.2 mm with a margin of 0.1 mm ends inside the hole of 0.5 mm.
        pad['padstack']['layers'] = {'top': disc(0.2), 'bottom': disc(0.2)}
        self.assertEqual(self.cell(bare, document=document)['result'], 'right')
        self.assertEqual(len(self.cell(covered, document=document)['wrong']), 2)


class ConnectionTests(unittest.TestCase):
    def cell(self, change=lambda elements: None, notes=(), document=None):
        elements = circuit()
        change(elements)
        return check.compare_connections(document or neutral_board(), elements,
                                         noted(*notes)).result()

    def test_the_copper_of_each_net_is_as_connected(self):
        cell = self.cell()
        self.assertEqual((cell['result'], cell['compared']), ('right', 1), cell)

    def test_a_cut_is_wrong_and_no_note_excuses_it(self):
        def cut(elements):
            elements[3] = wire('top', (0, 0), (3, 0))
        cell = self.cell(cut, [f'{BOARD}/routes/r1', SMT, f'{SMT}/padstack/layers'])
        self.assertEqual(cell['wrong'],
                         ['net GND: 1 open, 0 in the source; apart at (0, 0) on top'])

    def test_a_join_that_the_source_does_not_have_is_wrong(self):
        document = neutral_board()
        del document['boards']['b']['routes']['r1']
        self.assertEqual(self.cell(document=document)['wrong'],
                         ['net GND: 0 open, 1 in the source; apart in the source at (0, 0) on top'])

    def test_a_pour_with_a_gap_around_a_pad_does_not_join_it(self):
        def poured(radius):
            def change(elements):
                corners = [(-2, -2), (2, -2), (2, 2), (-2, 2)]
                gap = [{'x': radius, 'y': 0, 'bulge': 1}, {'x': -radius, 'y': 0, 'bulge': 1}]
                elements[3] = {'type': 'pcb_copper_pour', 'shape': 'brep', 'layer': 'top',
                               'source_net_id': 'gnd', 'brep_shape': {
                                   'outer_ring': {'vertices': [xy(*p) for p in corners[::-1]]},
                                   'inner_rings': [{'vertices': gap}]}}
                elements.append(wire('top', (1.5, 0), (5, 0)))
            return change
        self.assertEqual(self.cell(poured(0.4))['result'], 'right')
        self.assertEqual(self.cell(poured(0.8))['wrong'],
                         ['net GND: 1 open, 0 in the source; apart at (0, 0) on top'])

    def test_each_port_is_on_the_net_of_its_pad(self):
        def other(elements):
            elements.append({'type': 'source_net', 'source_net_id': 'x', 'name': 'X'})
            elements[6]['connected_source_port_ids'] = ['s2']
            elements.append({'type': 'source_trace', 'source_trace_id': 'u',
                             'connected_source_net_ids': ['x'],
                             'connected_source_port_ids': ['s1']})
        self.assertIn('port at (0, 0): on net X, expected GND', self.cell(other)['wrong'])

        def none(elements):
            elements[0].pop('pcb_port_id')
        cell = self.cell(none)
        self.assertEqual((cell['result'], len(cell['wrong'])), ('wrong', 1), cell)
        self.assertEqual(self.cell(none, [f'{SMT}/net'])['result'], 'right')

    def test_a_pad_in_pieces_needs_its_note(self):
        document = neutral_board()
        stack = document['boards']['b']['footprints']['fp']['pads']['smt']['padstack']

        def square(x):
            corners = [(x, -0.2), (x + 0.4, -0.2), (x + 0.4, 0.2), (x, 0.2)]
            return {'op': 'union', 'region': {'outer': [
                {'curve': {'type': 'line', 'start': xy(*a), 'end': xy(*b)}}
                for a, b in zip(corners, corners[1:] + corners[:1])]}}
        stack['layers']['top'] = {'state': 'shape', 'shape': {
            'type': 'custom', 'operations': [square(-1.0), square(0.0)]}}

        def pieces(elements):
            elements[0:1] = [
                {'type': 'pcb_smtpad', 'shape': 'polygon', 'layer': 'top', 'pcb_port_id': 'p1',
                 'points': [xy(x, -0.2), xy(x + 0.4, -0.2), xy(x + 0.4, 0.2), xy(x, 0.2)]}
                for x in (-1.0, 0.0)]
        self.assertEqual(self.cell(pieces, document=document)['result'], 'wrong')
        cell = self.cell(pieces, [f'{SMT}/padstack/layers'], document)
        self.assertEqual(cell['result'], 'noted', cell)

    def test_a_pad_that_no_element_holds_needs_its_note(self):
        document = neutral_board()
        pad = document['boards']['b']['footprints']['fp']['pads']['through']
        pad['drills'][0]['profile'] = {'type': 'square', 'size': 0.5}

        def gone(elements):
            del elements[1]
        # Without the pad, the two traces on its two layers do not meet.
        self.assertEqual(self.cell(gone, document=document)['result'], 'wrong')
        cell = self.cell(gone, [THROUGH], document)
        self.assertEqual(cell['result'], 'noted', cell)


class KeepoutTests(unittest.TestCase):
    """A keepout from (1, 2) to (4, 6) on the top layer of a document."""
    KEY = '/boards/board/keepouts/k'

    def document(self, affects=('track', 'via', 'pad', 'pour', 'component')):
        ends = points(corners(1, 2, 4, 6))
        outer = [{'curve': {'type': 'line', 'start': a, 'end': b}}
                 for a, b in zip(ends, ends[1:] + ends[:1])]
        return {'boards': {'board': {
            'layers': {'t': {'kind': 'copper', 'side': 'top'},
                       'b': {'kind': 'copper', 'side': 'bottom'}},
            'keepouts': {'k': {'layers': ['t'], 'regions': [{'outer': outer}],
                               'affects': list(affects), 'restriction': 'prohibit'}}}}}

    def element(self, **changes):
        return {'type': 'pcb_keepout', 'shape': 'rect', 'center': {'x': 2.5, 'y': 4},
                'width': 3, 'height': 4, 'layers': ['top'], 'allow_traces': False,
                'allow_placements': False, **changes}

    def result(self, document, elements, *paths):
        notes = check.Notes([('target.feature_dropped', path) for path in paths], False)
        return check.compare_keepouts(document, elements, notes).result()['result']

    def test_both_directions(self):
        document = self.document()
        self.assertEqual(self.result(document, [self.element()]), 'right')
        self.assertEqual(self.result(document, []), 'wrong')
        self.assertEqual(self.result(document, [], self.KEY), 'noted')
        self.assertEqual(self.result(document, [self.element(), self.element()]), 'wrong')
        for change in ({'width': 3.1}, {'layers': ['bottom']}, {'allow_traces': True},
                       {'allow_placements': True}, {'warning_only': True}):
            self.assertEqual(self.result(document, [self.element(**change)], self.KEY), 'wrong',
                             change)

    def test_rules_that_no_field_holds_are_never_written(self):
        document = self.document(['pour'])
        self.assertEqual(self.result(document, [], self.KEY), 'noted')
        self.assertEqual(self.result(document, [self.element()], self.KEY), 'wrong')

    def test_a_keepout_that_the_document_lacks_needs_its_note(self):
        document = self.document()
        raw = {'board': {'keepouts': [{'contour': lines(corners(6, 2, 8, 6)), 'holes': []}]}}
        for path, wrong in (
                ('/keepouts/0', []), ('/boards/board/keepouts/keepout-0', []),
                ('/keepouts/1', ['keepout 0 at (7, 4): not in the document'])):
            notes = check.Notes([('target.feature_dropped', path)], True)
            cell = check.compare_keepouts(document, [self.element()], notes, raw)
            self.assertEqual(cell.wrong, wrong, path)


class ModelTests(unittest.TestCase):
    """A board 1.6 mm thick with two parts, each with one STEP file. U1 is on the top at
    (10, 5), turned 90 degrees, its model 1 mm along the part's X and 0.5 mm above the board:
    (10, 6, 1.3), turned 90 degrees. U2 is on the bottom at (20, 5), turned 30 degrees: its
    model reads (180, 0, -30), as docs/neutral-format/tscircuit-writer.md says."""
    FILES = {'one.step': b'ISO-10303-21; one', 'two.step': b'ISO-10303-21; two'}

    def document(self):
        def component(name, x, side, turn, resource, offset):
            matrix = [1, 0, 0, offset[0], 0, 1, 0, offset[1], 0, 0, 1, offset[2]]
            return {'designator': name, 'footprint': 'fp',
                    'placement': {'position': xy(x, 5), 'side': side, 'rotation': turn},
                    'models': [{'resource': resource, 'transform': {'matrix': matrix}}]}
        return {
            'resources': {name[:3]: {'sha256': hashlib.sha256(data).hexdigest()}
                          for name, data in self.FILES.items()},
            'boards': {'b': {'components': {
                'u1': component('U1', 10, 'top', 90, 'one', (1, 0, 0.5)),
                'u2': component('U2', 20, 'bottom', 30, 'two', (0, 0, 0))}}}}

    def elements(self):
        def model(part, file, position, rotation):
            return {'type': 'cad_component', 'cad_component_id': f'{part}/model/0',
                    'pcb_component_id': part, 'source_component_id': part,
                    'position': dict(zip('xyz', position)), 'rotation': dict(zip('xyz', rotation)),
                    'model_origin_position': {'x': 0, 'y': 0, 'z': 0},
                    'model_step_url': f'./3dmodels/{file}'}
        elements = [{'type': 'pcb_board', 'pcb_board_id': 'b', 'thickness': 1.6}]
        for part, x, side, turn in (('U1', 10, 'top', 90), ('U2', 20, 'bottom', 30)):
            elements += [{'type': 'source_component', 'source_component_id': part, 'name': part},
                         {'type': 'pcb_component', 'pcb_component_id': part, 'layer': side,
                          'source_component_id': part, 'center': xy(x, 5), 'rotation': turn}]
        return elements + [model('U1', 'one.step', (10, 6, 1.3), (0, 0, 90)),
                           model('U2', 'two.step', (20, 5, -0.8), (180, 0, -30))]

    def compare(self, change=lambda elements: None, *paths, document=None, raw=None, files=None):
        elements = self.elements()
        change(elements)
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            (folder / '3dmodels').mkdir()
            for name, data in (self.FILES if files is None else files).items():
                (folder / '3dmodels' / name).write_bytes(data)
            notes = check.Notes([('target.feature_dropped', path) for path in paths], True)
            return check.compare_models(document or self.document(), elements, notes, raw,
                                        folder)

    def test_both_models_stand_where_the_document_puts_them(self):
        cell = self.compare()
        self.assertEqual((cell.wrong, cell.noted, cell.compared), ([], [], 2))

    def test_the_height_may_be_in_the_origin_of_the_model(self):
        # The same place, as our writer states it for a model at or above the middle.
        def raised(elements):
            elements[-1].update(position={'x': 20, 'y': 5, 'z': -0.8},
                                model_origin_position={'x': 0, 'y': 0, 'z': -2})
        document = self.document()
        document['boards']['b']['components']['u2']['models'][0]['transform']['matrix'][11] = -2
        # The model's Z points down on the bottom, so 2 mm under the part is 2 mm up: 1.2.
        cell = self.compare(raised, document=document)
        self.assertEqual(cell.wrong, [
            '3D model 1 of part U2 on bottom: at (20, 5, -2.8) turned (180, 0, -30) degrees, '
            'expected (20, 5, 1.2) turned (180, 0, -30) degrees'])

        def right(elements):
            raised(elements)
            elements[-1]['model_origin_position']['z'] = 2
        self.assertEqual(self.compare(right, document=document).wrong, [])

    def test_each_fault_is_named_with_its_place(self):
        def change(**fields):
            return lambda elements: elements[-2].update(fields)

        def swap(elements):
            first, second = elements[-2:]
            first['model_step_url'], second['model_step_url'] = (
                second['model_step_url'], first['model_step_url'])

        name = '3D model 1 of part U1 on top'
        for fault, words in (
                (change(position={'x': 10, 'y': 6.002, 'z': 1.3}),
                 [f'{name}: at (10, 6.002, 1.3) turned (0, 0, 90) degrees, expected (10, 6, 1.3) '
                  'turned (0, 0, 90) degrees']),
                (change(rotation={'x': 0, 'y': 0, 'z': -90}),
                 [f'{name}: at (10, 6, 1.3) turned (0, 0, -90) degrees, expected (10, 6, 1.3) '
                  'turned (0, 0, 90) degrees']),
                (change(model_unit_to_mm_scale_factor=25.4),
                 [f'{name}: at (10, 6, 1.3) turned (0, 0, 90) degrees scaled 25.4, expected '
                  '(10, 6, 1.3) turned (0, 0, 90) degrees']),
                (lambda elements: elements.pop(-2), [f'{name} at (10, 6, 1.3) is missing']),
                (lambda elements: elements.append(dict(elements[-2])),
                 ['3D model of part U1 on top at (10, 6, 1.3) is extra']),
                (change(pcb_component_id='U2'), [f'{name} at (10, 6, 1.3): on part U2 on bottom']),
                (change(model_step_url='https://example.com/one.step'),
                 ['3D model of part U1 on top at (10, 6, 1.3): the link '
                  "'https://example.com/one.step' does not lead into the folder of the file"]),
                (change(model_step_url='./3dmodels/gone.step'),
                 ["3D model of part U1 on top at (10, 6, 1.3): no file './3dmodels/gone.step' "
                  'beside the Circuit JSON file']),
                (change(model_stl_url='./3dmodels/one.stl'),
                 ['3D model of part U1 on top at (10, 6, 1.3): links a file in model_stl_url, '
                  'expected only STEP files']),
                (lambda elements: elements.append({**elements[-2], 'model_step_url': None}),
                 ['3D model of part U1 on top at (10, 6, 1.3): has no model'])):
            self.assertEqual(self.compare(fault).wrong, words)
        found = self.compare(swap).wrong
        self.assertEqual(len(found), 2, found)
        self.assertTrue(all('its file has the digest' in text for text in found), found)
        # The right name with the bytes of another model.
        files = {'one.step': self.FILES['two.step'], 'two.step': self.FILES['two.step']}
        self.assertEqual(len(self.compare(files=files).wrong), 1)

    def test_only_a_note_at_the_model_explains_that_it_is_missing(self):
        def without(elements):
            elements.pop(-2)
        for path, result in (('/boards/b/components/u1/models/0', 'noted'),
                             ('/boards/b/components/u1/models', 'noted'),
                             ('/boards/b/components/u2/models/0', 'wrong'),
                             ('/boards/b/components/u1/models/1', 'wrong'),
                             ('/boards/b/components', 'wrong')):
            self.assertEqual(self.compare(without, path).result()['result'], result, path)
        found = self.compare(lambda elements: None, '/boards/b/components/u1/models/0').wrong
        self.assertEqual(found, ['3D model 1 of part U1 on top at (10, 6, 1.3) is there, but a '
                                 'note says that it is left out'])

    def test_two_models_at_one_place_keep_their_own_file_and_turn(self):
        document = self.document()
        models = document['boards']['b']['components']['u1']['models']
        # The second model of U1 stands at the same place, turned back by 90 degrees.
        models.append({'resource': 'two', 'transform': {
            'matrix': [0, 1, 0, 1, -1, 0, 0, 0, 0, 0, 1, 0.5]}})

        def both(elements):
            elements.insert(-2, {**elements[-2], 'model_step_url': './3dmodels/two.step',
                                 'rotation': {'x': 0, 'y': 0, 'z': 0}})
        self.assertEqual(self.compare(both, document=document).wrong, [])

        def turned(elements):
            both(elements)
            elements[-3]['rotation'], elements[-2]['rotation'] = (
                elements[-2]['rotation'], elements[-3]['rotation'])
        self.assertEqual(len(self.compare(turned, document=document).wrong), 2)

    def test_a_generated_body_stands_at_its_part(self):
        def generated(**fields):
            def change(elements):
                del elements[-1]['model_step_url'], elements[-1]['model_origin_position']
                elements[-1].update(footprinter_string='res0603', **fields)
                elements[-3]['rotation'] = 0
            return change
        document = self.document()
        del document['boards']['b']['components']['u2']['models']
        right = {'position': {'x': 20, 'y': 5, 'z': -0.8}, 'rotation': {'x': 0, 'y': 180, 'z': 0}}
        self.assertEqual(self.compare(generated(**right), document=document).wrong, [])
        up = {**right, 'rotation': {'x': 0, 'y': 0, 'z': 0}}
        [found] = self.compare(generated(**up), document=document).wrong
        self.assertIn('generated body of part U2 on bottom: at (20, 5, -0.8)', found)
        found = self.compare(generated(**right, pcb_component_id='gone'), document=document).wrong
        self.assertEqual(found, ['generated body of part U2: on no part of the file'])

    def test_a_model_that_the_document_lacks_needs_its_note(self):
        def raw(*sources, **more):
            part = {'designator': 'U1', 'side': 'Top', 'at': xy(10, 5),
                    'models': [{'source': source} for source in sources], **more}
            return {'board': {'components': [part]}}
        document = self.document()
        components = document['boards']['b']['components']
        components['component-0'] = components.pop('u1')
        file, drawn = {'Embedded': {'id': 'a'}}, {'Extruded': {'height': 1}}

        def wrong(sources, *paths, **more):
            return self.compare(lambda elements: None, *paths, document=document,
                                raw=raw(*sources, **more)).wrong
        self.assertEqual(wrong([file]), [])
        self.assertEqual(wrong([file, file]), [
            'part U1 at (10, 5) on top: 1 of its 2 3D models did not get into the document'])
        self.assertEqual(wrong([file, file], '/components/0/models/1'), [])
        # A note at the part stands for a body that is only drawn, not for a file.
        self.assertEqual(wrong([file, drawn], '/components/0'), [])
        self.assertEqual(len(wrong([file, file], '/components/0')), 1)
        # A body that nobody can see is left out with a note at its opacity. A file loses only its
        # opacity, so such a note says nothing about a model that is missing.
        self.assertEqual(wrong([file, drawn], '/components/0/models/1/opacity'), [])
        self.assertEqual(len(wrong([file, file], '/components/0/models/0/opacity')), 1)
        self.assertEqual(len(wrong([file, file], '/components/0/models/1/opacity')), 1)
        self.assertEqual(len(wrong([file], models_hidden=True)), 1)
        self.assertEqual(wrong([file], '/components/0', models_hidden=True), [])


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


class PartTests(unittest.TestCase):
    """The values of components.circuit.json: R1 is 10k at (-20, 10)."""

    KEY = '/boards/board/components/component-0'

    def compare(self, *notes, **changes):
        board = {'components': [{'designator': 'R1', 'side': 'Top', 'at': {'x': -20, 'y': 10},
                                 'comment': '10k\u03a9', 'footprint': 'res0603',
                                 'source_kind': 'simple_resistor'}]}
        read = {'source': {'ftype': 'simple_resistor', 'resistance': 10000,
                           'display_resistance': '10k\u03a9', 'display_value': '10k\u03a9'},
                'metadata': {'footprintName': 'res0603'},
                'cad': {'footprinter_string': 'res0603'}}
        for element, fields in changes.items():
            read[element] = None if fields is None else {**read[element], **fields}
        elements = [
            {'type': 'source_component', 'source_component_id': 's', 'name': 'R1',
             **(read['source'] or {'ftype': 'simple_chip'})},
            {'type': 'pcb_component', 'pcb_component_id': 'p', 'source_component_id': 's',
             'center': {'x': -20, 'y': 10}, 'layer': 'top'}]
        if read['metadata'] is not None:
            elements[1]['metadata'] = {'kicad_footprint': read['metadata']}
        if read['cad'] is not None:
            elements.append({'type': 'cad_component', 'pcb_component_id': 'p', **read['cad']})
        said = check.Notes([('target.feature_dropped', self.KEY + path) for path in notes], False)
        return check.compare_parts(check.source_parts(board), check.written_parts(elements), said)

    def test_right_values(self):
        cell = self.compare()
        self.assertEqual((cell.wrong, cell.noted, cell.compared), ([], [], 1))

    def test_a_button_is_one_only_when_the_source_names_it(self):
        def wrong(ftype, library, kind=None):
            source = [{'key': self.KEY, 'ref': 'SW1', 'at': (0, 5), 'side': 'top',
                       'value': 'RESET', 'footprint': 'B3U-1000P', 'library': library,
                       'kind': kind, 'part number': None}]
            elements = [
                {'type': 'source_component', 'source_component_id': 's', 'name': 'SW1',
                 'ftype': ftype, 'display_value': 'RESET'},
                {'type': 'pcb_component', 'pcb_component_id': 'p', 'source_component_id': 's',
                 'center': {'x': 0, 'y': 5}, 'layer': 'top',
                 'metadata': {'kicad_footprint': {'footprintName': 'B3U-1000P'}}}]
            said = check.Notes([], False)
            return check.compare_parts(source, check.written_parts(elements), said).wrong

        self.assertEqual(wrong('simple_push_button', 'Button_Switch_SMD'), [])
        self.assertEqual(wrong('simple_switch', 'Button_Switch_SMD'), [])
        self.assertEqual(wrong('simple_push_button', None, 'simple_push_button'), [])
        self.assertEqual(len(wrong('simple_push_button', 'Connector')), 1)
        self.assertEqual(len(wrong('simple_switch', 'Button_SMD')), 1)
        self.assertEqual(len(wrong('simple_push_button', 'Button_SMD', 'simple_switch')), 1)

    def test_wrong_values(self):
        for changes, words in (({'source': {'display_value': '1k'}}, "value '1k'"),
                               ({'source': {'display_resistance': '1k'}}, "displays '1k'"),
                               ({'source': {'resistance': 1000}}, '1000 for the value'),
                               ({'metadata': {'footprintName': 'res0805'}}, "name 'res0805'"),
                               ({'cad': {'footprinter_string': 'res0805'}},
                                "body from 'res0805'")):
            # A note explains what is missing, never what is different.
            cell = self.compare('/value', '/footprint/name', **changes)
            self.assertTrue(any(words in s for s in cell.wrong), (words, cell.wrong))

    def test_missing_values(self):
        cell = self.compare(source=None, metadata=None, cad=None)
        self.assertEqual(len(cell.wrong), 2, cell.wrong)
        # A note excuses the value, but not a footprint name that fits its field.
        cell = self.compare('/value', '/footprint/name', source=None, metadata=None, cad=None)
        self.assertEqual(cell.wrong, ["part R1 on top at (-20, 10): footprint name None, "
                                      "expected 'res0603'"])
        self.assertEqual(len(cell.noted), 1)

    def test_only_a_footprint_name_over_256_bytes_may_be_noted_as_left_out(self):
        for length, wrong in ((256, 1), (257, 0)):
            source = [{'key': self.KEY, 'ref': 'U1', 'at': (0, 5), 'side': 'top', 'value': None,
                       'footprint': 'n' * length, 'kind': None, 'part number': None}]
            elements = [{'type': 'source_component', 'source_component_id': 's', 'name': 'U1'},
                        {'type': 'pcb_component', 'pcb_component_id': 'p',
                         'source_component_id': 's', 'center': {'x': 0, 'y': 5},
                         'layer': 'top'}]
            said = check.Notes([('target.feature_dropped', self.KEY + '/footprint/name')], False)
            cell = check.compare_parts(source, check.written_parts(elements), said)
            self.assertEqual((len(cell.wrong), len(cell.noted)), (wrong, 1 - wrong))

    def chip(self, written, *notes):
        source = [{'key': self.KEY, 'ref': 'U1', 'at': (0, 5), 'side': 'top', 'value': 'TL072',
                   'footprint': None, 'kind': None, 'part number': None}]
        element = {'type': 'source_component', 'source_component_id': 's', 'name': 'U1',
                   'ftype': 'simple_chip'}
        if written is not None:
            element['display_value'] = written
        elements = [element, {'type': 'pcb_component', 'pcb_component_id': 'p',
                              'source_component_id': 's', 'center': {'x': 0, 'y': 5},
                              'layer': 'top'}]
        said = check.Notes([('target.feature_dropped', self.KEY + path) for path in notes], False)
        return check.compare_parts(source, check.written_parts(elements), said)

    def test_a_chip_with_its_value(self):
        cell = self.chip('TL072')
        self.assertEqual((cell.wrong, cell.noted), ([], []))

    def test_a_chip_without_its_value(self):
        self.assertEqual(self.chip(None).wrong,
                         ["part U1 on top at (0, 5): value None, expected 'TL072'"])
        self.assertEqual(self.chip(None, '/value').wrong, [])

    def test_a_chip_with_a_wrong_value(self):
        cell = self.chip('TL074', '/value')
        self.assertEqual(cell.wrong,
                         ["part U1 on top at (0, 5): value 'TL074', expected 'TL072'"])

    def test_the_part_number_of_the_source_and_the_holder_of_loose_bodies(self):
        board = {'components': [{'designator': 'U1', 'side': 'Top', 'at': {'x': 0, 'y': 5},
                                 'properties': {'MPN': 'ABC-123'}}], 'free_models': [{}]}

        def judged(number, holder='free-bodies-0', bodies=1):
            elements = []
            for i, (name, y) in enumerate((('U1', 5), (holder, 0))):
                elements += [{'type': 'source_component', 'source_component_id': f's{i}',
                              'name': name, 'ftype': 'simple_chip'},
                             {'type': 'pcb_component', 'pcb_component_id': f'p{i}',
                              'source_component_id': f's{i}', 'center': {'x': 0, 'y': y},
                              'layer': 'top'}]
            if number:
                elements[0]['manufacturer_part_number'] = number
            source = check.source_parts({**board, 'free_models': [{}] * bodies})
            return check.compare_parts(source, check.written_parts(elements),
                                       check.Notes([], False)).wrong
        self.assertEqual(judged('ABC-123'), [])
        self.assertEqual(judged(None),
                         ["part U1 on top at (0, 5): manufacturer part number None, "
                          "expected 'ABC-123'"])
        self.assertEqual(judged('ABC-123', holder='U2'),
                         ['part U2 on top at (0, 0) is not in the source'])
        self.assertEqual(judged('ABC-123', bodies=0),
                         ['part free-bodies-0 on top at (0, 0) is not in the source'])

    def test_a_line_without_a_length_is_a_dot(self):
        dot = {'from': {'x': 1, 'y': 2}, 'to': {'x': 1, 'y': 2}, 'width': 0.4, 'layer': 0,
               'owner': None}
        kind, drawn = check.as_drawn('Line', dot)
        x0, y0, x1, y1 = check.bounds([check.contour_of(drawn['contour'])])
        for got, want in zip((x0, y0, x1, y1), (0.8, 1.8, 1.2, 2.2)):
            self.assertAlmostEqual(got, want)
        self.assertEqual(kind, 'Area')
        for other in ({**dot, 'to': {'x': 1, 'y': 3}}, {**dot, 'width': 0}):
            self.assertEqual(check.as_drawn('Line', other), ('Line', other))

    def test_a_missing_part_is_wrong(self):
        source = [{'key': self.KEY, 'ref': 'R1', 'at': (0, 0), 'side': 'top', 'value': None,
                   'footprint': None, 'kind': None, 'part number': None}]
        cell = check.compare_parts(source, [], check.Notes([], False))
        self.assertEqual(cell.wrong, ['part R1 on top at (0, 0) is missing'])


class SilkWidthTests(unittest.TestCase):
    """A drawing without a width is drawn as wide as the note on it says, and no other way."""

    def compare(self, kind, drawn, source_width=0, *notes, **more):
        circle = kind == 'circle'
        source = [{**more, 'key': '/graphics/0', 'side': 'top', 'width': source_width, 'part': '', 'group': 1,
                   'circle': (5.0, 5.0, 0.2) if circle else None, 'area': None,
                   'lines': [{'points': [(1, 1), (3, 1)], 'fields': ['/geometry/path/0']}]}]
        element = ({'type': 'pcb_silkscreen_circle', 'layer': 'top', 'radius': 0.2,
                    'center': {'x': 5, 'y': 5}, 'is_filled': False, 'stroke_width': drawn}
                   if circle else
                   {'type': 'pcb_silkscreen_line', 'layer': 'top', 'x1': 1, 'y1': 1, 'x2': 3,
                    'y2': 1, 'stroke_width': drawn})
        return check.compare_silk(source, [], [element], check.Notes(notes, False)).result()

    def test_a_note_gives_the_width(self):
        note = ('geometry.approximated', '/graphics/0', 0.1)
        for kind in ('circle', 'line'):
            with self.subTest(kind):
                self.assertEqual(self.compare(kind, 0.1, 0, note)['result'], 'noted')
                self.assertEqual(self.compare(kind, 0.1)['result'], 'wrong')
                self.assertEqual(self.compare(kind, 0.3, 0, note)['result'], 'wrong')
                self.assertEqual(self.compare(kind, 0.1, 0.2, note)['result'], 'wrong')
                other = ('geometry.approximated', '/graphics/1', 0.1)
                self.assertEqual(self.compare(kind, 0.1, 0, other)['result'], 'wrong')

    def test_the_note_decides_and_not_the_document(self):
        # The document gives the drawing 0.15 mm, and the note says 0.1 mm.
        note = ('geometry.approximated', '/graphics/0', 0.1)
        for kind in ('circle', 'line'):
            for drawn, word in ((0.1, 'noted'), (0.15, 'wrong')):
                with self.subTest(kind, drawn=drawn):
                    found = self.compare(kind, drawn, 0.15, note, widened=True)
                    self.assertEqual(found['result'], word, found)
            self.assertEqual(self.compare(kind, 0.15, 0.15, widened=True)['result'], 'wrong')

    def test_a_dashed_line_that_is_solid_needs_its_note(self):
        lost = ('target.feature_dropped', '/graphics/0/stroke/style', None)
        self.assertEqual(self.compare('line', 0.2, 0.2, style='dashed')['wrong'],
                         ['line on top at (1, 1): solid, expected dashed lines'])
        self.assertEqual(self.compare('line', 0.2, 0.2, lost, style='dashed')['result'], 'noted')


class SilkPartTests(unittest.TestCase):
    def compare(self, part):
        source = [{'key': '/graphics/0', 'side': 'top', 'width': 0.15,
                   'part': 'R1', 'circle': None, 'area': None,
                   'lines': [{'points': [(24, 15.8), (26, 15.8)],
                              'fields': ['/geometry/path/0']}]}]
        elements = [
            {'type': 'source_component', 'source_component_id': 's', 'name': 'R1'},
            {'type': 'pcb_component', 'pcb_component_id': 'c', 'source_component_id': 's'},
            {'type': 'pcb_silkscreen_line', 'pcb_component_id': part, 'layer': 'top',
             'x1': 24, 'y1': 15.8, 'x2': 26, 'y2': 15.8, 'stroke_width': 0.15}]
        return check.compare_silk(source, [], elements, check.Notes([], False))

    def test_right_part(self):
        self.assertEqual(self.compare('c').wrong, [])

    def test_wrong_part(self):
        self.assertTrue(any('in R2, expected R1' in s for s in self.compare('R2').wrong))

    def test_no_part(self):
        self.assertTrue(any('in no part, expected R1' in s for s in self.compare('').wrong))

    def test_a_part_whose_name_a_note_leaves_out(self):
        parts = [{'key': f'/boards/board/components/component-{i}', 'ref': 'L1', 'side': 'top',
                  'at': (5.0 * i, 0.0)} for i in range(2)]
        elements = [e for i, name in enumerate(('L1', '')) for e in (
            {'type': 'source_component', 'source_component_id': f's{i}', 'name': name},
            {'type': 'pcb_component', 'pcb_component_id': f'c{i}', 'source_component_id': f's{i}',
             'layer': 'top', 'center': {'x': 5.0 * i, 'y': 0.0}})]

        def second(parts, *paths):
            notes = check.Notes([('target.feature_dropped', path) for path in paths], True)
            return check.with_dropped_names(parts, elements, notes)[2]['name']
        note = parts[1]['key'] + '/designator'
        self.assertEqual(second(parts, note), 'L1')
        self.assertEqual(second(parts, '/components/1/designator'), 'L1')
        # Without its own note, or with no part or two parts at its place, it stays without a name.
        self.assertEqual(second(parts), '')
        self.assertEqual(second(parts, parts[0]['key'] + '/designator'), '')
        self.assertEqual(second(parts[:1], note), '')
        self.assertEqual(second(parts + [{**parts[1], 'ref': 'L2'}], note), '')

    def test_the_part_of_a_text_and_of_an_object_in_the_document(self):
        board = source()
        board['board']['components'] = [{'designator': 'R1', 'side': 'Top'}]
        board['board']['layers'].append({'kind': 'Silkscreen', 'side': 'Top', 'position': None})
        silk = len(board['board']['layers']) - 1
        board['board']['texts'] = [{'layer': silk, 'content': 'A', 'height': 1.0, 'component': part,
                                    'at': {'x': 1.0, 'y': 2.0}} for part in (0, None)]
        self.assertEqual([t['part'] for t in check.source_board(board)['silk_texts']], ['R1', ''])
        document = {'components': {'c': {'designator': 'R2'}}}
        for owner, expected in ((None, ''), ({'kind': 'component', 'id': 'c'}, 'R2'),
                                ({'kind': 'graphic', 'id': 'c'}, '')):
            self.assertEqual(check.part_of(document, {'owner': owner}), expected)


class DrawingTests(unittest.TestCase):
    """A courtyard rectangle of R1, a fabrication line, a mechanical line, and a text."""
    DRAWN = '/boards/board/graphics/graphic-'

    def fixture(self):
        board, elements = source(), written()
        layers = board['board']['layers']
        layers += [{**layer('Other', 'Top'), 'purpose': 'Courtyard'},
                   {**layer('Other', 'Bottom'), 'purpose': 'Assembly'}, layer('Other', 'Top')]

        def line(on, y):
            return {'Line': {'layer': on, 'from': {'x': 1, 'y': y}, 'to': {'x': 4, 'y': y},
                             'width': 0.1, 'owner': None}}
        board['board']['graphics'] = [
            {'Area': {'layer': 4, 'contour': lines(corners(4, 9, 6, 11)), 'holes': [],
                      'owner': 'R1'}},
            line(5, 2), line(6, 3)]
        board['board']['texts'] = [{'layer': 5, 'content': 'A1', 'height': 1.5,
                                    'at': {'x': 25.0, 'y': 10.0}}]
        elements += [
            {'type': 'pcb_courtyard_polygon', 'layer': 'top', 'pcb_component_id': 'p',
             'points': points(corners(4, 9, 6, 11))},
            {'type': 'pcb_fabrication_note_path', 'layer': 'bottom', 'stroke_width': 0.1,
             'route': points([(1, 2), (4, 2)])},
            {'type': 'pcb_note_line', 'layer': 'top', 'x1': 1, 'y1': 3, 'x2': 4, 'y2': 3,
             'stroke_width': 0.1},
            {'type': 'pcb_fabrication_note_text', 'layer': 'bottom', 'text': 'A1',
             'font_size': 1.5, 'anchor_position': {'x': 25, 'y': 10}}]
        return board, elements

    def test_every_drawing_is_there(self):
        found = cells(*self.fixture())['drawings']
        self.assertEqual((found['result'], found['compared']), ('right', 4), found)

    def test_a_missing_or_moved_drawing_needs_a_note(self):
        board, elements = self.fixture()
        elements.remove(by_type(elements, 'pcb_note_line'))
        self.assertEqual(cells(board, elements)['drawings']['result'], 'wrong')
        found = cells(board, elements, self.DRAWN + '2')['drawings']
        self.assertEqual(found['result'], 'noted', found)
        board, elements = self.fixture()
        by_type(elements, 'pcb_fabrication_note_path')['layer'] = 'top'
        self.assertEqual(cells(board, elements)['drawings']['result'], 'wrong')

    def test_a_counted_note_excuses_no_more_than_its_count(self):
        board, elements = self.fixture()
        board['board']['graphics'] += [
            {'Line': {'layer': 6, 'from': {'x': 1, 'y': y}, 'to': {'x': 4, 'y': y},
                      'width': 0.1, 'owner': None}} for y in (5, 6, 7)]
        for count, result in ((4, 'noted'), (3, 'wrong')):
            without = [e for e in elements if e['type'] != 'pcb_note_line']
            notes = {'document': [], 'circuit_json': [
                {'code': 'target.feature_dropped', 'paths': [self.DRAWN + '2'], 'count': count}]}
            found = check.compare(check.source_board(board), without, check.adapted_notes(notes))
            self.assertEqual(found['drawings']['result'], result, found)

    def test_a_counted_note_on_a_field_excuses_that_field_only(self):
        def text(number, group='Fab'):
            return {'key': f'/texts/{number}', 'group': group, 'turn': 0.0, 'mirror': True}

        turned = {'turn': 90.0, 'mirror': None, 'knockout': None, 'anchor': None}
        plain = {**turned, 'turn': 0.0}

        def result(count, *pairs):
            notes = check.Notes([('target.feature_dropped', '/texts/0/mirror')], False,
                                [(count, ['/texts/0/mirror'])])
            notes.budget({f'/texts/{i}': 'Fab' for i in range(4)})
            cell = check.Cell(len(pairs))
            for own, read in pairs:
                check.compare_look(cell, own, read, 'text', notes)
            # It never excuses a text that is missing.
            self.assertFalse(notes.spare('Fab'))
            return len(cell.noted), len(cell.wrong)

        three = [(text(i), plain) for i in range(3)]
        self.assertEqual(result(3, *three), (3, 0))
        self.assertEqual(result(2, *three), (2, 1))
        # Neither another field of the same layer nor the same field of another layer.
        self.assertEqual(result(4, (text(1), turned)), (1, 1))
        self.assertEqual(result(4, (text(1, 'Other'), plain)), (0, 1))


class UnseenLossTests(unittest.TestCase):
    """Faults that once came out right."""

    def test_a_small_gap_that_is_filled_is_wrong(self):
        # 0.03 mm2, less than the edges of the plane times the tolerance.
        board = source()
        board['board']['copper'][4]['Region']['holes'].append(ring(10, 12, 0.1))
        found = cells(board, written())['areas']
        self.assertEqual(found['result'], 'wrong', found)
        self.assertTrue(all('is missing' in text for text in found['wrong']), found)

    def test_a_small_gap_that_is_extra_is_wrong(self):
        elements = written()
        by_type(elements, 'pcb_copper_pour')['brep_shape']['inner_rings'].append(
            {'vertices': [{'x': 10.1, 'y': 12, 'bulge': 1}, {'x': 9.9, 'y': 12, 'bulge': 1}]})
        found = cells(source(), elements)['areas']
        self.assertEqual(found['result'], 'wrong', found)

    def test_silkscreen_text_must_stand_as_the_source_has_it(self):
        fixture = SilkscreenTests('test_each_fault_is_wrong').fixture
        for field, value, path in (('ccw_rotation', 90, '/rotation'),
                                   ('is_mirrored', True, '/mirror'),
                                   ('is_knockout', True, '/knockout'),
                                   ('anchor_alignment', 'top_left', '/anchor')):
            board, elements = fixture()
            board['board']['texts'][0].update(
                rotation_deg=0.0, mirrored=False, knockout=False,
                anchor={'horizontal': 'Center', 'vertical': 'Center'})
            drawn = SilkscreenTests.DRAWN + '0', '/boards/board/texts/text-0'
            text = by_type(elements, 'pcb_silkscreen_text')
            before = cells(board, elements, drawn[0])['silkscreen']
            self.assertEqual(before['wrong'], [], before)
            text[field] = value
            found = cells(board, elements, drawn[0])['silkscreen']
            self.assertEqual(len(found['wrong']), 1, (field, found))
            found = cells(board, elements, drawn[0], drawn[1] + path)['silkscreen']
            self.assertEqual((found['wrong'], found['result']), ([], 'noted'), (field, found))

    def test_copper_text_keeps_its_size(self):
        board, elements = source(), written()
        board['board']['texts'] = [{'layer': 1, 'content': 'I', 'height': 2.0,
                                    'at': {'x': 25.0, 'y': 10.0}}]
        text = {'type': 'pcb_copper_text', 'text': 'I', 'layer': 'top',
                'anchor_position': {'x': 25, 'y': 10}, 'font_size': 1.0}
        self.assertEqual(cells(board, elements + [text])['areas']['result'], 'wrong')

    def test_copper_far_larger_than_a_letter_is_not_one(self):
        board, elements = source(), written()
        board['board']['texts'] = [{'layer': 1, 'content': 'I', 'height': 2.0,
                                    'at': {'x': 25.0, 'y': 10.0}}]
        blob = {'type': 'pcb_copper_pour', 'pcb_copper_pour_id': 'i', 'shape': 'polygon',
                'layer': 'top', 'points': points(corners(15, 2, 35, 18))}
        found = cells(board, elements + [blob], '/texts/0')['areas']
        self.assertEqual(found['result'], 'wrong', found)

    def test_a_part_keeps_its_turn_and_whether_it_is_fitted(self):
        part = {'designator': 'R1', 'side': 'Top', 'at': {'x': 1, 'y': 2},
                'fitted': False, 'rotation_deg': 90.0}
        placed = {'type': 'pcb_component', 'pcb_component_id': 'p', 'source_component_id': 's',
                  'center': {'x': 1, 'y': 2}, 'layer': 'top', 'do_not_place': True, 'rotation': 90}
        def found(**changes):
            elements = [{'type': 'source_component', 'source_component_id': 's', 'name': 'R1'},
                        {**placed, **changes}]
            return check.compare_parts(check.source_parts({'components': [part]}),
                                       check.written_parts(elements),
                                       check.Notes([], False)).wrong
        self.assertEqual(found(), [])
        self.assertEqual(len(found(do_not_place=False)), 1)
        self.assertEqual(len(found(do_not_place=None)), 1)
        self.assertEqual(len(found(rotation=270)), 1)

    def test_a_port_away_from_every_pad_is_wrong(self):
        elements = circuit()
        next(e for e in elements if e['type'] == 'pcb_port')['x'] += 0.05
        found = check.compare_connections(neutral_board(), elements, noted()).result()
        self.assertEqual(found['result'], 'wrong', found)

    def test_a_note_that_nothing_is_left_out_excuses_nothing_missing(self):
        elements = written()
        elements.remove(by_type(elements, 'pcb_via'))
        notes = {'document': [], 'circuit_json': [
            {'code': 'geometry.approximated', 'paths': ['/boards/board/vias/copper-0']}]}
        found = check.compare(check.source_board(source()), elements, check.adapted_notes(notes))
        for column in ('nets', 'drills', 'pads'):
            self.assertEqual(found[column]['result'], 'wrong', found[column])

    def test_a_note_on_the_margins_does_not_say_that_a_mask_is_open(self):
        elements = circuit()
        elements[0].pop('soldermask_margin')
        elements[0]['is_covered_with_solder_mask'] = True
        found = check.compare_mask(neutral_board(), elements,
                                   noted(f'{SMT}/padstack/margins')).result()
        self.assertEqual(found['result'], 'wrong', found)

    def test_a_wire_keeps_its_width_to_its_end(self):
        board, elements = TrackTests('test_tracks_and_each_fault').fixture()
        elements[-1]['route'][-1]['width'] = 0.7
        self.assertEqual(cells(board, elements)['tracks']['result'], 'wrong')



class StackedViaTests(unittest.TestCase):
    def test_holes_at_one_place_pair_by_their_layers(self):
        def hole(start, end, key):
            return {'plated': True, 'shape': {'x': 1.0, 'y': 2.0, 'w': 0.1, 'h': 0.1, 'r': 0.05,
                                              'turn': 0.0}, 'span': (start, end), 'key': key}
        upper, lower = hole('top', 'inner1', 'a'), hole('inner1', 'bottom', 'b')
        cell = check.compare_drills([upper, lower], [lower, upper],
                                    check.adapted_notes({'document': [], 'circuit_json': []}))
        self.assertEqual(cell.result()['result'], 'right', cell.result())


class FrameTests(unittest.TestCase):
    def test_a_framed_text_is_expected_in_the_lines_of_its_frame(self):
        board = source()
        board['board']['layers'].append(layer('Silkscreen', 'Top', None))
        text = {'layer': len(board['board']['layers']) - 1, 'at': {'x': 2.0, 'y': 3.0},
                'content': 'SAMPLE TEXT', 'height': 1.0, 'font': None}
        board['board']['texts'] = [dict(text), {**text, 'frame': {
            'lines': ['SAMPLE', 'TEXT'], 'extension': 0.0}}]
        found = check.source_board(board)['silk_texts']
        self.assertEqual([t['text'] for t in found], ['SAMPLE TEXT', 'SAMPLE\nTEXT'])


def graphic(layer_id, start, end, width=0.2, **stroke):
    """A line of a document."""
    return {'layer': layer_id, 'stroke': {'width': width, **stroke}, 'filled': None,
            'geometry': {'type': 'path', 'path': [
                {'curve': {'type': 'line', 'start': xy(*start), 'end': xy(*end)}}]}}


class StricterDrawingTests(unittest.TestCase):
    """What a drawing or a text loses needs a note of its own."""

    @staticmethod
    def drawn(kind, **more):
        """A line from (1, 2) to (4, 2), 0.2 mm wide, on the top layer of this kind."""
        return {'key': '/graphics/0', 'group': ('drawing', 4), 'layer': (kind, 'top'),
                'filled': False, 'width': 0.2, 'circle': None, 'part': '',
                'lines': [{'points': [(1, 2), (4, 2)], 'fields': ['/geometry/path/0']}], **more}

    LINE = {'type': 'pcb_note_line', 'layer': 'top', 'x1': 1, 'y1': 2, 'x2': 4, 'y2': 2,
            'stroke_width': 0.2}

    @staticmethod
    def compare(source, elements, *paths, counted=(), document=None, raw=None, texts=()):
        notes = check.Notes([('target.feature_dropped', path) for path in paths], True, counted)
        notes.budget({item['key']: item['group'] for item in (*source, *texts)})
        return check.compare_drawings(source, list(texts), elements, notes, document, raw)

    def test_the_pen_of_a_courtyard_needs_its_note(self):
        source = [self.drawn('courtyard')]
        elements = [{'type': 'pcb_courtyard_outline', 'layer': 'top',
                     'outline': points([(1, 2), (4, 2)])}]
        cell = self.compare(source, elements)
        self.assertEqual(cell.wrong, ['drawing on the top courtyard layer at (1, 2): without a '
                                      'width, expected 0.2 mm wide'])
        for path, word in (('/stroke', 'noted'), ('', 'wrong'), ('/filled', 'wrong')):
            cell = self.compare(source, elements, f'/graphics/0{path}')
            self.assertEqual(cell.result()['result'], word, path)
        # A note that counts two pens and lists the other one.
        other = self.drawn('courtyard', key='/graphics/1',
                           lines=[{'points': [(1, 5), (4, 5)], 'fields': ['/geometry/path/0']}])
        elements.append({**elements[0], 'outline': points([(1, 5), (4, 5)])})
        listed = '/graphics/1/stroke'
        for count, word in ((2, 'noted'), (1, 'wrong')):
            cell = self.compare([*source, other], elements, listed, counted=[(count, [listed])])
            self.assertEqual(cell.result()['result'], word, count)

    def test_a_count_of_texts_excuses_no_drawing(self):
        source = [self.drawn('mechanical')]
        text = {'key': '/boards/board/texts/text-0', 'group': ('text', 4), 'part': '',
                'layer': ('mechanical', 'top'), 'text': 'A', 'at': (9.0, 9.0), 'height': 1.0}
        path = text['key']
        cell = self.compare(source, [], path, counted=[(2, [path])], texts=[text])
        self.assertEqual(cell.wrong, ['drawing on the top mechanical layer at (1, 2) is missing, '
                                      '0.2 mm wide'])
        self.assertEqual(cell.noted, ["text 'A' on the top mechanical layer at (9, 9) is "
                                      'missing, 1 mm high'])

    def test_a_dashed_line_is_dashed_or_noted(self):
        dashed, solid = {**self.LINE, 'is_dashed': True}, self.LINE
        lost = '/graphics/0/stroke/style'
        label = 'drawing on the top mechanical layer at (1, 2): '
        for style, element, paths, wrong in (
                ('dashed', dashed, (), []),
                ('dashed', solid, (), [f'{label}solid, expected dashed lines']),
                ('dash_dot', dashed, (), [f'{label}dashed, expected dash dot lines']),
                ('solid', dashed, (lost,), [f'{label}dashed, expected solid lines']),
                ('dotted', solid, (lost,), []),
                ('solid', solid, (), [])):
            cell = self.compare([self.drawn('mechanical', style=style)], [element], *paths)
            self.assertEqual(cell.wrong, wrong, (style, paths))

    def test_the_name_of_a_note_is_that_of_its_layer(self):
        source = [self.drawn('mechanical', name='Mechanical 1')]
        for name, wrong in (('Mechanical 1', []), (None, [
                "drawing on the top mechanical layer at (1, 2): named None, expected "
                "'Mechanical 1'"])):
            self.assertEqual(self.compare(source, [{**self.LINE, 'name': name}]).wrong, wrong)
        self.assertEqual(check.note_name(('fabrication', 'top'), {'name': 'F.Fab'}), None)
        self.assertEqual(check.note_name(('mechanical', 'none'), {'name': 'Notes'}), 'Notes')

    def test_styles_and_widths_come_from_the_document(self):
        document = {'boards': {'board': {'graphics': {
            'graphic-0': graphic('layer-4', (1, 2), (4, 2), 0.1, style='dashed')}}}}
        source = {'silk': [], 'drawings': [self.drawn('mechanical', width=0.0)], 'tracks': []}
        check.add_strokes(source, document)
        [item] = source['drawings']
        self.assertEqual((item['style'], item['width']), ('dashed', 0.1))
        element = {**self.LINE, 'stroke_width': 0.1, 'is_dashed': True}
        self.assertEqual(self.compare([item], [element]).wrong,
                         ['drawing on the top mechanical layer at (1, 2): 0.1 mm wide, and the '
                          'source states a width of zero'])
        # Its note says how wide it is, and explains no other width.
        for code, bound, count in (('geometry.approximated', 0.1, 1),
                                   ('geometry.approximated', 0.2, 0),
                                   ('target.intent_flattened', None, 0)):
            notes = check.Notes([(code, '/graphics/0', bound)], True)
            cell = check.compare_drawings([item], [], [element], notes)
            self.assertEqual((len(cell.noted), len(cell.wrong)), (count, 1 - count), code)

    def test_a_line_that_is_found_by_its_place_alone_is_there(self):
        def nothing(lines, edges, tests, matched=None):
            return [(line, 'missing') for line in lines], list(range(len(edges)))
        with mock.patch.object(check, 'match_in_turn', nothing):
            for width, wrong in ((0.2, []), (0.3, ['drawing on the top mechanical layer at '
                                                   '(1, 2): 0.3 mm wide, expected 0.2 mm wide'])):
                cell = self.compare([self.drawn('mechanical')],
                                    [{**self.LINE, 'stroke_width': width}])
                self.assertEqual(cell.wrong, wrong)

    def test_drawings_on_a_layer_without_an_element_are_counted(self):
        document = {'boards': {'board': {
            'layers': {'layer-1': {'kind': 'outline', 'name': 'Edge'},
                       'layer-2': {'kind': 'paste', 'name': 'Paste'}},
            'graphics': {f'graphic-{i}': graphic('layer-1', (i, 2), (i, 4)) for i in range(3)},
            'texts': {'text-0': {'layer': 'layer-2', 'position': xy(5, 6), 'text': 'A'}}}}}
        first, text = '/boards/board/graphics/graphic-0', '/boards/board/texts/text-0'
        cell = self.compare([], [], document=document)
        self.assertEqual(cell.compared, 4)
        self.assertEqual(cell.wrong, [
            '3 drawing(s) on the outline layer Edge, one at (0, 2): not in the file, and the '
            'notes name or count 0',
            '1 text(s) on the paste layer Paste, one at (5, 6): not in the file, and the notes '
            'name or count 0'])
        for count, wrong in ((3, 0), (2, 1), (4, 1)):
            cell = self.compare([], [], first, text, counted=[(count, [first])],
                                document=document)
            self.assertEqual(len(cell.wrong), wrong, count)

    def test_what_the_document_lacks_needs_a_note(self):
        layers = [{'kind': 'Outline', 'side': None, 'name': 'Edge'},
                  {'kind': 'Paste', 'side': 'Top', 'name': 'Paste'}]
        raw = {'board': {
            'layers': layers, 'mask_openings': [],
            'graphics': [{'Line': {'layer': 0, 'from': xy(1, 2), 'to': xy(3, 2), 'width': 0.0}}],
            'texts': [{'layer': 1, 'content': 'A', 'at': xy(5, 6)}]}}
        document = {'boards': {'board': {'layers': {}}}}
        cell = self.compare([], [], document=document, raw=raw)
        self.assertEqual(cell.wrong, [
            'drawing 0 on the layer Edge at (1, 2): not in the document',
            "text 'A' on the layer Paste at (5, 6): not in the document"])
        cell = self.compare([], [], '/graphics/0', '/texts/0', document=document, raw=raw)
        self.assertEqual((cell.wrong, len(cell.noted)), ([], 2))
        own = '/boards/board/graphics/graphic-0', '/boards/board/texts/text-0'
        cell = self.compare([], [], *own, document=document, raw=raw)
        self.assertEqual((cell.wrong, len(cell.noted)), ([], 2))
        raw['board'].update(graphics=[], texts=[], mask_openings=[
            {'contour': lines(corners(0, 0, 2, 2)), 'holes': []}])
        cell = self.compare([], [], '/graphics/0', document=document, raw=raw)
        self.assertEqual(cell.wrong, ['opening of the solder mask at (1, 1): not in the document'])
        # A note about another opening does not count, and one that names this one does.
        cell = self.compare([], [], '/boards/board/graphics/mask-opening-1', document=document,
                            raw=raw)
        self.assertEqual(len(cell.wrong), 1)
        cell = self.compare([], [], '/boards/board/graphics/mask-opening-0', document=document,
                            raw=raw)
        self.assertEqual((cell.wrong, len(cell.noted)), ([], 1))

    def test_paste_drawings_without_a_shape_need_a_note(self):
        layers = [layer('Paste', 'Top')]
        corner = {'segments': lines([(1, 5), (4, 5), (4, 7)])['segments'][:2]}
        bent = {'Path': {'layer': 0, 'contour': corner, 'width': 0.5, 'owner': None}}
        round_line = {'Arc': {'layer': 0, 'center': xy(8, 8), 'radius': 2.0, 'width': 0.2,
                              'start_deg': 0.0, 'end_deg': 90.0, 'owner': None}}
        pastes = check.source_drawn_paste([bent, round_line], layers)

        def judged(*paths, counted=()):
            notes = check.Notes([('target.feature_dropped', path) for path in paths], True,
                                counted)
            notes.budget({paste['key']: paste['group'] for paste in pastes})
            return check.compare_paste(pastes, [], notes)
        self.assertEqual(judged().wrong, [
            'paste of drawing 0 at (1, 5) on top is missing: 2 line(s) or arc(s), '
            '0.5 mm wide',
            'paste of drawing 1 at (10, 8) on top is missing: 1 line(s) or arc(s), '
            '0.2 mm wide'])
        self.assertEqual(len(judged('/graphics/0').wrong), 1)
        self.assertEqual(judged('/graphics/0', '/graphics/1').wrong, [])
        self.assertEqual(judged('/graphics/0', counted=[(2, ['/graphics/0'])]).wrong, [])


class NarrowNoteTests(unittest.TestCase):
    def test_a_note_on_one_layer_excuses_no_other_layer_of_a_pad(self):
        land = {'key': '/copper/0', 'via': False, 'unsayable': True,
                'ids': {'top': 'layer-1', 'inner1': 'layer-10'}}

        def gone(layer_name, *paths):
            return check.gone(land, layer_name, noted(*paths))
        layers = '/copper/0/padstack/layers'
        self.assertTrue(gone('top', '/copper/0'))
        self.assertTrue(gone('top', f'{layers}/layer-1'))
        self.assertFalse(gone('top', f'{layers}/layer-10'))
        self.assertFalse(gone(None, f'{layers}/layer-1'))
        # Of a part on the bottom, the source does not say which inner layer it is.
        below = {**land, 'below': True}
        self.assertTrue(check.gone(below, 'inner1', noted(f'{layers}/layer-2')))

    def test_one_area_drawn_twice_is_wrong(self):
        board, elements = source(), written()
        pour = by_type(elements, 'pcb_copper_pour')
        found = cells(board, elements + [{**pour, 'pcb_copper_pour_id': 'again'}])['areas']
        self.assertEqual(found['wrong'], ['area on inner1 on GND at (17, 10): drawn 2 times, '
                                          'expected 1'])
        board['board']['copper'].append(board['board']['copper'][4])
        found = cells(board, elements + [{**pour, 'pcb_copper_pour_id': 'again'}])['areas']
        self.assertEqual(found['result'], 'right', found)

    def test_a_size_that_the_source_does_not_state_is_wrong(self):
        source_part = {'key': '/c', 'ref': 'R1', 'at': (1, 2), 'side': 'top', 'value': None,
                       'footprint': None, 'kind': None, 'part number': None}
        elements = [{'type': 'source_component', 'source_component_id': 's', 'name': 'R1'},
                    {'type': 'pcb_component', 'pcb_component_id': 'p', 'source_component_id': 's',
                     'center': {'x': 1, 'y': 2}, 'layer': 'top', 'width': 0, 'height': 0}]
        for width, wrong in ((0, []), (3, ['part R1 on top at (1, 2): a size of 3 x 0 mm, and '
                                           'the source states none'])):
            elements[1]['width'] = width
            cell = check.compare_parts([source_part], check.written_parts(elements), noted())
            self.assertEqual(cell.wrong, wrong)


class OnePlaceTests(unittest.TestCase):
    """Two objects at one place are neither swapped nor counted twice."""

    def test_two_equal_lines_of_two_parts(self):
        source = [{'key': f'/graphics/{i}', 'side': 'top', 'width': 0.15, 'part': part,
                   'circle': None, 'area': None, 'group': ('drawing', 4),
                   'lines': [{'points': [(1, 2), (3, 2)], 'fields': ['/geometry/path/0']}]}
                  for i, part in enumerate(('R1', 'R2'))]
        elements = [e for i, name in enumerate(('R1', 'R2')) for e in (
            {'type': 'source_component', 'source_component_id': f's{i}', 'name': name},
            {'type': 'pcb_component', 'pcb_component_id': f'c{i}',
             'source_component_id': f's{i}'})]
        drawn = [{'type': 'pcb_silkscreen_line', 'pcb_component_id': f'c{i}', 'layer': 'top',
                  'x1': 1, 'y1': 2, 'x2': 3, 'y2': 2, 'stroke_width': 0.15} for i in (1, 0)]
        for order in (drawn, drawn[::-1]):
            cell = check.compare_silk(source, [], elements + order, noted())
            self.assertEqual(cell.wrong, [])
        cell = check.compare_silk(source, [], elements + [drawn[0], drawn[0]], noted())
        self.assertEqual(cell.wrong, ['line on top at (1, 2): in R2, expected R1'])

    def test_two_texts_that_differ_in_their_turn_alone(self):
        texts = [{'key': f'/t/{i}', 'group': ('text', 4), 'part': '', 'side': 'top', 'text': 'A',
                  'at': (1.0, 2.0), 'height': 1.0, 'turn': turn} for i, turn in enumerate((0, 90))]
        drawn = [{'type': 'pcb_silkscreen_text', 'layer': 'top', 'text': 'A', 'font_size': 1,
                  'anchor_position': {'x': 1, 'y': 2}, 'ccw_rotation': turn} for turn in (90, 0)]
        self.assertEqual(check.compare_silk([], texts, drawn, noted()).wrong, [])
        cell = check.compare_silk([], texts, [drawn[0], drawn[0]], noted())
        self.assertEqual(cell.wrong, ["text 'A' on top at (1, 2): turned 90, expected 0 degrees"])
        # The one that a note leaves out is the one that is missing.
        texts[0]['turn'] = 90
        for gone in (0, 1):
            cell = check.compare_silk([], texts, drawn[:1], noted(f'/t/{gone}'))
            self.assertEqual((cell.wrong, len(cell.noted)), ([], 1), gone)

    def parts(self, *said):
        """The source or the file with parts at (5, 5): each a name, a side, and a turn."""
        elements = []
        for i, (name, side, turn) in enumerate(said):
            elements += [{'type': 'source_component', 'source_component_id': f's{i}',
                          'name': name},
                         {'type': 'pcb_component', 'pcb_component_id': f'p{i}', 'layer': side,
                          'source_component_id': f's{i}', 'center': {'x': 5, 'y': 5},
                          'rotation': turn}]
        return check.written_parts(elements)

    def test_parts_on_both_sides_of_one_place(self):
        wanted = [{'key': f'/c/{i}', 'ref': name, 'side': side, 'at': (5.0, 5.0), 'turn': turn,
                   'value': None, 'footprint': None, 'kind': None, 'part number': None}
                  for i, (name, side, turn) in enumerate((('R1', 'top', 0.0),
                                                          ('R2', 'bottom', 90.0)))]

        def wrong(*said, notes=()):
            return check.compare_parts(wanted, self.parts(*said), noted(*notes)).wrong
        self.assertEqual(wrong(('R2', 'bottom', 90), ('R1', 'top', 0)), [])
        # Their sides are swapped, and so are their names.
        self.assertEqual(wrong(('R1', 'bottom', 90), ('R2', 'top', 0)), [
            "part R1 on top at (5, 5): named 'R2', expected 'R1'",
            "part R2 on bottom at (5, 5): named 'R1', expected 'R2'"])
        self.assertEqual(wrong(('R1', 'top', 0), ('R2', 'top', 90)), [
            'part R2 on bottom at (5, 5): on top, expected bottom'])
        # A note explains an empty name, not another one.
        note = ['/c/1/designator']
        self.assertEqual(wrong(('R1', 'top', 0), ('', 'bottom', 90), notes=note), [])
        self.assertEqual(len(wrong(('R1', 'top', 0), ('R3', 'bottom', 90), notes=note)), 1)
        self.assertEqual(len(wrong(('R1', 'top', 0), ('', 'bottom', 90))), 1)

    def test_a_pad_that_fits_no_element_leaves_the_others_theirs(self):
        # Two surface pads of 1 mm and 2 mm at one place. The first one fits neither element, and
        # the element of the second one stands first.
        document = neutral_board()
        board = document['boards']['b']
        first = board['footprints']['fp']['pads']['smt']
        first['padstack']['margins'] = {'mask_top': {'absolute': 0.3}}
        board['footprints']['fp']['pads'] = {
            'smt': first, 'wide': {**first, 'number': '3', 'padstack': {
                'layers': {'top': disc(2.0)}, 'margins': {'mask_top': {'absolute': 0.1}}}}}
        board['vias'], board['routes'] = {}, {}

        def pad_of(radius, margin):
            return {'type': 'pcb_smtpad', 'shape': 'circle', 'radius': radius, 'layer': 'top',
                    'is_covered_with_solder_mask': True, 'soldermask_margin': margin, **xy(0, 0)}
        cell = check.compare_mask(document, [pad_of(1.0, 0.1), pad_of(0.5, 0.2)], noted())
        self.assertEqual(len(cell.wrong), 1, cell.wrong)
        self.assertIn('1.400 x 1.400 mm open, expected 1.600 x 1.600 mm', cell.wrong[0])

    def test_two_keepouts_of_one_area(self):
        fixture = KeepoutTests('test_both_directions')
        document = fixture.document()
        own = document['boards']['board']['keepouts']
        own['l'] = {**own['k'], 'layers': ['b']}
        top, bottom = fixture.element(), fixture.element(layers=['bottom'])
        self.assertEqual(fixture.result(document, [bottom, top]), 'right')
        cell = check.compare_keepouts(document, [bottom, bottom], noted())
        self.assertEqual(cell.wrong, ['keepout k at (2.5, 4) on top: on bottom, expected top'])

    def test_a_turned_pad_and_a_mirrored_one_keep_their_place(self):
        # Two bars of 2 x 1 mm at one place, one turned a quarter, on either side of the board.
        board, elements = source(), written()
        plain = pad('7', 14.0, 14.0, 'Rectangle', 2.0, 1.0, 1)
        turned = pad('8', 14.0, 14.0, 'Rectangle', 2.0, 1.0, 2, rotation_deg=90.0)
        board['board']['copper'] += [plain, turned]

        def bar(number, side, turn):
            return {'type': 'pcb_smtpad', 'pcb_smtpad_id': number, 'shape': 'rotated_rect',
                    'x': 14, 'y': 14, 'width': 2, 'height': 1, 'corner_radius': 0,
                    'ccw_rotation': turn, 'layer': side, 'pcb_component_id': 'p',
                    'pcb_port_id': 'p1', 'port_hints': [number]}
        # Half a turn draws the same bar.
        found = cells(board, elements + [bar('8', 'bottom', 270), bar('7', 'top', 180)])
        self.assertEqual(found['pads']['result'], 'right', found['pads'])
        found = cells(board, elements + [bar('8', 'bottom', 0), bar('7', 'top', 0)])
        self.assertEqual(found['pads']['wrong'], [
            'pad R1 8 at (14, 14) on bottom: a rectangle of 2.000 x 1.000 mm, expected a rectangle '
            'of 2.000 x 1.000 mm at 90 degrees'])


class MessageTests(unittest.TestCase):
    """Each wrong object is one line: what it is, where, on which layer, and the value before and
    after."""

    def test_the_words_of_each_column(self):
        def change(kind, **fields):
            return lambda elements: by_type(elements, kind).update(fields)

        def drop(kind):
            return lambda elements: elements.remove(by_type(elements, kind))
        for fault, column, words in (
                (change('pcb_via', source_net_id=None), 'nets',
                 'via at (10, 5) on bottom, top: net missing, expected GND'),
                (change('pcb_smtpad', port_hints=['3']), 'nets',
                 'pad R1 1 at (5, 10) on top: number 3, expected 1'),
                (change('pcb_smtpad', pcb_component_id=None), 'nets',
                 'pad R1 1 at (5, 10) on top: part without a name, expected R1'),
                (change('pcb_via', outer_diameter=0.7), 'pads',
                 'via at (10, 5) on bottom, top: a circle of 0.700 mm, expected a circle of '
                 '0.600 mm'),
                (change('pcb_smtpad', layer='bottom'), 'pads',
                 'pad R1 1 at (5, 10): on bottom, expected top'),
                (drop('pcb_via'), 'pads',
                 'via at (10, 5) on bottom, top is missing: a circle of 0.600 mm'),
                (change('pcb_via', hole_diameter=0.4), 'drills',
                 'hole at (10, 5) from top to bottom: plated, a circle of 0.400 mm, expected '
                 'plated, a circle of 0.300 mm'),
                (drop('pcb_hole'), 'drills',
                 'unplated hole at (30, 5) from top to bottom is missing: a circle of 3.000 mm'),
                (change('pcb_cutout', radius=1.5), 'outline',
                 'cutout at (35, 15): a drawn shape of 3.000 x 3.000 mm, expected a drawn shape of '
                 '4.000 x 4.000 mm')):
            elements = written()
            fault(elements)
            self.assertIn(words, cells(source(), elements)[column]['wrong'])

    def test_a_track_on_another_layer_is_one_difference(self):
        fixture = TrackTests('test_tracks_and_each_fault').fixture
        first = 'track on top from (1, 2) to (4, 2), 0.5 mm wide, on net GND'
        second = 'track on top from (4, 2) to (4, 5), 0.5 mm wide, on net GND'
        for field, value, got, want in (('layer', 'bottom', 'on bottom', 'on top'),
                                        ('width', 0.7, '0.7 mm wide', '0.5 mm wide')):
            board, elements = fixture()
            for point in elements[-1]['route']:
                point[field] = value
            self.assertEqual(sorted(cells(board, elements)['tracks']['wrong']),
                             [f'{label}: {got}, expected {want}' for label in (first, second)])
        board, elements = fixture()
        elements[-1]['source_trace_id'] = None
        self.assertEqual(sorted(cells(board, elements)['tracks']['wrong']),
                         [f'{label}: on net none, expected on net GND'
                          for label in (first, second)])
        board, elements = fixture()
        self.assertEqual(sorted(cells(board, elements[:-1])['tracks']['wrong']),
                         [f'{label} is missing' for label in (first, second)])
        del board['board']['copper'][-1]
        self.assertEqual(cells(board, elements)['tracks']['wrong'], [f'{second} is extra'])

    def test_the_words_of_the_silkscreen(self):
        fixture = SilkscreenTests('test_each_fault_is_wrong')
        for kind, fields, words in (
                ('line', {'layer': 'bottom'},
                 'line on top at (1, 2): on bottom, expected on top'),
                ('line', {'stroke_width': 0.6},
                 'line on top at (1, 2): 0.6 mm wide, expected 0.5 mm wide'),
                ('circle', {'radius': 2.5},
                 'circle on bottom at (8, 8): on bottom with a radius of 2.5 mm, 0.2 mm wide, '
                 'expected on bottom with a radius of 2 mm, 0.2 mm wide'),
                ('text', {'text': 'R2', 'font_size': 2, 'layer': 'top'},
                 "text 'R1' on bottom at (25, 10): 'R2', on top, 2 mm high, expected 'R1', on "
                 'bottom, 1.5 mm high')):
            board, elements = fixture.fixture()
            by_type(elements, f'pcb_silkscreen_{kind}').update(fields)
            found = fixture.silk(board, elements, fixture.DRAWN + '0')
            self.assertEqual(found['wrong'], [words])

    def test_the_words_of_a_drawing(self):
        board, elements = DrawingTests('test_every_drawing_is_there').fixture()
        by_type(elements, 'pcb_fabrication_note_path')['layer'] = 'top'
        by_type(elements, 'pcb_note_line')['stroke_width'] = 0.3
        self.assertEqual(sorted(cells(board, elements)['drawings']['wrong']), [
            'drawing on the bottom fabrication layer at (1, 2): on the top fabrication layer, '
            'expected on the bottom fabrication layer',
            'drawing on the top mechanical layer at (1, 3): 0.3 mm wide, expected 0.1 mm wide'])


class SpeedTests(unittest.TestCase):
    def test_a_question_about_a_place_finds_what_a_look_at_every_item_does(self):
        items = [((i * 37) % 101 / 7, (i * 53) % 97 / 7) for i in range(400)] + [None]
        filed = check.Filed(items, lambda point: point)
        filed.take([3, 8])
        for x0, y0, x1, y1 in ((0, 0, 1, 1), (2.5, 3.1, 2.6, 9.9), (-5, -5, 50, 50), (4, 4, 4, 4)):
            self.assertEqual(
                filed.within(x0, y0, x1, y1),
                [i for i, point in enumerate(items) if point and i not in (3, 8)
                 and x0 <= point[0] <= x1 and y0 <= point[1] <= y1])

    def test_a_board_with_many_tracks_is_quick(self):
        # 20,000 tracks of 1 mm in rows, 5,000 vias, and 5,000 pads. The time allows for a slow
        # machine: comparing all with all would take many minutes.
        board = {'nets_stated': True, 'board': {
            'thickness': 1.6, 'texts': [],
            'layers': [layer('Copper', 'Top', 0.0), layer('Copper', 'Bottom', 1.6)],
            'outline': {'outer': lines(corners(0, 0, 400, 300)), 'cutouts': []}, 'copper': []}}
        elements = [e for e in written() if e['type'] in ('source_net', 'source_trace')]
        elements[1]['connected_source_port_ids'] = []
        elements.append({**written()[0], 'num_layers': 2, 'width': 400, 'height': 300,
                         'center': {'x': 200, 'y': 150},
                         'outline': points(corners(0, 0, 400, 300))})
        copper = board['board']['copper']
        for i in range(20000):
            x, y = 1 + i % 200 * 1.9, 1 + i // 200 * 2.5
            copper.append({'Track': {'from': xy(x, y), 'to': xy(x + 1, y), 'layer': 0,
                                     'width': 0.2, 'net': 'GND'}})
            elements.append({'type': 'pcb_trace', 'source_trace_id': 't', 'route': [
                {'route_type': 'wire', 'layer': 'top', 'width': 0.2, **xy(at, y)}
                for at in (x, x + 1)]})
            if i % 4 == 0:
                copper.append({'Via': {'net': 'GND', 'at': xy(x, y), 'diameter': 0.6,
                                       'drill': 0.3, 'layers': None}})
                elements.append({'type': 'pcb_via', 'pcb_via_id': f'v{i}', 'outer_diameter': 0.6,
                                 'hole_diameter': 0.3, 'layers': ['top', 'bottom'],
                                 'through_hole': True, 'source_net_id': 'n', **xy(x, y)})
            if i % 4 == 2:
                copper.append(pad(None, x, y, 'Rectangle', 0.6, 0.4, 0, net=None, owner=None))
                elements.append({'type': 'pcb_smtpad', 'pcb_smtpad_id': f'p{i}', 'shape':
                                 'rotated_rect', 'width': 0.6, 'height': 0.4, 'ccw_rotation': 0,
                                 'layer': 'top', **xy(x, y)})
        start = time.process_time()
        found = cells(board, elements)
        spent = time.process_time() - start
        for column in ('nets', 'drills', 'pads', 'tracks', 'outline', 'references'):
            self.assertEqual(found[column]['result'], 'right', column)
        self.assertEqual(found['tracks']['compared'], 20000)
        self.assertLess(spent, 10)


if __name__ == '__main__':
    unittest.main()
