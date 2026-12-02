"""Original CC0 text box probes. Run with KiCad 10.0.8 Python; no KiCad source used."""
import os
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
for i in range(8):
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
    t.SetStart(p(x, y))
    t.SetEnd(p(x + 16, y + 18))
    t.SetText('HH HH HH HH HH HH' if i >= 4 else 'H')
    t.SetLayer(k.F_SilkS)
    t.SetTextSize(p(2, 2))
    t.SetTextThickness(k.FromMM(.2))
    for setter in (t.SetMarginLeft, t.SetMarginRight, t.SetMarginTop, t.SetMarginBottom):
        setter(k.FromMM(1))
    t.SetBorderEnabled(i != 1)
    t.SetBorderWidth(k.FromMM(.3))
    if i == 2:
        # KiCad does not serialize a PCB_TEXTBOX fill. A separate filled rectangle
        # gives this probe a filled background that survives saving and loading.
        fill = k.PCB_SHAPE(b)
        fill.SetShape(k.SHAPE_T_RECT)
        fill.SetLayer(k.F_SilkS)
        fill.SetStart(p(x, y))
        fill.SetEnd(p(x + 16, y + 18))
        fill.SetWidth(0)
        fill.SetFilled(True)
        b.Add(fill)
    t.SetHorizJustify((k.GR_TEXT_H_ALIGN_LEFT, k.GR_TEXT_H_ALIGN_CENTER, k.GR_TEXT_H_ALIGN_RIGHT)[i % 3])
    if i == 3:
        t.Move(p(0, 10))
        t.Rotate(t.GetStart(), k.EDA_ANGLE(30, k.DEGREES_T))
    if i == 6:
        t.SetLineSpacing(1.5)
    print(i, repr(t.GetShownText(False)), tuple(t.GetTextPos()), t.GetTextAngleDegrees())
b.Save(os.path.join(out, 'k10-text-box.kicad_pcb'))
