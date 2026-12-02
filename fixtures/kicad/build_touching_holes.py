"""We build original CC0 hole-union fixtures with KiCad 10.0.8 as a tool.

We run this script with KiCad's Python; no reader uses this scripting interface.
The adjacent README files record the construction numbers in millimeters.
"""
import math
import os
import sys
import pcbnew

CC0 = "Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/\n"
if pcbnew.Version() != "10.0.8":
    raise RuntimeError("We require KiCad 10.0.8, got " + pcbnew.Version())
out = sys.argv[1]
os.makedirs(out, exist_ok=True)


def point(x, y):
    return pcbnew.VECTOR2I(pcbnew.FromMM(x), pcbnew.FromMM(y))


for name, centers in [
    ("overlap", [(10, 10, 0), (11, 10, 0)]),
    ("turned-overlap", [(10, 10, 30), (10 + math.sqrt(3) / 2, 9.5, 30)]),
    ("edge-touch", [(10, 10, 0), (10, 11, 0)]),
    ("point-touch", [(10, 10, 0), (13, 10, 0)]),
]:
    board = pcbnew.CreateEmptyBoard()
    board.SetCopperLayerCount(2)
    board.GetDesignSettings().SetBoardThickness(pcbnew.FromMM(1.6))
    edge = pcbnew.PCB_SHAPE(board)
    edge.SetShape(pcbnew.SHAPE_T_RECT)
    edge.SetLayer(pcbnew.Edge_Cuts)
    edge.SetWidth(pcbnew.FromMM(0.1))
    edge.SetStart(point(100, 100))
    edge.SetEnd(point(150, 130))
    board.Add(edge)
    for i, (x, y, angle) in enumerate(centers):
        fp = pcbnew.FOOTPRINT(board)
        fp.SetReference("H" + str(i + 1))
        fp.SetFPID(pcbnew.LIB_ID("test", "SlotUnion"))
        pad = pcbnew.PAD(fp)
        pad.SetNumber("1")
        pad.SetShape(pcbnew.PAD_SHAPE_OVAL)
        pad.SetAttribute(pcbnew.PAD_ATTRIB_PTH)
        pad.SetSize(point(4, 2))
        pad.SetLayerSet(pad.PTHMask())
        pad.SetDrillShape(pcbnew.PAD_DRILL_SHAPE_OBLONG)
        pad.SetDrillSize(point(3, 1))
        fp.Add(pad)
        board.Add(fp)
        fp.SetPosition(point(100 + x, 100 + y))
        fp.SetOrientationDegrees(angle)
    stem = "k10-holes-" + name
    board.Save(os.path.join(out, stem + ".kicad_pcb"))
    with open(os.path.join(out, stem + ".README.txt"), "w") as f:
        f.write(CC0 + "\nWe made this board with KiCad 10.0.8 using fixtures/kicad/build_touching_holes.py.\n")
        f.write("Outline: rectangle (100,100) to (150,130) mm; 50 x 30 mm.\n")
        f.write("Thickness: 1.6 mm; two copper layers; core thickness 1.51 mm.\n")
        f.write("Two plated oval pads, 4 x 2 mm; each oval drill is 3 x 1 mm.\n")
        f.write("Positions below are relative to (100,100), with KiCad Y down.\n")
        for i, (x, y, angle) in enumerate(centers):
            f.write(f"H{i+1}: center ({x:.9f}, {y:.9f}) mm, rotation {angle} degrees.\n")
        f.write("Each slot: straight section 2 x 1 mm plus two radius 0.5 mm semicircles.\n")
        if "overlap" in name:
            f.write("Union area: 3 + pi/4 mm2; the merged capsule is 4 x 1 mm.\n")
        else:
            f.write("Union area: 4 + pi/2 mm2; the slot interiors are disjoint.\n")
