"""We inspect only our CC0 fixtures through the installed KiCad program."""
import json
import subprocess
from pathlib import Path
import pcbnew as p

assert p.Version() == '10.0.8', p.Version()
names = ['copper-rule-circle-offset-drill', 'silk-clip-drill', 'k10-holes-edge-touch',
         'copper-rule-custom-offset-drill', 'silk-clip-plain', 'k10-holes-overlap']
root = Path('crates/kicad-pcb/tests/boards')
out = Path('.lane/probes')
out.mkdir(parents=True, exist_ok=True)

def rings(poly):
    return [[[[p.ToMM(r.CPoint(j).x), -p.ToMM(r.CPoint(j).y)]
              for j in range(r.PointCount())]
             for r in [poly.COutline(i)] + [poly.CHole(i, h) for h in range(poly.HoleCount(i))]]
            for i in range(poly.OutlineCount())]

for name in names:
    path = root / (name + '.kicad_pcb')
    assert path.with_suffix('.README.txt').read_text().startswith(
        'Original test board made for Dutchman Electronics. Released under CC0 1.0')
    board = p.LoadBoard(str(path))
    data = dict(version=p.Version(), coordinates='mm, Y up', items=[], layers={})
    for footprint in board.GetFootprints():
        for pad in footprint.Pads():
            pos, offset, size = pad.GetPosition(), pad.GetOffset(), pad.GetDrillSize()
            item = dict(reference=footprint.GetReference(), pad=pad.GetNumber(),
                        at=[p.ToMM(pos.x), -p.ToMM(pos.y)],
                        drill_mm=[p.ToMM(size.x), p.ToMM(size.y)],
                        offset_mm=[p.ToMM(offset.x), -p.ToMM(offset.y)], polygons={}, errors=[])
            for label, layer in [('copper', p.F_Cu), ('mask-top', p.F_Mask), ('mask-bottom', p.B_Mask)]:
                poly = p.SHAPE_POLY_SET()
                try:
                    pad.TransformShapeToPolygon(poly, layer, 0, 5000, p.ERROR_INSIDE)
                    item['polygons'][label] = rings(poly)
                except Exception as error:
                    item['errors'].append(f'{label}: {error}')
            # Binding signatures are recorded on failure; we never inspect implementation files.
            poly = p.SHAPE_POLY_SET()
            try:
                pad.TransformHoleToPolygon(poly, 0, 5000, p.ERROR_INSIDE)
                item['polygons']['drill'] = rings(poly)
            except Exception as error:
                item['errors'].append(f'drill: {error}; signature: {pad.TransformHoleToPolygon.__doc__}')
            try:
                value = pad.GetSolderMaskExpansion(p.F_Mask)
                item['effective_mask_expansion'] = str(value)
            except Exception as error:
                item['errors'].append(f'effective mask expansion: {error}; signature: {pad.GetSolderMaskExpansion.__doc__}')
            data['items'].append(item)
    for label, layer in [('mask-top', p.F_Mask), ('mask-bottom', p.B_Mask), ('silkscreen-top', p.F_SilkS)]:
        poly = p.SHAPE_POLY_SET()
        board.ConvertBrdLayerToPolygonalContours(layer, poly)
        data['layers'][label] = rings(poly)
    for fp in board.GetFootprints():
        text = fp.Reference()
        data['items'].append(dict(reference=fp.GetReference(), text=text.GetShownText(False),
                                  at=[p.ToMM(text.GetPosition().x), -p.ToMM(text.GetPosition().y)]))
    subprocess.run(['kicad-cli', 'pcb', 'export', 'step', '--force', '--include-pads', '--include-tracks', '--include-zones', '--include-silkscreen', '--include-soldermask', '-o', str(out / (name + '.step')), str(path)], check=True)
    (out / (name + '.json')).write_text(json.dumps(data, indent=2) + '\n')
