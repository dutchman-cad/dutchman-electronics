"""We measure every CC0 Altium board with a matching STEP export; differences are not a gate."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[2]
BOARDS = ROOT / 'crates/altium-pcbdoc/tests/boards'


def failure_reason(row):
    """We report actual failed measures rather than a successful name-match label."""
    label = f"{row['item']}: {row['measurement']}"
    if row['measurement'] == 'component':
        if 'ref_bbox' not in row or 'mod_bbox' not in row:
            return f"{label}: {row.get('cause', 'missing body')}"
        measures = [('position_mm', .01, 'mm'), ('rotation_deg', .1, 'deg'),
                    ('bbox_mm', .01, 'mm')]
        return label + ': ' + ', '.join(
            f'{key}={row[key]:.6f} {unit} > {limit}'
            for key, limit, unit in measures if row[key] > limit)
    if row.get('distance_mm') is not None:
        return f"{label}: {row['distance_mm']:.6f} mm > 0.01 mm"
    return f"{label}: reference={row.get('ref_value')}, package={row.get('mod_value')}"


def summarize(result):
    """We keep missing/extra bodies separate from measured component failures."""
    rows = result.get('body_rows', [])
    substrate = [row for row in rows if row['measurement'] != 'component']
    components = [row for row in rows if row['measurement'] == 'component']
    missing = [row for row in components if 'ref_bbox' not in row or 'mod_bbox' not in row]
    measured = [row for row in components if row not in missing]
    counts = {verdict: sum(row['result'] == verdict for row in measured)
              for verdict in ('PASS', 'FAIL')}
    counts['missing'] = len(missing)
    failed = next((row for row in rows if row['result'] != 'PASS'), None)
    board_ok = bool(substrate) and all(row['result'] == 'PASS' for row in substrate)
    distances = [row for row in substrate if row.get('distance_mm') is not None]
    worst = max(distances, key=lambda row: row['distance_mm'], default=None)
    detail = (f"{worst['measurement']} {worst['distance_mm']:.6f} mm" if worst else 'no measures')
    # A count mismatch or missing opening has no distance; it must remain visible.
    non_distance_failure = next((row for row in substrate
                                 if row['result'] != 'PASS' and row.get('distance_mm') is None), None)
    if non_distance_failure:
        detail = failure_reason(non_distance_failure) + '; worst distance: ' + detail
    error = result.get('error')
    reason = error or (failure_reason(failed) if failed else '')
    if not substrate and not reason:
        reason = 'no board-solid measurements'
    return dict(board=result['board'], board_solid='FAIL' if error or not board_ok else 'PASS',
                worst=detail, components=counts, reason=reason)


def table(results):
    def cell(value):
        return str(value).replace('|', '\\|').replace('\r', ' ').replace('\n', ' ')
    lines = ['| Board | Board solid (worst measure) | Components (PASS / FAIL / missing or extra) | First failure reason | Comparison notes |',
             '|---|---|---|---|---|']
    for result in results:
        summary = summarize(result)
        counts = summary['components']
        components = f"{counts['PASS']} / {counts['FAIL']} / {counts['missing']}"
        if result.get('error'):
            components += ' (unmeasured)'
        lines.append('| ' + ' | '.join(map(cell, (
            summary['board'], f"{summary['board_solid']}: {summary['worst']}",
            components, summary['reason'] or '—', '; '.join(result.get('notes', [])) or '—'))) + ' |')
    return '\n'.join(lines) + '\n'


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2, allow_nan=False) + '\n', encoding='utf-8')


def measure(binary, output, boards=BOARDS, via_metadata=None):
    # Dependency/import errors are tool errors, never board verdicts.
    import geometry
    pairs = [(board, boards / 'altium-step' / (board.stem + '.step'))
             for board in sorted(boards.glob('*.PcbDoc'))
             if (boards / 'altium-step' / (board.stem + '.step')).is_file()]
    if not pairs:
        raise ValueError('no Altium boards with matching STEP exports')
    binary = Path(binary).resolve(strict=True)
    output.mkdir(parents=True, exist_ok=True)
    (output / 'binary-sha256.txt').write_text(
        hashlib.sha256(binary.read_bytes()).hexdigest() + '\n', encoding='utf-8')
    results = []
    env = dict(os.environ, DUTCHMAN_ELECTRONICS_SYSTEM_FONTS='none',
               DUTCHMAN_ELECTRONICS_KICAD='none')
    with tempfile.TemporaryDirectory(prefix='altium-bodies-') as temporary:
        for board, reference in pairs:
            package = Path(temporary) / board.stem
            run = subprocess.run([str(binary), 'read', str(board), '--out', str(package),
                                  '--json', '--bodies', 'file', '--copper', 'all',
                                  '--accept-overlay', 'laminate', '--no-downloads'],
                                 capture_output=True, text=True, env=env)
            (output / (board.stem + '-read.json')).write_text(run.stdout, encoding='utf-8')
            (output / (board.stem + '-read.log')).write_text(run.stderr, encoding='utf-8')
            if run.returncode:
                result = dict(board=board.stem, error=f'reader exit {run.returncode}: ' + run.stdout + run.stderr)
            else:
                try:
                    raw = geometry.compare_bodies(str(board), str(package), str(reference))
                    write_json(output / (board.stem + '-raw.json'), raw)
                    vias, squares = [], []
                    if via_metadata:
                        metadata = subprocess.run([str(via_metadata), str(board)],
                                                  capture_output=True, text=True, check=True)
                        vias = json.loads(metadata.stdout)
                        write_json(output / (board.stem + '-via-drills.json'), vias)
                        metadata = subprocess.run([str(via_metadata), str(board), '--square-pads'],
                                                  capture_output=True, text=True, check=True)
                        squares = json.loads(metadata.stdout)
                        write_json(output / (board.stem + '-square-pad-drills.json'), squares)
                    result = geometry.compare_bodies(str(board), str(package), str(reference), True, vias, squares)
                except ValueError as error:
                    # Unsupported/ambiguous board measurements are recorded and we continue.
                    result = dict(board=board.stem, error=str(error))
            results.append(result)
    write_json(output / 'results.json', results)
    markdown = table(results)
    (output / 'results.md').write_text(markdown, encoding='utf-8')
    return markdown


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path, help='built dutchman-electronics module')
    parser.add_argument('--output', type=Path, default=Path('.'), help='report directory (default: current directory)')
    parser.add_argument('--via-metadata', type=Path, help='reader example listing via drills (and square pad drills with --square-pads)')
    args = parser.parse_args(argv)
    try:
        print(measure(args.binary, args.output, via_metadata=args.via_metadata.resolve() if args.via_metadata else None), end='')
    except Exception as error:
        print(f'altium-bodies tool error: {error}', file=sys.stderr)
        return 2
    return 0


if __name__ == '__main__':
    sys.exit(main())
