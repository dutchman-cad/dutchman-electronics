"""We check the optional Gerber verdict in the full fixture run, without KiCad."""
import json
from pathlib import Path
import subprocess
import tempfile
import types
import unittest
from unittest.mock import patch

import gerber_reference as gr
import kicad_layers


def rows():
    return [dict(layer='copper top', result='FAIL', ref_invalid_solids=[{}]),
            dict(layer='mask top', result='FAIL', ref_invalid_faces=1),
            dict(layer='silkscreen top', result='PASS', ref_invalid_faces=1),
            dict(layer='mask bottom', result='FAIL')]


def verdicts(result, package, folder):
    for row, verdict in zip(gr.selected_rows(result), ['PASS', 'FAIL', 'PASS']):
        row['gerber_reference'] = dict(result=verdict, area_diff_pct=.1, hausdorff_mm=.002)


class RunnerTests(unittest.TestCase):
    def measure(self, measured, gerber, export_exit=0):
        commands = []

        def run(command, **_):
            commands.append(command)
            code = export_exit if 'gerbers' in command else 0
            return subprocess.CompletedProcess(command, code, '10.0.8\n', '')

        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            board = root / 'one.kicad_pcb'
            board.write_text('(kicad_pcb (dimension (type aligned)) (gr_line))')
            geometry = types.SimpleNamespace(
                compare_layers=lambda *_: dict(board='one', rows=measured))
            with patch.object(kicad_layers.kicad_fixtures, 'discover',
                              return_value=([board], {})), \
                 patch.object(subprocess, 'run', side_effect=run), \
                 patch.object(gr, 'add_reference', side_effect=verdicts), \
                 patch.dict('sys.modules', {'geometry': geometry}):
                code = kicad_layers.run(root / 'module', root / 'out', gerber=gerber)
            plot = root / 'out/one/one.kicad_pcb'
            plotted = plot.read_text() if plot.exists() else None
            report = (root / 'out/results.json').read_text()
            text = (root / 'out/results.md').read_text()
        exports = [command for command in commands if 'gerbers' in command]
        return code, json.loads(report), text, exports, plotted

    def test_gerber_verdict_is_added_beside_unchanged_step_verdict(self):
        code, report, text, exports, plotted = self.measure(rows(), True)
        self.assertEqual(code, 0)
        self.assertEqual(len(exports), 1)
        self.assertNotIn('(dimension', plotted)
        self.assertEqual(report['counts'], {'FAIL': 3, 'PASS': 1})
        self.assertEqual(report['fail_rows_passing_gerber'], 1)
        measured = report['results'][0]['rows']
        self.assertEqual([row['result'] for row in measured], ['FAIL', 'FAIL', 'PASS', 'FAIL'])
        self.assertNotIn('gerber_reference', measured[3])
        self.assertIn('FAIL rows that pass against the Gerber: 1.', text)
        self.assertIn('| FAIL | PASS (0.100000 %, 0.002000 mm) |', text)

    def test_output_without_the_option(self):
        code, report, text, exports, plotted = self.measure(rows(), False)
        self.assertEqual((code, exports, plotted), (0, [], None))
        self.assertEqual(list(report), ['kicad_version', 'excluded', 'counts', 'results'])
        self.assertEqual(report['results'], [dict(board='one', rows=rows())])
        self.assertTrue(text.startswith(
            "Measured 1 boards; excluded 0. Layer verdicts: {'FAIL': 3, 'PASS': 1}. "
            "Boards with errors: 0.\n\n| board |"))
        self.assertNotIn('Gerber', text)

    def test_failed_export_is_an_error_and_keeps_the_step_verdict(self):
        code, report, text, _, _ = self.measure(rows(), True, export_exit=9)
        self.assertEqual(code, 2)
        self.assertEqual(report['counts'], {'FAIL': 3, 'PASS': 1})
        self.assertEqual(report['fail_rows_passing_gerber'], 0)
        measured = report['results'][0]['rows']
        self.assertEqual([row['gerber_reference']['result'] for row in measured[:3]],
                         ['ERROR'] * 3)
        self.assertEqual(measured[0]['result'], 'FAIL')
        self.assertIn('ERROR: ', text)

    def test_valid_step_references_need_no_gerber_export(self):
        code, report, _, exports, _ = self.measure([dict(layer='mask top', result='FAIL')], True)
        self.assertEqual((code, exports), (0, []))
        self.assertEqual(report['fail_rows_passing_gerber'], 0)

    def test_command_line_option(self):
        for extra, expected in [([], False), (['--gerber-reference'], True)]:
            with patch('sys.argv', ['kicad_layers.py', 'module', '--output', 'out', *extra]), \
                 patch.object(kicad_layers, 'run', return_value=0) as run:
                self.assertEqual(kicad_layers.main(), 0)
            self.assertEqual(run.call_args.kwargs['gerber'], expected)


if __name__ == '__main__':
    unittest.main()
