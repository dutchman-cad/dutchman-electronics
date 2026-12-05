"""We test orchestration without an exporter or geometry dependencies."""
import json
from pathlib import Path
import tempfile
import sys
import types
import unittest
from unittest.mock import patch

import gerber_crosscheck as cross


class CrosscheckTests(unittest.TestCase):
    def test_default_selection_is_varied_and_available(self):
        boards, _ = cross.kicad_fixtures.discover()
        self.assertEqual(len(set(cross.DEFAULT_BOARDS)), 20)
        self.assertLessEqual(set(cross.DEFAULT_BOARDS), {p.stem for p in boards})
        self.assertIn('bezier-step', cross.DEFAULT_BOARDS)
        self.assertIn('k10-castellated', cross.DEFAULT_BOARDS)

    def test_exports_preserve_origin_and_request_x2_and_drills(self):
        board = cross.kicad_fixtures.BOARDS / 'k10-four-layer.kicad_pcb'
        gerber, drill, step = cross.export_commands('cli', board, Path('/output'))
        self.assertNotIn('--no-x2', gerber)
        layers = gerber[gerber.index('--layers') + 1].split(',')
        self.assertEqual(layers[:4], ['F.Cu', 'In1.Cu', 'In2.Cu', 'B.Cu'])
        self.assertNotIn('*', ','.join(layers))
        self.assertNotIn('--no-job-file', gerber)
        self.assertIn('excellon', drill)
        self.assertIn('--include-inner-copper', step)
        for cmd in (gerber, drill, step):
            self.assertNotIn('--use-drill-file-origin', cmd)
            self.assertEqual(cmd[-1], str(board))

    def test_unknown_and_wrong_version_are_errors(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            with self.assertRaisesRegex(ValueError, 'unknown'):
                cross.run(root / 'module', root / 'out', selected=['not-a-board'])
            with patch.object(cross.subprocess, 'run', return_value=types.SimpleNamespace(stdout='9.0')):
                with self.assertRaisesRegex(ValueError, '10.0.8'):
                    cross.run(root / 'module', root / 'out')

    def test_failures_do_not_hide_later_boards(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            module = root / 'module'
            module.write_bytes(b'test binary')
            boards = [root / f'{name}.kicad_pcb' for name in ('first', 'second')]
            for board in boards:
                board.write_text('')
            def execute(cmd, work, label, env):
                if work.name == 'first':
                    raise RuntimeError('export failed')
                if label == 'export-0':
                    (work / 'gerbers').mkdir()
                    (work / 'gerbers/test.gbrjob').write_text('{}')
            def measure(board, work):
                return {key: dict(board=board.stem, rows=[dict(layer='copper top', result='FAIL',
                                area_diff_pct=1.2, hausdorff_mm=.03)]) for key in ('step', 'package')}
            with patch.object(cross.kicad_fixtures, 'discover', return_value=(boards, {})), \
                 patch.object(cross.subprocess, 'run', return_value=types.SimpleNamespace(stdout='10.0.8')), \
                 patch.object(cross, 'execute', side_effect=execute), \
                 patch.object(cross, 'measure', side_effect=measure):
                self.assertEqual(cross.run(module, root / 'out', selected=['first', 'second']), 2)
            report = json.loads((root / 'out/results.json').read_text())
            self.assertEqual(len(report['results']), 2)
            self.assertIn('export failed', report['results'][0]['step']['error'])
            self.assertEqual(report['results'][1]['step']['rows'][0]['result'], 'FAIL')
            text = (root / 'out/results.md').read_text()
            self.assertIn('1.200000', text)
            self.assertIn('0.030000', text)
            self.assertEqual(len(report['module_sha256']), 64)

    def test_substrate_caps_use_shared_tolerances_and_keep_body_checks(self):
        board = dict(name='Board')
        poly = types.SimpleNamespace(area=100)
        def solids(path, *, solids_only=False):
            self.assertTrue(solids_only)
            return [board]
        fake = types.SimpleNamespace(
            package_bodies=lambda *args: ({}, [board]),
            reference_bodies=solids,
            select_board=lambda *args: (board, []),
            board_caps=lambda *args: (poly, poly),
            edge_distances=lambda *args: (.01, 0),
            board_rows=lambda *args: ['thickness and openings'])
        with patch.dict(sys.modules, {'geometry': fake}):
            rows, checks = cross.body_layers(Path('package'), Path('reference.step'))
            self.assertEqual([r['result'] for r in rows], ['PASS', 'PASS'])
            self.assertEqual(checks, ['thickness and openings'])
            fake.edge_distances = lambda *args: (.010001, 0)
            rows, _ = cross.body_layers(Path('package'), Path('reference.step'))
            self.assertEqual([r['result'] for r in rows], ['FAIL', 'FAIL'])

    def test_export_command_counts_exclude_drills_and_job(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / 'layer.gbr').write_text('G36*\nX0Y0D02*\nX1Y1D01*\nX1Y2D01*\nD10*\nX2Y2D03*')
            (root / 'board.drl').write_text('D01*')
            (root / 'board.gbrjob').write_text('{}')
            self.assertEqual(cross.export_statistics(root), {'layer.gbr': dict(
                draw_commands=2, move_commands=1, flash_commands=1, region_starts=1)})

    def test_step_error_preserves_package_measurement_and_reader_notes(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / 'gerbers').mkdir()
            note = dict(severity='Dropped', message='drawing budget used up')
            for name in ('gerber', 'kicad'):
                (root / f'{name}-package').mkdir()
                (root / f'{name}-package/manifest.json').write_text(json.dumps(dict(notes=[note])))
            fake = types.SimpleNamespace(
                compare_layers=lambda *args: (_ for _ in ()).throw(ValueError('bad STEP')),
                compare_packages=lambda *args: dict(board='test', rows=[]))
            with patch.dict(sys.modules, {'geometry': fake}):
                result = cross.measure(Path('test.kicad_pcb'), root)
            self.assertEqual(result['step']['error'], 'bad STEP')
            self.assertNotIn('error', result['package'])
            self.assertEqual(result['reader_notes']['gerber'], [note])

    def test_saved_exports_rebuild_packages_without_calling_exporter(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            saved = root / 'saved'
            old = saved / 'bezier-step'
            (old / 'gerbers').mkdir(parents=True)
            (saved / 'results.json').write_text(json.dumps(dict(kicad_version='10.0.8')))
            (old / 'gerbers/board.gbrjob').write_text('{}')
            (old / 'reference.step').write_text('recorded reference')
            for i in range(3):
                (old / f'export-{i}.json').write_text(json.dumps(dict(exit=0)))
            module = root / 'module'
            module.write_bytes(b'module')
            measured = {key: dict(board='bezier-step', rows=[]) for key in ('step', 'package')}
            with patch.object(cross, 'execute') as execute, \
                 patch.object(cross, 'measure', return_value=measured), \
                 patch.object(cross.subprocess, 'run') as external:
                self.assertEqual(cross.run(module, root / 'out', selected=['bezier-step'], reuse_exports=saved), 0)
                external.assert_not_called()
                self.assertEqual(execute.call_count, 2)
            self.assertEqual((root / 'out/bezier-step/reference.step').read_text(), 'recorded reference')

    def test_missing_job_file_is_explicit(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            module = root / 'module'
            module.write_bytes(b'test')
            with patch.object(cross.subprocess, 'run', return_value=types.SimpleNamespace(stdout='10.0.8')), \
                 patch.object(cross, 'execute'):
                self.assertEqual(cross.run(module, root / 'out', selected=['bezier-step']), 2)
            result = json.loads((root / 'out/results.json').read_text())['results'][0]
            self.assertIn('found 0', result['step']['error'])


if __name__ == '__main__':
    unittest.main()
