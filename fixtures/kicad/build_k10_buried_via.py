"""Builds the KiCad 10 test board with one via of each kind, in the style of build_boards.py.

Run it in KiCad's own container, from the root of this repository:

  podman run --rm --network none --user 0 -v "$PWD:/w:Z" \
    docker.io/kicad/kicad@sha256:95b9db852c7025111dcbe2cd774e2a102522fad71d74c0257807368513180793 \
    python3 /w/fixtures/kicad/build_k10_buried_via.py /w/crates/kicad-pcb/tests/boards

The script only places objects at the numbers written below and saves the board; the reader learns
only from the saved file and the numbers in its README.txt. KiCad's Y axis points down; the numbers
below are page coordinates in millimeters.
"""
import os
import sys

import pcbnew
from pcbnew import FromMM, VECTOR2I

OUT = sys.argv[1] if len(sys.argv) > 1 else "."


def p(x, y):
    return VECTOR2I(FromMM(x), FromMM(y))


# k10-buried-via: a 40 x 30 mm rectangle from (100, 100), six copper layers, 1.6 mm.
b = pcbnew.CreateEmptyBoard()
b.SetCopperLayerCount(6)
b.GetDesignSettings().SetBoardThickness(FromMM(1.6))
edge = pcbnew.PCB_SHAPE(b)
edge.SetShape(pcbnew.SHAPE_T_RECT)
edge.SetLayer(pcbnew.Edge_Cuts)
edge.SetWidth(FromMM(0.1))
edge.SetStart(p(100, 100))
edge.SetEnd(p(140, 130))
b.Add(edge)

# Kind, place, diameter, drill, first and last layer, and net. Every number is used once.
for kind, x, y, diameter, drill, first, last, name in [
    (pcbnew.VIATYPE_THROUGH, 108, 106, 1.0, 0.5, pcbnew.F_Cu, pcbnew.B_Cu, "THROUGH"),
    (pcbnew.VIATYPE_BLIND, 116, 111, 0.8, 0.4, pcbnew.F_Cu, pcbnew.In2_Cu, "BLIND"),
    (pcbnew.VIATYPE_BURIED, 124, 117, 0.7, 0.35, pcbnew.In1_Cu, pcbnew.In4_Cu, "BURIED"),
    (pcbnew.VIATYPE_MICROVIA, 132, 123, 0.45, 0.15, pcbnew.In4_Cu, pcbnew.B_Cu, "MICRO"),
]:
    net = pcbnew.NETINFO_ITEM(b, name)
    b.Add(net)
    via = pcbnew.PCB_VIA(b)
    via.SetViaType(kind)
    via.SetPosition(p(x, y))
    via.SetWidth(FromMM(diameter))
    via.SetDrill(FromMM(drill))
    via.SetLayerPair(first, last)
    via.SetNet(net)
    b.Add(via)

path = os.path.join(OUT, "k10-buried-via.kicad_pcb")
b.Save(path)
# The project files KiCad writes beside the board are not needed.
for extension in (".kicad_pro", ".kicad_prl"):
    side = os.path.splitext(path)[0] + extension
    if os.path.exists(side):
        os.remove(side)
print(pcbnew.GetBuildVersion())
