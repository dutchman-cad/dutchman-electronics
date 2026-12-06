"""We check layer classification, the Altium Gerber dialect and the comparison rules."""
import importlib.util
import math
import unittest

import altium_gerber as ag
import gerber_planar


class ClassifyTests(unittest.TestCase):
    def test_file_function_decides_the_layer(self):
        for function, key in [
                ('Copper,L1,Top,Signal', ('copper', 'top', 0)),
                ('Copper,L3,Inr,Plane', ('copper', 'inner', 3)),
                ('Copper,L4,Bot,Signal', ('copper', 'bottom', 0)),
                ('Soldermask,Bot', ('mask', 'bottom', 0)),
                ('Legend,Top', ('silkscreen', 'top', 0)),
                ('Paste,Top', ('paste', 'top', 0)),
                ('Profile,NP', ('profile', '', 0)),
                ('Plated,1,4,PTH,Drill', ('drill', 'plated', 0)),
                ('NonPlated,1,4,NPTH,Drill', ('drill', 'nonplated', 0))]:
            self.assertEqual(ag.classify(dict(FileFunction=function)), key, function)
        for attributes in ({}, dict(FileFunction='Glue,Top'), dict(FileFunction='Copper,L1')):
            with self.assertRaises(ValueError):
                ag.classify(attributes)

    def test_attributes_in_commands_and_comments(self):
        text = '%TF.FileFunction,Legend,Top*%\nG04 #@! TF.FilePolarity,Negative*\n'
        self.assertEqual(gerber_planar.file_attributes(text),
                         dict(FileFunction='Legend,Top', FilePolarity='Negative'))

    def test_inner_layers_number_from_the_top(self):
        keys = [('copper', 'inner', 3), ('copper', 'inner', 2)]
        self.assertEqual(ag.inner_index(keys), {keys[1]: 1, keys[0]: 2})

    def test_single_references_use_current_boards(self):
        self.assertEqual(ag.SINGLES, (
            ('plane-polygon-connect', 'plane-polygon-connect.GP1', ('copper', 'inner', 1)),
            ('text-frames', 'text-frames_Legend_Top.gbr', None),
            ('text-frames-2', 'text-frames-2_Legend_Top.gbr', None),
            ('text-frames-3', 'text-frames-3_Legend_Top.gbr', None),
        ))

    def test_single_references_and_table(self):
        for _, name, _ in ag.SINGLES:
            self.assertTrue((ag.SINGLE / name).is_file(), name)
        text = ag.table([dict(board='b', reference='r', layer='copper top', result='FAIL',
                              ref_area=1., mod_area=2., area_diff_pct=100., hausdorff_mm=None)])
        self.assertIn('| b | r | copper top | 1.000000 | 2.000000 | 100.000000 | - | FAIL |', text)


@unittest.skipUnless(importlib.util.find_spec('shapely'), 'requires Shapely')
class DialectTests(unittest.TestCase):
    HEADER = '%FSLAX45Y45*%\n%MOMM*%\nG01*\nG75*\n'

    def read(self, text, record=None):
        return gerber_planar.read_layer(self.HEADER + text + 'M02*', record)

    def test_four_decimal_and_five_decimal_coordinates(self):
        a = self.read('%ADD10C,1*%D10*X100000Y200000D03*')
        b = gerber_planar.read_layer(
            '%FSLAX44Y44*%\n%MOMM*%\nG71*\n%ADD10C,1*%D10*X10000Y20000D03*M02*')
        for shape in (a, b):
            self.assertAlmostEqual(shape.centroid.x, 1.)
            self.assertAlmostEqual(shape.centroid.y, 2.)
        with self.assertRaises(ValueError):
            gerber_planar.read_layer('%FSLAX24Y24*%\n%MOMM*%\nM02*')

    def test_full_circle_and_clockwise_arc_strokes(self):
        ring = self.read('%ADD10C,0.2*%D10*X100000Y0D02*G03*X100000Y0I-100000J0D01*G01*')
        self.assertAlmostEqual(ring.area, 2 * math.pi * 1 * .2, delta=.001)
        record = {}
        self.read('%ADD10C,0.2*%D10*X0Y100000D02*G02*X100000Y0I0J-100000D01*G01*', record)
        middle = record['paths'][0][len(record['paths'][0]) // 2]
        self.assertAlmostEqual(middle[0], math.sqrt(.5), delta=.01)
        self.assertAlmostEqual(middle[1], math.sqrt(.5), delta=.01)

    def test_a_wide_pen_fills_a_small_circle(self):
        dot = self.read('%ADD10C,0.2*%D10*X10000Y0D02*G03*X10000Y0I-10000J0D01*G01*')
        self.assertEqual(len(dot.interiors), 0)
        self.assertAlmostEqual(dot.area, math.pi * .2 ** 2, delta=.001)

    def test_macros_without_arguments_and_flash_record(self):
        record = {}
        shape = self.read('%AMRR*\n21,1,2,1,0,0,0.0*\n1,1,0.5,1,0*\n%\n'
                          '%TA.AperFunction,ViaDrill,NotFilled*%\n%ADD10RR*%D10*X0Y0D03*', record)
        self.assertAlmostEqual(shape.area, 2 + math.pi * .25 ** 2 / 2, delta=.001)
        self.assertEqual(record['flashes'][0][1], 'ViaDrill,NotFilled')

    def test_thermal_spokes_follow_the_rotation(self):
        from shapely.geometry import Point
        shape = self.read('%AMTH*\n7,0,0,2.0,1.0,0.2,45*\n%\n%ADD10TH*%D10*X0Y0D03*')
        self.assertFalse(shape.covers(Point(.53, .53)))
        self.assertTrue(shape.covers(Point(.75, 0)))
        self.assertEqual(len(shape.geoms), 4)


@unittest.skipUnless(importlib.util.find_spec('shapely'), 'requires Shapely')
class RuleTests(unittest.TestCase):
    @staticmethod
    def measure(a, b):
        if a.is_empty or b.is_empty:
            return (0., 0.) if a.is_empty and b.is_empty else (None, None)
        return a.boundary.hausdorff_distance(b.boundary), 0.

    def test_tented_via_side_stays_whole(self):
        from shapely.geometry import GeometryCollection, Point, box
        board = box(0, 0, 10, 10)
        flashes = [((2, 2), 'ViaDrill,NotFilled', Point(2, 2).buffer(.2)),
                   ((8, 8), 'ComponentDrill', Point(8, 8).buffer(.5))]
        openings = dict(top=Point(2, 2).buffer(.4), bottom=GeometryCollection())
        domains, counts = ag.drilled_domains(board, GeometryCollection(), flashes, openings)
        self.assertFalse(domains['top'].covers(Point(2, 2)))
        self.assertTrue(domains['bottom'].covers(Point(2, 2)))
        self.assertFalse(domains['inner'].covers(Point(2, 2)))
        for domain in domains.values():
            self.assertFalse(domain.covers(Point(8, 8)))
        self.assertEqual(counts, dict(pad_holes=1, via_holes=1, open_vias_top=1,
                                      open_vias_bottom=0))

    def test_negative_image_and_profile_outline(self):
        from shapely.geometry import box
        outline = ag.board_outline([[(0, 0), (4, 0), (4, 4)], [(4, 4), (0, 4), (0, 0)]])
        self.assertAlmostEqual(outline.area, 16)
        self.assertAlmostEqual(ag.material(box(1, 1, 2, 2), 'Negative', outline).area, 15)
        with self.assertRaises(ValueError):
            ag.board_outline([[(0, 0), (1, 0)]])

    def test_ink_over_openings_is_stated_not_passed(self):
        from shapely.geometry import box
        domain, ink, opening = box(0, 0, 10, 10), box(1, 1, 5, 2), box(4, 0, 6, 3)
        row, _, _ = ag.legend_check(ink, ink.difference(opening), opening, domain, self.measure)
        self.assertEqual(row['result'], 'STATED')
        self.assertAlmostEqual(row['omitted_mm2'], 1)
        self.assertEqual(row['uncut']['result'], 'FAIL')
        row, _, _ = ag.legend_check(ink, ink, box(8, 8, 9, 9), domain, self.measure)
        self.assertEqual(row['result'], 'PASS')


if __name__ == '__main__':
    unittest.main()
