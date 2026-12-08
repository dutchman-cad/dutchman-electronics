#!/usr/bin/env python3
"""We measure Eagle and Gerber packages without realigning or changing either reader."""
import argparse
import json
from pathlib import Path



def write_edge_job(root, output, inventory=None):
    """Stage hash-verified pinned CAM bytes and our explicit role metadata.

    The job is our comparison input, not independently published reference data.
    No roles are inferred from arbitrary file names.
    """
    import csv
    import hashlib
    if inventory is None:
        inventory = Path(__file__).resolve().parents[2] / 'fixtures/eagle/gerbers.tsv'
    roles = {
        'GTL': 'Copper,L1,Top', 'GL2': 'Copper,L2,Inr',
        'GL3': 'Copper,L3,Inr', 'GBL': 'Copper,L4,Bot',
        'GTS': 'Soldermask,Top', 'GBS': 'Soldermask,Bot',
        'GTO': 'Legend,Top', 'GBO': 'Legend,Bot',
        'GTP': 'Paste,Top', 'GBP': 'Paste,Bot', 'GKO': 'Profile,NP',
        'TXT.0102': 'Plated,1,2,PTH', 'TXT.0115': 'Plated,1,3,PTH',
        'TXT.0116': 'Plated,1,4,PTH',
    }
    verified = []
    with Path(inventory).open() as source:
        for row in csv.reader(source, delimiter='\t'):
            if row[0] != 'Edge':
                continue
            relative = Path(row[3])
            if relative.is_absolute() or '..' in relative.parts:
                raise ValueError('unsafe reference path')
            name = relative.name
            suffix = name.split('-Panel.', 1)[-1]
            if suffix not in roles:
                raise ValueError(f'no explicit Edge role: {name}')
            data = (Path(root) / 'Edge' / relative).read_bytes()
            if hashlib.sha256(data).hexdigest() != row[4]:
                raise ValueError(f'reference hash mismatch: {name}')
            entry = dict(Path=name, FileFunction=roles[suffix])
            if suffix in ('GTS', 'GBS'):
                entry['FilePolarity'] = 'Negative'
            verified.append((entry, data))
    if len(verified) != len(roles):
        raise ValueError('incomplete Edge reference inventory')
    output = Path(output)
    output.mkdir(parents=True, exist_ok=True)
    for entry, data in verified:
        (output / entry['Path']).write_bytes(data)
    job = output / 'edge-roles.gbrjob'
    job.write_text(json.dumps(dict(Header={}, GeneralSpecs=dict(LayerNumber=4),
                                  FilesAttributes=[e for e, _ in verified]), indent=2) + '\n')
    return job

def match_features(eagle, reference, distance, tolerance=0.01):
    """Match unique center candidates only; ambiguous neighborhoods remain unmatched.

    Each feature has x, y and geom. Geometry comes from the caller, never from
    guessing whether a copper island is a pad or via.
    """
    from math import hypot
    candidates = [(i, j) for i, a in enumerate(eagle)
                  for j, b in enumerate(reference)
                  if hypot(a['x'] - b['x'], a['y'] - b['y']) <= tolerance]
    pairs = [(i, j) for i, j in candidates
             if sum(k == i for k, _ in candidates) == 1
             and sum(k == j for _, k in candidates) == 1]
    different = 0
    for i, j in pairs:
        bound, _ = distance(eagle[i]['geom'], reference[j]['geom'])
        different += bound is None or bound > tolerance
    return dict(matched=len(pairs), unmatched_eagle=len(eagle) - len(pairs),
                unmatched_reference=len(reference) - len(pairs),
                different_size_or_shape=different)


def farthest(outside, reference):
    """The largest distance from a vertex of `outside` to `reference` (0 when empty)."""
    from shapely import get_coordinates, points
    if outside.is_empty or reference.is_empty:
        return 0.0
    return float(max(reference.distance(points(get_coordinates(outside))), default=0.0))


def compare(eagle, reference, distance):
    """Compare raw overlay unions, including missing and empty layers."""
    from shapely.geometry import GeometryCollection
    rows = []
    for key in sorted(set(eagle) | set(reference), key=str):
        if key[0] not in ('copper', 'mask', 'holes'):
            continue
        a = eagle.get(key, {}).get('geom')
        b = reference.get(key, {}).get('geom')
        a = GeometryCollection() if a is None else a
        b = GeometryCollection() if b is None else b
        bound, _ = distance(a, b)
        # One-sided: what the Eagle reader draws that the reference lacks. Pours are
        # absent from a .brd (only their outlines are saved), so the reverse is large.
        outside = a.difference(b)
        rows.append(dict(layer=' '.join(map(str, key)),
                         eagle_area_mm2=a.area,
                         reference_area_mm2=b.area,
                         eagle_outside_reference_mm2=outside.area,
                         eagle_outside_reference_farthest_mm=farthest(outside, b),
                         reference_outside_eagle_mm2=b.difference(a).area,
                         symmetric_difference_mm2=a.symmetric_difference(b).area,
                         largest_boundary_distance_mm=bound,
                         missing_eagle=key not in eagle,
                         missing_reference=key not in reference))
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--stage-edge', type=Path, help='stage pinned Edge CAM from this reference root')
    parser.add_argument('--eagle-package', type=Path)
    parser.add_argument('--gerber-package', type=Path)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    if args.stage_edge:
        write_edge_job(args.stage_edge, args.output)
        return 0
    if not args.eagle_package or not args.gerber_package:
        parser.error('comparison requires both packages')
    import geometry as g
    manifests = [json.loads((p / 'manifest.json').read_text())
                 for p in (args.eagle_package, args.gerber_package)]
    import eagle_geometry as raw
    outcomes = [json.loads((p / 'read-geometry.json').read_text())
                for p in (args.eagle_package, args.gerber_package)]
    domain = raw.area(outcomes[0]['board']['outline']['outer'],
                      outcomes[0]['board']['outline']['cutouts'])
    # The CAM job that wrote the published Gerbers placed the panel at an offset from the
    # .brd frame. Fit that one translation from the whole-panel top mask openings (present
    # for every pad in both), report it, and move the reference by it; nothing else is fitted.
    from shapely import affinity
    from shapely.geometry import box
    everywhere = box(-1e4, -1e4, 1e4, 1e4)
    whole = [raw.layers(o, everywhere) for o in outcomes]
    key = ('mask', 'top', 0)
    ea, ra = whole[0][0][key]['geom'], whole[1][0][key]['geom']
    shift = (ea.bounds[0] - ra.bounds[0], ea.bounds[1] - ra.bounds[1])
    corner_check = (ea.bounds[2] - ra.bounds[2] - shift[0], ea.bounds[3] - ra.bounds[3] - shift[1])
    for k, v in whole[1][0].items():
        v['geom'] = affinity.translate(v['geom'], *shift)
    measured = [({k: dict(geom=v['geom'].intersection(domain)) for k, v in w[0].items()}, w[1])
                for w in whole]
    result = dict(rows=compare(*(m[0] for m in measured), g.edge_distances),
                  notes=dict(eagle=manifests[0].get('notes', []) + outcomes[0]['notes'],
                             gerber=manifests[1].get('notes', []) + outcomes[1]['notes']),
                  excluded=dict(eagle=measured[0][1], gerber=measured[1][1]),
                  registration=dict(reference_shift_mm=shift, upper_corner_residual_mm=corner_check,
                                    fitted_from='whole-panel top mask opening bounds'),
                  feature_counts=None,
                  limitations=['Only geometry retained by both readers is measured; all notes are reported.',
                               'Text is excluded with counts.',
                               'Feature attribution, hole counts and pad subclasses remain unavailable.',
                               'Mask rows measure openings, clipped to the Eagle panel outline.',
                               'The reference is moved by one fitted translation (registration); nothing else is fitted.',
                               'Curves sampled at 1024 segments per full circle.'])
    args.output.write_text(json.dumps(result, indent=2, allow_nan=False) + '\n')
    print('| Layer | Eagle (mm²) | Reference (mm²) | Eagle outside reference (mm²) | Farthest (mm) | Reference outside Eagle (mm²) |')
    print('|---|---:|---:|---:|---:|---:|')
    for row in result['rows']:
        print(f"| {row['layer']} | {row['eagle_area_mm2']:.3f} | {row['reference_area_mm2']:.3f} | "
              f"{row['eagle_outside_reference_mm2']:.3f} | {row['eagle_outside_reference_farthest_mm']:.4f} | "
              f"{row['reference_outside_eagle_mm2']:.3f} |")
    print(json.dumps({k: v for k, v in result.items() if k != 'rows'}, indent=2))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
