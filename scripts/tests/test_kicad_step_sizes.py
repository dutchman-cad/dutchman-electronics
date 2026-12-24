"""Every KiCad test board has an expected STEP size, so that check-board-step.sh does not stop on it."""

from fnmatch import fnmatchcase
import json
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[2]


def stated(script):
    """The KiCad patterns of the size cases that state the thickness and do not look it up."""
    cases = re.findall(r'^ +(kicad-\S+)\) width=(.*)$', script, re.M)
    return [p for names, size in cases if 'z_from_sizes' not in size for p in names.split('|')]


class KicadStepSizes(unittest.TestCase):
    def test_every_board_has_a_size(self):
        sizes = json.loads((ROOT / 'scripts/kicad-step-sizes.json').read_text())
        patterns = stated((ROOT / 'scripts/check-board-step.sh').read_text())
        self.assertIn('kicad-four-layer', patterns)
        boards = sorted((ROOT / 'crates/kicad-pcb/tests/boards').glob('*.kicad_pcb'))
        self.assertTrue(boards)
        missing = [
            board.stem
            for board in boards
            if board.stem not in sizes
            and not any(fnmatchcase(f'kicad-{board.stem}', p) for p in patterns)
        ]
        self.assertEqual(missing, [])


if __name__ == '__main__':
    unittest.main()
