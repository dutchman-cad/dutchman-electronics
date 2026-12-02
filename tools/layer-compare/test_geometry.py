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

    def test_copper_projected_rims_are_opt_in_and_keep_other_layers(self):
        import geometry as g
        from test_rims import area
        overlays = [dict(kind=kind, side=side, name=name, z=z, thickness=.035,
                         areas=[area()])
                    for kind, side, name in [('copper', 'top', 'Copper'),
                                              ('copper', 'bottom', 'Copper bottom'),
                                              ('copper', 'inner', 'L2'),
                                              ('mask', 'top', 'Mask'),
                                              ('silkscreen', 'bottom', 'Silk')]
                    for z in (0, .035)]
        overlays += [dict(kind='copper', side='top', name='Finish', finish='gold',
                          z=z, thickness=.005, areas=[area()]) for z in (0, .035)]
        manifest = dict(overlays=overlays)
        raw = g.mod_layers(manifest)
        projected = g.mod_layers(manifest, physical_copper_rims=True)
        for key in raw:
            expected = 1 if key[0] == 'copper' and key[1] in ('top', 'bottom') else 2
            self.assertEqual(raw[key]['arcs'], 2)
            self.assertEqual(projected[key]['arcs'], expected)
            self.assertEqual(projected[key]['raw_arcs'], 2)
            self.assertEqual(raw[key]['polyline_circles'], projected[key]['polyline_circles'])
            self.assertEqual(raw[key]['vol'], projected[key]['vol'])
            self.assertTrue(raw[key]['geom'].equals_exact(projected[key]['geom'], 0))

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
