"""Pour differences on our own CC0 boards, with the values of their README.txt."""
import contextlib
import io
from pathlib import Path
import struct
import tempfile
import unittest

import pour_diff as diff

BOARDS = Path(__file__).resolve().parents[2] / 'crates/altium-pcbdoc/tests/boards'


def board(name):
    return (BOARDS / name).read_bytes()


def changed(data, old, new):
    """The file with the one place that holds `old` written over, at the same length."""
    assert len(old) == len(new) and data.count(old) == 1, old
    return data.replace(old, new)


class PourDiffTests(unittest.TestCase):
    def test_one_board_has_no_difference(self):
        data = board('one-pour.PcbDoc')
        self.assertEqual(diff.compare(data, data), ['polygon and rule records: no difference'])

    def test_a_changed_polygon_setting_is_named(self):
        # Board6 holds the same words, in the same order, so each place is tried: one of them is
        # the polygon record's.
        data = board('one-pour.PcbDoc')
        old = b'NECKWIDTHTHRESHOLD=5mil'
        self.assertEqual(data.count(old), 2)
        reports = []
        for at in (data.find(old), data.rfind(old)):
            other = data[:at] + old.replace(b'5mil', b'8mil') + data[at + len(old):]
            reports.append(diff.compare(data, other))
        self.assertIn(["polygon 0: NECKWIDTHTHRESHOLD: '5mil' -> '8mil'"], reports)
        self.assertIn('other stream Board6/Data: 88552 -> 88552 bytes',
                      [line for report in reports for line in report])

    def test_a_changed_rule_is_named(self):
        # plane-polygon-connect: the pad D has its own PolygonConnect rule, Direct.
        data = board('plane-polygon-connect.PcbDoc')
        old = b'NAME=PolygonConnect_D|ENABLED=TRUE|PRIORITY=2'
        other = changed(data, old, old[:-1] + b'0')
        self.assertEqual(diff.compare(data, other),
                         ["rule PolygonConnect 'PolygonConnect_D': PRIORITY: '2' -> '0'"])

    def test_the_four_pours_of_pour_modes_against_one_pour(self):
        # README.txt: one-pour is one solid pour with no net; pour-modes has four pours on GND,
        # saved in the order None, 45 degrees, 90 degrees, and Solid.
        lines = diff.compare(board('one-pour.PcbDoc'), board('pour-modes.PcbDoc'))
        self.assertIn("polygon 0: HATCHSTYLE: 'Solid' -> 'None'", lines)
        self.assertIn("polygon 0: NET: (absent) -> '0'", lines)
        for i in (1, 2, 3):
            self.assertIn(f'polygon {i}: only in the second file', lines)
        self.assertTrue(any(line.startswith('other stream Tracks6/Data: ') for line in lines))

    def test_bytes_are_shown_when_the_properties_agree(self):
        old = b'|A=1\0x'
        self.assertEqual(diff.record_changes('polygon 0', old, b'|A=1\0y'),
                         ['polygon 0: byte 5: 78 -> 79'])
        self.assertEqual(diff.record_changes('polygon 0', old, old + b'z'),
                         ['polygon 0: byte 6: (none) -> 7a'])

    def test_broken_input_is_refused(self):
        data = board('one-pour.PcbDoc')
        looped = bytearray(data)
        # The directory starts at a sector past the sector table.
        struct.pack_into('<I', looped, 48, 0x00FFFFFF)
        for bad in (b'', b'x' * 600, data[:1024], bytes(looped)):
            with self.assertRaises(diff.Unreadable):
                diff.streams(bad)
        for stream in (b'\x01', struct.pack('<I', 9) + b'ab'):
            with self.assertRaises(diff.Unreadable):
                diff.records(stream, 0)
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'bad.PcbDoc'
            path.write_bytes(b'no')
            with contextlib.redirect_stderr(io.StringIO()) as errors:
                self.assertEqual(diff.main([str(path), str(path)]), 2)
            self.assertIn('not a compound file', errors.getvalue())


if __name__ == '__main__':
    unittest.main()
