"""We check the CI report without loading geometry dependencies."""
import contextlib
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

import altium_bodies as report


def fake_result():
    return dict(board='tiny|board', body_rows=[
        dict(item='Board', measurement='thickness', distance_mm=.002, result='PASS'),
        dict(item='Board', measurement='top boundaries', distance_mm=.025, result='FAIL'),
        dict(item='R1', measurement='component', result='PASS', ref_bbox=[0]*6, mod_bbox=[0]*6),
        dict(item='R2', measurement='component', result='FAIL', ref_bbox=[0]*6, mod_bbox=[1]*6,
             position_mm=.2, rotation_deg=0, bbox_mm=.2, cause='name'),
        dict(item='R3', measurement='component', result='FAIL', cause='body missing in package'),
        dict(item='R4', measurement='component', result='FAIL', cause='extra package body')])


class ReportTests(unittest.TestCase):
    def test_summary_and_table(self):
        result = fake_result()
        summary = report.summarize(result)
        self.assertEqual(summary['board_solid'], 'FAIL')
        self.assertEqual(summary['worst'], 'top boundaries 0.025000 mm')
        self.assertEqual(summary['components'], dict(PASS=1, FAIL=1, missing=2))
        self.assertEqual(summary['reason'], 'Board: top boundaries: 0.025000 mm > 0.01 mm')
        text = report.table([result])
        self.assertIn('tiny\\|board', text)
        self.assertIn('FAIL: top boundaries 0.025000 mm', text)
        self.assertIn('1 / 1 / 2', text)
        result['notes'] = ["via holes not in Altium's export: 1"]
        self.assertIn(result['notes'][0], report.table([result]))

    def test_passing_empty_components_and_missing_board_measures(self):
        result = dict(board='empty', body_rows=[fake_result()['body_rows'][0]])
        self.assertEqual(report.summarize(result)['board_solid'], 'PASS')
        self.assertIn('0 / 0 / 0 | —', report.table([result]))
        summary = report.summarize(dict(board='empty', body_rows=[]))
        self.assertEqual(summary['board_solid'], 'FAIL')
        self.assertEqual(summary['reason'], 'no board-solid measurements')

    def test_component_failure_names_failed_measure(self):
        row = fake_result()['body_rows'][3]
        result = dict(board='tiny', body_rows=[fake_result()['body_rows'][0], row])
        summary = report.summarize(result)
        self.assertEqual(summary['board_solid'], 'PASS')
        self.assertIn('position_mm=0.200000', summary['reason'])
        self.assertNotIn('name', summary['reason'])

    def test_missing_opening_is_visible_without_distance(self):
        result = dict(board='tiny', body_rows=[
            dict(item='Board', measurement='top opening count', ref_value=2, mod_value=1, result='FAIL'),
            dict(item='Board', measurement='top opening 2', distance_mm=None,
                 ref_value='present', mod_value='missing', result='FAIL')])
        text = report.table([result])
        self.assertIn('FAIL:', text)
        self.assertIn('reference=2, package=1', text)

    def test_board_error_is_visible_and_escaped(self):
        text = report.table([dict(board='tiny', error='bad|shape\nsecond line')])
        self.assertIn('FAIL: no measures', text)
        self.assertIn('(unmeasured)', text)
        self.assertIn('bad\\|shape second line', text)

    def test_cli_differences_succeed_tool_errors_fail(self):
        with patch.object(report, 'measure', return_value=report.table([fake_result()])), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(report.main(['module']), 0)
        with patch.object(report, 'measure', side_effect=ImportError('missing OCP')), contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(report.main(['module']), 2)

    def test_square_pad_metadata_reaches_comparison_and_artifact(self):
        import json
        import types
        import sys
        fake_geometry = types.SimpleNamespace(compare_bodies=Mock(return_value=fake_result()))
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            refs = root / 'altium-step'
            refs.mkdir()
            (root / 'tiny.PcbDoc').touch()
            (refs / 'tiny.step').touch()
            binary = root / 'module'
            binary.write_bytes(b'module')
            square = [[39.6, 4.9, .7, 0]]
            replies = [types.SimpleNamespace(returncode=0, stdout='{}', stderr=''),
                       types.SimpleNamespace(stdout='[[25, 15, 0.5]]'),
                       types.SimpleNamespace(stdout=json.dumps(square))]
            with patch.dict(sys.modules, geometry=fake_geometry), patch.object(
                    report.subprocess, 'run', side_effect=replies) as runner:
                report.measure(binary, root / 'out', root, via_metadata=binary)
            self.assertEqual(runner.call_args.args[0][-1], '--square-pads')
            self.assertEqual(fake_geometry.compare_bodies.call_args.args[-2:],
                             ([[25, 15, .5]], square))
            self.assertEqual(json.loads((root / 'out/tiny-square-pad-drills.json').read_text()), square)
            self.assertEqual(len(fake_geometry.compare_bodies.call_args_list[0].args), 3)

    def test_only_matching_boards_run_and_both_coordinate_reports_are_saved(self):
        import json
        import types
        calls = []
        def compare(board, package, reference, normalized=False, vias=(), squares=()):
            calls.append((Path(board).stem, normalized))
            return dict(fake_result(), board=Path(board).stem)
        fake_geometry = types.SimpleNamespace(compare_bodies=compare)
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            boards, output = root / 'boards', root / 'out'
            refs = boards / 'altium-step'
            refs.mkdir(parents=True)
            for name in ('tiny', 'no-export'):
                (boards / (name + '.PcbDoc')).touch()
            (refs / 'tiny.step').touch()
            (refs / 'no-board.step').touch()
            binary = root / 'module'
            binary.write_bytes(b'test module')
            run = types.SimpleNamespace(returncode=0, stdout='{}', stderr='')
            with patch.dict('sys.modules', geometry=fake_geometry), patch.object(report.subprocess, 'run', return_value=run) as runner:
                text = report.measure(binary, output, boards)
            self.assertEqual(calls, [('tiny', False), ('tiny', True)])
            self.assertEqual(len(json.loads((output / 'results.json').read_text())), 1)
            self.assertTrue((output / 'tiny-raw.json').is_file())
            self.assertEqual(text, (output / 'results.md').read_text())
            self.assertIn('--no-downloads', runner.call_args.args[0])
            self.assertEqual(runner.call_args.kwargs['env']['DUTCHMAN_ELECTRONICS_SYSTEM_FONTS'], 'none')


if __name__ == '__main__':
    unittest.main()
