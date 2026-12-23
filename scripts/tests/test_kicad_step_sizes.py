"""Every KiCad test board has an expected STEP size, so that check-board-step.sh does not stop on it."""

from fnmatch import fnmatchcase
import json
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[2]


class KicadStepSizes(unittest.TestCase):
    def test_every_board_has_a_size(self):
        sizes = json.loads((ROOT / 'scripts/kicad-step-sizes.json').read_text())
        script = (ROOT / 'scripts/check-board-step.sh').read_text()
        # The patterns of the script's size cases, without the last one, which reads the file.
        patterns = [
            pattern
            for line in re.findall(r'^ +(\S+)\) width=', script, re.M)
            for pattern in line.split('|')
        ]
        self.assertIn('kicad-four-layer', patterns)
        boards = (ROOT / 'crates/kicad-pcb/tests/boards').glob('*.kicad_pcb')
        missing = [
            board.stem
            for board in sorted(boards)
            if board.stem not in sizes
            and not any(fnmatchcase(f'kicad-{board.stem}', p) for p in fixed(script, patterns))
        ]
        self.assertEqual(missing, [])


def fixed(script, patterns):
    """The patterns whose case states the thickness itself."""
    from_file = set()
    for line in script.splitlines():
        if 'z_from_sizes "$stem"' in line:
            from_file.update(line.strip().split(')')[0].split('|'))
    return [p for p in patterns if p not in from_file]


if __name__ == '__main__':
    unittest.main()
