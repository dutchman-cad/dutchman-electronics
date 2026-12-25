"""Builds the KiCad 10 test board k10-two-boards: two boards side by side in one file.

Run it with KiCad 10's own Python (inside docker.io/kicad/kicad:10.0). The script only places
objects at the numbers written below and saves the board; the reader learns only from the saved
file and the numbers in the board's README.txt. Coordinates are millimeters from the first
board's top left corner at page position (100, 100), with Y down as KiCad shows it.
"""
import os
import sys

import pcbnew
from pcbnew import FromMM, VECTOR2I

OUT = sys.argv[1] if len(sys.argv) > 1 else "."


def p(x, y):
    return VECTOR2I(FromMM(100.0 + x), FromMM(100.0 + y))


b = pcbnew.CreateEmptyBoard()
b.SetCopperLayerCount(2)
nets = {}
for name in ("A", "B"):
    nets[name] = pcbnew.NETINFO_ITEM(b, name)
    b.Add(nets[name])

# The first board, its cutout, and the second board.
for x0, y0, x1, y1 in ((0, 0, 40, 30), (28, 18, 34, 24), (50, 5, 70, 20)):
    edge = pcbnew.PCB_SHAPE(b)
    edge.SetShape(pcbnew.SHAPE_T_RECT)
    edge.SetLayer(pcbnew.Edge_Cuts)
    edge.SetWidth(FromMM(0.1))
    edge.SetStart(p(x0, y0))
    edge.SetEnd(p(x1, y1))
    b.Add(edge)

# On each board a part with a plated hole and a pad, and the track that joins them.
for ref, x, y, net in (("J1", 10, 10, "A"), ("J2", 55, 12, "B")):
    part = pcbnew.FOOTPRINT(b)
    part.SetReference(ref)
    part.SetValue("two pads")
    part.SetFPID(pcbnew.LIB_ID("test", "TwoPads"))
    part.SetPosition(p(x, y))
    hole = pcbnew.PAD(part)
    hole.SetNumber("1")
    hole.SetAttribute(pcbnew.PAD_ATTRIB_PTH)
    hole.SetShape(pcbnew.PAD_SHAPE_CIRCLE)
    hole.SetSize(VECTOR2I(FromMM(2.0), FromMM(2.0)))
    hole.SetDrillSize(VECTOR2I(FromMM(1.0), FromMM(1.0)))
    hole.SetLayerSet(pcbnew.PAD.PTHMask())
    hole.SetPosition(p(x, y))
    hole.SetNet(nets[net])
    part.Add(hole)
    pad = pcbnew.PAD(part)
    pad.SetNumber("2")
    pad.SetAttribute(pcbnew.PAD_ATTRIB_SMD)
    pad.SetShape(pcbnew.PAD_SHAPE_RECT)
    pad.SetSize(VECTOR2I(FromMM(2.0), FromMM(1.0)))
    pad.SetLayerSet(pcbnew.PAD.SMDMask())
    pad.SetPosition(p(x + 8, y))
    pad.SetNet(nets[net])
    part.Add(pad)
    b.Add(part)
    track = pcbnew.PCB_TRACK(b)
    track.SetStart(p(x, y))
    track.SetEnd(p(x + 8, y))
    track.SetWidth(FromMM(0.5))
    track.SetLayer(pcbnew.F_Cu)
    track.SetNet(nets[net])
    b.Add(track)

pcbnew.SaveBoard(os.path.join(OUT, "k10-two-boards.kicad_pcb"), b)
