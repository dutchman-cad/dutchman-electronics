"""Builds the KiCad 10 test board k10-copper-nets: the same kinds of copper with and without a net,
to see how KiCad writes each.

Run it with KiCad 10's own Python (for example inside docker.io/kicad/kicad:10.0):
`python3 fixtures/kicad/build_k10_copper_nets.py crates/kicad-pcb/tests/boards`. The script only
places objects at the numbers written below and saves the board; the reader learns only from the
saved file and the numbers in its README.txt. The numbers are millimeters as KiCad shows them (Y
down), relative to the board's corner at page position (100, 100).
"""
import os
import sys

import pcbnew
from pcbnew import FromMM, VECTOR2I

OUT = sys.argv[1] if len(sys.argv) > 1 else "."
X0, Y0 = 100.0, 100.0


def p(x, y):
    return VECTOR2I(FromMM(X0 + x), FromMM(Y0 + y))


def shape(board, kind, layer, width, filled):
    s = pcbnew.PCB_SHAPE(board)
    s.SetShape(kind)
    s.SetLayer(layer)
    s.SetWidth(FromMM(width))
    s.SetFilled(filled)
    board.Add(s)
    return s


def polygon(board, corners, net):
    s = shape(board, pcbnew.SHAPE_T_POLY, pcbnew.F_Cu, 0, True)
    chain = pcbnew.SHAPE_LINE_CHAIN()
    for x, y in corners:
        chain.Append(p(x, y))
    chain.SetClosed(True)
    outline = pcbnew.SHAPE_POLY_SET()
    outline.AddOutline(chain)
    s.SetPolyShape(outline)
    if net is not None:
        s.SetNet(net)


board = pcbnew.CreateEmptyBoard()
board.SetCopperLayerCount(2)
board.GetDesignSettings().SetBoardThickness(FromMM(1.6))
nets = {}
for name in ("SIG", "GND"):
    nets[name] = pcbnew.NETINFO_ITEM(board, name)
    board.Add(nets[name])

edge = shape(board, pcbnew.SHAPE_T_RECT, pcbnew.Edge_Cuts, 0.1, False)
edge.SetStart(p(0, 0))
edge.SetEnd(p(50, 30))

for y, net in ((5, "SIG"), (8, None)):
    track = pcbnew.PCB_TRACK(board)
    track.SetStart(p(5, y))
    track.SetEnd(p(15, y))
    track.SetWidth(FromMM(0.5))
    track.SetLayer(pcbnew.F_Cu)
    board.Add(track)
    if net:
        track.SetNet(nets[net])

for x, net in ((20, "GND"), (24, None)):
    via = pcbnew.PCB_VIA(board)
    via.SetPosition(p(x, 5))
    via.SetWidth(FromMM(0.8))
    via.SetDrill(FromMM(0.4))
    board.Add(via)
    if net:
        via.SetNet(nets[net])

polygon(board, ((5, 12), (9, 12), (9, 15), (5, 15)), nets["GND"])
polygon(board, ((12, 12), (16, 12), (16, 15), (12, 15)), None)

circle = shape(board, pcbnew.SHAPE_T_CIRCLE, pcbnew.F_Cu, 0, True)
circle.SetCenter(p(22, 13.5))
circle.SetEnd(p(23.5, 13.5))
circle.SetNet(nets["SIG"])

line = shape(board, pcbnew.SHAPE_T_SEGMENT, pcbnew.F_Cu, 0.3, False)
line.SetStart(p(5, 18))
line.SetEnd(p(15, 18))
line.SetNet(nets["SIG"])

footprint = pcbnew.FOOTPRINT(board)
footprint.SetReference("U1")
footprint.SetFPID(pcbnew.LIB_ID("test", "TwoPads"))
for number, x, net in (("1", -1.5, "SIG"), ("2", 1.5, None)):
    pad = pcbnew.PAD(footprint)
    pad.SetNumber(number)
    pad.SetAttribute(pcbnew.PAD_ATTRIB_SMD)
    pad.SetShape(pcbnew.PAD_SHAPE_RECTANGLE)
    pad.SetSize(VECTOR2I(FromMM(1), FromMM(1)))
    layers = pcbnew.LSET()
    layers.AddLayer(pcbnew.F_Cu)
    pad.SetLayerSet(layers)
    pad.SetPosition(p(30 + x, 22))
    footprint.Add(pad)
    if net:
        pad.SetNet(nets[net])
footprint.SetPosition(p(30, 22))
for pad in footprint.Pads():
    pad.SetPosition(p(30 + (-1.5 if pad.GetNumber() == "1" else 1.5), 22))
board.Add(footprint)

pcbnew.SaveBoard(os.path.join(OUT, "k10-copper-nets.kicad_pcb"), board)
