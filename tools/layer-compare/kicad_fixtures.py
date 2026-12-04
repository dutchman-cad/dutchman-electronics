"""Discover every CC0 KiCad fixture; exclusions must name a board and a reason."""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BOARDS = ROOT / 'crates/kicad-pcb/tests/boards'
EXCLUSIONS = Path(__file__).with_name('kicad-exclusions.json')


def discover(folder=BOARDS, exclusions=EXCLUSIONS):
    boards = sorted(folder.rglob('*.kicad_pcb'))
    if not boards or len({p.stem for p in boards}) != len(boards):
        raise ValueError('fixtures must be nonempty and have unique stems')
    omitted = json.loads(exclusions.read_text())
    names = {p.relative_to(folder).as_posix() for p in boards}
    if not isinstance(omitted, dict) or set(omitted) - names:
        raise ValueError('exclusions must name existing fixture paths')
    if any(not isinstance(reason, str) or not reason.strip() for reason in omitted.values()):
        raise ValueError('each exclusion needs a reason')
    return [p for p in boards if p.relative_to(folder).as_posix() not in omitted], omitted


def export_command(cli, board, reference):
    flags = ['--include-tracks', '--include-pads', '--include-zones',
             '--include-silkscreen', '--include-soldermask']
    if '\"In' in board.read_text(encoding='utf-8'):
        flags.append('--include-inner-copper')
    return [cli, 'pcb', 'export', 'step', '--subst-models', '--no-dnp',
            *flags, '-o', str(reference.resolve()), str(board.resolve())]
