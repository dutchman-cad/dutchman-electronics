"""We test audit failures and optional independent OpenCascade geometry checks."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import validity
import validity_campaign


class ReportTests(unittest.TestCase):
    def test_counts_include_file_shape_and_package_failures(self):
        result = [dict(defects=['manifest_units_not_mm'], files=[
            dict(defects=['units_not_mm'], shapes=[dict(defects=['free_edges']),
                                                    dict(defects=['free_edges', 'brep_invalid'])])])]
        self.assertEqual(validity.counts(result), dict(files_checked=1, defects_by_kind={
            'manifest_units_not_mm': 1, 'units_not_mm': 1, 'free_edges': 2, 'brep_invalid': 1}))

    def test_missing_step_is_reported_and_imported_model_is_not_hidden(self):
        with tempfile.TemporaryDirectory() as temp:
            p = Path(temp)
            (p / 'manifest.json').write_text(json.dumps(dict(units='mm', models=[
                dict(id='x', file='missing.step')], parts=[dict(model='x', model_source='embedded')])) )
            with patch.object(validity, 'inspect_file', side_effect=ValueError('missing')):
                report = validity.check_package(p)
            self.assertEqual(report['files'][0]['defects'], ['read_or_analysis_error'])
            self.assertIn('Input model', report['files'][0]['note'])
            self.assertEqual(validity.counts([report])['files_checked'], 1)

    def test_unreferenced_and_empty_packages_do_not_pass_silently(self):
        with tempfile.TemporaryDirectory() as temp:
            p = Path(temp)
            (p / 'manifest.json').write_text('{"units":"mm"}')
            self.assertEqual(validity.check_package(p)['defects'], ['no_step_files'])
            (p / 'extra.STP').write_text('bad STEP')
            with patch.object(validity, 'inspect_file', side_effect=ValueError('bad STEP')):
                report = validity.check_package(p)
            self.assertEqual(report['files'][0]['file'], 'extra.STP')
            self.assertEqual(report['files'][0]['model_sources'], ['unreferenced'])

    def test_cc0_discovery_covers_all_formats(self):
        boards = validity_campaign.fixtures()
        self.assertTrue(any(p.suffix == '.PcbDoc' for p in boards))
        self.assertTrue(any(p.suffix == '.kicad_pcb' for p in boards))
        self.assertTrue(any(p.name.endswith('.circuit.json') for p in boards))
        self.assertEqual(len(boards), len(set(boards)))

    def test_campaign_runs_every_mode_and_keeps_conversion_errors(self):
        with tempfile.TemporaryDirectory() as temp:
            p = Path(temp)
            binary = p / 'module'
            binary.write_text('dummy')
            board = p / 'board.PcbDoc'
            with patch.object(validity, 'ocp'), patch.object(validity_campaign, 'fixtures',
                    return_value=[board]), patch.object(validity_campaign.subprocess, 'run') as run:
                run.return_value.returncode = 1
                run.return_value.stdout = 'rejected'
                run.return_value.stderr = 'error'
                report = validity_campaign.campaign(binary, p / 'results', p)
            self.assertEqual(report['completed_packages'], 4)
            self.assertIn('package writer exit 1: error', report['packages'][0]['error'])
            self.assertEqual(report['summary']['defects_by_kind'], {'package_error': 4})
            modes = {(r['bodies'], r['mask']) for r in report['packages']}
            self.assertEqual(len(modes), 4)
            self.assertTrue((p / 'results/validity.json').is_file())


@unittest.skipUnless(importlib.util.find_spec('OCP'), 'requires OCP')
class GeometryTests(unittest.TestCase):
    def test_box_cylinder_and_reversed_solid(self):
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCylinder
        api = validity.ocp()
        box = BRepPrimAPI_MakeBox(1, 2, 3).Shape()
        self.assertEqual(validity.inspect_shape(api, box)['defects'], [])
        self.assertEqual(validity.inspect_shape(api, BRepPrimAPI_MakeCylinder(1, 2).Shape())['free_edges'], 0)
        reversed_ = validity.inspect_shape(api, box.Reversed())
        self.assertIn('nonpositive_volume', reversed_['defects'])
        self.assertAlmostEqual(reversed_['volume_mm3'], -6)

    def test_sheet_is_valid_only_when_explicitly_intended(self):
        from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeFace
        from OCP.gp import gp_Pln
        api = validity.ocp()
        face = BRepBuilderAPI_MakeFace(gp_Pln(), 0, 2, 0, 3).Shape()
        self.assertEqual(validity.inspect_shape(api, face, sheet=True)['defects'], [])
        report = validity.inspect_shape(api, face)
        self.assertEqual(report['free_edges'], 4)
        self.assertIn('open_shell', report['defects'])

    def test_open_shell_and_crossed_wire(self):
        from OCP.BRep import BRep_Builder
        from OCP.TopoDS import TopoDS_Shell
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
        from OCP.BRepBuilderAPI import BRepBuilderAPI_MakePolygon, BRepBuilderAPI_MakeFace
        from OCP.gp import gp_Pnt
        api = validity.ocp()
        shell = TopoDS_Shell()
        builder = BRep_Builder()
        builder.MakeShell(shell)
        faces = list(validity.explore(api, BRepPrimAPI_MakeBox(1, 2, 3).Shape(),
                                      api['TopAbs'].TopAbs_FACE))
        for face in faces[:-1]:
            builder.Add(shell, face)
        report = validity.inspect_shape(api, shell)
        self.assertIn('open_shell', report['defects'])
        self.assertEqual(report['free_edges'], 4)
        polygon = BRepBuilderAPI_MakePolygon()
        for x, y in [(0, 0), (2, 2), (0, 2), (2, 0)]:
            polygon.Add(gp_Pnt(x, y, 0))
        polygon.Close()
        face = BRepBuilderAPI_MakeFace(polygon.Wire()).Shape()
        report = validity.inspect_shape(api, face, sheet=True)
        self.assertIn('brep_invalid', report['defects'])
        self.assertTrue(report['self_intersections'])

    def test_tiny_geometry(self):
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
        report = validity.inspect_shape(validity.ocp(), BRepPrimAPI_MakeBox(.001, 1, 1).Shape(),
                                        edge_mm=.002, face_mm2=.002)
        self.assertEqual(report['tiny_edges'], 4)
        self.assertEqual(report['tiny_faces'], 4)

    def test_step_units_and_solid_roundtrip(self):
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
        from OCP.STEPControl import STEPControl_Writer, STEPControl_AsIs
        from OCP.Interface import Interface_Static
        with tempfile.TemporaryDirectory() as temp:
            p = Path(temp) / 'box.step'
            writer = STEPControl_Writer()
            previous = Interface_Static.CVal_s('write.step.unit')
            try:
                for unit, expected in [('MM', True), ('INCH', False)]:
                    Interface_Static.SetCVal_s('write.step.unit', unit)
                    writer = STEPControl_Writer()
                    self.assertEqual(int(writer.Transfer(BRepPrimAPI_MakeBox(1, 2, 3).Shape(), STEPControl_AsIs)), 1)
                    self.assertEqual(int(writer.Write(str(p))), 1)
                    report = validity.inspect_file(p)
                    self.assertEqual(report['units_mm'], expected)
                    self.assertEqual(len(report['shapes']), 1)
                    self.assertEqual(report['shapes'][0]['defects'], [])
            finally:
                Interface_Static.SetCVal_s('write.step.unit', previous)


if __name__ == '__main__':
    unittest.main()


class ExpectedDefectTest(unittest.TestCase):
    def test_listed_board_defects_are_reported_but_set_aside(self):
        import validity_campaign as c
        board = 'crates/kicad-pcb/tests/boards/k10-holes-point-touch.kicad_pcb'
        result = dict(defects=[], files=[dict(defects=[], shapes=[
            dict(defects=['self_intersections', 'open_shell'])])])
        c.set_aside(result, board)
        self.assertEqual(result['files'][0]['shapes'][0]['defects'], ['open_shell'])
        self.assertIn('self_intersections', result['expected'])
        other = dict(defects=[], files=[dict(defects=[], shapes=[
            dict(defects=['self_intersections'])])])
        c.set_aside(other, 'crates/kicad-pcb/tests/boards/other.kicad_pcb')
        self.assertEqual(other['files'][0]['shapes'][0]['defects'], ['self_intersections'])
        self.assertNotIn('expected', other)
