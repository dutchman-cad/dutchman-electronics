"""Run inside KiCad 10.0.8 Python, using only our CC0 copper-rule boards.

Write filled copies, raw united polygons, and STEP exports into a separate folder.
No installed KiCad files are read by this script.
"""
import hashlib
import json
from pathlib import Path
import subprocess
import sys

import pcbnew

if pcbnew.Version() != '10.0.8':
    raise SystemExit('We require KiCad 10.0.8')
source, out = map(Path, sys.argv[1:])
if source.resolve() == out.resolve():
    raise SystemExit('Output must be separate from the source board folder')
paths = sorted(source.glob('copper-rule-*.kicad_pcb'))
if not paths:
    raise SystemExit('No controlled copper boards found')
out.mkdir(parents=True, exist_ok=True)
for path in paths:
    if not path.with_suffix('.README.txt').read_text().startswith(
        'Original test board made for Dutchman Electronics. Released under CC0 1.0'
    ):
        raise SystemExit(f'Missing CC0 declaration: {path.name}')
    board = pcbnew.LoadBoard(str(path))
    if board.GetAreaCount():
        pcbnew.ZONE_FILLER(board).Fill(board.Zones())
    filled = out / path.name
    pcbnew.SaveBoard(str(filled), board)
    polygons = pcbnew.SHAPE_POLY_SET()
    board.ConvertBrdLayerToPolygonalContours(pcbnew.F_Cu, polygons)
    polygons.Simplify()
    rings = []
    for i in range(polygons.OutlineCount()):
        for h in range(-1, polygons.HoleCount(i)):
            ring = polygons.COutline(i) if h < 0 else polygons.CHole(i, h)
            rings.append(dict(outline=i, hole=h, points=[
                [pcbnew.ToMM(ring.CPoint(j).x), -pcbnew.ToMM(ring.CPoint(j).y)]
                for j in range(ring.PointCount())]))
    data = dict(version=pcbnew.Version(), source_sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                filled_sha256=hashlib.sha256(filled.read_bytes()).hexdigest(), rings=rings)
    (out / (path.stem + '.raw.json')).write_text(json.dumps(data, indent=2) + '\n')
    subprocess.run(['kicad-cli', 'pcb', 'export', 'step', '--force', '--include-pads',
                    '--include-tracks', '--include-zones', '-o',
                    str(out / (path.stem + '.step')), str(filled)], check=True)
