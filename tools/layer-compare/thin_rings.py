"""Measure ring edges without replacing invalid reference solids or reader geometry."""
import argparse
import json
from pathlib import Path
import sys


def package_edges(manifest):
    """Keep every annotated circular edge, including holes and stacked sheets."""
    result = []
    for overlay in manifest.get('overlays', []):
        if overlay['kind'] != 'copper' or 'finish' in overlay:
            continue
        for index, area in enumerate(overlay['areas']):
            annotations = [('outer', area.get('outer_arcs', []))]
            annotations += [(f'hole-{i}', arcs)
                            for i, arcs in enumerate(area.get('holes_arcs', []))]
            for role, arcs in annotations:
                for arc in arcs:
                    result.append(dict(side=overlay['side'], z=overlay['z'],
                                       area=index, role=role, center=arc['center'],
                                       radius_mm=arc['radius']))
    return result


def measure(folder):
    # Our own export inspector reads the exact STEP supporting circles. It does
    # not fit a circle to a tessellated boundary or repair an invalid face.
    sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'fixtures/kicad'))
    from copper_rule_edges import measure as reference_wires
    stem = folder.name
    wires = reference_wires(folder / 'reference.step', {'rings': []})
    copper = [w for w in wires if w['component'] in (stem + '_pad', stem + '_copper')]
    if not copper:
        raise ValueError(f'no reference copper wires for {stem}')
    manifest = json.loads((folder / 'package/manifest.json').read_text())
    return dict(reference_wires=copper, package_circles=package_edges(manifest))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path, help='selected kicad_layers.py output folder')
    args = parser.parse_args()
    report = json.loads((args.output / 'results.json').read_text())
    measured = {}
    for result in report['results']:
        stem = result['board']
        measured[stem] = ({'error': result['error']} if result.get('error')
                          else measure(args.output / stem))
    (args.output / 'radii.json').write_text(json.dumps(measured, indent=2) + '\n')
    raise SystemExit(2 if any('error' in r for r in measured.values()) else 0)
