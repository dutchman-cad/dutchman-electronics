#!/usr/bin/env python3
"""Writes our CC0 custom-pad stroke board, then KiCad 10 loads and saves it.

Run inside the KiCad 10 image: python3 build_k10_pad_strokes.py OUT.kicad_pcb
Every number is ours. Pad frame: millimeters, Y down, as in the file."""
import sys

import pcbnew


def pts(items):
    out = []
    for item in items:
        if item[0] == "arc":
            _, s, m, e = item
            out.append("(arc (start %g %g) (mid %g %g) (end %g %g))" % (*s, *m, *e))
        else:
            out.append("(xy %g %g)" % item)
    return "(pts %s)" % " ".join(out)


def poly(items, width, fill):
    return "(gr_poly %s (width %g) (fill %s))" % (pts(items), width, fill)


def rect(a, b, width, fill):
    return "(gr_rect (start %g %g) (end %g %g) (width %g) (fill %s))" % (*a, *b, width, fill)


def circle(c, r, width, fill):
    return "(gr_circle (center %g %g) (end %g %g) (width %g) (fill %s))" % (
        *c, c[0] + r, c[1], width, fill)


def line(a, b, width):
    return "(gr_line (start %g %g) (end %g %g) (width %g))" % (*a, *b, width)


def arc(s, m, e, width):
    return "(gr_arc (start %g %g) (mid %g %g) (end %g %g) (width %g))" % (*s, *m, *e, width)


def curve(points, width):
    return "(gr_curve %s (width %g))" % (pts(points), width)


# An L with one inward corner, so that a stroke has both kinds of corner.
ELL = [(0, 0), (2, 0), (2, 1), (1, 1), (1, 2), (0, 2)]
# A half disk: one arc and the straight edge between its ends.
HALF = [("arc", (0, -1.5), (1.5, 0), (0, 1.5))]
PADS = {
    "1": poly(ELL, 0.4, "yes"),
    "2": poly(ELL, 0, "yes"),
    "3": poly(ELL, 0.2, "no"),
    "4": rect((-1, -0.5), (1.5, 1), 0.4, "yes"),
    "5": rect((-1, -0.5), (1.5, 1), 0.2, "no"),
    "6": circle((0.3, 0), 1.0, 0.4, "yes"),
    "7": circle((0, 0), 1.5, 0.3, "no"),
    "8": line((0, 0), (2, 1), 0.3),
    "9": arc((1.2, 0), (0, -1.2), (0, 1.2), 0.4),
    "10": curve([(0, 0), (1, -2), (2, 2), (3, 0)], 0.3),
    "11": poly(HALF, 0.3, "yes"),
    "12": rect((-1, -0.5), (1.5, 1), 0, "yes") + " " + circle((2, 0), 0.6, 0, "yes"),
    # What draws nothing, or is filled although its kind has no inside.
    "13": poly(ELL, 0, "no"),
    "14": line((0, 0), (2, 1), 0),
    "15": "(gr_arc (start 1.2 0) (mid 0 -1.2) (end 0 1.2) (width 0.2) (fill yes))",
    "16": "(gr_curve (pts (xy 0 0) (xy 1 -2) (xy 2 2) (xy 3 0)) (width 0.2) (fill yes))",
    # Rectangles with rounded corners, filled and not.
    "17": "(gr_rect (start -1 -0.5) (end 1.5 1) (radius 0.4) (width 0.2) (fill yes))",
    "18": "(gr_rect (start -1 -0.5) (end 1.5 1) (radius 0.4) (width 0.2) (fill no))",
}
# (reference, x, y, angle, layer, pad numbers)
PARTS = [
    ("U1", 110, 110, 0, "F", list(PADS)),
    ("U2", 110, 140, 30, "F", ["1", "4", "6", "8", "9", "10", "11", "17"]),
    ("U3", 110, 170, 90, "B", ["1", "4", "6", "8", "9", "10", "11", "17"]),
]


def pad(number, x, y, side, angle):
    copper = "%s.Cu" % side
    turn = " %g" % angle if angle else ""
    return (
        '(pad "%s" smd custom (at %g %g%s) (size 0.2 0.2) (layers "%s")\n'
        "(options (clearance outline) (anchor circle)) (primitives %s))"
        % (number, x, y, turn, copper, PADS[number])
    )


def board():
    layers = (
        '(0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) '
        '(25 "Edge.Cuts" user)'
    )
    out = [
        '(kicad_pcb (version 20241229) (generator "pcbnew") (generator_version "9.0")',
        "(general (thickness 1.6))",
        '(paper "A4")',
        "(layers %s)" % layers,
        '(net 0 "")',
    ]
    for ref, x, y, angle, side, numbers in PARTS:
        out.append(
            '(footprint "test:%s" (layer "%s.Cu") (at %g %g %g)' % (ref, side, x, y, angle)
        )
        out.append(
            '(property "Reference" "%s" (at 0 -4) (layer "%s.Fab") (hide yes))' % (ref, side)
        )
        out.append("(attr smd)")
        for i, number in enumerate(numbers):
            out.append(pad(number, (i % 6) * 8, (i // 6) * 8, side, angle))
        out.append(")")
    out.append(
        '(gr_rect (start 100 100) (end 165 190) (stroke (width 0.1) (type default)) '
        '(fill no) (layer "Edge.Cuts"))'
    )
    out.append(")")
    return "\n".join(out) + "\n"


if __name__ == "__main__":
    target = sys.argv[1]
    with open(target, "w", encoding="utf-8") as f:
        f.write(board())
    pcbnew.SaveBoard(target, pcbnew.LoadBoard(target))
