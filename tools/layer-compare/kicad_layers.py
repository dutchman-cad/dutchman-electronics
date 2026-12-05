#!/usr/bin/env python3
"""Measure every discovered KiCad fixture, retaining errors and excluded boards."""
import argparse
import collections
import json
import os
from pathlib import Path
import subprocess

import gerber_reference as gr
import kicad_fixtures
import layers


def add_gerber_verdicts(result, board, package, work, cli, env):
    """We measure rows with an invalid STEP reference against Gerber X2 as well."""
    if not gr.selected_rows(result):
        return
    try:
        command, fab = gr.prepare_export(cli, board, work)
        gr.record_command(command, work / 'command-2.json', env)
        gr.add_reference(result, package, fab)
    except Exception as error:
        for row in gr.selected_rows(result):
            row.setdefault('gerber_reference', dict(result='ERROR', error=str(error)))


def run(module, output, cli='kicad-cli', selected=None, gerber=False):
    boards, excluded = kicad_fixtures.discover()
    if selected is not None:
        unknown = set(selected) - {p.stem for p in boards}
        if unknown:
            raise ValueError(f'unknown fixture names: {sorted(unknown)}')
        boards = [p for p in boards if p.stem in selected]
    output.mkdir(parents=True, exist_ok=True)
    version = subprocess.run([cli, '--version'], capture_output=True, text=True,
                             check=True, timeout=60).stdout.strip()
    if version != '10.0.8':
        raise ValueError(f'expected KiCad 10.0.8, got {version!r}')
    import geometry
    results = []
    env = dict(os.environ, DUTCHMAN_ELECTRONICS_SYSTEM_FONTS='none',
               DUTCHMAN_ELECTRONICS_KICAD='none', DUTCHMAN_NO_DOWNLOADS='1')
    for board in boards:
        work = output / board.stem
        work.mkdir(parents=True, exist_ok=True)
        package, reference = work / 'package', work / 'reference.step'
        try:
            # Use the fixture in place: both exporters see its companion project file.
            commands = [[str(module.resolve()), 'read', str(board), '--out', str(package),
                         '--json', '--copper', 'all', '--accept-overlay', 'laminate'],
                        kicad_fixtures.export_command(cli, board, reference)]
            for index, command in enumerate(commands):
                reply = subprocess.run(command, capture_output=True, text=True, env=env,
                                       timeout=900)
                (work / f'command-{index}.json').write_text(json.dumps({
                    'command': command, 'exit': reply.returncode,
                    'stdout': reply.stdout, 'stderr': reply.stderr}, indent=2) + '\n')
                reply.check_returncode()
            result = geometry.compare_layers(str(board), str(package), str(reference), 'kicad')
            if gerber:
                add_gerber_verdicts(result, board, package, work, cli, env)
        except Exception as error:
            result = {'board': board.stem, 'rows': [], 'error': str(error)}
        results.append(result)
        print(f"{board.stem}: {result.get('error', 'measured')}", flush=True)
    counts = collections.Counter(row['result'] for r in results for row in r.get('rows', []))
    report = {'kicad_version': version, 'excluded': excluded, 'counts': dict(counts),
              'results': results}
    gerber_summary, gerber_error = '', False
    if gerber:
        rows = [row for r in results for row in r.get('rows', [])]
        checked = [row for row in rows if 'gerber_reference' in row]
        passing = sum(row['result'] == 'FAIL' and row['gerber_reference']['result'] == 'PASS'
                      for row in checked)
        gerber_error = any(row['gerber_reference']['result'] == 'ERROR' for row in checked)
        report['fail_rows_passing_gerber'] = passing
        gerber_summary = f'FAIL rows that pass against the Gerber: {passing}.\n\n'
    (output / 'results.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
    summary = (f"Measured {len(boards)} boards; excluded {len(excluded)}. "
               f"Layer verdicts: {dict(counts)}. "
               f"Boards with errors: {sum(bool(r.get('error') or r.get('notes')) for r in results)}.\n\n")
    (output / 'results.md').write_text(summary + gerber_summary + layers.table(results))
    # Differences are measurements, not tool failures. CI retains the complete table.
    return 2 if gerber_error or any(r.get('error') or r.get('notes') for r in results) else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('module', type=Path)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--kicad-cli', default='kicad-cli')
    parser.add_argument('--board', action='append', dest='selected',
                        help='fixture stem to measure (repeat for multiple boards)')
    parser.add_argument('--gerber-reference', action='store_true',
                        help='also measure rows with an invalid STEP reference against Gerber X2')
    args = parser.parse_args()
    return run(args.module, args.output.resolve(), args.kicad_cli, selected=args.selected,
               gerber=args.gerber_reference)


if __name__ == '__main__':
    raise SystemExit(main())
