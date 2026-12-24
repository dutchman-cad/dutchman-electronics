"""Builds the KiCad 10 board whose vias and pads have no ring on some copper layers, in the style
of build_k10_buried_via.py.

Run it in KiCad's own container, from the root of this repository:

  podman run --rm --network none --user 0 -v "$PWD:/w:Z" \
    docker.io/kicad/kicad@sha256:95b9db852c7025111dcbe2cd774e2a102522fad71d74c0257807368513180793 \
    python3 /w/fixtures/kicad/build_k10_unused_layers.py \
    /w/board-format/crates/dutchman-board-format-kicad/tests/data

The script only places objects at the numbers written below, saves the board, opens it again, and
prints the layers on which KiCad draws each ring. The numbers below are page coordinates in
millimeters; KiCad's Y axis points down.
"""
import os
import sys

import pcbnew
from pcbnew import FromMM, VECTOR2I

OUT = sys.argv[1] if len(sys.argv) > 1 else "."


def p(x, y):
    return VECTOR2I(FromMM(x), FromMM(y))


# k10-unused-layers: a 30 x 20 mm rectangle from (100, 100), six copper layers, 1.6 mm.
b = pcbnew.CreateEmptyBoard()
b.SetCopperLayerCount(6)
b.GetDesignSettings().SetBoardThickness(FromMM(1.6))
edge = pcbnew.PCB_SHAPE(b)
edge.SetShape(pcbnew.SHAPE_T_RECT)
edge.SetLayer(pcbnew.Edge_Cuts)
edge.SetWidth(FromMM(0.1))
edge.SetStart(p(100, 100))
edge.SetEnd(p(130, 120))
b.Add(edge)
net = pcbnew.NETINFO_ITEM(b, "GND")
b.Add(net)

ENDS = pcbnew.UNCONNECTED_LAYER_MODE_REMOVE_EXCEPT_START_AND_END
NONE = pcbnew.UNCONNECTED_LAYER_MODE_REMOVE_ALL
F, IN1, IN2, IN3, IN4, B = (
    pcbnew.F_Cu, pcbnew.In1_Cu, pcbnew.In2_Cu, pcbnew.In3_Cu, pcbnew.In4_Cu, pcbnew.B_Cu)


def rings(item, mode, named):
    """Removes the rings by the mode, then keeps those on the named layers."""
    item.Padstack().SetUnconnectedLayerMode(mode)
    for layer in named:
        item.SetZoneLayerOverride(layer, pcbnew.ZLO_FORCE_FLASHED)


# Kind, x, diameter, drill, first and last layer, mode, and the layers named; all at y 105.
for kind, x, diameter, drill, first, last, mode, named in [
    (pcbnew.VIATYPE_THROUGH, 105, 0.6, 0.3, F, B, ENDS, []),
    (pcbnew.VIATYPE_THROUGH, 110, 0.7, 0.35, F, B, ENDS, [IN2, IN3]),
    (pcbnew.VIATYPE_BLIND, 115, 0.8, 0.4, F, IN1, NONE, [F]),
    (pcbnew.VIATYPE_BURIED, 120, 0.9, 0.45, IN1, IN4, NONE, []),
]:
    via = pcbnew.PCB_VIA(b)
    via.SetViaType(kind)
    via.SetPosition(p(x, 105))
    via.SetWidth(FromMM(diameter))
    via.SetDrill(FromMM(drill))
    via.SetLayerPair(first, last)
    via.SetNet(net)
    rings(via, mode, named)
    b.Add(via)

# J1 at (100, 100): plated round pads 1.6 across with a 0.9 hole, at y 115.
part = pcbnew.FOOTPRINT(b)
part.SetReference("J1")
part.SetFPID(pcbnew.LIB_ID("test", "Pads"))
part.SetPosition(p(100, 100))
for number, x, named in [("1", 105, []), ("2", 110, [IN2, IN3])]:
    pad = pcbnew.PAD(part)
    pad.SetNumber(number)
    pad.SetAttribute(pcbnew.PAD_ATTRIB_PTH)
    pad.SetLayerSet(pcbnew.PAD.PTHMask())
    pad.SetShape(pcbnew.PAD_SHAPE_CIRCLE)
    pad.SetSize(p(1.6, 1.6))
    pad.SetDrillSize(p(0.9, 0.9))
    pad.SetPosition(p(x, 115))
    pad.SetNet(net)
    rings(pad, ENDS, named)
    part.Add(pad)
b.Add(part)

path = os.path.join(OUT, "k10-unused-layers.kicad_pcb")
b.Save(path)
# The project files KiCad writes beside the board are not needed.
for extension in (".kicad_pro", ".kicad_prl"):
    side = os.path.splitext(path)[0] + extension
    if os.path.exists(side):
        os.remove(side)
print(pcbnew.GetBuildVersion())
b = pcbnew.LoadBoard(path)
stack = list(b.GetEnabledLayers().CuStack())
items = [(f"via {v.GetPosition().x / 1e6:g}", v) for v in b.GetTracks()]
items += [(f"pad {q.GetNumber()}", q) for q in b.GetPads()]
for name, item in sorted(items, key=lambda i: i[0]):
    print(name, [b.GetLayerName(layer) for layer in stack if item.FlashLayer(layer)])
