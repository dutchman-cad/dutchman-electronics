"""A board of rectangles with cut corners, as text after KiCad's published file format:
    python3 build_k10_cut_corners.py FOLDER
KiCad 10.0.9 then loads and saves it: kicad-cli pcb upgrade --force k10-cut-corners.kicad_pcb
"""
import sys

import build_k10_own_cases as t

CUTS = ["top_left", "top_right", "bottom_right", "bottom_left", "top_left top_right"]
SHAPES = [("roundrect", f"(roundrect_rratio 0) (chamfer_ratio 0.2) (chamfer {c})") for c in CUTS]
SHAPES += [("rect", ""), ("oval", "")]
# part, Y, turn of its pads, side
PARTS = [("U1", 5, 0, "F"), ("U2", 12, 30, "F"), ("U3", 19, 0, "B"), ("U4", 26, 30, "B")]

o = t.Out("k10-cut-corners", 40, 31)
for ref, y, turn, side in PARTS:
    layers = f'"{side}.Cu" "{side}.Mask" "{side}.Paste"'
    body = [t.pad(o, i + 1, "smd", shape, 5 * i, 0, turn, (3, 2), "", layers, more)
            for i, (shape, more) in enumerate(SHAPES)]
    t.footprint(o, ref, 5, y, 0, side, body)
o.save(sys.argv[1])
