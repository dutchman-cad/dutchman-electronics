"""Synthetic package changes; no board files or geometry libraries are needed."""
import copy
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import package_diff as diff


class PackageDiffTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.old = Path(self.temp.name) / 'old'
        self.new = Path(self.temp.name) / 'new'
        self.manifest = {'overlays': [{'areas': [{'outer': [[1, 2], [3, 4]]}]}],
                         'parts': [{'transform': [1, 0, 0], 'color': [1, 1, 1]}],
                         'notes': []}
        for root in (self.old, self.new):
            self.write(root, 'manifest.json', json.dumps(self.manifest))
            self.write(root, 'board.step', "ISO-10303-21;DATA;\n#1=CARTESIAN_POINT('',(1.,2.,3.));\nENDSEC;END-ISO-10303-21;")

    def write(self, root, name, text, fixture='one.PcbDoc/default'):
        path = root / fixture / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding='utf-8')

    def fixture(self):
        return diff.compare(self.old, self.new)['fixtures']['one.PcbDoc/default']

    def test_single_ring_coordinate_derivation(self):
        changed = copy.deepcopy(self.manifest)
        changed['overlays'][0]['areas'][0]['outer'][1][0] = 3.001
        self.write(self.new, 'manifest.json', json.dumps(changed))
        report = self.fixture()
        self.assertEqual(report['by_kind'], {'overlay ring points': 1})
        self.assertEqual(list(report['files']), ['manifest.json'])
        self.assertEqual(report['files']['manifest.json']['by_kind']['overlay ring points'],
                         [dict(path='/overlays/0/areas/0/outer/1/0', old_present=True,
                               new_present=True, old=3, new=3.001)])

    def test_step_parameter_and_counts(self):
        self.write(self.new, 'board.step', "ISO-10303-21;DATA;#1=CARTESIAN_POINT('',(1.,2.001,3.));ENDSEC;END-ISO-10303-21;")
        step = self.fixture()['files']['board.step']
        self.assertEqual(step['counts'], {'changed:CARTESIAN_POINT': 1})
        self.assertEqual(step['entities'][0]['fields'],
                         [dict(path='/parameters/1', old_present=True, new_present=True,
                               old='(1.,2.,3.)', new='(1.,2.001,3.)')])

    def test_identity_and_cli_exit_codes(self):
        script = Path(diff.__file__)
        for expected in (0, 1):
            if expected:
                self.write(self.new, 'manifest.json', '{}')
            result = subprocess.run([sys.executable, str(script), str(self.old), str(self.new)],
                                    capture_output=True, text=True, check=False)
            self.assertEqual(result.returncode, expected, result.stderr)
            self.assertEqual(json.loads(result.stdout)['changed_fixtures'], expected)
        result = subprocess.run([sys.executable, str(script), str(self.old / 'missing'), str(self.new)],
                                capture_output=True, text=True, check=False)
        self.assertEqual(result.returncode, 2)

    def test_added_removed_null_and_escaped_paths(self):
        self.assertEqual(diff.changes({'a/b': None}, {'x~y': None}), [
            dict(path='/a~1b', old_present=True, new_present=False, old=None, new=None),
            dict(path='/x~0y', old_present=False, new_present=True, old=None, new=None)])
        self.write(self.new, 'extra.stp', 'DATA;#2=COLOUR_RGB(\'\',1.,0.,0.);ENDSEC;')
        report = self.fixture()
        self.assertEqual(report['files']['extra.stp']['counts'], {'added:COLOUR_RGB': 1})
        reverse = diff.compare(self.new, self.old)['fixtures']['one.PcbDoc/default']
        self.assertEqual(reverse['files']['extra.stp']['counts'], {'removed:COLOUR_RGB': 1})

    def test_step_quotes_comments_complex_entities_and_header(self):
        left = b"HEADER;FILE_NAME('it''s;,(x)',1);ENDSEC;DATA;/* ; */#1/*adjacent*/=(A(1) B('x,y'));ENDSEC;"
        right = left.replace(b'B(\'x,y\')', b'B(\'x,z\')').replace(b',1);', b',2);')
        report = diff.step_diff(left, right)
        self.assertEqual(report['counts'], {'changed:complex': 1})
        self.assertTrue(report['non_entity_records'])
        for invalid in (b"DATA;#1=A('unterminated);", b'DATA;#1=A();#1=B();', b'DATA;#1=A()', b'DATA;/*unclosed'):
            with self.assertRaises(ValueError):
                diff.step_diff(invalid, right)

    def test_serialization_and_other_files_are_not_silent(self):
        self.write(self.new, 'manifest.json', json.dumps(self.manifest, indent=2))
        self.write(self.new, 'board.step', "ISO-10303-21;DATA;#1 = CARTESIAN_POINT('', (1., 2., 3.));ENDSEC;END-ISO-10303-21;")
        self.write(self.new, 'extra.bin', 'changed')
        report = self.fixture()
        self.assertTrue(report['files']['manifest.json']['byte_only'])
        self.assertTrue(report['files']['board.step']['byte_only'])
        self.assertEqual(report['by_kind']['other file bytes'], 1)

    def test_fixture_addition_and_removal(self):
        self.write(self.new, 'manifest.json', '{}', fixture='two.PcbDoc/default')
        report = diff.compare(self.old, self.new)
        self.assertEqual(list(report['fixtures']), ['two.PcbDoc/default'])
        self.assertEqual(report['fixtures']['two.PcbDoc/default']['files']['manifest.json']['status'], 'added')
        self.assertEqual(diff.compare(self.new, self.old)['fixtures']['two.PcbDoc/default']
                         ['files']['manifest.json']['status'], 'removed')

    def test_numeric_spelling_and_types(self):
        self.assertEqual(diff.changes({'x': [1]}, {'x': [1.0]})[0]['path'], '/x/0')
        self.assertTrue(diff.changes({'x': 1}, {'x': True}))

    def test_kinds_and_legacy_manifests(self):
        for path, kind in [('/notes/0', 'notes'), ('/parts/0/transform/3', 'transforms'),
                           ('/parts/0/color/0', 'colors'),
                           ('/overlays/0/areas/0/outer_arcs/0/radius', 'overlay arcs')]:
            self.assertEqual(diff.manifest_kind(path), kind)
        root = Path(self.temp.name) / 'legacy'
        root.mkdir()
        (root / 'one.PcbDoc-default.json').write_text('{}', encoding='utf-8')
        self.assertEqual(list(diff.inventory(root)), ['one.PcbDoc-default'])


if __name__ == '__main__':
    unittest.main()
