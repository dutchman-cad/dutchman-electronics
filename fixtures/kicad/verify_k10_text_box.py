"""Verify our CC0 native text-box backgrounds with KiCad 10.0.8 as a program."""
import argparse
from pathlib import Path
import shlex
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('board', type=Path)
parser.add_argument('output', type=Path)
parser.add_argument('--cli', default='kicad-cli')
args = parser.parse_args()
cli = shlex.split(args.cli)
version = subprocess.check_output(cli + ['version'], text=True).strip()
assert version == '10.0.8', version
args.output.mkdir(parents=True, exist_ok=True)
source = args.board.read_text()
board = args.output / args.board.name
board.write_text(source)
subprocess.run(cli + ['pcb', 'upgrade', '--force', str(board)], check=True)
saved = board.read_text()
assert saved.count('(knockout yes)') == 2
assert '(fill yes)' not in saved  # No stand-in filled rectangle.
subprocess.run(cli + ['pcb', 'export', 'step', '--include-silkscreen',
                     '--include-tracks', '--include-pads', '--include-zones',
                     '--include-soldermask', '-f', '-o',
                     str(args.output / 'native.step'), str(board)], check=True)
# One controlled change per copy: the parser must reject invented fill tokens.
for value in ('yes', 'solid'):
    probe = args.output / f'rejected-fill-{value}.kicad_pcb'
    probe.write_text(source.replace('(knockout yes)', f'(fill {value}) (knockout yes)', 1))
    result = subprocess.run(cli + ['pcb', 'upgrade', '--force', str(probe)],
                            capture_output=True, text=True)
    diagnostic = result.stdout + result.stderr
    assert 'Failed to load board' in diagnostic and 'fill' in diagnostic, diagnostic
    print(diagnostic.strip())
print('PASS: native backgrounds retained, STEP exported, unsupported fill rejected')
