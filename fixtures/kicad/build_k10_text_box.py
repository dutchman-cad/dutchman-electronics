"""Original CC0 text box probes. Run with KiCad 10.0.8 Python; no KiCad source used."""
import os
import re
import sys
import pcbnew as k

out = sys.argv[1]
b = k.CreateEmptyBoard()
b.GetDesignSettings().SetBoardThickness(k.FromMM(1.6))
def p(x, y):
    return k.VECTOR2I(k.FromMM(x), k.FromMM(y))
e = k.PCB_SHAPE(b)
e.SetShape(k.SHAPE_T_RECT)
e.SetLayer(k.Edge_Cuts)
e.SetStart(p(100, 100))
e.SetEnd(p(190, 160))
e.SetWidth(k.FromMM(.1))
b.Add(e)
for i in range(9):
    parent = b
    if i == 7:
        parent = k.FOOTPRINT(b)
        parent.SetReference('TB1')
        parent.Reference().SetVisible(False)
        parent.Value().SetVisible(False)
        b.Add(parent)
        parent.SetPosition(p(140, 140))
    t = k.PCB_TEXTBOX(parent)
    parent.Add(t)
    x, y = 104 + (i % 4) * 19, 104 + (i // 4) * 25
    if i == 8:
        x, y = 104, 150
    t.SetStart(p(x, y))
    t.SetEnd(p(x + 16, y + (8 if i == 8 else 18)))
    t.SetText('HH HH HH HH HH HH' if 4 <= i <= 7 else 'H')
    t.SetLayer(k.F_Cu if i == 8 else k.F_SilkS)
    t.SetTextSize(p(2, 2))
    t.SetTextThickness(k.FromMM(.2))
    for setter in (t.SetMarginLeft, t.SetMarginRight, t.SetMarginTop, t.SetMarginBottom):
        setter(k.FromMM(1))
    t.SetBorderEnabled(i != 1)
    t.SetBorderWidth(k.FromMM(.3))
    t.SetHorizJustify((k.GR_TEXT_H_ALIGN_LEFT, k.GR_TEXT_H_ALIGN_CENTER, k.GR_TEXT_H_ALIGN_RIGHT)[i % 3])
    if i == 3:
        t.Move(p(0, 10))
        t.Rotate(t.GetStart(), k.EDA_ANGLE(30, k.DEGREES_T))
    if i == 6:
        t.SetLineSpacing(1.5)
    print(i, repr(t.GetShownText(False)), tuple(t.GetTextPos()), t.GetTextAngleDegrees())
b.Save(os.path.join(out, 'k10-text-box.kicad_pcb'))

# Write the native background explicitly, then verify persistence with kicad-cli
# pcb upgrade --force and export step. Knockout fills the frame and cuts out ink.
path = os.path.join(out, 'k10-text-box.kicad_pcb')
with open(path) as source:
    saved = source.read()
for start in ('142 104', '104 150'):
    pattern = r'(\(gr_text_box "H"\s+\(start ' + start + r'\).*?\(knockout )no(\))'
    saved, count = re.subn(pattern, r'\g<1>yes\2', saved, flags=re.S)
    assert count == 1, (start, count)
with open(path, 'w') as target:
    target.write(saved)
