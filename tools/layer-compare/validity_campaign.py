"""We build and audit every documented CC0 fixture in all four body/mask modes."""
import argparse
import hashlib
import itertools
import json
import os
from pathlib import Path
import subprocess
import sys

import validity

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = [('altium-pcbdoc', '*.PcbDoc'), ('kicad-pcb', '*.kicad_pcb'),
            ('tscircuit-json', '*.circuit.json')]
CC0 = 'Original test board made for Dutchman Electronics. Released under CC0 1.0'
# Boards whose own geometry makes a defect unavoidable, with the reason.
# They are still audited and reported; they only stop failing the run.
EXPECTED = {
    ('crates/kicad-pcb/tests/boards/k10-holes-point-touch.kicad_pcb', 'self_intersections'):
        'the two slots touch at a single point by design, so the board face '
        'boundary meets itself there',
}


def fixtures(root=ROOT):
    boards = []
    for crate, pattern in FIXTURES:
        base = root / 'crates' / crate / 'tests' / 'boards'
        for board in sorted(base.rglob(pattern)):
            readmes = [board.with_suffix('.README.txt'),
                       board.with_name(board.name + '.README.txt')]
            readmes += [p / 'README.txt' for p in [board.parent, *board.parents]
                        if p == base or base in p.parents]
            if not any(p.is_file() and p.read_text(encoding='utf-8').startswith(CC0)
                       for p in readmes):
                raise ValueError(f'fixture has no CC0 declaration: {board}')
            boards.append(board)
    if not boards:
        raise ValueError('no CC0 fixtures found')
    return boards


def set_aside(result, board):
    """Move defects listed in EXPECTED for this board into result['expected']."""
    expected = {}
    rows = [result] + result.get('files', [])
    rows += [shape for row in result.get('files', []) for shape in row.get('shapes', [])]
    for row in rows:
        kept = []
        for kind in row.get('defects', []):
            if (board, kind) in EXPECTED:
                expected[kind] = EXPECTED[(board, kind)]
            else:
                kept.append(kind)
        row['defects'] = kept
    if expected:
        result['expected'] = expected


def campaign(binary, output, root=ROOT):
    validity.ocp()  # Dependency failures must not masquerade as geometry failures.
    binary = binary.resolve(strict=True)
    boards = fixtures(root)
    output.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, DUTCHMAN_ELECTRONICS_KICAD='none',
               DUTCHMAN_ELECTRONICS_SYSTEM_FONTS='none', DUTCHMAN_NO_DOWNLOADS='1')
    binary_sha256 = hashlib.sha256(binary.read_bytes()).hexdigest()
    results = []
    for board, bodies, mask in itertools.product(boards, ('standard', 'file'), ('conformal', 'flat')):
        relative = board.relative_to(root).as_posix()
        key = hashlib.sha256(relative.encode()).hexdigest()[:12]
        package = output / f'{board.stem}-{key}-{bodies}-{mask}'
        command = [str(binary), 'read', str(board), '--out', str(package), '--json',
                   '--bodies', bodies, '--mask', mask, '--copper', 'all',
                   '--accept-overlay', 'laminate', '--no-downloads']
        try:
            run = subprocess.run(command, capture_output=True, text=True, env=env, timeout=300)
            (output / (package.name + '-reader.json')).write_text(run.stdout, encoding='utf-8')
            (output / (package.name + '-reader.log')).write_text(run.stderr, encoding='utf-8')
            if run.returncode:
                raise ValueError(f'package writer exit {run.returncode}: '
                                 + (run.stderr or run.stdout)[-4000:])
            result = validity.check_package(package)
        except Exception as error:
            result = dict(package=str(package), defects=['package_error'], files=[], error=str(error))
        result.update(board=relative, bodies=bodies, mask=mask)
        set_aside(result, relative)
        results.append(result)
        # We retain completed measurements even if a later conversion is interrupted.
        report = dict(binary_sha256=binary_sha256,
                      fixtures=len(boards), expected_packages=len(boards)*4,
                      completed_packages=len(results), summary=validity.counts(results), packages=results)
        (output / 'validity.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n',
                                            encoding='utf-8')
        print(f"{relative} {bodies}/{mask}: {json.dumps(validity.counts([result]))}", flush=True)
    return report


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        report = campaign(args.binary, args.output.resolve())
        print(json.dumps(report['summary']))
        return int(bool(report['summary']['defects_by_kind']))
    except Exception as error:
        print(f'STEP validity campaign error: {error}', file=sys.stderr)
        return 2


if __name__ == '__main__':
    sys.exit(main())
