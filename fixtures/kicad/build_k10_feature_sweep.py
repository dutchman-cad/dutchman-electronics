"""Our CC0 feature probe. Run with KiCad 10 Python; coordinates are page mm.

Only creates our board and asks KiCad to fill it; never reads KiCad implementation.
"""
import os
import sys
import pcbnew as k


def v(x, y):
    return k.VECTOR2I(k.FromMM(x), k.FromMM(y))


b = k.CreateEmptyBoard()
b.SetCopperLayerCount(2)
b.GetDesignSettings().SetBoardThickness(k.FromMM(1.6))


def shape(parent, kind, layer, start, end, width=0.2):
    s = k.PCB_SHAPE(parent)
    s.SetShape(kind)
    s.SetLayer(layer)
    s.SetStart(v(*start))
    s.SetEnd(v(*end))
    s.SetWidth(k.FromMM(width))
    parent.Add(s)
    return s


shape(b, k.SHAPE_T_RECT, k.Edge_Cuts, (100, 100), (160, 140), 0.1)
# Rounded board graphics, one stroked and one filled on each visible layer.
for layer, y in [(k.F_SilkS, 104), (k.F_Cu, 113)]:
    s = shape(b, k.SHAPE_T_RECT, layer, (104, y), (112, y + 5))
    s.SetCornerRadius(k.FromMM(1))
    s.SetLocked(True)
    s = shape(b, k.SHAPE_T_RECT, layer, (116, y), (124, y + 5), 0)
    s.SetCornerRadius(k.FromMM(1))
    s.SetFilled(True)
    s = shape(b, k.SHAPE_T_BEZIER, layer, (128, y + 4), (140, y + 4))
    s.SetBezierC1(v(132, y - 2))
    s.SetBezierC2(v(136, y + 10))

fp = k.FOOTPRINT(b)
fp.SetFPID(k.LIB_ID('test', 'Sweep'))
fp.SetReference('U1')
fp.Reference().SetVisible(False)
fp.Value().SetVisible(False)
b.Add(fp)
fp.SetPosition(v(100, 100))
fp.AddNetTiePadGroup('1,2')
# Paste-only pad and an NPTH with a 3 mm copper annulus, plus two net-tie pads.
for num, x, attr, size, drill, layers in [
    ('P', 7, k.PAD_ATTRIB_SMD, 3, 0, [k.F_Paste]),
    ('', 17, k.PAD_ATTRIB_NPTH, 3, 1, [k.F_Cu, k.B_Cu, k.F_Mask, k.B_Mask]),
    ('1', 27, k.PAD_ATTRIB_SMD, 2, 0, [k.F_Cu, k.F_Mask]),
    ('2', 29, k.PAD_ATTRIB_SMD, 2, 0, [k.F_Cu, k.F_Mask]),
]:
    d = k.PAD(fp)
    d.SetNumber(num)
    d.SetAttribute(attr)
    d.SetShape(k.PAD_SHAPE_CIRCLE)
    d.SetPosition(v(100 + x, 124))
    d.SetSize(v(size, size))
    if drill:
        d.SetDrillSize(v(drill, drill))
    ls = k.LSET()
    for layer in layers:
        ls.AddLayer(layer)
    d.SetLayerSet(ls)
    fp.Add(d)
# Footprint graphics on the documentation layers have no STEP material.
for layer, x in [(k.F_Fab, 3), (k.B_Fab, 9), (k.F_CrtYd, 15), (k.B_CrtYd, 21)]:
    shape(fp, k.SHAPE_T_RECT, layer, (100 + x, 130), (104 + x, 134), 0.1)
# Hatched filled zone; a board rule area excludes a rectangle within it.
z = k.ZONE(b)
z.SetLayer(k.B_Cu)
z.SetFillMode(1)
z.SetHatchThickness(k.FromMM(0.5))
z.SetHatchGap(k.FromMM(1))
z.SetHatchOrientation(k.EDA_ANGLE(45, k.DEGREES_T))
z.SetMinThickness(k.FromMM(0.25))
z.SetLocalClearance(k.FromMM(0.5))
z.SetThermalReliefGap(k.FromMM(0.4))
z.SetThermalReliefSpokeWidth(k.FromMM(0.3))
o = z.Outline()
o.NewOutline()
for x, y in [(137, 123), (157, 123), (157, 137), (137, 137)]:
    o.Append(k.FromMM(x), k.FromMM(y))
b.Add(z)
r = k.ZONE(b)
r.SetLayer(k.B_Cu)
r.SetIsRuleArea(True)
r.SetDoNotAllowZoneFills(True)
r.SetDoNotAllowTracks(True)
r.SetDoNotAllowVias(True)
o = r.Outline()
o.NewOutline()
for x, y in [(144, 127), (150, 127), (150, 133), (144, 133)]:
    o.Append(k.FromMM(x), k.FromMM(y))
b.Add(r)
# Multi-line bold italic stroke text, mirror and lock; hidden text stays invisible.
for hidden, x in [(False, 109), (True, 125)]:
    t = k.PCB_TEXT(b)
    t.SetText('AB\n12' if not hidden else 'HIDDEN')
    t.SetPosition(v(x, 137))
    t.SetLayer(k.B_SilkS)
    t.SetTextSize(v(1, 1))
    t.SetTextThickness(k.FromMM(0.15))
    t.SetBold(True)
    t.SetItalic(True)
    t.SetMirrored(True)
    t.SetLocked(True)
    t.SetVisible(not hidden)
    b.Add(t)

k.ZONE_FILLER(b).Fill(b.Zones())
out = sys.argv[1]
os.makedirs(out, exist_ok=True)
b.Save(os.path.join(out, 'k10-feature-sweep.kicad_pcb'))
print(k.Version())
print('zone area mm2', z.GetFilledArea() / 1e12)
