"""Original tool-only experiment on our CC0 boards; never inspect KiCad code.

Run inside KiCad's Python environment, passing one generated board path.
Coordinates printed in millimeters, in KiCad's page frame (Y down).
"""
import sys
import pcbnew

board = pcbnew.LoadBoard(sys.argv[1])
for shape in board.GetDrawings():
    if shape.GetClass() != 'PCB_SHAPE' or shape.GetLayer() != pcbnew.F_SilkS:
        continue
    for cleanup in (0, 1000, 2000, 3000, 4000, 5000):
        poly = pcbnew.SHAPE_POLY_SET()
        shape.TransformShapeToPolygon(poly, pcbnew.F_SilkS, 0, 5000, pcbnew.ERROR_INSIDE)
        if cleanup:
            poly.SimplifyOutlines(cleanup)
        for index in range(poly.OutlineCount()):
            outline = poly.COutline(index)
            print('cleanup_mm', cleanup / 1e6, 'outline', index, 'points', [
                (pcbnew.ToMM(outline.CPoint(i).x), pcbnew.ToMM(outline.CPoint(i).y))
                for i in range(outline.PointCount())
            ])
