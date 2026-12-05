"""Optional OCP regressions; the standard-library CI suite skips these."""
import importlib.util
import unittest

AVAILABLE = all(importlib.util.find_spec(name) for name in ('OCP', 'shapely', 'numpy'))


@unittest.skipUnless(AVAILABLE, 'requires OCP, Shapely 2 and NumPy')
class GeometryTests(unittest.TestCase):
    def test_mask_partition_closing_keeps_real_openings(self):
        import geometry as g
        from shapely.geometry import box, Point
        from shapely.ops import unary_union
        hole = Point(2, 2).buffer(.2, quad_segs=128)
        target = box(0, 0, 10, 10).difference(hole)
        coats = unary_union([box(0, 0, 5, 10), box(5.00003, 0, 10, 10)]).difference(hole)
        fixed = g.close_mask_partition_gaps(coats)
        self.assertLess(abs(fixed.area - target.area), .00001)
        self.assertFalse(fixed.covers(Point(2, 2)))
        self.assertLess(g.edge_distances(target, fixed)[0], .001)

    def test_package_castellations_use_the_same_outline_normalization(self):
        import geometry as g
        from unittest.mock import patch
        from shapely.geometry import box
        domain = box(0, 0, 10, 10)
        def layer(poly):
            return dict(geom=poly, area=poly.area, vol=poly.area, slabs=[], thick=.035)
        a, b = layer(box(-1, 0, 2, 2)), layer(box(0, 0, 2, 2))
        with patch.object(g, 'package_bodies', return_value=({}, [dict(name='Board', shape=None)])), \
             patch.object(g, 'compare_body_items', return_value=dict(rows=[])), \
             patch.object(g, 'mod_layers', side_effect=[{('copper', 'top'): a}, {('copper', 'top'): b}]), \
             patch.object(g, 'board_outline', return_value=domain):
            row = g.compare_packages('board', 'module', 'reference')['rows'][0]
        self.assertEqual(row['result'], 'PASS')
        self.assertEqual(row['raw_mod_area'], 6)
        self.assertEqual(row['mod_area'], 4)

    def test_castellated_copper_clips_both_sides_and_retains_raw_metrics(self):
        import geometry as g
        import json
        import math
        import tempfile
        from pathlib import Path
        from unittest.mock import patch
        from shapely.geometry import Point, box
        from shapely.ops import unary_union
        board = 'k10-castellated.kicad_pcb'
        # The reference board solid's outline, as board_outline returns it.
        domain = box(100, -130, 150, -100)
        # Independent values from the CC0 README: four pads on the top edge,
        # outer radius .8, plated bore radius .475, two .035/.005 mm slabs.
        full = unary_union([Point(x, -100).buffer(.8, quad_segs=256).difference(
            Point(x, -100).buffer(.475, quad_segs=256)) for x in (110, 115, 120, 125)])
        half = full.intersection(domain)
        self.assertAlmostEqual(half.area, .82875 * math.pi, delta=.0001)
        def layer(geom):
            return dict(geom=geom, area=geom.area, vol=geom.area*.04,
                        slabs=[(geom, .035), (geom, .005)],
                        zmin=1.51, zmax=1.55, solid=True, n=4,
                        sumarea=geom.area*2, circles=8, kind='solids',
                        arcs=8, raw_arcs=16, polyline_circles=0, thick=.035)
        reference, module = layer(full), layer(half)
        def compare(package):
            return g.compare_layers(str(board), package, 'unused.step', 'kicad')['rows'][0]
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / 'manifest.json').write_text(json.dumps({}))
            outline = {g.OUTLINE_KEY: {'geom': domain}}
            with patch.object(g, 'ref_layers', side_effect=lambda *_: ({('copper', 'top', 0): reference, **outline}, 1.51)), \
                 patch.object(g, 'mod_layers', return_value={('copper', 'top', 0): module}):
                outline.clear()
                raw = compare(folder)
                outline[g.OUTLINE_KEY] = {'geom': domain}
                self.assertEqual(raw['result'], 'FAIL')
                self.assertAlmostEqual(raw['area_diff_pct'], 50)
                row = compare(folder)
                self.assertEqual(row['result'], 'PASS')
                self.assertTrue(row['vol_ok'])
                self.assertAlmostEqual(row['raw_ref_area'], 2*row['ref_area'])
                self.assertAlmostEqual(row['raw_ref_vol'], 2*row['ref_vol'])
                self.assertIn('board outline', row['normalization_note'])
                layers = [r['layer'] for r in g.compare_layers(str(board), folder, 'unused.step', 'kicad')['rows']]
                self.assertEqual(layers, ['copper top'])
                self.assertEqual(row['ref_circles'], 8)
                self.assertEqual(row['mod_arcs'], 8)
                # Missing inner copper remains a failure after normalization.
                missing = half.difference(box(110, -101, 111, -100))
                module.update(layer(missing))
                self.assertEqual(compare(folder)['result'], 'FAIL')
                # Copper outside the edge is clipped on the module side too.
                module.update(layer(full))
                self.assertEqual(compare(folder)['result'], 'PASS')
                # Thickness contributions are clipped separately, not scaled
                # by one union-area ratio, including disjoint cap geometries.
                module.update(layer(half))
                module['slabs'] = [(half, .035), (full.difference(domain), .005)]
                clipped = g.clip_copper_layer(module, domain)
                self.assertAlmostEqual(clipped['vol'], half.area*.035)

    def test_board_outline_keeps_only_exterior_rings(self):
        import geometry as g
        from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCylinder
        from OCP.gp import gp_Ax2, gp_Dir, gp_Pnt
        plate = BRepPrimAPI_MakeBox(gp_Pnt(0, 0, 0), 50, 30, 1.51).Shape()
        drill = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(10, 0, -1), gp_Dir(0, 0, 1)), .5, 4).Shape()
        hole = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(25, 15, -1), gp_Dir(0, 0, 1)), 2, 4).Shape()
        board = BRepAlgoAPI_Cut(BRepAlgoAPI_Cut(plate, drill).Shape(), hole).Shape()
        outline = g.board_outline(board)
        # The drill on the edge notches the outline; the interior hole does not count.
        self.assertAlmostEqual(outline.area, 50 * 30 - 3.14159 * .25 / 2, delta=.01)
        self.assertEqual(len(outline.interiors), 0)

    def test_flat_reference_faces_are_checked_before_projection_repair(self):
        import math
        import geometry as g
        from unittest.mock import patch
        from OCP.BRepBuilderAPI import (BRepBuilderAPI_MakeEdge,
                                       BRepBuilderAPI_MakeWire, BRepBuilderAPI_MakeFace)
        from OCP.gp import gp_Ax2, gp_Circ, gp_Dir, gp_Pnt, gp_Pln

        def circle(x, radius):
            curve = gp_Circ(gp_Ax2(gp_Pnt(x, 0, 1.595), gp_Dir(0, 0, 1)), radius)
            return BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(curve).Edge()).Wire()

        # We give a unit disk an offset radius-0.8 hole that crosses its rim.
        # Its signed surface area is pi * (1 - 0.8**2), before any repair.
        maker = BRepBuilderAPI_MakeFace(circle(0, 1))
        maker.Add(g.TopoDS.Wire(circle(.5, .8).Reversed()))
        invalid = maker.Face()
        valid = BRepBuilderAPI_MakeFace(gp_Pln(), 0, 2, 0, 3).Face()
        self.assertFalse(g.BRepCheck_Analyzer(invalid).IsValid())
        self.assertTrue(g.BRepCheck_Analyzer(valid).IsValid())

        # We put two copies in one layer to check counts and summed areas;
        # a valid face on the other side must receive zero diagnostics.
        labels = {'bad1': invalid, 'bad2': invalid, 'good': valid}
        class Step:
            def free(self): return ['root']
            def children(self, root): return list(labels)
            def shape(self, label): return labels[label]

        with patch.object(g.c, 'Step', return_value=Step()), \
             patch.object(g.c, 'label_name', return_value='synthetic_silkscreen'):
            reference, _ = g.ref_layers('unused.step', 'synthetic')
        top = reference['silkscreen', 'top', 0]
        bottom = reference['silkscreen', 'bottom', 0]
        self.assertEqual(top['invalid_solids'], [])
        self.assertEqual(top['invalid_faces'], 2)
        self.assertAlmostEqual(top['invalid_face_area'], 2 * math.pi * (1 - .8**2))
        self.assertEqual(bottom['invalid_faces'], 0)
        self.assertEqual(bottom['invalid_face_area'], 0.)
        self.assertAlmostEqual(bottom['area'], 6.)

    def test_invalid_face_details_survive_matching_differing_and_missing_layers(self):
        import geometry as g
        import layers
        from unittest.mock import patch, mock_open
        from shapely.geometry import box
        reference = dict(geom=box(0, 0, 1, 1), area=1., sumarea=1., vol=None,
                         zmin=1.595, zmax=1.595, solid=False, n=1, circles=0,
                         kind='flat faces', invalid_faces=1, invalid_face_area=.75)
        module = dict(reference, arcs=0, raw_arcs=0, polyline_circles=0, thick=0.)
        key = ('silkscreen', 'top', 0)
        note = 'KiCad reference has 1 invalid face(s) covering 0.75 mm2'
        for mode in ('matching', 'differing', 'missing', 'valid'):
            with self.subTest(mode=mode):
                ref = dict(reference)
                mod = dict(module)
                if mode == 'differing':
                    mod.update(geom=box(0, 0, 2, 1), area=2.)
                if mode == 'valid':
                    ref.update(invalid_faces=0, invalid_face_area=0.)
                with patch('builtins.open', mock_open(read_data='{}')), \
                     patch.object(g, 'ref_layers', return_value=({key: ref}, 1.6)), \
                     patch.object(g, 'mod_layers', return_value={} if mode == 'missing' else {key: mod}):
                    result = g.compare_layers('board.kicad_pcb', 'package', 'reference.step', 'kicad')
                row = result['rows'][0]
                # An invalid reference face is reported but never fails a matching layer.
                self.assertEqual(row['result'], 'PASS' if mode in ('valid', 'matching') else 'FAIL')
                self.assertEqual(row['ref_invalid_faces'], ref['invalid_faces'])
                self.assertEqual(row['ref_invalid_face_area'], ref['invalid_face_area'])
                if mode == 'valid':
                    self.assertNotIn('invalid face', row['cause'])
                else:
                    self.assertIn(note, row['cause'])
                    self.assertIn(note, layers.table([result]))
                if mode == 'matching':
                    self.assertTrue(row['area_ok'])
                    self.assertEqual(row['hausdorff_mm'], 0.)
                if mode == 'differing':
                    self.assertFalse(row['area_ok'])
                    self.assertIn('outline differs', row['cause'])

    def test_measured_pad_arcs_invalid_rings_are_reported_per_side(self):
        import geometry as g
        from unittest.mock import patch
        from OCP.BRepBuilderAPI import (BRepBuilderAPI_MakeEdge,
                                       BRepBuilderAPI_MakeWire, BRepBuilderAPI_MakeFace)
        from OCP.BRepPrimAPI import BRepPrimAPI_MakePrism
        from OCP.gp import gp_Ax2, gp_Circ, gp_Dir, gp_Pnt, gp_Vec

        def ring(x, y, radius, hole_x, hole_y, hole_radius, z):
            def wire(cx, cy, r):
                circle = gp_Circ(gp_Ax2(gp_Pnt(cx, cy, z), gp_Dir(0, 0, 1)), r)
                return BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(circle).Edge()).Wire()
            face = BRepBuilderAPI_MakeFace(wire(x, y, radius))
            face.Add(g.TopoDS.Wire(wire(hole_x, hole_y, hole_radius).Reversed()))
            return BRepPrimAPI_MakePrism(face.Face(), gp_Vec(0, 0, .04)).Shape()

        # Measured KiCad 10.0.8 STEP circles, documented in kicad-copper-outline.md.
        # Closing their tiny seams as circles retains the hole-containment defect.
        top = [ring(117.74731066139, -107.895332, 1.093149378358,
                    118, -108, 1.055080, 1.6),
               ring(116.16180574867, -116.012079966, 1.140180665609,
                    116.392305, -116, 1.055080, 1.6)]
        bottom = ring(138, -108, 1.35, 138, -108, 1.05, -.04)
        labels = {index: shape for index, shape in enumerate([*top, bottom])}

        class Step:
            def free(self): return ['root']
            def children(self, root): return list(labels)
            def shape(self, label): return labels[label]

        with patch.object(g.c, 'Step', return_value=Step()), \
             patch.object(g.c, 'label_name', return_value='pad-arcs_pad'):
            reference, _ = g.ref_layers('unused.step', 'pad-arcs')
        self.assertEqual(len(reference['copper', 'top', 0]['invalid_solids']), 2)
        self.assertEqual(reference['copper', 'bottom', 0]['invalid_solids'], [])
        self.assertEqual(reference['copper', 'top', 0]['invalid_faces'], 2)
        self.assertEqual(reference['copper', 'bottom', 0]['invalid_faces'], 0)
        for bounds in reference['copper', 'top', 0]['invalid_solids']:
            self.assertEqual(len(bounds), 6)

    def test_invalid_reference_cannot_pass_even_when_planar_areas_match(self):
        import geometry as g
        from unittest.mock import patch, mock_open
        from shapely.geometry import box
        reference = dict(geom=box(0, 0, 1, 1), area=1., sumarea=1., vol=.04,
                         zmin=1.6, zmax=1.64, solid=True, n=1, circles=0,
                         kind='solids', invalid_solids=[[0, 0, 1.6, 1, 1, 1.64]])
        module = dict(reference, arcs=0, raw_arcs=0, polyline_circles=0, thick=.04)
        with patch('builtins.open', mock_open(read_data='{}')), \
             patch.object(g, 'ref_layers', return_value=({('copper', 'top', 0): reference}, 1.6)), \
             patch.object(g, 'mod_layers', return_value={('copper', 'top', 0): module}):
            row = g.compare_layers('board.kicad_pcb', 'package', 'reference.step', 'kicad')['rows'][0]
        self.assertTrue(row['area_ok'])
        self.assertEqual(row['hausdorff_mm'], 0.)
        self.assertEqual(row['result'], 'FAIL')
        self.assertEqual(row['ref_invalid_solids'], reference['invalid_solids'])
        self.assertIn('1 invalid solids', row['cause'])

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

    def test_only_verified_absent_vias_are_omitted(self):
        import geometry as g
        from shapely.geometry import Polygon, Point
        outer = [(0, 0), (30, 0), (30, 20), (0, 20)]
        via = Point(5, 6).buffer(1, quad_segs=64)
        pad = Point(10, 6).buffer(1, quad_segs=64)
        square = Polygon([(15, 5), (17, 5), (17, 7), (15, 7)])
        package = Polygon(outer, [via.exterior.coords, pad.exterior.coords, square.exterior.coords])
        reference = Polygon(outer)
        filtered, omitted = g.omit_absent_vias(reference, package, [[5, 6, 2]])
        self.assertEqual(omitted, [[5, 6, 2]])
        self.assertEqual(len(filtered.interiors), 2)  # pad and square remain failures
        # A reference drill at this position must be measured, including wrong diameters.
        reference = Polygon(outer, [Point(5, 6).buffer(.8).exterior.coords])
        filtered, omitted = g.omit_absent_vias(reference, package, [[5, 6, 2]])
        self.assertFalse(omitted)
        self.assertEqual(len(filtered.interiors), 3)
        self.assertFalse(g.omit_absent_vias(Polygon(outer), package, [[5.1, 6, 2]])[1])
        self.assertFalse(g.omit_absent_vias(Polygon(outer), package, [[5, 6, 1.8]])[1])

    def test_only_verified_absent_square_pads_are_omitted(self):
        import geometry as g
        from shapely.geometry import Polygon, Point, box
        from shapely.affinity import rotate
        outer = box(0, 0, 30, 20)
        square = rotate(box(4, 5, 6, 7), 30)
        round_pad = Point(10, 6).buffer(1, quad_segs=64)
        cutout = box(15, 5, 17, 7)  # same size, but not identified as a pad
        package = Polygon(outer.exterior.coords,
                          [p.exterior.coords for p in (square, round_pad, cutout)])
        pads = [[5, 6, 2, 30]]
        filtered, omitted = g.omit_absent_square_pads(outer, package, pads)
        self.assertEqual(omitted, pads)
        self.assertEqual(len(filtered.interiors), 2)
        self.assertTrue(Polygon(filtered.interiors[0]).equals(round_pad)
                        or Polygon(filtered.interiors[1]).equals(round_pad))
        # Present, undersized, shifted and differently shaped reference openings
        # all remain measurable, including an opening that only partly overlaps.
        for opening in (square, box(4.8, 5.8, 5.2, 6.2),
                        Point(5, 6).buffer(.8), box(5.5, 6, 7, 8)):
            reference = Polygon(outer.exterior.coords, [opening.exterior.coords])
            self.assertFalse(g.omit_absent_square_pads(reference, package, pads)[1])
        for wrong in ([[5.1, 6, 2, 30]], [[5, 6, 1.8, 30]], [[5, 6, 2, 0]],
                      [[10, 6, 2, 0]], []):
            self.assertFalse(g.omit_absent_square_pads(outer, package, wrong)[1])

    def test_real_all_features_export_absent_square_pad(self):
        import geometry as g
        from pathlib import Path
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
        from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut
        from OCP.gp import gp_Pnt
        path = (Path(__file__).resolve().parents[2]
                / 'crates/altium-pcbdoc/tests/boards/altium-step/all-features.step')
        reference = next(b for b in g.reference_bodies(str(path)) if b['name'] == 'Board')
        # README step 15: SQH at (39.600, 4.900), square side .700, rotation 0.
        square = BRepPrimAPI_MakeBox(gp_Pnt(39.25, 4.55, -3), .7, .7, 4).Shape()
        shape = BRepAlgoAPI_Cut(reference['shape'], square).Shape()
        package = dict(name='Board', shape=shape, bbox=g.bbox(shape))
        self.assertEqual([len(cap.interiors) for cap in g.board_caps(reference)], [17, 17])
        self.assertEqual([len(cap.interiors) for cap in g.board_caps(package)], [18, 18])
        raw = g.board_rows(reference, package)
        self.assertTrue(any(r['result'] == 'FAIL' for r in raw))
        notes = []
        rows = g.board_rows(reference, package, notes=notes,
                            square_pad_drills=[[39.6, 4.9, .7, 0]])
        self.assertTrue(all(r['result'] == 'PASS' for r in rows))
        self.assertEqual(notes, [f"{side}: square pad holes not in Altium's export: 1; "
                                 + '[[39.6, 4.9, 0.7, 0]]' for side in ('bottom', 'top')])
        # A real hole in a reference must never be hidden by the exemption.
        notes = []
        rows = g.board_rows(package, reference, notes=notes,
                            square_pad_drills=[[39.6, 4.9, .7, 0]])
        self.assertFalse(notes)
        self.assertTrue(any(r['result'] == 'FAIL' for r in rows))

    def test_altium_bottom_and_rotated_local_frames(self):
        import geometry as g
        from bodies import IDENTITY
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
        from OCP.gp import gp_Pnt
        from unittest.mock import patch
        # README: R1 at (25,15), bottom, x24.2..25.8, y14.6..15.4,
        # height .45 below the substrate. Package bottom is Z=0.
        shape = BRepPrimAPI_MakeBox(gp_Pnt(24.2, 14.6, -.45), 1.6, .8, .45).Shape()
        ref = dict(name='R1', shape=shape, bbox=g.bbox(shape), pose=IDENTITY.copy())
        ref['pose'][3], ref['pose'][7], ref['pose'][11] = 25, 15, -.45
        mod = dict(ref, pose=[-1, 0, 0, 25, 0, 1, 0, 15, 0, 0, -1, 0])
        board = dict(self.board(), pose=IDENTITY.copy())
        result = g.compare_body_items('bottom', [board, mod], [board, ref], altium_frames=True)
        row = result['body_rows'][-1]
        self.assertEqual(row['result'], 'PASS')
        self.assertAlmostEqual(row['position_mm'], .45)
        self.assertEqual(row['rotation_deg'], 180)
        self.assertTrue(row['placed_solid_equivalent'])
        # We also compare the committed export with the ideal README-derived box.
        from pathlib import Path
        from OCP.gp import gp_Trsf, gp_Vec
        from OCP.TopLoc import TopLoc_Location
        path = (Path(__file__).resolve().parents[2]
                / 'crates/altium-pcbdoc/tests/boards/altium-step/one-bottom-resistor.step')
        exported = g.reference_bodies(str(path))
        substrate = next(item for item in exported if item['name'] == 'Board')
        resistor = next(item for item in exported if item['name'] == 'R1')
        shift = gp_Trsf()
        shift.SetTranslation(gp_Vec(0, 0, -substrate['bbox'][2]))
        resistor['shape'] = resistor['shape'].Moved(TopLoc_Location(shift))
        self.assertTrue(g.equivalent_placed_solids(resistor, mod))
        # Identical boxes do not prove geometry: a bored component still fails.
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeCylinder
        from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut
        from OCP.gp import gp_Ax2, gp_Dir
        bore = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(25, 15, -1), gp_Dir(0, 0, 1)), .1, 2).Shape()
        wrong = dict(mod, shape=BRepAlgoAPI_Cut(shape, bore).Shape())
        result = g.compare_body_items('bottom', [board, wrong], [board, ref], altium_frames=True)
        self.assertEqual(result['body_rows'][-1]['result'], 'FAIL')
        # A top extrusion with baked 90-degree geometry has the same frame issue.
        rotated = dict(mod, pose=[0, -1, 0, 25, 1, 0, 0, 15, 0, 0, 1, -.45])
        result = g.compare_body_items('rotated', [board, rotated], [board, ref], altium_frames=True)
        self.assertEqual(result['body_rows'][-1]['result'], 'PASS')

    def test_real_exports_exclude_only_documented_via_drills(self):
        import geometry as g
        from pathlib import Path
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeCylinder
        from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut
        from OCP.gp import gp_Ax2, gp_Pnt, gp_Dir
        refs = (Path(__file__).resolve().parents[2]
                / 'crates/altium-pcbdoc/tests/boards/altium-step')
        # Centers and drill diameters from the CC0 boards' README.txt.
        cases = [('one-via', [[25, 15, .5]]),
                 ('four-layer', [[30, 15, .3]]),
                 ('vias-tenting', [[x, 15, .3] for x in (8, 16, 24, 32, 40)])]
        for name, vias in cases:
            with self.subTest(board=name):
                reference = next(b for b in g.reference_bodies(str(refs / (name+'.step')))
                                 if b['name'] == 'Board')
                # Drill the reference solid using exactly the documented numbers.
                # This tests real STEP cap sampling, rather than buffered polygons.
                shape = reference['shape']
                for x, y, diameter in vias:
                    drill = BRepPrimAPI_MakeCylinder(
                        gp_Ax2(gp_Pnt(x, y, -3), gp_Dir(0, 0, 1)), diameter/2, 4).Shape()
                    shape = BRepAlgoAPI_Cut(shape, drill).Shape()
                package = dict(name='Board', shape=shape, bbox=g.bbox(shape))
                self.assertEqual([len(cap.interiors) for cap in g.board_caps(reference)], [0, 0])
                self.assertEqual([len(cap.interiors) for cap in g.board_caps(package)],
                                 [len(vias), len(vias)])
                notes = []
                rows = g.board_rows(reference, package, vias, notes)
                self.assertTrue(all(r['result'] == 'PASS' for r in rows))
                self.assertEqual(len(notes), 2)
                self.assertTrue(all(f"via holes not in Altium's export: {len(vias)};" in n
                                    for n in notes))

    def test_exported_resistors_against_transformed_local_boxes(self):
        import geometry as g
        from bodies import pose_delta
        from pathlib import Path
        from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox
        from OCP.BRepBuilderAPI import BRepBuilderAPI_Transform
        from OCP.gp import gp_Pnt, gp_Trsf, gp_Vec
        from OCP.TopLoc import TopLoc_Location
        refs = (Path(__file__).resolve().parents[2]
                / 'crates/altium-pcbdoc/tests/boards/altium-step')
        # README: local box 1.6 x .8, height .45, standoff zero.
        # Bottom: Rz(180) Rx(180) maps (x,y,z) to (-x,y,-z).
        local = BRepPrimAPI_MakeBox(gp_Pnt(-.8, -.4, 0), 1.6, .8, .45).Shape()
        for name, signs, origin_z in [('one-resistor', (1, 1, 1), 1.60000188),
                                      ('one-bottom-resistor', (-1, 1, -1), 0)]:
            with self.subTest(board=name):
                exported = g.reference_bodies(str(refs / (name + '.step')))
                board = next(b for b in exported if b['name'] == 'Board')
                ref = next(b for b in exported if b['name'] == 'R1')
                # Export substrate is -T..0; package substrate is 0..T.
                shift = gp_Trsf()
                shift.SetTranslation(gp_Vec(0, 0, -board['bbox'][2]))
                ref['shape'] = ref['shape'].Moved(TopLoc_Location(shift))
                ref['bbox'] = g.bbox(ref['shape'])
                ref['pose'][11] -= board['bbox'][2]
                sx, sy, sz = signs
                pose = [sx, 0, 0, 25, 0, sy, 0, 15, 0, 0, sz, origin_z]
                transform = gp_Trsf()
                transform.SetValues(*pose)
                shape = BRepBuilderAPI_Transform(local, transform, True).Shape()
                mod = dict(name='R1', shape=shape, bbox=g.bbox(shape), pose=pose)
                self.assertLess(max(abs(a-b) for a, b in zip(ref['bbox'], mod['bbox'])), .00001)
                self.assertTrue(g.equivalent_placed_solids(ref, mod))
                position, rotation = pose_delta(ref['pose'], pose)
                self.assertAlmostEqual(position, .45 if sz < 0 else 0, delta=.00001)
                self.assertAlmostEqual(rotation, 180 if sz < 0 else 0, delta=.00001)
                # A real standoff error must not be accepted as a frame change.
                move = gp_Trsf()
                move.SetTranslation(gp_Vec(0, 0, .02))
                wrong = dict(mod, shape=shape.Moved(TopLoc_Location(move)))
                self.assertFalse(g.equivalent_placed_solids(ref, wrong))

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

    def test_nested_instance_locations_and_coating_filter(self):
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
            # Original CC0 geometry: an independent planar coating must not
            # prevent selecting the named solid substrate or component bodies.
            from OCP.BRepBuilderAPI import BRepBuilderAPI_MakeFace
            from OCP.gp import gp_Pln, gp_Pnt, gp_Dir
            sheet = tool.AddShape(BRepBuilderAPI_MakeFace(
                gp_Pln(gp_Pnt(0, 0, 0), gp_Dir(0, 0, 1)), 0, 1, 0, 1).Face(), False)
            add(root, sheet, 0, 'Silkscreen')
            tool.UpdateAssemblies()
            writer = STEPCAFControl_Writer()
            writer.SetNameMode(True)
            self.assertTrue(writer.Transfer(doc, STEPControl_AsIs))
            self.assertEqual(writer.Write(path), 1)
            with self.assertRaisesRegex(ValueError, 'non-solid reference body'):
                g.reference_bodies(path)
            solids = g.reference_bodies(path, solids_only=True)
            self.assertEqual(len(solids), 1)
            self.assertEqual(solids[0]['name'], 'R1')
        self.assertEqual(len(items), 1)
        self.assertEqual(items[0]['name'], 'R1')
        self.assertAlmostEqual(items[0]['pose'][3], 12)
        self.assertAlmostEqual(items[0]['bbox'][0], 12)
