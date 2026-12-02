#!/usr/bin/env python3
"""Record KiCad 10.0.8 effective glyph polygons from our CC0 font probe.

Run inside KiCad's Python environment with the probe board as the sole argument.
This uses the installed application as a tool and does not inspect its source.
Coordinates and requested sizes in the JSON are integer nanometers, Y down.
"""
import json
import sys

import pcbnew


def measure(board):
    assert pcbnew.Version() == '10.0.8', pcbnew.Version()
    rows = []
    for text in board.GetDrawings():
        if text.GetClass() != 'PCB_TEXT':
            continue
        rings = []
        # Each subshape is a filled polygon; together they describe the glyph ink.
        effective = text.GetEffectiveTextShape()
        for shape in effective.GetSubshapes():
            rings.append([[shape.CPoint(j).x, shape.CPoint(j).y]
                          for j in range(shape.PointCount())])
        rows.append(dict(text=text.GetText(), size=text.GetTextSize().y,
                         at=[text.GetPosition().x, text.GetPosition().y],
                         bold=text.IsBold(), italic=text.IsItalic(), rings=rings))
    return dict(version=pcbnew.Version(), rows=rows)


if __name__ == '__main__':
    print(json.dumps(measure(pcbnew.LoadBoard(sys.argv[1]))))
