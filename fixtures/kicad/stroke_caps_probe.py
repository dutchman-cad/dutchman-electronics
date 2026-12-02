# Original diagnostic: installed KiCad is used only as a geometry tool.
import json, sys, pcbnew
assert pcbnew.Version() == '10.0.8', pcbnew.Version()
b = pcbnew.LoadBoard(sys.argv[1])
pads = []
for fp in b.GetFootprints():
    for pad in fp.Pads():
        poly = pcbnew.SHAPE_POLY_SET()
        pad.TransformShapeToPolygon(poly, pcbnew.F_Cu, 0, 5000, pcbnew.ERROR_INSIDE)
        pads.append(dict(number=pad.GetNumber(), outlines=[[[poly.COutline(j).CPoint(i).x, poly.COutline(j).CPoint(i).y] for i in range(poly.COutline(j).PointCount())] for j in range(poly.OutlineCount())]))
    ref = fp.Reference()
    shape = ref.GetEffectiveTextShape()
    segments = [[[s.GetStart().x, s.GetStart().y], [s.GetEnd().x, s.GetEnd().y]] for s in shape.GetSubshapes()]
caps = []
for a, z in segments:
    stroke = pcbnew.PCB_SHAPE()
    stroke.SetShape(pcbnew.SHAPE_T_SEGMENT)
    stroke.SetStart(pcbnew.VECTOR2I(*a))
    stroke.SetEnd(pcbnew.VECTOR2I(*z))
    stroke.SetWidth(ref.GetTextThickness())
    stroke.SetLayer(pcbnew.F_SilkS)
    poly = pcbnew.SHAPE_POLY_SET()
    stroke.TransformShapeToPolygon(poly, pcbnew.F_SilkS, 0, 5000, pcbnew.ERROR_INSIDE)
    ring = poly.COutline(0)
    caps.append(dict(a=a, b=z, w=ref.GetTextThickness(), points=[[ring.CPoint(i).x, ring.CPoint(i).y] for i in range(ring.PointCount())]))
print(json.dumps(dict(version=pcbnew.Version(), pads=pads, text=ref.GetText(), width=ref.GetTextThickness(), segments=segments, caps=caps)))
