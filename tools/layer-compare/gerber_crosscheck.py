#!/usr/bin/env python3
"""We compare Gerber packages with independent KiCad STEP exports and KiCad packages."""
import argparse
import collections
import hashlib
import json
import os
import re
import shutil
from pathlib import Path
import subprocess

import kicad_fixtures
import layers

DEFAULT_BOARDS = (
    'k10-empty-outline', 'k10-one-track-arc-via', 'k10-one-zone',
    'k10-zone-cutout', 'k10-zone-thermal', 'k10-pad-shapes',
    'k10-pad-shapes-turned', 'k10-oval-drills', 'k10-castellated',
    'k10-silkscreen', 'k10-silk-filled', 'k10-text-box', 'k10-text-vars',
    'k10-four-layer', 'k10-four-layer-stackup', 'k10-mask-shapes',
    'k10-copper-shapes', 'k10-outline-shapes', 'k10-all-features', 'bezier-step',
)


def gerber_layers(board):
    """We name each inner copper layer the board declares; KiCad takes no wildcard."""
    text = Path(board).read_text(encoding='utf-8')
    inner = sorted(set(re.findall(r'\(\d+\s+"(In\d+\.Cu)"', text)),
                   key=lambda name: int(name[2:-3]))
    return ','.join(['F.Cu', *inner, 'B.Cu', 'F.Mask', 'B.Mask',
                     'F.Silkscreen', 'B.Silkscreen', 'Edge.Cuts'])


def export_commands(cli, board, work):
    # X2 is KiCad's default Gerber dialect. We retain the board's absolute
    # origin for both exports and both readers.
    return [
        [cli, 'pcb', 'export', 'gerbers', '--layers', gerber_layers(board),
         '-o', str(work / 'gerbers') + os.sep, str(board)],
        [cli, 'pcb', 'export', 'drill', '--format', 'excellon',
         '-o', str(work / 'gerbers') + os.sep, str(board)],
        kicad_fixtures.export_command(cli, board, work / 'reference.step'),
    ]


def execute(command, work, label, env):
    reply = subprocess.run(command, capture_output=True, text=True, env=env, timeout=1800)
    (work / f'{label}.json').write_text(json.dumps(dict(
        command=command, exit=reply.returncode, stdout=reply.stdout,
        stderr=reply.stderr), indent=2) + '\n')
    reply.check_returncode()
    return reply


def body_layers(package, reference):
    """We measure only substrate caps; Gerber carries no component bodies."""
    import geometry as g
    _, items = g.package_bodies(str(package))
    board = next(item for item in items if item['name'] == 'Board')
    ref, _ = g.select_board(g.reference_bodies(str(reference), solids_only=True), board)
    rows = []
    for side, a, b in zip(('bottom', 'top'), g.board_caps(ref), g.board_caps(board)):
        haus, _ = g.edge_distances(a, b)
        pct = 100 * abs(a.area - b.area) / a.area if a.area else (0 if not b.area else None)
        rows.append(dict(layer=f'board {side}', ref_area=a.area, mod_area=b.area,
                         hausdorff_mm=haus, area_diff_pct=pct,
                         result='PASS' if haus is not None and haus <= .01 and
                         pct is not None and pct <= .5 else 'FAIL',
                         cause='' if haus is not None and haus <= .01 and
                         pct is not None and pct <= .5 else 'substrate cap boundary or net area differs'))
    return rows, g.board_rows(ref, board)


def export_statistics(folder):
    """We count explicit exporter commands, separately from tessellated package points."""
    result = {}
    for path in sorted(folder.iterdir()):
        if path.suffix.lower() in ('.gbrjob', '.drl') or not path.is_file():
            continue
        data = path.read_text(encoding='utf-8', errors='replace')
        result[path.name] = {name: len(re.findall(pattern, data)) for name, pattern in (
            ('draw_commands', r'D01\*'), ('move_commands', r'D02\*'),
            ('flash_commands', r'D03\*'), ('region_starts', r'G36\*'))}
    return result


def measure(board, work):
    import geometry as g
    result = {}
    for key in ('step', 'package'):
        try:
            if key == 'step':
                measured = g.compare_layers(str(board), str(work / 'gerber-package'),
                                            str(work / 'reference.step'), 'kicad')
                try:
                    caps, checks = body_layers(work / 'gerber-package', work / 'reference.step')
                    measured['rows'] += caps
                    measured['body_rows'] = checks
                except Exception as error:
                    measured.setdefault('notes', []).append(f'substrate comparison: {error}')
            else:
                measured = g.compare_packages(str(board), str(work / 'gerber-package'),
                                               str(work / 'kicad-package'))
            result[key] = measured
        except Exception as error:
            result[key] = dict(board=board.stem, rows=[], error=str(error))
    result['exports'] = export_statistics(work / 'gerbers')
    try:
        gm = json.loads((work / 'gerber-package/manifest.json').read_text())
        km = json.loads((work / 'kicad-package/manifest.json').read_text())
        gl, kl = g.mod_layers(gm), g.mod_layers(km)
        from shapely.ops import unary_union
        result['silk_diagnostics'] = []
        for side in ('top', 'bottom'):
            def combined(groups, kind):
                return unary_union([v['geom'] for key, v in groups.items()
                                    if key[0] == kind and key[1] == side])
            ref = combined(kl, 'silkscreen')
            mod = combined(gl, 'silkscreen')
            missing = ref.difference(mod)
            mask = combined(gl, 'mask')
            result['silk_diagnostics'].append(dict(side=side,
                reference_mm2=ref.area, gerber_mm2=mod.area,
                missing_mm2=missing.area,
                missing_outside_mask_mm2=missing.difference(mask).area))
        result['package_points'] = {kind: sum(len(a['outer']) + sum(map(len, a.get('holes', [])))
            for o in gm.get('overlays', []) if o['kind'] == kind for a in o.get('areas', []))
            for kind in ('copper', 'silkscreen')}
    except Exception as error:
        result['diagnostic_error'] = str(error)
    result['reader_notes'] = {}
    for name in ('gerber', 'kicad'):
        manifest = json.loads((work / f'{name}-package/manifest.json').read_text())
        result['reader_notes'][name] = manifest.get('notes', [])
    # We retain signed differences and witnesses for failed outer layers.
    failed = [r['layer'] for r in result['step'].get('rows', [])
              if r['result'] == 'FAIL' and r['layer'].split()[-1] in ('top', 'bottom')
              and not r['layer'].startswith('board ')]
    if failed:
        import difference_polygons
        try:
            result['differences'] = difference_polygons.export(
                work / 'gerber-package', work / 'reference.step', board.stem,
                work / 'differences', failed)
        except Exception as error:
            result['difference_error'] = str(error)
    return result


def write_report(output, report):
    (output / 'results.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
    text = '# Gerber crosscheck\n\nWe use KiCad 10.0.8 as an executable only. '
    text += 'PASS requires net area difference ≤ 0.5% and boundary Hausdorff ≤ 0.01 mm. '
    text += 'Coordinates remain in the shared export frame. Blank measurements are unavailable, not zero.\n'
    for key, title in [('step', 'Gerber against KiCad STEP'),
                       ('package', 'Gerber against our KiCad package')]:
        results = [r[key] for r in report['results']]
        counts = collections.Counter(row['result'] for r in results for row in r.get('rows', []))
        text += f'\n## {title}\n\nLayer verdicts: {dict(counts)}.\n\n' + layers.table(results)
        import bodies
        text += '\n' + bodies.table(results)
    text += '\n## Silkscreen clipping diagnostics\n\n'
    text += '| board | side | reference mm² | Gerber package mm² | missing mm² | missing outside mask coating mm² |\n'
    text += '|---|---|---:|---:|---:|---:|\n'
    for result in report['results']:
        for row in result.get('silk_diagnostics', []):
            text += ('| ' + result['step']['board'] + ' | ' + row['side'] + ' | '
                     + ' | '.join(f'{row[key]:.6f}' for key in ('reference_mm2', 'gerber_mm2',
                         'missing_mm2', 'missing_outside_mask_mm2')) + ' |\n')
    text += '\n## Reader notes\n\n'
    for result in report['results']:
        for reader, notes in result.get('reader_notes', {}).items():
            for note in notes:
                message = note.get('message', str(note)) if isinstance(note, dict) else str(note)
                text += f"- {result['step']['board']} ({reader}): {message}\n"
    (output / 'results.md').write_text(text)


def run(module, output, cli='kicad-cli', selected=None, reuse_exports=None):
    boards, excluded = kicad_fixtures.discover()
    selected = DEFAULT_BOARDS if selected is None else selected
    unknown = set(selected) - {p.stem for p in boards}
    if unknown:
        raise ValueError(f'unknown or excluded fixtures: {sorted(unknown)}')
    boards = [p for p in boards if p.stem in selected]
    output.mkdir(parents=True, exist_ok=True)
    version = (json.loads((reuse_exports / 'results.json').read_text())['kicad_version']
               if reuse_exports else subprocess.run([cli, '--version'], capture_output=True, text=True,
                             check=True, timeout=60).stdout.strip())
    if version != '10.0.8':
        raise ValueError(f'expected KiCad 10.0.8, got {version!r}')
    report = dict(kicad_version=version, module_sha256=hashlib.sha256(module.read_bytes()).hexdigest(),
                  excluded=excluded, results=[])
    env = dict(os.environ, DUTCHMAN_ELECTRONICS_SYSTEM_FONTS='none',
               DUTCHMAN_ELECTRONICS_KICAD='none', DUTCHMAN_NO_DOWNLOADS='1')
    for board in boards:
        work = output / board.stem
        work.mkdir(parents=True, exist_ok=True)
        try:
            if (work / 'gerbers').exists():
                raise ValueError('Gerber output already exists; choose a fresh output directory')
            if reuse_exports:
                saved = reuse_exports / board.stem
                for i in range(3):
                    log = saved / f'export-{i}.json'
                    if json.loads(log.read_text())['exit'] != 0:
                        raise ValueError(f'saved export failed: {log}')
                    shutil.copy2(log, work / log.name)
                shutil.copytree(saved / 'gerbers', work / 'gerbers')
                shutil.copy2(saved / 'reference.step', work / 'reference.step')
            else:
                for i, command in enumerate(export_commands(cli, board, work)):
                    execute(command, work, f'export-{i}', env)
            jobs = sorted((work / 'gerbers').glob('*.gbrjob'))
            if len(jobs) != 1:
                raise ValueError(f'expected one Gerber job file, found {len(jobs)}')
            for label, source in [('gerber', jobs[0]), ('kicad', board)]:
                execute([str(module.resolve()), 'read', str(source), '--out',
                         str(work / f'{label}-package'), '--json', '--copper', 'all',
                         '--accept-overlay', 'laminate'], work, f'read-{label}', env)
            result = measure(board, work)
        except Exception as error:
            result = {key: dict(board=board.stem, rows=[], error=str(error))
                      for key in ('step', 'package')}
        report['results'].append(result)
        write_report(output, report)
        print(f"{board.stem}: {result['step'].get('error', 'measured')}", flush=True)
    return 2 if any(r[k].get('error') or r[k].get('notes')
                    for r in report['results'] for k in ('step', 'package')) else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('module', type=Path)
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--kicad-cli', default='kicad-cli')
    parser.add_argument('--board', action='append', dest='selected')
    parser.add_argument('--reuse-exports', type=Path, help='reuse a recorded successful export run; rebuild both packages')
    args = parser.parse_args()
    return run(args.module.resolve(), args.output.resolve(), args.kicad_cli, args.selected, args.reuse_exports)


if __name__ == '__main__':
    raise SystemExit(main())
