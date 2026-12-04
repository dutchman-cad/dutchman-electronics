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
