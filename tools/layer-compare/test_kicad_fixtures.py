"""Discovery coverage requires no KiCad or geometry installation."""
import json
from pathlib import Path
import tempfile
import unittest

from kicad_fixtures import BOARDS, ROOT, discover, export_command


class FixturesTests(unittest.TestCase):
    def test_repository_coverage_and_sizes(self):
        boards, omitted = discover()
        self.assertEqual(len(boards) + len(omitted), len(list(BOARDS.rglob('*.kicad_pcb'))))
        sizes = json.loads((ROOT / 'scripts/kicad-step-sizes.json').read_text())
        self.assertEqual(set(sizes), {p.stem for p in BOARDS.rglob('*.kicad_pcb')})
        self.assertTrue(all(len(v) == 3 and all(x > 0 for x in v) for v in sizes.values()))

    def test_new_fixture_is_discovered_and_exclusions_are_checked(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            exclusions = root / 'exclude.json'
            exclusions.write_text('{}')
            for name in ['old', 'new']:
                (root / f'{name}.kicad_pcb').write_text('')
            self.assertEqual([p.stem for p in discover(root, exclusions)[0]], ['new', 'old'])
            exclusions.write_text('{"new.kicad_pcb": "no closed outline"}')
            self.assertEqual([p.stem for p in discover(root, exclusions)[0]], ['old'])
            for invalid in [{"absent.kicad_pcb": 'reason'}, {"new.kicad_pcb": ''}]:
                exclusions.write_text(json.dumps(invalid))
                with self.assertRaises(ValueError):
                    discover(root, exclusions)
            exclusions.write_text('{}')
            (root / 'nested').mkdir()
            (root / 'nested/old.kicad_pcb').write_text('')
            with self.assertRaisesRegex(ValueError, 'unique'):
                discover(root, exclusions)

    def test_export_options_and_inner_copper(self):
        with tempfile.TemporaryDirectory() as folder:
            board = Path(folder) / 'test.kicad_pcb'
            board.write_text('(layers (0 "F.Cu" signal))')
            command = export_command('kicad-cli', board, Path(folder) / 'ref.step')
            self.assertIn('--include-soldermask', command)
            self.assertNotIn('--include-inner-copper', command)
            board.write_text('(layers (4 "In1.Cu" signal))')
            self.assertIn('--include-inner-copper', export_command('kicad-cli', board, board))


class RunnerTests(unittest.TestCase):
    def test_errors_continue_and_all_boards_are_reported(self):
        import sys
        import types
        from unittest.mock import patch
        import kicad_layers
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            boards = [root / f'{name}.kicad_pcb' for name in ['first', 'second']]
            for board in boards:
                board.write_text('')
            reply = types.SimpleNamespace(stdout='10.0.8\n')
            with patch.object(kicad_layers.kicad_fixtures, 'discover', return_value=(boards, {})), \
                 patch.object(kicad_layers.subprocess, 'run', side_effect=[reply, RuntimeError('bad input'), RuntimeError('bad export')]), \
                 patch.dict(sys.modules, {'geometry': types.SimpleNamespace()}):
                self.assertEqual(kicad_layers.run(root / 'module', root / 'out'), 2)
            report = json.loads((root / 'out/results.json').read_text())
            self.assertEqual([r['board'] for r in report['results']], ['first', 'second'])
            text = (root / 'out/results.md').read_text()
            self.assertIn('ERROR | bad input', text)
            self.assertIn('ERROR | bad export', text)

    def test_selected_board_filters_exports_and_rejects_unknown_names(self):
        import sys
        import types
        from unittest.mock import Mock, patch
        import kicad_layers
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            boards = [root / f'{name}.kicad_pcb' for name in ['one', 'two']]
            for board in boards:
                board.write_text('')
            reply = Mock(stdout='10.0.8', stderr='', returncode=0)
            geometry = types.SimpleNamespace(compare_layers=Mock(
                return_value={'board': 'two', 'rows': []}))
            with patch.object(kicad_layers.kicad_fixtures, 'discover', return_value=(boards, {})), \
                 patch.object(kicad_layers.subprocess, 'run', return_value=reply) as command, \
                 patch.dict(sys.modules, {'geometry': geometry}):
                self.assertEqual(kicad_layers.run(root / 'module', root / 'out',
                                                 selected=['two']), 0)
                self.assertEqual(command.call_count, 3)
                self.assertEqual(geometry.compare_layers.call_args.args[0], str(boards[1]))
                self.assertFalse((root / 'out/one').exists())
                with self.assertRaisesRegex(ValueError, 'unknown fixture'):
                    kicad_layers.run(root / 'module', root / 'out', selected=['absent'])

    def test_differences_are_recorded_without_a_tool_error(self):
        import sys
        import types
        from unittest.mock import Mock, patch
        import kicad_layers
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            board = root / 'one.kicad_pcb'
            board.write_text('')
            reply = Mock(stdout='10.0.8', stderr='', returncode=0)
            measured = {'board': 'one', 'rows': [{'layer': 'copper top', 'result': 'FAIL'}]}
            geometry = types.SimpleNamespace(compare_layers=Mock(return_value=measured))
            with patch.object(kicad_layers.kicad_fixtures, 'discover', return_value=([board], {})), \
                 patch.object(kicad_layers.subprocess, 'run', return_value=reply), \
                 patch.dict(sys.modules, {'geometry': geometry}):
                self.assertEqual(kicad_layers.run(root / 'module', root / 'out'), 0)
            report = json.loads((root / 'out/results.json').read_text())
            self.assertEqual(report['counts'], {'FAIL': 1})
            self.assertEqual(report['results'], [measured])
            self.assertTrue((root / 'out/one/command-1.json').is_file())


class SelectionTests(unittest.TestCase):
    def test_cli_forwards_repeated_board_selection(self):
        from unittest.mock import patch
        import kicad_layers
        with patch('sys.argv', ['kicad_layers.py', 'module', '--output', 'out',
                                '--board', 'pad-arcs', '--board', 'k10-pad-shapes']), \
             patch.object(kicad_layers, 'run', return_value=0) as run:
            self.assertEqual(kicad_layers.main(), 0)
        self.assertEqual(run.call_args.kwargs['selected'], ['pad-arcs', 'k10-pad-shapes'])
