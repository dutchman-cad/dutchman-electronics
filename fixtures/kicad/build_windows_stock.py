"""Our CC0 Windows library test board, saved by KiCad 10's board API.

We construct simple test footprints ourselves; model files stay in the KiCad install.
Usage: KiCad's python.exe build_windows_stock.py output.kicad_pcb
"""
import sys
from pathlib import Path

import pcbnew

if not pcbnew.Version().startswith("10.0."):
    raise RuntimeError("We require KiCad 10 to save this board")

board = pcbnew.CreateEmptyBoard()
board.SetCopperLayerCount(2)
board.GetDesignSettings().SetBoardThickness(pcbnew.FromMM(1.6))


def point(x, y):
    return pcbnew.VECTOR2I(pcbnew.FromMM(x), pcbnew.FromMM(y))


edge = pcbnew.PCB_SHAPE(board)
edge.SetShape(pcbnew.SHAPE_T_RECT)
edge.SetLayer(pcbnew.Edge_Cuts)
edge.SetStart(point(100, 100))
edge.SetEnd(point(140, 125))
edge.SetWidth(pcbnew.FromMM(0.1))
board.Add(edge)

# Reference, library, footprint/model name, position, pad pitch, pad size, drill.
parts = [
    ("R1", "Resistor_SMD", "R_0603_1608Metric", 110, 110, 1.6, 0.9, 0.95, 0),
    ("C1", "Capacitor_SMD", "C_0603_1608Metric", 120, 110, 1.6, 0.9, 0.95, 0),
    ("J1", "Connector_JST", "JST_XH_B2B-XH-A_1x02_P2.50mm_Vertical", 130, 110, 2.5, 1.7, 1.7, 1),
]
for ref, library, name, x, y, pitch, width, height, drill in parts:
    fp = pcbnew.FOOTPRINT(board)
    fp.SetReference(ref)
    fp.SetValue(name)
    fp.SetFPID(pcbnew.LIB_ID(library, name))
    for number in (1, 2):
        pad = pcbnew.PAD(fp)
        pad.SetNumber(str(number))
        pad.SetShape(pcbnew.PAD_SHAPE_RECT if not drill else pcbnew.PAD_SHAPE_CIRCLE)
        pad.SetAttribute(pcbnew.PAD_ATTRIB_SMD if not drill else pcbnew.PAD_ATTRIB_PTH)
        pad.SetSize(point(width, height))
        pad.SetLayerSet(pad.SMDMask() if not drill else pad.PTHMask())
        if drill:
            pad.SetDrillSize(point(drill, drill))
        pad.SetPosition(point((number - 1.5) * pitch, 0))
        fp.Add(pad)
    model = pcbnew.FP_3DMODEL()
    model.m_Filename = f"${{KICAD10_3DMODEL_DIR}}/{library}.3dshapes/{name}.step"
    fp.Models().push_back(model)
    board.Add(fp)
    fp.SetPosition(point(x, y))

output = Path(sys.argv[1])
output.parent.mkdir(parents=True, exist_ok=True)
if not pcbnew.SaveBoard(str(output), board):
    raise RuntimeError("KiCad did not save the test board")
