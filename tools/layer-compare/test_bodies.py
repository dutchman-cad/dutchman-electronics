"""Body matching and verdicts run in CI without geometry dependencies."""
import math
import unittest
import bodies


def item(name='R1', x=0, angle=0):
    pose = bodies.IDENTITY.copy()
    pose[0], pose[1] = math.cos(angle), -math.sin(angle)
    pose[4], pose[5], pose[3] = math.sin(angle), math.cos(angle), x
    return dict(name=name, pose=pose, bbox=(x, 0, 0, x+1, 1, 1))


class BodyTests(unittest.TestCase):
    def test_altium_product_names_survive_numeric_and_geometry_wrappers(self):
        self.assertEqual(bodies.product_name('5', 'R1', 'PCB'), 'R1')
        self.assertEqual(bodies.product_name('4', '12910192', 'R1'), 'R1')
        self.assertEqual(bodies.product_name('1', 'Extruded', 'R1'), 'R1')
        self.assertEqual(bodies.product_name('1', 'Open CASCADE STEP translator 7.9 1.1.1', 'Board'), 'Board')
        self.assertEqual(bodies.product_name('R2', 'R1', 'PCB'), 'R2')

    def test_self_and_moved_part(self):
        row = bodies.component_row(item(), item(), 'name')
        self.assertEqual((row['position_mm'], row['rotation_deg'], row['bbox_mm']), (0, 0, 0))
        self.assertEqual(row['result'], 'PASS')
        row = bodies.component_row(item(), item(x=.1), 'name')
        self.assertEqual(row['result'], 'FAIL')
        self.assertAlmostEqual(row['position_mm'], .1)
        self.assertEqual(row['ref_pose'], item()['pose'])
        self.assertEqual(row['mod_pose'], item(x=.1)['pose'])

    def test_rotation_and_invalid_transform(self):
        self.assertEqual(bodies.component_row(item(), item(angle=math.radians(.2)), 'name')['result'], 'FAIL')
        with self.assertRaises(ValueError):
            bodies.pose_delta([0]*12, bodies.IDENTITY)
        with self.assertRaises(ValueError):
            bodies.pose_delta([float('nan')]*12, bodies.IDENTITY)

    def test_names_before_nearest_and_missing(self):
        pairs = bodies.match_items([item('R1', 100), item('', 0)], [item('R1', 0), item('C1', 100)])
        self.assertEqual([p[1]['name'] for p in pairs], ['R1', 'C1'])
        self.assertEqual(bodies.component_row(item(), None, 'name')['result'], 'FAIL')
        pairs = bodies.match_items([item('R2')], [item()])
        self.assertEqual(len(pairs), 2)

    def test_ambiguity_and_table(self):
        with self.assertRaisesRegex(ValueError, 'ambiguous'):
            bodies.match_items([item('', 0)], [item('R1', -1), item('R2', 1)])
        text = bodies.table([dict(board='test|board', body_rows=[bodies.component_row(item(), item(x=.1), 'name')])])
        self.assertIn('test\\|board', text)
        self.assertIn('0.100000', text)
        self.assertIn('FAIL', text)


if __name__ == '__main__':
    unittest.main()
