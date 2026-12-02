"""Optional OCP regressions; the standard-library CI suite skips these."""
import importlib.util
import unittest

AVAILABLE = all(importlib.util.find_spec(name) for name in ('OCP', 'shapely', 'numpy'))


@unittest.skipUnless(AVAILABLE, 'requires OCP, Shapely 2 and NumPy')
class GeometryTests(unittest.TestCase):
    def board(self, square_shift=0):
        import geometry as g
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCylinder
        from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut, BRepAlgoAPI_Fuse
        from OCP.gp import gp_Pnt, gp_Ax2, gp_Dir
        shape = BRepPrimAPI_MakeBox(30, 20, 1.6).Shape()
        def cylinder(x, y):
            return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, y, -1), gp_Dir(0, 0, 1)), 1, 4).Shape()
        # One drill, one square hole and a capsule slot, all separated.
        square = BRepPrimAPI_MakeBox(gp_Pnt(12+square_shift, 5, -1), 2, 2, 4).Shape()
        slot = BRepAlgoAPI_Fuse(cylinder(20, 6), cylinder(23, 6)).Shape()
        bridge = BRepPrimAPI_MakeBox(gp_Pnt(20, 5, -1), 3, 2, 4).Shape()
        slot = BRepAlgoAPI_Fuse(slot, bridge).Shape()
        for hole in (cylinder(5, 6), square, slot):
            shape = BRepAlgoAPI_Cut(shape, hole).Shape()
        return dict(shape=shape, bbox=g.bbox(shape), name='Board')

    def test_drill_slot_square_caps_self_and_moved(self):
        import geometry as g
        board = self.board()
        rows = g.board_rows(board, board)
        self.assertTrue(all(r['result'] == 'PASS' for r in rows))
        counts = [r['ref_value'] for r in rows if 'count' in r['measurement']]
        self.assertEqual(counts, [3, 3])
        rows = g.board_rows(board, self.board(.1))
        self.assertTrue(any(r['result'] == 'FAIL' and 'boundaries' in r['measurement'] for r in rows))
        self.assertTrue(any(r['result'] == 'FAIL' and 'center' in r['measurement'] for r in rows))

    def test_packages_self_moved_and_inner_names(self):
        import geometry as g
        import bodies
        import json
        from pathlib import Path
        import tempfile
        from OCP.STEPControl import STEPControl_Writer, STEPControl_AsIs
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            for name, shape in [('board', self.board()['shape']), ('part', BRepPrimAPI_MakeBox(1, 2, 3).Shape())]:
                writer = STEPControl_Writer()
                writer.Transfer(shape, STEPControl_AsIs)
                self.assertEqual(writer.Write(str(root / (name+'.step'))), 1)
            transform = [bodies.IDENTITY[:4], bodies.IDENTITY[4:8], bodies.IDENTITY[8:]]
            manifest = dict(models=[dict(id=n, file=n+'.step') for n in ('board', 'part')],
                            parts=[dict(name=n, model=m, transform=transform) for n, m in [('Board', 'board'), ('R1', 'part')]],
                            overlays=[dict(kind='copper', side='inner', name='L2', z=.8, thickness=.035,
                                           areas=[dict(outer=[[0, 0], [1, 0], [1, 1], [0, 1]], holes=[])])])
            (root/'manifest.json').write_text(json.dumps(manifest))
            import body_reference
            body_reference.write(root, root/'self.step')
            body_result = g.compare_bodies('test', root, str(root/'self.step'))
            self.assertTrue(all(r['result'] == 'PASS' for r in body_result['body_rows']))
            result = g.compare_packages('test', root, root)
            self.assertTrue(all(r['result'] == 'PASS' for r in result['rows']+result['body_rows']))
            other = root/'other'
            other.mkdir()
            import shutil
            for name in ('board.step', 'part.step'):
                shutil.copy(root/name, other/name)
            manifest['parts'][1]['transform'] = [[1, 0, 0, .1], [0, 1, 0, 0], [0, 0, 1, 0]]
            manifest['overlays'][0]['name'] = 'L3'
            (other/'manifest.json').write_text(json.dumps(manifest))
            result = g.compare_packages('test', other, root)
            self.assertTrue(all(r['result'] == 'FAIL' for r in result['rows']))
            row = next(r for r in result['body_rows'] if r['item'] == 'R1')
            self.assertEqual(row['result'], 'FAIL')
            self.assertAlmostEqual(row['position_mm'], .1)

    def test_altium_export_hierarchy_and_top_origin(self):
        import geometry as g
        from pathlib import Path
        from unittest.mock import patch
        root = Path(__file__).resolve().parents[2]
        refs = root/'crates/altium-pcbdoc/tests/boards/altium-step'
        resistor = g.reference_bodies(str(refs/'one-resistor.step'))
        self.assertEqual([b['name'] for b in resistor], ['Board', 'R1'])
        tree = g.dump_tree(str(refs/'one-resistor.step'))
        self.assertIn('R1', tree)
        self.assertIn('Extruded', tree)
        all_features = g.reference_bodies(str(refs/'all-features.step'))
        self.assertEqual([b['name'] for b in all_features if b['name'].startswith('D1')],
                         ['D1', 'D1 body 2', 'D1 body 3'])
        from OCP.gp import gp_Trsf, gp_Vec
        from OCP.TopLoc import TopLoc_Location
        from bodies import IDENTITY
        substrate = self.board()
        substrate['pose'] = IDENTITY.copy()
        transform = gp_Trsf()
        transform.SetTranslation(gp_Vec(0, 0, -1.6))
        reference = dict(substrate, shape=substrate['shape'].Moved(TopLoc_Location(transform)),
                         pose=IDENTITY.copy())
        reference['bbox'] = g.bbox(reference['shape'])
        reference['pose'][11] = -1.6
        with patch.object(g, 'package_bodies', return_value=({}, [substrate])), patch.object(
                g, 'reference_bodies', side_effect=lambda _: [dict(reference, pose=reference['pose'].copy())]):
            raw = g.compare_bodies('test', '.', '.')
            aligned = g.compare_bodies('test', '.', '.', True)
        self.assertTrue(any(r['result'] == 'FAIL' for r in raw['body_rows']))
        self.assertTrue(all(r['result'] == 'PASS' for r in aligned['body_rows']))
        self.assertAlmostEqual(aligned['reference_z_shift_mm'], 1.6)
        with patch.object(g, 'package_bodies', return_value=({}, [substrate])), patch.object(
                g, 'reference_bodies', return_value=[substrate]):
            with self.assertRaisesRegex(ValueError, 'top at Z=0'):
                g.compare_bodies('test', '.', '.', True)

    def test_nested_instance_locations(self):
        import geometry as g
        from OCP.TDocStd import TDocStd_Document
        from OCP.TCollection import TCollection_ExtendedString as String
        from OCP.XCAFDoc import XCAFDoc_DocumentTool
        from OCP.TDataStd import TDataStd_Name
        from OCP.TopoDS import TopoDS_Compound
        from OCP.BRep import BRep_Builder
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
        from OCP.gp import gp_Trsf, gp_Vec
        from OCP.TopLoc import TopLoc_Location
        from OCP.STEPCAFControl import STEPCAFControl_Writer
        from OCP.STEPControl import STEPControl_AsIs
        import tempfile
        from pathlib import Path
        doc = TDocStd_Document(String('nested'))
        tool = XCAFDoc_DocumentTool.ShapeTool_s(doc.Main())
        def assembly():
            shape = TopoDS_Compound()
            BRep_Builder().MakeCompound(shape)
            return tool.AddShape(shape, True)
        root, sub = assembly(), assembly()
        definition = tool.AddShape(BRepPrimAPI_MakeBox(1, 2, 3).Shape(), False)
        def add(parent, child, x, name):
            transform = gp_Trsf()
            transform.SetTranslation(gp_Vec(x, 0, 0))
            instance = tool.AddComponent(parent, child, TopLoc_Location(transform))
            TDataStd_Name.Set_s(instance, String(name))
        add(sub, definition, 2, 'R1')
        add(root, sub, 10, 'group')
        tool.UpdateAssemblies()
        with tempfile.TemporaryDirectory() as temp:
            path = str(Path(temp)/'nested.step')
            writer = STEPCAFControl_Writer()
            writer.SetNameMode(True)
            self.assertTrue(writer.Transfer(doc, STEPControl_AsIs))
            self.assertEqual(writer.Write(path), 1)
            items = g.reference_bodies(path)
        self.assertEqual(len(items), 1)
        self.assertEqual(items[0]['name'], 'R1')
        self.assertAlmostEqual(items[0]['pose'][3], 12)
        self.assertAlmostEqual(items[0]['bbox'][0], 12)
