"""Original CC0 test probes; KiCad is used only as a program."""
import pcbnew as p
import json, sys
from pathlib import Path
out = Path(sys.argv[1])
out.mkdir(exist_ok=True)
cases = [dict(name='base'), dict(name='text1', text='CC1'), dict(name='text2', text='hello'), dict(name='long', text='Original CC0 QR mask probe 0123456789'), dict(name='small', size=4), dict(name='large', size=16), dict(name='rot90', angle=90), dict(name='rot37', angle=37), dict(name='knockout', knockout=True), dict(name='copper', neighbor='F.Cu'), dict(name='silk', neighbor='F.SilkS'), dict(name='repeat')]
b = p.CreateEmptyBoard()
s = p.PCB_SHAPE(b)
s.SetShape(p.SHAPE_T_RECT)
s.SetStart(p.VECTOR2I(0, 0))
s.SetEnd(p.VECTOR2I(p.FromMM(100), p.FromMM(360)))
s.SetLayer(p.Edge_Cuts)
s.SetWidth(p.FromMM(0.05))
b.Add(s)
layers = [p.F_Cu, p.F_Mask, p.B_Mask]
for i, c in enumerate(cases):
    c.update(y=15 + 28 * i, size=c.get('size', 8), text=c.get('text', 'CC0'), angle=c.get('angle', 0))
    for j, layer in enumerate(layers):
        q = p.PCB_BARCODE(b)
        q.SetLayer(layer)
        q.SetKind(p.BARCODE_T_QR_CODE)
        q.SetText(c['text'])
        q.SetPosition(p.VECTOR2I(p.FromMM(15 + 30 * j), p.FromMM(c['y'])))
        q.SetWidth(p.FromMM(c['size']))
        q.SetHeight(p.FromMM(c['size']))
        q.SetShowText(False)
        q.SetOrientation(c['angle'])
        q.SetIsKnockout(c.get('knockout', False))
        b.Add(q)
        if j == 1 and 'neighbor' in c:
            n = q.Duplicate()
            n.SetLayer(p.F_Cu if c['neighbor'] == 'F.Cu' else p.F_SilkS)
            n.SetText('CC1')
            b.Add(n)
b.Save(str(out / 'probes.kicad_pcb'))
(out / 'cases.json').write_text(json.dumps(cases))
