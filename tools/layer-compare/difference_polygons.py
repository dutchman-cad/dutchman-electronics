#!/usr/bin/env python3
"""We export signed layer differences without changing comparison tolerances."""
import argparse
import json
from pathlib import Path


def differences(reference, module, measure):
    """We retain holes and distinguish missing material from extra material.

    ``measure`` uses the comparison harness's certified boundary refinement.
    Empty layers have no finite Hausdorff witness.
    """
    from shapely.geometry import GeometryCollection, mapping
    reference = reference if reference is not None else GeometryCollection()
    module = module if module is not None else GeometryCollection()
    features = []

    def polygons(shape):
        if shape.geom_type == 'Polygon':
            if not shape.is_empty:
                yield shape
        else:
            for part in getattr(shape, 'geoms', ()):
                yield from polygons(part)

    for label, shape in [('missing', reference.difference(module)),
                         ('extra', module.difference(reference))]:
        for part in polygons(shape):
            features.append(dict(type='Feature', geometry=mapping(part), properties=dict(
                direction=label, area_mm2=part.area, bounds_mm=list(part.bounds))))
    features.sort(key=lambda f: (-f['properties']['area_mm2'],
                                 f['properties']['direction'], f['properties']['bounds_mm']))
    distance, p99 = measure(reference, module)
    witness = (getattr(measure, 'worst', None)
               if not reference.is_empty and not module.is_empty else None)
    return dict(type='FeatureCollection', features=features,
                coordinates='millimeters, Y up, shared export origin',
                hausdorff_mm=distance, edge_p99_mm=p99, worst=witness)


def export(package, reference, board, output, selected):
    import geometry as g
    manifest = json.loads((package / 'manifest.json').read_text())
    refs, _ = g.ref_layers(str(reference), board)
    mods = g.mod_layers(manifest, physical_copper_rims=True)
    output.mkdir(parents=True, exist_ok=True)
    summaries = []
    for layer in selected:
        kind, side = layer.split()
        key = (kind, side, 0)
        ref, mod = refs.get(key, {}), mods.get(key, {})
        if not ref and not mod:
            raise ValueError(f'{layer}: absent from both exports')
        a, b = ref.get('geom'), mod.get('geom')
        if kind == 'copper':
            domain = refs.get(g.OUTLINE_KEY, {}).get('geom')
            if domain is not None:
                a = a.intersection(domain) if a is not None else None
                b = b.intersection(domain) if b is not None else None
        result = differences(a, b, g.edge_distances)
        result.update(layer=layer, board=board,
                      ref_invalid_faces=ref.get('invalid_faces', 0))
        name = layer.replace(' ', '-') + '.geojson'
        (output / name).write_text(json.dumps(result, indent=2, allow_nan=False) + '\n')
        summaries.append(dict(layer=layer, hausdorff_mm=result['hausdorff_mm'],
                              worst=result['worst'], largest=[f['properties'] for f in result['features'][:10]]))
    (output / 'summary.json').write_text(json.dumps(summaries, indent=2, allow_nan=False) + '\n')
    return summaries


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('package', type=Path)
    parser.add_argument('reference', type=Path)
    parser.add_argument('--stem', required=True, help='original fixture stem used by STEP labels')
    parser.add_argument('--layer', action='append', required=True,
                        help='comparison layer label, for example "mask top"')
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    export(args.package, args.reference, args.stem, args.output, args.layer)


if __name__ == '__main__':
    main()
