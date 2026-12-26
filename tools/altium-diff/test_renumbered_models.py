"""Synthetic packages; no board files are needed."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

TOOL = Path(__file__).with_name('renumbered_models.py')


class RenumberedModelsTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def write(self, side, parts, shapes, name=None):
        """`parts` maps a part to its model number, `shapes` a model number to its content."""
        folder = self.root / side / 'one.PcbDoc' / 'default'
        folder.mkdir(parents=True)
        models = [{'id': f'model-{n}', 'file': f'model-{n}.step'} for n in shapes]
        rows = [{'name': p, 'model': f'model-{n}'} for p, n in parts]
        (folder / 'manifest.json').write_text(json.dumps({'models': models, 'parts': rows}))
        for n, shape in shapes.items():
            own = name or f'model-{n}'
            (folder / f'model-{n}.step').write_text(
                f"FILE_NAME('{own}','2000');\n#1=PRODUCT('{own}','{own}');\n{shape}\n")

    def run_tool(self, *changed):
        words = [sys.executable, str(TOOL), str(self.root / 'old'), str(self.root / 'new')]
        for part in changed:
            words += ['--changed', part]
        done = subprocess.run(words, capture_output=True, text=True, check=False)
        return done.returncode, json.loads(done.stdout) if done.stdout else done.stderr

    def test_a_new_shape_that_moves_the_other_files(self):
        self.write('old', [('D1', 1), ('R1', 1), ('U1', 2)], {1: 'low', 2: 'chip'})
        self.write('new', [('D1', 2), ('R1', 1), ('U1', 3)], {1: 'low', 2: 'high', 3: 'chip'})
        code, report = self.run_tool('D1')
        self.assertEqual((code, report['packages']), (0, 1))
        found = report['different']['one.PcbDoc/default']
        self.assertEqual([p['part'] for p in found['changed']], ['D1'])
        self.assertEqual([(p['part'], p['old'], p['new']) for p in found['renumbered']],
                         [('U1', 'model-2', 'model-3')])
        # Nobody said that D1 changes, or somebody said that U1 does too.
        self.assertEqual(self.run_tool()[0], 1)
        self.assertEqual(self.run_tool('D1', 'U1')[0], 1)

    def test_a_changed_file_under_a_new_number_is_not_called_renumbered(self):
        self.write('old', [('U1', 1)], {1: 'chip'})
        self.write('new', [('U1', 2)], {2: 'chip with a dent'})
        code, report = self.run_tool()
        found = report['different']['one.PcbDoc/default']
        self.assertEqual((code, found['renumbered']), (1, []))
        self.assertNotEqual(found['changed'][0]['old_sha256'], found['changed'][0]['new_sha256'])

    def test_the_same_packages(self):
        for side in ('old', 'new'):
            self.write(side, [('U1', 1)], {1: 'chip'})
        self.assertEqual(self.run_tool(), (0, {'packages': 1, 'different': {}}))

    def test_only_a_files_own_name_is_left_out(self):
        self.write('old', [('U1', 1)], {1: 'chip'}, name='body')
        self.write('new', [('U1', 2)], {2: 'chip'}, name='body')
        code, report = self.run_tool()
        self.assertEqual((code, len(report['different']['one.PcbDoc/default']['renumbered'])), (0, 1))
        self.root = self.root / 'second'
        self.write('old', [('U1', 1)], {1: 'chip'}, name='body')
        self.write('new', [('U1', 1)], {1: 'chip'}, name='other')
        self.assertEqual(self.run_tool()[0], 1)

    def test_other_parts_are_invalid(self):
        self.write('old', [('U1', 1)], {1: 'chip'})
        self.write('new', [('U2', 1)], {1: 'chip'})
        self.assertEqual(self.run_tool()[0], 2)


if __name__ == '__main__':
    unittest.main()
