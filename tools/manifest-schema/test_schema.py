"""Contract examples and deliberate errors, independent of the package writer."""
import copy
import unittest

from jsonschema import ValidationError
from check import fixtures, validator


class SchemaTests(unittest.TestCase):
    def setUp(self):
        self.validator = validator()
        self.manifest = {
            'schema': 'dutchman.parts/1', 'ok': True, 'name': 'test', 'units': 'mm',
            'source': {'format': 'test', 'format_name': 'Test'},
            'models': [{'id': 'board', 'file': 'board.step'}],
            'parts': [{'name': 'Board', 'model': 'board', 'notes': [],
                       'transform': [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]]}],
            'overlays': [], 'notes': [], 'variants': [], 'missing_models': [],
            'model_sources': dict.fromkeys(
                ['embedded', 'file', 'project', 'kicad', 'user', 'standard', 'board', 'missing'], 0),
        }
        self.overlay = {
            'name': 'Copper top', 'part': 'Board', 'group': 'Layers',
            'kind': 'copper', 'side': 'top', 'z': 1.6, 'thickness': 0.035,
            'color': '#b87333', 'metallic': 0, 'roughness': 0.5,
            'areas': [{'outer': [[0, 0], [1, 0], [1, 1]], 'holes': [],
                       'outer_arcs': [{'from': 0, 'to': 2, 'center': [0, 1],
                                       'radius': 1, 'ccw': True}], 'holes_arcs': []}],
        }

    def test_minimal_and_optional_fields(self):
        self.validator.validate(self.manifest)
        self.manifest['overlays'] = [self.overlay]
        self.manifest.update(
            variants=['Lite'], variant='Lite', kicad_install_found=True,
            kicad_version_used='10',
            source_inputs=[{'path': '../board.tsx', 'role': 'entry',
                            'sha256': 'a' * 64, 'outside_project': True}],
            circuit_json_source={'mode': 'build'},
            missing_models=[{'designator': 'U1', 'footprint': 'QFN', 'link': '',
                             'fallback': None, 'partial': True}])
        part = self.manifest['parts'][0]
        part.update(group='Components bottom', color='#123abc', opacity=0,
                    metallic=0, roughness=1, model_source='board', comment='changed')
        self.manifest['notes'] = [{'severity': level, 'message': 'example'}
                                  for level in ['Info', 'Warning', 'Degraded', 'Dropped']]
        for model_format in ['sldprt', 'iges', 'parasolid_text']:
            self.manifest['models'][0]['format'] = model_format
            self.validator.validate(self.manifest)
        self.manifest['circuit_json_source'] = {'mode': 'follow-build', 'path': 'dist/circuit.json'}
        self.validator.validate(self.manifest)
        del self.overlay['thickness']
        self.validator.validate(self.manifest)

    def test_negative_cases(self):
        self.manifest['overlays'] = [self.overlay]
        changes = [
            ([], 'schema', 'dutchman.parts/2'), ([], 'ok', False),
            ([], 'units', 'inch'), ([], 'variants', [3]),
            ([], 'variant', None), ([], 'typo', 1),
            (['parts', 0], 'transform', [[1, 0, 0]] * 3),
            (['parts', 0], 'model', 7), (['parts', 0], 'group', ['nested']),
            (['parts', 0], 'opacity', 1.1), (['models', 0], 'format', 'stl'),
            (['overlays', 0], 'color', '#B87333'),
            (['overlays', 0], 'roughness', -0.1),
            (['overlays', 0], 'side', 'left'), (['overlays', 0], 'kind', 'paste'),
            (['overlays', 0], 'thickness', '0.035'),
            (['overlays', 0, 'areas', 0], 'outer', [[0, 0], [1, 1]]),
            (['overlays', 0, 'areas', 0], 'holes', [[[0, 0, 0]]]),
            (['overlays', 0, 'areas', 0], 'typo', True),
            (['overlays', 0, 'areas', 0, 'outer_arcs', 0], 'from', -1),
            (['overlays', 0, 'areas', 0, 'outer_arcs', 0], 'radius', 0),
            (['overlays', 0, 'areas', 0, 'outer_arcs', 0], 'ccw', 1),
            (['model_sources'], 'file', -1),
            ([], 'notes', [{'severity': 'error', 'message': 'invalid'}]),
            ([], 'source_inputs', [{'path': 'a', 'role': 'entry', 'sha256': 'bad'}]),
            ([], 'circuit_json_source', {'mode': 'build', 'path': 'unexpected'}),
            ([], 'circuit_json_source', {'mode': 'follow-build'}),
        ]
        for path, key, value in changes:
            with self.subTest(path=path, key=key, value=value):
                broken = copy.deepcopy(self.manifest)
                target = broken
                for component in path:
                    target = target[component]
                target[key] = value
                with self.assertRaises(ValidationError):
                    self.validator.validate(broken)
        for key in self.manifest:
            with self.subTest(missing=key):
                broken = copy.deepcopy(self.manifest)
                del broken[key]
                with self.assertRaises(ValidationError):
                    self.validator.validate(broken)

    def test_fixture_discovery(self):
        boards = list(fixtures())
        self.assertTrue(boards)
        self.assertEqual(len(boards), len(set(boards)))


if __name__ == '__main__':
    unittest.main()
