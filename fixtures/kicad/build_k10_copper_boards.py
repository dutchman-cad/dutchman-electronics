"""Builds the KiCad 10 copper-shape test boards, in the style of build_boards.py (one feature per
board).

Run it with KiCad 10's own Python (for example `"C:\\Program Files\\KiCad\\10.0\\bin\\python.exe"
fixtures/kicad/build_k10_copper_boards.py crates/kicad-pcb/tests/boards`, or inside
docker.io/kicad/kicad:10.0), then fill the zones with fill_zones.py as run.sh does. The script
only places objects at the numbers written below and saves the boards; the reader learns only
from the saved files and the numbers in each board's README.txt. KiCad's Y axis points down; the
numbers below are the coordinates as KiCad shows them (millimeters, relative to the board's corner
at page position X0, Y0).
"""
import os
import sys

import pcbnew
from pcbnew import FromMM, VECTOR2I

OUT = sys.argv[1] if len(sys.argv) > 1 else "."
X0, Y0 = 100.0, 100.0  # where the board's top-left corner sits on the page


def p(x, y):
    return VECTOR2I(FromMM(X0 + x), FromMM(Y0 + y))


def mm(x, y):
    return VECTOR2I(FromMM(x), FromMM(y))


def new_board():
    b = pcbnew.CreateEmptyBoard()
    b.SetCopperLayerCount(2)
    b.GetDesignSettings().SetBoardThickness(FromMM(1.6))
    return b


def shape(parent, kind, layer, width, filled=False):
    s = pcbnew.PCB_SHAPE(parent)
    s.SetShape(kind)
    s.SetLayer(layer)
    s.SetWidth(FromMM(width))
    s.SetFilled(filled)
    parent.Add(s)
    return s


def outline(b):
    s = shape(b, pcbnew.SHAPE_T_RECT, pcbnew.Edge_Cuts, 0.1)
    s.SetStart(p(0, 0))
    s.SetEnd(p(50, 30))


def footprint(b, ref, at, rot, flip, make):
    fp = pcbnew.FOOTPRINT(b)
    fp.SetReference(ref)
    fp.SetFPID(pcbnew.LIB_ID("test", "Shapes"))
    make(fp)
    b.Add(fp)
    fp.SetPosition(p(*at))
    if rot:
        fp.SetOrientationDegrees(rot)
    if flip:
        fp.Flip(fp.GetPosition(), False)
    return fp


def save(b, name):
    b.Save(os.path.join(OUT, name + ".kicad_pcb"))


# k10-copper-shapes: shapes drawn on copper, on the 50 x 30 mm rectangle (two layers, 1.6 mm).
# Filled on the board: an L polygon on F.Cu (5,5) (15,5) (15,8) (8,8) (8,12) (5,12), no stroke; a
# rectangle on F.Cu (20,5) to (28,12) with a 0.2 stroke; a circle on F.Cu about (36,8.5), radius 3,
# no stroke; a triangle on B.Cu (42,4) (47,4) (44.5,10) with a 0.3 stroke. Not filled: a rectangle
# on F.Cu (5,16) to (12,22) with a 0.25 stroke. In footprints: U1 on the top at (20,22), not
# turned, with a filled circle of radius 1.5 about its origin and a filled rectangle (2,-1.5) to
# (5,1.5), both on F.Cu, no stroke; U2 flipped to the bottom at (38,22), turned 30, with a filled
# triangle (0,-2) (3,1) (-3,1) on its copper (B.Cu once flipped), no stroke.
def shapes_board(name, F, B):
    """The shapes of k10-copper-shapes on the layers F (top) and B (bottom)."""
    b = new_board()
    outline(b)
    s = shape(b, pcbnew.SHAPE_T_POLY, F, 0, True)
    s.SetPolyPoints([p(5, 5), p(15, 5), p(15, 8), p(8, 8), p(8, 12), p(5, 12)])
    s = shape(b, pcbnew.SHAPE_T_RECT, F, 0.2, True)
    s.SetStart(p(20, 5))
    s.SetEnd(p(28, 12))
    s = shape(b, pcbnew.SHAPE_T_CIRCLE, F, 0, True)
    s.SetCenter(p(36, 8.5))
    s.SetEnd(p(39, 8.5))
    s = shape(b, pcbnew.SHAPE_T_POLY, B, 0.3, True)
    s.SetPolyPoints([p(42, 4), p(47, 4), p(44.5, 10)])
    s = shape(b, pcbnew.SHAPE_T_RECT, F, 0.25, False)
    s.SetStart(p(5, 16))
    s.SetEnd(p(12, 22))

    def u1(fp):
        c = shape(fp, pcbnew.SHAPE_T_CIRCLE, F, 0, True)
        c.SetCenter(mm(0, 0))
        c.SetEnd(mm(1.5, 0))
        r = shape(fp, pcbnew.SHAPE_T_RECT, F, 0, True)
        r.SetStart(mm(2, -1.5))
        r.SetEnd(mm(5, 1.5))

    def u2(fp):
        t = shape(fp, pcbnew.SHAPE_T_POLY, F, 0, True)
        t.SetPolyPoints([mm(0, -2), mm(3, 1), mm(-3, 1)])

    footprint(b, "U1", (20, 22), 0.0, False, u1)
    footprint(b, "U2", (38, 22), 30.0, True, u2)
    save(b, name)


shapes_board("k10-copper-shapes", pcbnew.F_Cu, pcbnew.B_Cu)

# k10-silk-filled: the same shapes as k10-copper-shapes, at the same numbers, on F.SilkS and
# B.SilkS instead of F.Cu and B.Cu (U2's triangle is on its F.SilkS, so B.SilkS once flipped).
shapes_board("k10-silk-filled", pcbnew.F_SilkS, pcbnew.B_SilkS)

# k10-mask-shapes: shapes drawn on the solder mask layers, which open the mask, on the 50 x 30 mm
# rectangle (two layers, 1.6 mm). Filled: an L polygon on F.Mask (5,5) (15,5) (15,8) (8,8) (8,12)
# (5,12), no stroke; a rectangle on F.Mask (20,5) to (28,12) with a 0.2 stroke; a circle on
# F.Mask about (36,8.5), radius 3, with a 0.2 stroke; a triangle on B.Mask (42,4) (47,4)
# (44.5,10), no stroke. Strokes only: a line on F.Mask (5,16) to (15,16), width 0.5; an arc on
# F.Mask from (20,20) through (22,18) to (24,20) (radius 2 about (22,20)), width 0.4; a circle
# on F.Mask about (30,20), radius 2, not filled, width 0.3. In a footprint: U1 flipped to the
# bottom at (40,22), turned 30, with a filled rectangle (-2,-1.5) to (2,1.5) on its F.Mask
# (B.Mask once flipped), no stroke.
b = new_board()
outline(b)
FM, BM = pcbnew.F_Mask, pcbnew.B_Mask
s = shape(b, pcbnew.SHAPE_T_POLY, FM, 0, True)
s.SetPolyPoints([p(5, 5), p(15, 5), p(15, 8), p(8, 8), p(8, 12), p(5, 12)])
s = shape(b, pcbnew.SHAPE_T_RECT, FM, 0.2, True)
s.SetStart(p(20, 5))
s.SetEnd(p(28, 12))
s = shape(b, pcbnew.SHAPE_T_CIRCLE, FM, 0.2, True)
s.SetCenter(p(36, 8.5))
s.SetEnd(p(39, 8.5))
s = shape(b, pcbnew.SHAPE_T_POLY, BM, 0, True)
s.SetPolyPoints([p(42, 4), p(47, 4), p(44.5, 10)])
s = shape(b, pcbnew.SHAPE_T_SEGMENT, FM, 0.5)
s.SetStart(p(5, 16))
s.SetEnd(p(15, 16))
s = shape(b, pcbnew.SHAPE_T_ARC, FM, 0.4)
s.SetArcGeometry(p(20, 20), p(22, 18), p(24, 20))
s = shape(b, pcbnew.SHAPE_T_CIRCLE, FM, 0.3, False)
s.SetCenter(p(30, 20))
s.SetEnd(p(32, 20))


def mask_part(fp):
    r = shape(fp, pcbnew.SHAPE_T_RECT, FM, 0, True)
    r.SetStart(mm(-2, -1.5))
    r.SetEnd(mm(2, 1.5))


footprint(b, "U1", (40, 22), 30.0, True, mask_part)
save(b, "k10-mask-shapes")


def stack_pad(fp, number, x, front, back, inner=None, rot=0.0):
    """A plated pad (drill 0.8) whose pad stack (front/inner/back) gives each part its own shape:
    `front`, `back` and `inner` are (shape, (w, h), extra) with extra a dict of `ratio`
    (rounded-rectangle radius ratio) or `delta` (trapezoid delta); `inner` None keeps the front."""
    d = pcbnew.PAD(fp)
    d.SetNumber(number)
    d.SetAttribute(pcbnew.PAD_ATTRIB_PTH)
    d.SetLayerSet(d.PTHMask())
    d.SetDrillSize(mm(0.8, 0.8))
    d.SetPosition(mm(x, 0))
    if rot:
        d.SetOrientationDegrees(rot)
    ps = d.Padstack()
    ps.SetMode(pcbnew.PADSTACK.MODE_FRONT_INNER_BACK)
    parts = [(pcbnew.F_Cu, front), (pcbnew.PADSTACK.INNER_LAYERS, inner or front), (pcbnew.B_Cu, back)]
    for layer, (kind, size, extra) in parts:
        ps.SetShape(kind, layer)
        ps.SetSize(mm(*size), layer)
        if "ratio" in extra:
            ps.SetRoundRectRadiusRatio(extra["ratio"], layer)
        if "delta" in extra:
            ps.TrapezoidDeltaSize(layer).x = FromMM(extra["delta"][0])
            ps.TrapezoidDeltaSize(layer).y = FromMM(extra["delta"][1])
    fp.Add(d)
    return d


# k10-padstack: plated pads whose KiCad 10 pad stack (mode front/inner/back) gives the back
# copper, and the inner layers, shapes of their own. Four copper layers, 1.6 mm, on the 50 x 30 mm
# rectangle. U1 on the top at (25,12), not turned, four pads on a row at y = 0, drill 0.8:
#   1 at (-15,0): front circle 2.0, inner circle 1.2, back rectangle 3 x 1.5;
#   2 at (-5,0): front rectangle 2 x 2, inner the same, back oval 3 x 1.6;
#   3 at (5,0): front circle 1.8, inner the same, back rounded rectangle 2.4 x 1.6, ratio 0.25;
#   4 at (15,0), turned 30: front rounded rectangle 2 x 1.6, ratio 0.25, inner the same, back
#     trapezoid 2 x 1.6 with delta (0.4, 0).
# U2 flipped to the bottom at (25,22), not turned, one pad like U1's 1 at (0,0) of the
# footprint (front circle 2.0 and back rectangle 3 x 1.5, before the flip).
b = new_board()
b.SetCopperLayerCount(4)
outline(b)
C, R, O, RR, T = (
    pcbnew.PAD_SHAPE_CIRCLE,
    pcbnew.PAD_SHAPE_RECT,
    pcbnew.PAD_SHAPE_OVAL,
    pcbnew.PAD_SHAPE_ROUNDRECT,
    pcbnew.PAD_SHAPE_TRAPEZOID,
)


def stack_u1(fp):
    stack_pad(fp, "1", -15, (C, (2.0, 2.0), {}), (R, (3.0, 1.5), {}), (C, (1.2, 1.2), {}))
    stack_pad(fp, "2", -5, (R, (2.0, 2.0), {}), (O, (3.0, 1.6), {}))
    stack_pad(fp, "3", 5, (C, (1.8, 1.8), {}), (RR, (2.4, 1.6), {"ratio": 0.25}))
    stack_pad(
        fp, "4", 15, (RR, (2.0, 1.6), {"ratio": 0.25}), (T, (2.0, 1.6), {"delta": (0.4, 0)}), rot=30.0
    )


def stack_u2(fp):
    stack_pad(fp, "1", 0, (C, (2.0, 2.0), {}), (R, (3.0, 1.5), {}))


footprint(b, "U1", (25, 12), 0.0, False, stack_u1)
footprint(b, "U2", (25, 22), 0.0, True, stack_u2)
save(b, "k10-padstack")


def fp_zone(fp, corners, layer=pcbnew.F_Cu, rule_area=False):
    z = pcbnew.ZONE(fp)
    z.SetLayer(layer)
    if rule_area:
        z.SetIsRuleArea(True)
        z.SetDoNotAllowTracks(True)
        z.SetDoNotAllowVias(True)
    else:
        z.SetMinThickness(FromMM(0.25))
        z.SetLocalClearance(FromMM(0.5))
    o = z.Outline()
    o.NewOutline()
    for x, y in corners:
        o.Append(FromMM(x), FromMM(y))
    fp.Add(z)
    return z


# k10-footprint-zone (then fill_zones.py, which fills the footprints' zones too): copper zones
# inside footprints, on the 50 x 30 mm rectangle (two layers, 1.6 mm). Each of U1 and U2 holds a
# zone on its copper layer, outline (-6,-5) (6,-5) (6,5) (-6,5) from its origin, no net, minimum
# width 0.25, clearance 0.5, and a plain hole of 1.0 at its origin that the fill keeps clear of.
# U2 also holds a keep-out rule area (no tracks, no vias) (-3,6) (3,6) (3,8) (-3,8). U1 is on the
# top at (13,15), not turned; U2 is flipped to the bottom at (36,15), turned 30.
b = new_board()
outline(b)


def zone_part(fp, keepout):
    d = pcbnew.PAD(fp)
    d.SetNumber("")
    d.SetShape(pcbnew.PAD_SHAPE_CIRCLE)
    d.SetAttribute(pcbnew.PAD_ATTRIB_NPTH)
    d.SetSize(mm(1.0, 1.0))
    d.SetDrillSize(mm(1.0, 1.0))
    d.SetLayerSet(d.UnplatedHoleMask())
    d.SetPosition(mm(0, 0))
    fp.Add(d)
    fp_zone(fp, [(-6, -5), (6, -5), (6, 5), (-6, 5)])
    if keepout:
        fp_zone(fp, [(-3, 6), (3, 6), (3, 8), (-3, 8)], rule_area=True)


footprint(b, "U1", (13, 15), 0.0, False, lambda fp: zone_part(fp, False))
footprint(b, "U2", (36, 15), 30.0, True, lambda fp: zone_part(fp, True))
save(b, "k10-footprint-zone")
