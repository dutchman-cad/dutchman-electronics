"""Writes the board k10-zero-strokes-everywhere as text, unsaved by KiCad:
    python3 build_k10_zero_strokes_everywhere.py FOLDER
The file is FOLDER/k10-zero-strokes-everywhere-written.kicad_pcb. Copy it to
k10-zero-strokes-everywhere.kicad_pcb and let KiCad 10.0.9 load and save the copy:
    kicad-cli pcb upgrade --force k10-zero-strokes-everywhere.kicad_pcb
Positions below are millimeters from the board's top left corner at page (100, 100), Y down.
Every stroke but the board's own outline has a width of 0.
"""
import sys

import build_k10_own_cases as own
from build_k10_own_cases import n, p, stroke

NAME = "k10-zero-strokes-everywhere"
LAYERS = ["F.Cu", "In1.Cu", "B.Cu", "F.SilkS", "B.SilkS", "F.Mask", "B.Mask", "F.Paste", "B.Paste",
          "F.Adhes", "B.Adhes", "F.Fab", "B.Fab", "F.CrtYd", "B.CrtYd", "Dwgs.User", "Cmts.User",
          "Eco1.User", "Eco2.User", "User.1", "Margin", "Edge.Cuts"]
# every other inner copper layer and layer of the designer: these hold one drawing each, which goes
# through the columns in turn, so that each column is on some layers of both sorts
MORE = [f"In{i}.Cu" for i in range(2, 31)] + [f"User.{i}" for i in range(2, 46)]
OLD = "(width 0)"
NONE = ""
CLOSED = ("circle", "rect", "poly")
# one column for each: the kind, its stroke, and its fill
COLUMNS = [("line", stroke(0), None), ("arc", stroke(0), None), ("curve", stroke(0), None)] + [
    (kind, stroke(0), fill) for kind in CLOSED for fill in ("no", "yes", "none", None)] + [
    ("line", OLD, None), ("line", NONE, None)]
# further forms, on F.SilkS only
FORMS = [("arc", OLD, None), ("curve", OLD, None), ("arc", NONE, None), ("curve", NONE, None),
         ("line", "(stroke (width 0) (type dash))", None), ("line", "(stroke (type dash))", None)] + [
    (kind, width, fill) for width, fill in ((stroke(0), "solid"), (OLD, "none"), (NONE, "no"), (NONE, None))
    for kind in CLOSED]
STEP = 3
PART = (55, 0)  # the footprint's place; its drawings repeat the board's, 55 to the right


def item(o, prefix, kind, width, fill, layer, x, y, place):
    """One drawing in the 2 x 2 field whose middle is (x, y)."""
    at = lambda *points: [place(x + a, y + b) for a, b in points]
    if kind == "line":
        a, b = at((-1, 0), (1, 0))
        body = f"(start {a}) (end {b})"
    elif kind == "arc":  # the upper half of a circle of radius 1 about (x, y + 0.5)
        a, m, b = at((-1, 0.5), (0, -0.5), (1, 0.5))
        body = f"(start {a}) (mid {m}) (end {b})"
    elif kind == "circle":
        c, e = at((0, 0), (1, 0))
        body = f"(center {c}) (end {e})"
    elif kind == "rect":
        a, b = at((-1, -0.75), (1, 0.75))
        body = f"(start {a}) (end {b})"
    else:
        points = [(-1, 0.5), (-0.5, -1), (0.5, 1), (1, -0.5)] if kind == "curve" else [(-1, 1), (1, 1), (0, -1)]
        body = "(pts " + " ".join(f"(xy {q})" for q in at(*points)) + ")"
    fill = f" (fill {fill})" if fill else ""
    return f'({prefix}_{kind} {body} {width}{fill} (layer "{layer}") {o.id()})'


def text_box(o, prefix, layer, x, y, place):
    return (f'({prefix}_text_box "H" (start {place(x, y)}) (end {place(x + 6, y + 4)}) (margins 1 1 1 1)'
            f' (layer "{layer}") {o.id()} (effects (font (size 1 1) (thickness 0.15))) (border yes) {stroke(0)})')


def table(o, layer, x, y):
    cells = "".join(
        f'(table_cell "H" (start {p(x + 4 * c, y + 3 * r)}) (end {p(x + 4 * c + 4, y + 3 * r + 3)})'
        f' (margins 0.5 0.5 0.5 0.5) (span 1 1) (layer "{layer}") {o.id()}'
        ' (effects (font (size 1 1) (thickness 0.15))))' for r in range(2) for c in range(2))
    return (f'(table (column_count 2) {o.id()} (layer "{layer}")'
            f' (border (external yes) (header yes) {stroke(0)}) (separators (rows yes) (cols yes) {stroke(0)})'
            f' (column_widths 4 4) (row_heights 3 3) (cells {cells}))')


def main(folder):
    copper = [(0, "F.Cu", "signal")] + [(2 + 2 * i, f"In{i}.Cu", "signal") for i in range(1, 31)] + [(2, "B.Cu", "signal")]
    o = own.Out(NAME + "-written", 112, 108, copper)
    user = " ".join(f'({37 + 2 * i} "User.{i}" user)' for i in range(1, 46))
    o.head = o.head.replace('(33 "B.Fab" user)', '(33 "B.Fab" user) (21 "Eco1.User" user) (23 "Eco2.User" user) ' + user)

    def drawings(prefix, place):
        out = []
        for row, layer in enumerate(LAYERS):
            for col, (kind, width, fill) in enumerate(COLUMNS):
                out.append(item(o, prefix, kind, width, fill, layer, 4 + STEP * col, 4 + STEP * row, place))
        for col, (kind, width, fill) in enumerate(FORMS):
            out.append(item(o, prefix, kind, width, fill, "F.SilkS", 4 + STEP * col, 4 + STEP * len(LAYERS), place))
        for i, layer in enumerate(MORE):
            x, y = 4 + STEP * (i % 17), 4 + STEP * (len(LAYERS) + 1 + i // 17)
            kind, width, fill = COLUMNS[i % len(COLUMNS)]
            out.append(item(o, prefix, kind, width, fill, layer, x, y, place))
        for col, layer in enumerate(BOXES):
            out.append(text_box(o, prefix, layer, 3 + 8 * col, 89, place))
        return out

    for text in drawings("gr", p):
        o.add(text)
    own.footprint(o, "U1", *PART, 0, "F", drawings("fp", lambda x, y: f"{n(x)} {n(y)}"))
    for col, layer in enumerate(BOXES):
        o.add(table(o, layer, 3 + 10 * col, 98))
    o.save(folder)


BOXES = ["F.Cu", "F.SilkS", "F.Mask", "F.Paste", "Dwgs.User"]

if __name__ == "__main__":
    main(sys.argv[1])
