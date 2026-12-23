"""Builds the KiCad 10 test board k10-zone-layers: zones and a rule area that KiCad holds once for
two layers, with zones of another net over them.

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
    pcbnew.ZONE_FILLER(b).Fill([z for z in b.Zones() if not z.GetIsRuleArea()])
    b.Save(path)


b, nets = board(60, 40)
both = (pcbnew.F_Cu, pcbnew.B_Cu)
# One GND zone on both layers, with a zone of net A over it on each layer: of a higher priority on
# F.Cu, and of a lower one on B.Cu.
zone(b, "both", nets["GND"], (5, 5), (35, 35), both, 1)
zone(b, "over", nets["A"], (20, 10), (50, 30), (pcbnew.F_Cu,), 2)
zone(b, "under", nets["A"], (25, 15), (55, 35), (pcbnew.B_Cu,), 0)
# One rule area on both layers, which keeps tracks, vias, and zone fill out.
area = zone(b, "area", None, (10, 10), (15, 15), both)
area.SetIsRuleArea(True)
area.SetDoNotAllowTracks(True)
area.SetDoNotAllowVias(True)
area.SetDoNotAllowPads(False)
area.SetDoNotAllowZoneFills(True)
area.SetDoNotAllowFootprints(False)
pad(b, "P1", nets["GND"], (8, 20), (2, 2))
pad(b, "P2", nets["GND"], (8, 25), (2, 2), pcbnew.B_Cu)
pad(b, "P3", nets["A"], (45, 20), (2, 2))
pad(b, "P4", nets["A"], (50, 25), (2, 2), pcbnew.B_Cu)
save(b, "k10-zone-layers")
