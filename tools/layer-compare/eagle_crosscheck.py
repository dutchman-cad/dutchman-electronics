#!/usr/bin/env python3
"""We measure Eagle and Gerber packages without realigning or changing either reader."""
import argparse
import json
from pathlib import Path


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


def compare(eagle, reference, distance):
    """Compare raw overlay unions, including missing and empty layers."""
    from shapely.geometry import GeometryCollection
    rows = []
    for key in sorted(set(eagle) | set(reference), key=str):
        if key[0] not in ('copper', 'mask'):
            continue
        a = eagle.get(key, {}).get('geom')
        b = reference.get(key, {}).get('geom')
        a = GeometryCollection() if a is None else a
        b = GeometryCollection() if b is None else b
        bound, _ = distance(a, b)
        rows.append(dict(layer=' '.join(map(str, key)),
                         symmetric_difference_mm2=a.symmetric_difference(b).area,
                         largest_boundary_distance_mm=bound,
                         missing_eagle=key not in eagle,
                         missing_reference=key not in reference))
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--eagle-package', required=True, type=Path)
    parser.add_argument('--gerber-package', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    import geometry as g
    manifests = [json.loads((p / 'manifest.json').read_text())
                 for p in (args.eagle_package, args.gerber_package)]
    # Never interpret omitted commands as measured agreement.
    for manifest in manifests:
        for note in manifest.get('notes', []):
            message = str(note.get('message', note) if isinstance(note, dict) else note).lower()
            if 'unknown' in message or 'unsupported' in message:
                raise ValueError(f'reference eligibility requires review: {note}')
    result = dict(rows=compare(*(g.mod_layers(m) for m in manifests), g.edge_distances),
                  feature_counts=None,
                  limitations=['Pads, vias, rounded and octagonal pads, approximated diameters, '
                               'individual mask openings and holes require source feature attribution; '
                               'merged package overlays do not preserve these identities.',
                               'Mask rows measure coating, not individual openings.',
                               'Outline and drill measurements are not implemented.'])
    args.output.write_text(json.dumps(result, indent=2, allow_nan=False) + '\n')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
