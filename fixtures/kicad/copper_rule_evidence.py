"""Reduce our KiCad 10.0.8 measurements; never read KiCad program files.

Usage: python3 fixtures/kicad/copper_rule_evidence.py edges.json evidence.json
We retain one upper horizontal face per pad/copper sheet, excluding PCB faces.
Pad sheets end at Z=1.55 mm; graphic/zone sheets end at Z=1.545 mm.
"""
import json
from pathlib import Path
import sys


def retained(name):
    return name.startswith(('chord-', 'ring-', 'zone-')) or name.endswith('offset-drill')


def reduce_measurements(data):
    probes = {}
    for full_name, value in sorted(data.items()):
        name = full_name.removeprefix('copper-rule-')
        raw = value['raw']
        wires = []
        for wire in value['wires']:
            component = wire['component'].removeprefix(full_name + '_')
            top = {'pad': 1.55, 'copper': 1.545}.get(component)
            if top is None or any(abs(e['start'][2] - top) > 1e-6 for e in wire['edges']):
                continue
            edges = []
            for edge in wire['edges']:
                e = dict(kind=edge['kind'].split('_')[-1],
                         start=edge['start'][:2], end=edge['end'][:2])
                if 'radius_mm' in edge:
                    e.update(center=edge['center'][:2], radius_mm=edge['radius_mm'],
                             sweep_rad=edge['sweep_rad'])
                edges.append(e)
            wires.append(dict(component=component, face=wire['face'], wire=wire['wire'], edges=edges))
        record = dict(version=raw['version'], source_sha256=raw['source_sha256'],
                      filled_sha256=raw['filled_sha256'],
                      raw_counts=[[r['outline'], r['hole'], len(r['points'])] for r in raw['rings']],
                      top_wires=wires)
        if retained(name):
            record['rings'] = raw['rings']
        else:
            # Size/shape sweeps need only segment kinds and fitted radii here.
            record['top_wires'] = [dict(component=w['component'], edges=[
                {k: v for k, v in e.items() if k in ('kind', 'radius_mm', 'sweep_rad')}
                for e in w['edges']]) for w in wires]
        probes[name] = record
    return dict(schema=1, units='mm, degrees not used; XY Y up',
                source='KiCad 10.0.8 exports of our original CC0 copper-rule probes',
                selection='One upper face per pad/copper sheet; PCB faces excluded. Wires may overlap.',
                probes=probes)


if __name__ == '__main__':
    result = reduce_measurements(json.loads(Path(sys.argv[1]).read_text()))
    # One probe per line keeps the measured data compact and reviewable.
    header = {k: v for k, v in result.items() if k != 'probes'}
    prefix = json.dumps(header)[:-1] + ', "probes": {\n'
    rows = [json.dumps(k) + ': ' + json.dumps(v, separators=(',', ':'))
            for k, v in result['probes'].items()]
    Path(sys.argv[2]).write_text(prefix + ',\n'.join(rows) + '\n}}\n')
