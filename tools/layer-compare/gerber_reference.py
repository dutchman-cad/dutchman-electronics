#!/usr/bin/env python3
"""We add a planar Gerber reference without changing the STEP verdict."""
import argparse
import json
import os
from pathlib import Path
import subprocess

import kicad_fixtures
import layers

CANDIDATES = (
    'copper-rule-custom-offset-drill',
    'copper-rule-ring-w0.3-d0', 'copper-rule-ring-w0.3-d0.3',
    'copper-rule-ring-w0.4-d0', 'copper-rule-ring-w0.4-d0.3',
    'pad-arcs', 'ring-fit-30', 'k10-dims-tables',
    'k10-qr-mask-probes', 'k10-qr-small',
)
CONTROLS = ('bezier-step', 'k10-holes-overlap', 'zone-thermal')
GERBER_LAYERS = 'F.Cu,B.Cu,F.Mask,B.Mask,F.SilkS,B.SilkS,Edge.Cuts'


def export_command(cli, board, output):
    # X2 is the default; keep attributes and use the board's absolute origin.
    return [cli, 'pcb', 'export', 'gerbers', '--layers', GERBER_LAYERS,
            '-o', str(output.resolve()) + os.sep, str(board.resolve())]


def prepare_export(cli, board, work):
    """We copy the board without dimensions and return its export command and folder.

    A fresh folder prevents stale layers from entering the Gerber set.
    """
    fab = work / 'gerbers'
    fab.mkdir(exist_ok=False)
    plot_board = work / board.name
    plot_board.write_text(without_dimensions(board.read_text()))
    return export_command(cli, plot_board, fab), fab


def selected_rows(result, control=False):
    return [row for row in result['rows'] if control or
            row.get('ref_invalid_solids') or row.get('ref_invalid_faces', 0)]


def planar_check(reference, module, domain, measure):
    """We remove board openings from both sides, including plated drill rims."""
    from shapely.geometry import GeometryCollection
    a = (reference if reference is not None else GeometryCollection()).intersection(domain)
    b = (module if module is not None else GeometryCollection()).intersection(domain)
    distance, _ = measure(a, b)
    area = abs(a.area - b.area) / a.area * 100 if a.area else (0. if b.is_empty else None)
    passed = ((a.is_empty and b.is_empty) or
              (not a.is_empty and not b.is_empty and distance is not None and
               distance <= 0.01 and area is not None and area <= 0.5))
    result = dict(result='PASS' if passed else 'FAIL', area_diff_pct=area,
                  hausdorff_mm=distance, ref_area=a.area, mod_area=b.area)
    if a.is_empty != b.is_empty:
        result['cause'] = 'empty reference' if a.is_empty else 'empty package layer'
    return result


def without_dimensions(text):
    """We exclude source objects with the `dimension` type before plotting.

    X2 NonConductor also labels retained text/table graphics; mask dimensions
    have no distinguishing X2 attribute. Filtering that attribute is unsafe.
    """
    import re
    tokens = list(re.finditer(r'"(?:\\.|[^"\\])*"|[()]|[^\s()]+', text))
    stack, removals = [], []
    for index, token in enumerate(tokens):
        if token.group() == '(':
            stack.append((token.start(), index + 1 < len(tokens) and
                          tokens[index + 1].group() == 'dimension'))
        elif token.group() == ')':
            if not stack:
                raise ValueError('unbalanced board')
            start, dimension = stack.pop()
            if dimension:
                removals.append((start, token.end()))
    if stack:
        raise ValueError('unbalanced board')
    for start, end in reversed(removals):
        text = text[:start] + text[end:]
    return text


def add_reference(result, package, gerber_folder, control=False):
    import geometry as g
    import gerber_planar
    from shapely.geometry import GeometryCollection
    manifest, bodies = g.package_bodies(package)
    boards = [body for body in bodies if body['name'] == 'Board']
    if len(boards) != 1:
        raise ValueError('expected one package Board for drill and outline clipping')
    bottom, top = g.board_caps(boards[0])
    refs = gerber_planar.reference_layers(gerber_folder, dict(top=top, bottom=bottom))
    mods = g.mod_layers(manifest)
    differences = package.parent / 'gerber-differences'
    differences.mkdir(exist_ok=True)
    for row in selected_rows(result, control):
        kind, side = row['layer'].split()[:2]
        if side not in ('top', 'bottom'):
            row['gerber_reference'] = dict(
                result='ERROR', error=f'unsupported Gerber comparison layer: {row["layer"]}')
            continue
        key = (kind, side, 0)
        domain = top if side == 'top' else bottom
        a = refs.get(key, GeometryCollection())
        b = mods.get(key, {}).get('geom')
        b = (b if b is not None else GeometryCollection()).intersection(domain)
        row['gerber_reference'] = planar_check(a, b, domain, g.edge_distances)
        write_difference(differences / f'{kind}-{side}.geojson', a, b,
                         g.edge_distances, result['board'], row['layer'])
    result['gerber_notes'] = ['Source dimension objects excluded before plotting; '
                              'ink clipped to the remaining mask coat; direct polygon reference.']


def write_difference(path, reference, module, measure, board, layer):
    """We retain signed polygons and the certified worst-point pair together."""
    from difference_polygons import differences
    diagnostic = differences(reference, module, measure)
    diagnostic.update(board=board, layer=layer)
    path.write_text(json.dumps(diagnostic, allow_nan=False) + '\n')


def record_command(command, path, env):
    reply = subprocess.run(command, capture_output=True, text=True, timeout=1800, env=env)
    path.write_text(json.dumps(dict(command=command, exit=reply.returncode,
                                   stdout=reply.stdout, stderr=reply.stderr), indent=2) + '\n')
    reply.check_returncode()


def run(module, output, cli='kicad-cli'):
    import geometry as g
    boards, _ = kicad_fixtures.discover()
    wanted = set(CANDIDATES + CONTROLS)
    boards = [b for b in boards if b.stem in wanted]
    if {b.stem for b in boards} != wanted:
        raise ValueError('missing Gerber comparison fixtures')
    output.mkdir(parents=True, exist_ok=True)
    version = subprocess.run([cli, '--version'], capture_output=True, text=True,
                             check=True, timeout=120).stdout.strip()
    if version != '10.0.8':
        raise ValueError(f'expected KiCad 10.0.8, got {version!r}')
    env = dict(os.environ, DUTCHMAN_ELECTRONICS_SYSTEM_FONTS='none',
               DUTCHMAN_ELECTRONICS_KICAD='none', DUTCHMAN_NO_DOWNLOADS='1')
    results = []
    for board in boards:
        work = output / board.stem
        work.mkdir(parents=True, exist_ok=True)
        package, reference = work / 'package', work / 'reference.step'
        result = dict(board=board.stem, rows=[])
        try:
            gerber_command, fab = prepare_export(cli, board, work)
            commands = [
                [str(module.resolve()), 'read', str(board), '--out', str(package),
                 '--json', '--copper', 'all', '--accept-overlay', 'laminate'],
                kicad_fixtures.export_command(cli, board, reference),
                gerber_command,
            ]
            for index, command in enumerate(commands):
                record_command(command, work / f'command-{index}.json', env)
            result = g.compare_layers(str(board), str(package), str(reference), 'kicad')
            add_reference(result, package, fab, board.stem in CONTROLS)
        except Exception as error:
            result['error'] = str(error)
            for row in selected_rows(result, board.stem in CONTROLS):
                row.setdefault('gerber_reference', dict(result='ERROR', error=str(error)))
        results.append(result)
        print(f'{board.stem}: {result.get("error", "measured")}', flush=True)
        (output / 'results.json').write_text(json.dumps(dict(
            kicad_version=version, results=results), indent=2, allow_nan=False) + '\n')
        (output / 'results.md').write_text(layers.table(results))
    invalid_rows = [row for result in results if result['board'] in CANDIDATES
                    for row in selected_rows(result)]
    control_rows = [row for result in results if result['board'] in CONTROLS
                    for row in result['rows']]
    coverage_errors = []
    if len(invalid_rows) != 17:
        coverage_errors.append(f'expected 17 invalid STEP rows, measured {len(invalid_rows)}')
    if not control_rows or any(row['result'] != 'PASS' for row in control_rows):
        coverage_errors.append('control STEP layers must all be valid and PASS')
    report = dict(kicad_version=version, results=results, coverage_errors=coverage_errors,
                  invalid_step_rows=len(invalid_rows), control_rows=len(control_rows))
    (output / 'results.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
    summary = (f"Invalid STEP rows: {len(invalid_rows)} (expected 17); "
               f"control rows: {len(control_rows)}.\n\n")
    if coverage_errors:
        summary += 'Coverage errors: ' + '; '.join(coverage_errors) + '\n\n'
    (output / 'results.md').write_text(summary + layers.table(results))
    return 2 if coverage_errors or any(r.get('error') or r.get('notes') for r in results) else int(any(
        row.get('gerber_reference', {}).get('result', 'PASS') != 'PASS'
        for result in results for row in result['rows']))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('module', type=Path)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--kicad-cli', default='kicad-cli')
    args = parser.parse_args()
    return run(args.module, args.output.resolve(), args.kicad_cli)


if __name__ == '__main__':
    raise SystemExit(main())
