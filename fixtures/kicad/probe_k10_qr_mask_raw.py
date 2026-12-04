"""Original CC0 probes of KiCad program output, without reading its source."""
import pcbnew as p, json, math, sys
from pathlib import Path
root = Path(sys.argv[1])
b = p.LoadBoard(str(root / 'probes.kicad_pcb'))
for q in b.GetDrawings():
    if not isinstance(q, p.PCB_BARCODE):
        continue
    poly = p.SHAPE_POLY_SET()
    q.TransformShapeToPolygon(poly, q.GetLayer(), 0, p.FromMM(0.001))
    n = 29 if len(q.GetText()) > 10 else 21
    size = p.ToMM(q.GetWidth())
    at = q.GetPosition()
    angle = math.radians(q.GetOrientation())
    mirror = q.GetLayer() == p.B_Mask
    rows = []
    for r in range(n):
        row = []
        for c in range(n):
            dx = (c + 0.5) * size / n - size / 2
            dy = size / 2 - (r + 0.5) * size / n
            if mirror:
                dx = -dx
            point = p.VECTOR2I(at.x + p.FromMM(dx * math.cos(angle) - dy * math.sin(angle)), at.y - p.FromMM(dx * math.sin(angle) + dy * math.cos(angle)))
            row.append(int(poly.Contains(point)))
        rows.append(row)
    print(json.dumps(dict(x=p.ToMM(at.x), y=p.ToMM(at.y), layer=q.GetLayerName(), count=sum(map(sum, rows)), rows=rows)))
b.GetDesignSettings().m_SolderMaskExpansion = p.FromMM(0.2)
b.Save(str(root / 'margin.kicad_pcb'))
b.GetDesignSettings().m_SolderMaskExpansion = 0
b.GetDesignSettings().m_SolderMaskMinWidth = p.FromMM(0.3)
b.Save(str(root / 'minwidth.kicad_pcb'))
