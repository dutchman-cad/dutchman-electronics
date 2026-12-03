#!/usr/bin/env python3
"""Audit our CC0 ring controls against fresh KiCad 10.0.8 exports.

Keep the ordinary boundary verdicts, and independently report invalid copper
solids. A repaired planar polygon is a measurement, not a valid reference solid.
"""
import argparse
import json
from pathlib import Path

import kicad_layers

BOARDS = [f'copper-rule-ring-w{width}-d{drill}'
          for width in ('0.2', '0.3', '0.4') for drill in ('0', '0.3')]
BOARDS += ['copper-rule-custom-offset-drill', 'ring-fit-20']


def copper_validity(reference, stem):
    import geometry as g
    from OCP.BRepCheck import BRepCheck_Analyzer
    step = g.c.Step(str(reference))
    counts = {'solids': 0, 'invalid_solids': 0}
    for root in step.free():
        for label in step.children(root):
            name = g.c.label_name(label)
            if not name or name.startswith('=>'):
                name = g.c.label_name(step.referred(label))
            if name not in (stem + '_pad', stem + '_copper'):
                continue
            for solid in g.c.solids(step.shape(label)):
                bounds = g.bbox(solid)
                if bounds[5] - bounds[2] > 0.2:
                    continue  # Barrels are outside the layer comparison.
                counts['solids'] += 1
                counts['invalid_solids'] += not BRepCheck_Analyzer(solid).IsValid()
    if not counts['solids']:
        raise ValueError(f'no copper sheet solids in {reference}')
    return counts


def run(module, output, cli):
    status = kicad_layers.run(module, output, cli, selected=BOARDS)
    report = json.loads((output / 'results.json').read_text())
    for result in report['results']:
        if result.get('error'):
            continue
        stem = result['board']
        result['copper_validity'] = copper_validity(output / stem / 'reference.step', stem)
    (output / 'audit.json').write_text(json.dumps(report, indent=2, allow_nan=False) + '\n')
    return status


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('module', type=Path)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--kicad-cli', default='kicad-cli')
    args = parser.parse_args()
    raise SystemExit(run(args.module, args.output.resolve(), args.kicad_cli))
