"""Builds the KiCad 10 test board k10-zone-settings: one zone for each setting we read, and pads
with zone settings of their own. It fills every zone but the one named "unfilled".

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


b = pcbnew.CreateEmptyBoard()
b.SetCopperLayerCount(2)
edge = pcbnew.PCB_SHAPE(b)
edge.SetShape(pcbnew.SHAPE_T_RECT)
edge.SetLayer(pcbnew.Edge_Cuts)
edge.SetWidth(FromMM(0.1))
edge.SetStart(p(0, 0))
edge.SetEnd(p(60, 40))
b.Add(edge)

nets = {}
for name in ("GND", "A"):
    nets[name] = pcbnew.NETINFO_ITEM(b, name)
    b.Add(nets[name])


def zone(name, net, a, c, layer=pcbnew.F_Cu):
    z = pcbnew.ZONE(b)
    z.SetLayer(layer)
    z.SetNet(nets[net])
    if name:
        z.SetZoneName(name)
    z.SetMinThickness(FromMM(0.2))
    z.SetLocalClearance(FromMM(0.3))
    b.Add(z)
    outline = z.Outline()
    outline.NewOutline()
    for q in ((a[0], a[1]), (c[0], a[1]), (c[0], c[1]), (a[0], c[1])):
        outline.Append(FromMM(X0 + q[0]), FromMM(Y0 + q[1]))
    return z


# (5, 5) to (25, 35): priority 3, solid, island removal under 5 mm2, fillet of radius 1, locked.
z = zone("plane", "GND", (5, 5), (25, 35))
z.SetAssignedPriority(3)
z.SetPadConnection(pcbnew.ZONE_CONNECTION_FULL)
z.SetThermalReliefGap(FromMM(0.4))
z.SetThermalReliefSpokeWidth(FromMM(0.35))
z.SetIslandRemovalMode(pcbnew.ISLAND_REMOVAL_MODE_AREA)
z.SetMinIslandArea(FromMM(1) * FromMM(5))
z.SetCornerSmoothingType(pcbnew.ZONE_SETTINGS.CORNER_SMOOTHING_FILLET)
z.SetCornerRadius(FromMM(1))
z.SetLocked(True)

# The same rectangle on the bottom: no connection to pads, chamfer of 0.5, islands stay.
z = zone("open", "A", (5, 5), (25, 35), pcbnew.B_Cu)
z.SetPadConnection(pcbnew.ZONE_CONNECTION_NONE)
z.SetIslandRemovalMode(pcbnew.ISLAND_REMOVAL_MODE_NEVER)
z.SetCornerSmoothingType(pcbnew.ZONE_SETTINGS.CORNER_SMOOTHING_CHAMFER)
z.SetCornerRadius(FromMM(0.5))

# (30, 5) to (55, 15): relief on through holes only.
z = zone("thru", "A", (30, 5), (55, 15))
z.SetPadConnection(pcbnew.ZONE_CONNECTION_THT_THERMAL)

# (30, 20) to (55, 35) with a hole (40, 25) to (45, 30), thermal relief.
z = zone("holed", "GND", (30, 20), (55, 35))
outline = z.Outline()
outline.NewHole()
for q in ((40, 25), (45, 25), (45, 30), (40, 30)):
    outline.Append(FromMM(X0 + q[0]), FromMM(Y0 + q[1]), 0, 0)

# (30, 5) to (55, 15) on the bottom: never filled.
zone("unfilled", "GND", (30, 5), (55, 15), pcbnew.B_Cu)

# One zone on both copper layers, (45, 36) to (55, 39).
z = zone("both", "GND", (45, 36), (55, 39))
layers = pcbnew.LSET()
layers.addLayer(pcbnew.F_Cu)
layers.addLayer(pcbnew.B_Cu)
z.SetLayerSet(layers)

# A teardrop area, as KiCad marks the ones it adds itself. KiCad's Python has no name for the
# teardrop type, so the token is written into the saved file and KiCad saves it once more.
# The spoke width of pad 5 of U1 is written the same way.
z = zone("$teardrop_padvia$", "GND", (26, 36), (29, 39))
z.SetAssignedPriority(30000)
z.SetPadConnection(pcbnew.ZONE_CONNECTION_FULL)


def footprint(reference, at):
    f = pcbnew.FOOTPRINT(b)
    f.SetReference(reference)
    f.Reference().SetVisible(False)
    f.SetPosition(p(*at))
    b.Add(f)
    return f


def pad(f, number, at, drilled=True):
    q = pcbnew.PAD(f)
    q.SetNumber(number)
    if drilled:
        q.SetAttribute(pcbnew.PAD_ATTRIB_PTH)
        q.SetLayerSet(q.PTHMask())
        q.SetDrillSize(VECTOR2I(FromMM(0.8), FromMM(0.8)))
    else:
        q.SetAttribute(pcbnew.PAD_ATTRIB_SMD)
        q.SetLayerSet(q.SMDMask())
    q.SetShape(pcbnew.PAD_SHAPE_CIRCLE)
    q.SetSize(VECTOR2I(FromMM(1.6), FromMM(1.6)))
    q.SetPosition(p(*at))
    f.Add(q)
    q.SetNet(nets["GND"])
    return q


# Pads with settings of their own, inside the "plane" zone.
u1 = footprint("U1", (10, 10))
pad(u1, "1", (10, 10)).SetLocalZoneConnection(pcbnew.ZONE_CONNECTION_THERMAL)
pad(u1, "2", (13, 10)).SetLocalZoneConnection(pcbnew.ZONE_CONNECTION_FULL)
pad(u1, "3", (16, 10)).SetLocalZoneConnection(pcbnew.ZONE_CONNECTION_NONE)
pad(u1, "4", (19, 10)).SetLocalZoneConnection(pcbnew.ZONE_CONNECTION_THT_THERMAL)
q = pad(u1, "5", (10, 14))
q.SetLocalClearance(FromMM(0.6))
q.SetThermalGap(FromMM(0.3))
q.SetThermalSpokeAngleDegrees(30)
pad(u1, "6", (13, 14))

# A footprint with settings for all its pads; pad 2 states its own.
u2 = footprint("U2", (10, 20))
u2.SetLocalZoneConnection(pcbnew.ZONE_CONNECTION_THERMAL)
u2.SetLocalClearance(FromMM(0.4))
pad(u2, "1", (10, 20), False)
q = pad(u2, "2", (13, 20), False)
q.SetLocalZoneConnection(pcbnew.ZONE_CONNECTION_NONE)
q.SetLocalClearance(FromMM(0.5))

b.BuildConnectivity()
pcbnew.ZONE_FILLER(b).Fill([z for z in b.Zones() if z.GetZoneName() != "unfilled"])
path = os.path.join(OUT, "k10-zone-settings.kicad_pcb")
b.Save(path)

with open(path, encoding="utf-8") as f:
    text = f.read()
name = '(name "$teardrop_padvia$")'
assert text.count(name) == 1
with open(path, "w", encoding="utf-8", newline="\n") as f:
    text = text.replace(name, name + " (attr (teardrop (type padvia)))")
    gap = "(thermal_gap 0.3)"
    assert text.count(gap) == 1
    f.write(text.replace(gap, "(thermal_bridge_width 0.45) " + gap))
pcbnew.LoadBoard(path).Save(path)
