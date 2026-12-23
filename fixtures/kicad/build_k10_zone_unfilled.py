"""Builds the KiCad 10 test boards k10-zone-unfilled (zones without copper) and k10-zone-drawn
(zones on the mask and silkscreen layers). It fills every zone but those whose name starts with
"never".

Run it with KiCad 10's own Python (inside docker.io/kicad/kicad:10.0). The script only places
objects at the numbers written below and saves the board; the reader learns only from the saved
file and the numbers in the board's README.txt. Coordinates are millimeters from the board's top
left corner at page position (100, 100), with Y down as KiCad shows it.
"""
import os
import sys

import pcbnew
from pcbnew import FromMM, VECTOR2I

OUT = sys.argv[1] if len(sys.argv) > 1 else "."
X0, Y0 = 100.0, 100.0


def p(x, y):
    return VECTOR2I(FromMM(X0 + x), FromMM(Y0 + y))


def board(width, height):
    b = pcbnew.CreateEmptyBoard()
    b.SetCopperLayerCount(2)
    edge = pcbnew.PCB_SHAPE(b)
    edge.SetShape(pcbnew.SHAPE_T_RECT)
    edge.SetLayer(pcbnew.Edge_Cuts)
    edge.SetWidth(FromMM(0.1))
    edge.SetStart(p(0, 0))
    edge.SetEnd(p(width, height))
    b.Add(edge)
    nets = {}
    for name in ("GND", "A"):
        nets[name] = pcbnew.NETINFO_ITEM(b, name)
        b.Add(nets[name])
    return b, nets


def zone(b, name, net, a, c, layers, priority=0):
    z = pcbnew.ZONE(b)
    if len(layers) == 1:
        z.SetLayer(layers[0])
    else:
        chosen = pcbnew.LSET()
        for layer in layers:
            chosen.addLayer(layer)
        z.SetLayerSet(chosen)
    if net:
        z.SetNet(net)
    z.SetZoneName(name)
    z.SetAssignedPriority(priority)
    z.SetMinThickness(FromMM(0.2))
    z.SetLocalClearance(FromMM(0.3))
    b.Add(z)
    outline = z.Outline()
    outline.NewOutline()
    for q in ((a[0], a[1]), (c[0], a[1]), (c[0], c[1]), (a[0], c[1])):
        outline.Append(FromMM(X0 + q[0]), FromMM(Y0 + q[1]))
    return z


def pad(b, reference, net, at, size, layer=pcbnew.F_Cu):
    f = pcbnew.FOOTPRINT(b)
    f.SetReference(reference)
    f.Reference().SetVisible(False)
    f.SetPosition(p(*at))
    b.Add(f)
    q = pcbnew.PAD(f)
    q.SetNumber("1")
    q.SetAttribute(pcbnew.PAD_ATTRIB_SMD)
    chosen = pcbnew.LSET()
    chosen.addLayer(layer)
    q.SetLayerSet(chosen)
    q.SetShape(pcbnew.PAD_SHAPE_RECTANGLE)
    q.SetSize(VECTOR2I(FromMM(size[0]), FromMM(size[1])))
    q.SetPosition(p(*at))
    f.Add(q)
    q.SetNet(net)


def save(b, name):
    path = os.path.join(OUT, name + ".kicad_pcb")
    pcbnew.SaveBoard(path, b)
    b = pcbnew.LoadBoard(path)
    b.BuildConnectivity()
    chosen = [z for z in b.Zones() if not z.GetZoneName().startswith("never")]
    pcbnew.ZONE_FILLER(b).Fill(chosen)
    b.Save(path)


b, nets = board(60, 40)
both = (pcbnew.F_Cu, pcbnew.B_Cu)
# Never filled: two GND pads inside, which only the fill would connect.
zone(b, "never", nets["GND"], (5, 5), (25, 15), (pcbnew.F_Cu,))
pad(b, "P1", nets["GND"], (8, 10), (2, 2))
pad(b, "P2", nets["GND"], (22, 10), (2, 2))
# Filled, and empty because a pad of another net covers all of it.
zone(b, "noroom", nets["GND"], (32, 7), (38, 13), (pcbnew.F_Cu,))
pad(b, "P3", nets["A"], (35, 10), (10, 10))
# On both layers: copper on F.Cu, none on B.Cu, where a pad of another net covers it.
zone(b, "partly", nets["GND"], (5, 22), (25, 32), both)
pad(b, "P4", nets["A"], (15, 27), (24, 14), pcbnew.B_Cu)
pad(b, "P5", nets["GND"], (8, 27), (2, 2))
pad(b, "P6", nets["GND"], (22, 27), (2, 2))
# A filled zone, for comparison.
zone(b, "filled", nets["GND"], (45, 25), (55, 35), (pcbnew.F_Cu,))
# On both layers and never filled.
zone(b, "never both", nets["A"], (45, 5), (55, 15), both)
save(b, "k10-zone-unfilled")

b, nets = board(60, 40)
# A track under the mask opening that the F.Mask zone draws.
t = pcbnew.PCB_TRACK(b)
t.SetStart(p(2, 10))
t.SetEnd(p(30, 10))
t.SetWidth(FromMM(1))
t.SetLayer(pcbnew.F_Cu)
t.SetNet(nets["A"])
b.Add(t)
zone(b, "opening", None, (5, 5), (25, 15), (pcbnew.F_Mask,))
z = zone(b, "holed opening", None, (35, 5), (55, 15), (pcbnew.B_Mask,))
outline = z.Outline()
outline.NewHole()
for q in ((40, 8), (50, 8), (50, 12), (40, 12)):
    outline.Append(FromMM(X0 + q[0]), FromMM(Y0 + q[1]), 0, 0)
zone(b, "legend", None, (5, 22), (25, 32), (pcbnew.F_SilkS,))
zone(b, "back legend", None, (35, 22), (55, 32), (pcbnew.B_SilkS,))
zone(b, "never legend", None, (28, 34), (32, 38), (pcbnew.F_SilkS,))
save(b, "k10-zone-drawn")
