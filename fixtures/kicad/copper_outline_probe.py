"""Measure our CC0 copper outlines with KiCad 10.0.8 used only as a tool.

Run inside KiCad's Python environment with CC0 board paths as arguments.
Output rings in millimeters, Y up, before the STEP writer's chord/circle passes.
"""
import json
import sys
from pathlib import Path

import pcbnew

if pcbnew.Version() != "10.0.8":
    raise SystemExit("This measurement requires KiCad 10.0.8")
result = {}
for path in sys.argv[1:]:
    board = pcbnew.LoadBoard(path)
    polygons = pcbnew.SHAPE_POLY_SET()
    board.ConvertBrdLayerToPolygonalContours(pcbnew.F_Cu, polygons)
    polygons.Simplify()
    shapes = []
    for i in range(polygons.OutlineCount()):
        rings = [polygons.COutline(i)] + [
            polygons.CHole(i, h) for h in range(polygons.HoleCount(i))
        ]
        shapes.append([
            [[pcbnew.ToMM(r.CPoint(j).x), -pcbnew.ToMM(r.CPoint(j).y)]
             for j in range(r.PointCount())]
            for r in rings
        ])
    result[Path(path).stem] = shapes
json.dump(result, sys.stdout, indent=2)
print()
