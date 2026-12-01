"""Builds k10-text-upright, the KiCad 10 test board for texts turned past a quarter turn: the same
text "L1" at five angles (90, 91, 150, 270, 271), as board texts and as footprint texts, on the
top and the bottom.

Run it with KiCad 10's own Python (for example `"C:\\Program Files\\KiCad\\10.0\\bin\\python.exe"
fixtures/kicad/build_k10_text_upright.py crates/kicad-pcb/tests/boards`, or inside
docker.io/kicad/kicad:10.0). The script only places objects at the numbers written below and saves
the board; the reader learns only from the saved file, the numbers in the board's README.txt and
KiCad's own STEP export of it. KiCad's Y axis points down; the numbers below are the coordinates as
KiCad shows them (millimeters, relative to the board's corner at page position X0, Y0).
"""
import os
import sys

import pcbnew
from pcbnew import FromMM, VECTOR2I

OUT = sys.argv[1] if len(sys.argv) > 1 else "."
X0, Y0 = 100.0, 100.0  # where the board's top-left corner sits on the page
ANGLES = (90.0, 91.0, 150.0, 270.0, 271.0)  # one column each, at x = 5, 15, 25, 35, 45


def p(x, y):
    return VECTOR2I(FromMM(X0 + x), FromMM(Y0 + y))


def style(t, angle, mirrored):
    t.SetTextSize(VECTOR2I(FromMM(1.27), FromMM(1.27)))
    t.SetTextThickness(FromMM(0.15))
    t.SetTextAngleDegrees(angle)
    t.SetMirrored(mirrored)


def board_text(b, x, y, angle, layer):
    t = pcbnew.PCB_TEXT(b)
    t.SetText("L1")
    t.SetLayer(layer)
    t.SetPosition(p(x, y))
    style(t, angle, layer == pcbnew.B_SilkS)
    b.Add(t)


def footprint(b, x, y):
    fp = pcbnew.FOOTPRINT(b)
    fp.SetFPID(pcbnew.LIB_ID("test", "Text"))
    fp.SetReference("L1")
    fp.Value().SetVisible(False)
    b.Add(fp)
    fp.SetPosition(p(x, y))
    return fp


b = pcbnew.CreateEmptyBoard()
b.SetCopperLayerCount(2)
b.GetDesignSettings().SetBoardThickness(FromMM(1.6))
edge = pcbnew.PCB_SHAPE(b)
edge.SetShape(pcbnew.SHAPE_T_RECT)
edge.SetLayer(pcbnew.Edge_Cuts)
edge.SetWidth(FromMM(0.1))
edge.SetStart(p(0, 0))
edge.SetEnd(p(50, 30))
b.Add(edge)

for i, a in enumerate(ANGLES):
    x = 5.0 + 10.0 * i
    # Row 1 (y = 3.5): a board text on F.SilkS.
    board_text(b, x, 3.5, a, pcbnew.F_SilkS)
    # Row 2 (y = 9): a board text on B.SilkS, mirrored.
    board_text(b, x, 9.0, a, pcbnew.B_SilkS)
    # Row 3 (y = 15): a footprint on the top, not turned; its Reference on F.SilkS at the angle.
    fp = footprint(b, x, 15.0)
    style(fp.Reference(), a, False)
    # Row 4 (y = 21): a footprint flipped to the bottom, not turned; its Reference (B.SilkS once
    # flipped, mirrored) set to the angle after the flip.
    fp = footprint(b, x, 21.0)
    fp.Flip(fp.GetPosition(), False)
    style(fp.Reference(), a, True)
    # Row 5 (y = 26.5): a footprint on the top turned to the angle, its Reference hidden, with a
    # text of its own "L1" on F.SilkS at its origin, at the same angle.
    fp = footprint(b, x, 26.5)
    fp.Reference().SetVisible(False)
    t = pcbnew.PCB_TEXT(fp)
    t.SetText("L1")
    t.SetLayer(pcbnew.F_SilkS)
    fp.Add(t)
    fp.SetOrientationDegrees(a)
    t.SetPosition(p(x, 26.5))
    style(t, a, False)

b.Save(os.path.join(OUT, "k10-text-upright.kicad_pcb"))
