"""Ring audit selection and reporting checks, without geometry dependencies."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import copper_rings
import kicad_layers


class CopperRingsTests(unittest.TestCase):
    def test_all_eight_cc0_controls_are_selected(self):
        boards, _ = kicad_layers.kicad_fixtures.discover()
        self.assertEqual(len(copper_rings.BOARDS), 8)
        self.assertTrue(set(copper_rings.BOARDS) <= {p.stem for p in boards})

    def test_unknown_control_is_an_error(self):
        with self.assertRaisesRegex(ValueError, 'unknown fixture'):
            kicad_layers.run(Path('unused'), Path('unused'), selected=['missing-board'])

    def test_invalid_reference_keeps_failed_boundary_measurements(self):
        with tempfile.TemporaryDirectory() as folder:
            output = Path(folder)
            result = {'board': 'ring-fit-20', 'rows': [
                {'layer': 'copper top', 'ref_area': 1.679347, 'mod_area': 1.703336,
                 'hausdorff_mm': 0.004007, 'result': 'FAIL'}]}
            (output / 'results.json').write_text(json.dumps({'results': [result]}))
            with patch.object(kicad_layers, 'run', return_value=0) as measure, \
                 patch.object(copper_rings, 'copper_validity', return_value={
                     'solids': 2, 'invalid_solids': 1}):
                self.assertEqual(copper_rings.run(Path('module'), output, 'cli'), 0)
            measure.assert_called_once_with(Path('module'), output, 'cli',
                                            selected=copper_rings.BOARDS)
            audit = json.loads((output / 'audit.json').read_text())['results'][0]
            self.assertEqual(audit['rows'], result['rows'])
            self.assertEqual(audit['copper_validity']['invalid_solids'], 1)
