"""We check independent reference reporting, drill clipping, and empty layers."""
import importlib.util
from pathlib import Path
import unittest
from unittest.mock import patch

import gerber_reference as gr
import layers


class ReportTests(unittest.TestCase):
    def test_step_failure_survives_gerber_pass(self):
        row = dict(layer='copper top', result='FAIL', cause='invalid STEP',
                   gerber_reference=dict(result='PASS', area_diff_pct=.1, hausdorff_mm=.002))
        text = layers.table([dict(board='probe', rows=[row])])
        self.assertIn('Gerber reference', text)
        self.assertIn('FAIL | PASS (0.100000 %, 0.002000 mm)', text)
        self.assertEqual(row['result'], 'FAIL')
        self.assertEqual(len(text.splitlines()[0].split('|')), 11)
        self.assertEqual(len(text.splitlines()[2].split('|')), 11)

    def test_invalid_faces_and_solids_selected_and_controls_retained(self):
        rows = [dict(layer='copper top', ref_invalid_solids=[{}]),
                dict(layer='mask top', ref_invalid_faces=1),
                dict(layer='mask bottom', result='PASS')]
        self.assertEqual(gr.selected_rows(dict(rows=rows)), rows[:2])
        self.assertEqual(gr.selected_rows(dict(rows=rows), True), rows)

    def test_export_preserves_x2_origin_and_masks(self):
        command = gr.export_command('cli', Path('board.kicad_pcb'), Path('fab'))
        self.assertEqual(command[:4], ['cli', 'pcb', 'export', 'gerbers'])
        self.assertIn('F.Mask', command[5])
        self.assertNotIn('--no-x2', command)
        self.assertNotIn('--use-drill-file-origin', command)

    def test_errors_and_unmeasured_rows_are_distinct(self):
        self.assertEqual(layers.gerber_cell({}), '-')
        self.assertEqual(layers.gerber_cell(dict(gerber_reference=dict(
            result='ERROR', error='missing export'))), 'ERROR: missing export')


@unittest.skipUnless(importlib.util.find_spec('shapely'), 'requires Shapely')
class PlanarTests(unittest.TestCase):
    @staticmethod
    def measure(a, b):
        if a.is_empty or b.is_empty:
            return (0., 0.) if a.is_empty and b.is_empty else (None, None)
        return a.boundary.hausdorff_distance(b.boundary), 0.

    def test_off_center_slot_cut_from_both_sides(self):
        from shapely.geometry import box
        board = box(0, 0, 10, 10)
        slot = box(2, 3, 4, 6)
        domain = board.difference(slot)
        result = gr.planar_check(board, domain, domain, self.measure)
        self.assertEqual(result['result'], 'PASS')
        self.assertEqual(result['ref_area'], 94.)
        self.assertEqual(result['area_diff_pct'], 0.)
        self.assertEqual(result['hausdorff_mm'], 0.)

    def test_empty_missing_and_area_threshold(self):
        from shapely.geometry import box
        domain = box(0, 0, 10, 10)
        self.assertEqual(gr.planar_check(None, None, domain, self.measure)['result'], 'PASS')
        for a, b in [(None, domain), (domain, None)]:
            result = gr.planar_check(a, b, domain, self.measure)
            self.assertEqual(result['result'], 'FAIL')
            self.assertIsNone(result['hausdorff_mm'])
            self.assertIn('empty', layers.gerber_cell(dict(gerber_reference=result)))
            self.assertNotIn('- %', layers.gerber_cell(dict(gerber_reference=result)))
        # A 0.006 mm shift meets distance but exceeds 0.5% of a 1 mm-wide strip.
        result = gr.planar_check(box(1, 1, 2, 2), box(1, 1, 1.994, 2), domain, self.measure)
        self.assertEqual(result['result'], 'FAIL')
        self.assertLess(result['hausdorff_mm'], .01)
        result = gr.planar_check(box(1, 1, 3, 3), box(1.02, 1, 3.02, 3), domain, self.measure)
        self.assertEqual(result['result'], 'FAIL')
        self.assertAlmostEqual(result['area_diff_pct'], 0.)


class CommandTests(unittest.TestCase):
    def test_nonzero_export_keeps_real_exit_and_log(self):
        import json
        import subprocess
        import tempfile
        from types import SimpleNamespace
        reply = SimpleNamespace(returncode=9, stdout='partial output', stderr='failed',
                                check_returncode=lambda: (_ for _ in ()).throw(
                                    subprocess.CalledProcessError(9, ['cli'])))
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'command.json'
            with patch.object(gr.subprocess, 'run', return_value=reply):
                with self.assertRaises(subprocess.CalledProcessError):
                    gr.record_command(['cli'], path, {})
            log = json.loads(path.read_text())
            self.assertEqual(log['exit'], 9)
            self.assertEqual(log['stderr'], 'failed')

    def test_version_mismatch_stops_before_export(self):
        import sys
        import tempfile
        from types import SimpleNamespace
        boards = [Path(name + '.kicad_pcb') for name in gr.CANDIDATES + gr.CONTROLS]
        with tempfile.TemporaryDirectory() as folder, \
             patch.dict(sys.modules, {'geometry': SimpleNamespace()}), \
             patch.object(gr.kicad_fixtures, 'discover', return_value=(boards, {})), \
             patch.object(gr.subprocess, 'run', return_value=SimpleNamespace(stdout='11.0.0')):
            with self.assertRaisesRegex(ValueError, 'expected KiCad 10.0.8'):
                gr.run(Path('module'), Path(folder))


class DimensionTests(unittest.TestCase):
    def test_source_type_exclusion_preserves_text_and_quoted_parentheses(self):
        source = '(kicad_pcb (gr_text "dimension (keep)" (at 1 2))\n' \
                 '(dimension (type aligned) (gr_text "1\\\" mm")) (gr_line (start 0 0)))'
        result = gr.without_dimensions(source)
        self.assertIn('(gr_text "dimension (keep)" (at 1 2))', result)
        self.assertIn('(gr_line (start 0 0))', result)
        self.assertNotIn('(dimension ', result)
        with self.assertRaisesRegex(ValueError, 'unbalanced'):
            gr.without_dimensions('(kicad_pcb')


@unittest.skipUnless(importlib.util.find_spec('shapely'), 'requires Shapely')
class DirectPolygonTests(unittest.TestCase):
    HEADER = '%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\n'

    def read(self, text):
        import gerber_planar
        return gerber_planar.read_layer(self.HEADER + text + 'M02*')

    def test_circular_flash_area_without_coarse_display_tessellation(self):
        import math
        shape = self.read('%ADD10C,1.600000*%D10*X0Y0D03*')
        self.assertLess(abs(shape.area - math.pi * .8**2), .00021)
        self.assertEqual(len(shape.exterior.coords), 257)

    def test_reference_not_truncated_at_display_point_budget(self):
        # 800 disjoint flashes contain 204800 nonclosing circle vertices.
        text = '%ADD10C,0.1*%D10*' + ''.join(
            f'X{i * 1000000}Y0D03*' for i in range(800))
        shape = self.read(text)
        self.assertEqual(len(shape.geoms), 800)
        self.assertGreater(sum(len(p.exterior.coords) for p in shape.geoms), 200000)

    def test_clear_polarity_and_ordered_redark(self):
        shape = self.read('%ADD10C,2*%%ADD11C,1*%D10*X0Y0D03*'
                          '%LPC*%D11*X0Y0D03*%LPD*%X0Y0D03*')
        self.assertAlmostEqual(shape.area, self.read('%ADD10C,2*%D10*X0Y0D03*').area)

    def test_even_odd_region_hole_and_empty_layer(self):
        shape = self.read('G36*X0Y0D02*X4000000Y0D01*X4000000Y4000000D01*'
                          'X0Y4000000D01*X0Y0D01*X1000000Y1000000D02*'
                          'X3000000Y1000000D01*X3000000Y3000000D01*'
                          'X1000000Y3000000D01*X1000000Y1000000D01*G37*')
        self.assertEqual(shape.area, 12.)
        self.assertTrue(self.read('').is_empty)

    def test_cut_in_contour_keeps_its_hole(self):
        # One contour: a 4 mm square whose 2 mm hole is joined to the outline
        # by a zero-width cut line along y = 1, as exporters write zone fills.
        shape = self.read('G36*X0Y0D02*X4000000Y0D01*X4000000Y4000000D01*'
                          'X0Y4000000D01*X0Y1000000D01*X1000000Y1000000D01*'
                          'X1000000Y3000000D01*X3000000Y3000000D01*'
                          'X3000000Y1000000D01*X1000000Y1000000D01*'
                          'X0Y1000000D01*X0Y0D01*G37*')
        self.assertTrue(shape.is_valid)
        self.assertAlmostEqual(shape.area, 12.)
        self.assertEqual(shape.bounds, (0., 0., 4., 4.))

    def test_ring_macro_outline_keeps_its_hole(self):
        # One outline: a 4 mm square, out along y = 2 to a 2 mm square hole,
        # round the hole the other way, and back along the same cut, as ring pads are written.
        pts = [0, 0, 4, 0, 4, 2, 3, 2, 3, 1, 1, 1, 1, 3, 3, 3, 3, 2, 4, 2, 4, 4, 0, 4, 0, 0]
        count = len(pts) // 2 - 1
        body = ','.join(str(v) for v in pts)
        shape = self.read(f'%AMRing*4,1,{count},{body},0*%%ADD10Ring*%D10*X0Y0D03*')
        self.assertTrue(shape.is_valid)
        self.assertAlmostEqual(shape.area, 12.)

    def test_macro_rotation_and_unknown_command_rejected(self):
        shape = self.read('%AMFreePoly0*4,1,4,0,0,2,0,2,1,0,1,0,0,$1*%'
                          '%ADD10FreePoly0,90*%D10*X10000000Y0D03*')
        self.assertEqual(shape.bounds, (9., 0., 10., 2.))
        with self.assertRaisesRegex(ValueError, 'unsupported Gerber command'):
            self.read('G74*')

    def test_ink_cut_by_drills_and_edge_not_mask_openings(self):
        import tempfile
        import gerber_planar
        from shapely.geometry import Point, box
        cap = box(-5, -5, 5, 5).difference(Point(0, 0).buffer(.5, 256))
        ink = self.read('%ADD10C,4*%D10*X0Y0D03*X5000000Y0D03*')
        with tempfile.TemporaryDirectory() as folder:
            folder = Path(folder)
            for name, role, drawing in [
                ('mask', 'Soldermask', '%ADD10C,2*%D10*X0Y0D03*'),
                ('ink', 'Legend', '%ADD10C,4*%D10*X0Y0D03*X5000000Y0D03*')]:
                (folder / name).write_text(self.HEADER + '%TF.FileFunction,' + role +
                                          ',Top*%' + drawing + 'M02*')
            with_mask = gerber_planar.reference_layers(folder, {'top': cap})
            (folder / 'mask').unlink()
            without_mask = gerber_planar.reference_layers(folder, {'top': cap})
        expected = ink.intersection(cap)
        for result in (with_mask, without_mask):
            self.assertAlmostEqual(result['silkscreen', 'top', 0].area, expected.area)
            self.assertTrue(result['silkscreen', 'top', 0].symmetric_difference(expected).area < 1e-9)
        self.assertNotIn(('mask', 'top', 0), without_mask)


@unittest.skipUnless(importlib.util.find_spec('shapely'), 'requires Shapely')
class GerberDifferenceTests(unittest.TestCase):
    def test_export_retains_signed_pieces_and_witness_coordinates(self):
        import json
        import tempfile
        from shapely.geometry import box
        def measure(a, b):
            measure.worst = dict(direction='module to reference', source=[2.03, 1.],
                                 target=[2., 1.], distance_mm=.03)
            return .03, .03
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'copper-top.geojson'
            gr.write_difference(path, box(1, 1, 2, 2), box(1.03, 1, 2.03, 2),
                                measure, 'offset-probe', 'copper top')
            report = json.loads(path.read_text())
        self.assertEqual(report['board'], 'offset-probe')
        self.assertEqual(report['layer'], 'copper top')
        self.assertEqual(report['worst']['source'], [2.03, 1.])
        self.assertEqual(report['worst']['target'], [2., 1.])
        self.assertEqual(report['hausdorff_mm'], .03)
        self.assertEqual({f['properties']['direction'] for f in report['features']},
                         {'missing', 'extra'})
        self.assertTrue(all('bounds_mm' in f['properties'] for f in report['features']))
