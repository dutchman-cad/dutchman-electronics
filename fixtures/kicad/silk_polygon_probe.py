# Own diagnostic driver: KiCad is used solely as a geometry tool.
import sys
import pcbnew
b=pcbnew.LoadBoard(sys.argv[1])
for s in b.GetDrawings():
 if s.GetClass()!='PCB_SHAPE' or s.GetLayer()!=pcbnew.F_SilkS:continue
 for err in [.005,.0005]:
  p=pcbnew.SHAPE_POLY_SET();s.TransformShapeToPolygon(p,pcbnew.F_SilkS,0,pcbnew.FromMM(err),pcbnew.ERROR_INSIDE)
  o=p.COutline(0);print('W',pcbnew.ToMM(s.GetWidth()),'err',err,'pts',[(pcbnew.ToMM(o.CPoint(i).x)-110,pcbnew.ToMM(o.CPoint(i).y)+0) for i in range(o.PointCount())])
