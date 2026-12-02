#!/usr/bin/env python3
"""Measure our CC0 text fixtures with KiCad as a tool; never inspect its source.

Run with the pcbnew module supplied by KiCad 10.0.8:
  python3 stroke_ends_probe.py path/to/boards [--sweep]
Output is JSON in file coordinates (integer nm, Y down).
"""
import argparse
import itertools
import json
from pathlib import Path
import pcbnew

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("boards", type=Path)
parser.add_argument("--sweep", action="store_true")
parser.add_argument("--geometry-probe", action="store_true",
                    help="Measure H/Hg geometry with explicit size, pen and anchor controls")
args = parser.parse_args()
rows = []

def measure(text, board):
    # Retain the owner of the returned subshapes for their entire lifetime.
    shape = text.GetEffectiveTextShape()
    rows.append(dict(
        board=board, text=text.GetShownText(False),
        at=[text.GetPosition().x, text.GetPosition().y],
        size=text.GetTextSize().x, pen=text.GetTextThickness(),
        angle=text.GetTextAngle().AsDegrees(),
        h=text.GetHorizJustify(), v=text.GetVertJustify(),
        mirror=text.IsMirrored(), italic=text.IsItalic(), bold=text.IsBold(),
        segments=[[[s.GetStart().x, s.GetStart().y],
                   [s.GetEnd().x, s.GetEnd().y]] for s in shape.GetSubshapes()],
    ))

names = [] if args.geometry_probe else [
    "text-strings", "text-justify", "text-justify-probe",
    "k10-text-upright", "k10-text-vars"]
for name in names:
    board = pcbnew.LoadBoard(str(args.boards / (name + ".kicad_pcb")))
    if board is None:
        raise RuntimeError("Could not load our fixture: " + name)
    for text in board.GetDrawings():
        if text.GetClass() == "PCB_TEXT":
            measure(text, name)

if args.geometry_probe:
    if pcbnew.Version() != "10.0.8":
        raise RuntimeError("Geometry observations require KiCad 10.0.8")
    board = pcbnew.LoadBoard(str(args.boards / "text-strings.kicad_pcb"))
    text = next(t for t in board.GetDrawings() if t.GetClass() == "PCB_TEXT")
    text.SetItalic(False)
    text.SetBold(False)
    text.SetMirrored(False)
    text.SetVertJustify(0)
    text.SetTextAngle(pcbnew.EDA_ANGLE(0, pcbnew.DEGREES_T))
    text.SetPosition(pcbnew.VECTOR2I(0, 0))
    for content, size, pen, h in itertools.product(
            ["H", "Hg", "HH", "HHHH"], [1000000, 2000000],
            [150000, 300000], [-1, 0]):
        text.SetText(content)
        text.SetTextSize(pcbnew.VECTOR2I(size, size))
        # Set thickness after bold: changing bold can reset the stored pen width.
        text.SetTextThickness(pen)
        text.SetHorizJustify(h)
        measure(text, "text-strings geometry probe")

if args.sweep:
    board = pcbnew.LoadBoard(str(args.boards / "text-strings.kicad_pcb"))
    text = next(t for t in board.GetDrawings() if t.GetClass() == "PCB_TEXT")
    for content, size, h, v, angle, mirror, italic, bold in itertools.product(
            ["H", "HH", "0.1uF"], [1000000, 1500000], [-1, 0, 1], [-1, 0, 1],
            [0, 30, 90, 150], [False, True], [False, True], [False, True]):
        text.SetText(content)
        text.SetTextSize(pcbnew.VECTOR2I(size, size))
        text.SetTextThickness(150000)
        text.SetHorizJustify(h)
        text.SetVertJustify(v)
        text.SetTextAngle(pcbnew.EDA_ANGLE(angle, pcbnew.DEGREES_T))
        text.SetPosition(pcbnew.VECTOR2I(100000000, 100000000))
        text.SetMirrored(mirror)
        text.SetItalic(italic)
        text.SetBold(bold)
        measure(text, "text-strings controlled sweep")
    text.SetItalic(False)
    text.SetBold(False)
    text.SetVertJustify(0)
    text.SetTextAngle(pcbnew.EDA_ANGLE(0, pcbnew.DEGREES_T))
    text.SetMirrored(False)
    text.SetTextSize(pcbnew.VECTOR2I(1500000, 1500000))
    text.SetTextThickness(200000)
    for at, content, h in itertools.product(
            [0, 100000000, -100000000], ["H", "HH", "0.1uF", "R1"], [-1, 0, 1]):
        text.SetPosition(pcbnew.VECTOR2I(at, at))
        text.SetText(content)
        text.SetHorizJustify(h)
        measure(text, "text-strings signed-anchor probe")
print(json.dumps(rows, separators=(",", ":")))
