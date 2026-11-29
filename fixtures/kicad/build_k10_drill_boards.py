"""Builds the KiCad 10 drill test boards, in the style of build_boards.py (one feature per board).

Run it with KiCad 10's own Python (for example `"C:\\Program Files\\KiCad\\10.0\\bin\\python.exe"
fixtures/kicad/build_k10_drill_boards.py crates/kicad-pcb/tests/boards`, or inside
docker.io/kicad/kicad:10.0). The script only places objects at the numbers written below and
saves the boards; the reader learns only from the saved files and the numbers in each board's
README.txt. KiCad's Y axis points down; the numbers below are the coordinates as KiCad shows them
(millimeters, relative to the board's corner at page position X0, Y0).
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
    s = pcbnew.PCB_SHAPE(b)
    s.SetShape(pcbnew.SHAPE_T_RECT)
    s.SetLayer(pcbnew.Edge_Cuts)
    s.SetWidth(FromMM(0.1))
    s.SetStart(p(0, 0))
    s.SetEnd(p(50, 30))
    b.Add(s)
    return b


def footprint(b, ref, at, rot, flip, make):
    fp = pcbnew.FOOTPRINT(b)
    fp.SetReference(ref)
    fp.SetFPID(pcbnew.LIB_ID("test", "Slots"))
    make(fp)
    b.Add(fp)
    fp.SetPosition(p(*at))
    if rot:
        fp.SetOrientationDegrees(rot)
    if flip:
        fp.Flip(fp.GetPosition(), False)
    return fp


def slot_pad(fp, number, x, size, drill, shape=pcbnew.PAD_SHAPE_OVAL, rot=0.0, offset=None, plated=True):
    """A pad at (x, 0) of the footprint with an oval drill `drill` (w, h), turned `rot`, its hole
    set off `offset` (x, y) from the pad's center when given; unplated with no number otherwise."""
    d = pcbnew.PAD(fp)
    d.SetNumber(number)
    d.SetShape(shape)
    d.SetAttribute(pcbnew.PAD_ATTRIB_PTH if plated else pcbnew.PAD_ATTRIB_NPTH)
    d.SetSize(mm(*size))
    d.SetLayerSet(d.PTHMask() if plated else d.UnplatedHoleMask())
    d.SetDrillShape(pcbnew.PAD_DRILL_SHAPE_OBLONG)
    d.SetDrillSize(mm(*drill))
    d.SetPosition(mm(x, 0))
    if rot:
        d.SetOrientationDegrees(rot)
    if offset:
        d.SetOffset(pcbnew.F_Cu, mm(*offset))
    fp.Add(d)
    return d


# k10-oval-drills: through-hole pads with oval (slotted) drills, on the 50 x 30 mm rectangle (two
# layers, 1.6 mm). U1 on the top at (25,10), not turned, pads on a row at y = 0:
#   1 at (-15,0): plated, oval pad 3 x 1.6, oval drill 2 x 0.8 (a horizontal slot);
#   2 at (-7,0): plated, oval pad 1.6 x 3, oval drill 0.8 x 2 (a vertical slot);
#   3 at (1,0), turned 30: plated, oval pad 3 x 1.6, oval drill 2 x 0.8;
#   4 at (9,0): plated, rectangle pad 3 x 2, oval drill 1.6 x 0.8 set off (0.4, 0) from the pad's
#     center;
#   5 at (16,0): unplated, no number, oval 2.4 x 1.0, oval drill 2.4 x 1.0;
#   6 at (-15,8), turned 90: as pad 4 (rectangle 3 x 2, oval drill 1.6 x 0.8, offset (0.4, 0)).
# U2 flipped to the bottom at (25,22), turned 30, three plated pads: 1 at (-4,0), oval pad 3 x 1.6,
# oval drill 2 x 0.8; 2 at (4,0), oval pad 1.6 x 3, oval drill 0.8 x 2; 3 at (0,5), as pad 4 of U1
# (rectangle 3 x 2, oval drill 1.6 x 0.8, offset (0.4, 0)), so the offset is mirrored with the
# footprint.
b = new_board()


def u1(fp):
    slot_pad(fp, "1", -15, (3, 1.6), (2, 0.8))
    slot_pad(fp, "2", -7, (1.6, 3), (0.8, 2))
    slot_pad(fp, "3", 1, (3, 1.6), (2, 0.8), rot=30.0)
    slot_pad(fp, "4", 9, (3, 2), (1.6, 0.8), shape=pcbnew.PAD_SHAPE_RECT, offset=(0.4, 0))
    slot_pad(fp, "", 16, (2.4, 1.0), (2.4, 1.0), plated=False)
    d = slot_pad(fp, "6", 0, (3, 2), (1.6, 0.8), shape=pcbnew.PAD_SHAPE_RECT, rot=90.0, offset=(0.4, 0))
    d.SetPosition(mm(-15, 8))


def u2(fp):
    slot_pad(fp, "1", -4, (3, 1.6), (2, 0.8))
    slot_pad(fp, "2", 4, (1.6, 3), (0.8, 2))
    d = slot_pad(fp, "3", 0, (3, 2), (1.6, 0.8), shape=pcbnew.PAD_SHAPE_RECT, offset=(0.4, 0))
    d.SetPosition(mm(0, 5))


footprint(b, "U1", (25, 10), 0.0, False, u1)
footprint(b, "U2", (25, 22), 30.0, True, u2)
b.Save(os.path.join(OUT, "k10-oval-drills.kicad_pcb"))
