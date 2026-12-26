#!/usr/bin/env python3
"""Writes a made-up KiCad board with much drawn artwork, to time the drawing budget for areas.

Drawn areas and mask openings have 2,000,000 points together. A border 0.01 mm wide costs 12 points
for each straight piece and the fill 1, so each polygon corner costs 13 points and 150,000 corners
(1,950,000 points) stay under the budget. The polygons are rows of 1,000-corner stars on F.Mask,
side by side, over one copper area.

    python3 scripts/art-budget-board.py 150000 under.kicad_pcb
    python3 scripts/art-budget-board.py 170000 over.kicad_pcb
    time dutchman-electronics read under.kicad_pcb --out under-out
    time dutchman-electronics read over.kicad_pcb --out over-out

The second run has to end with a note that drawn areas were left out. With --pile, every polygon
is drawn in one place, so that their edges pile up: the note then has to say that they cross or
crowd too much, at 200,000 points.
"""

import math
import sys

# The corners of one polygon and the polygons in one row.
CORNERS = 1000
ROW = 15


def star(x: float, y: float) -> str:
    """A star that does not cross itself, about 9 mm across."""
    points = []
    for k in range(CORNERS):
        angle = 2 * math.pi * k / CORNERS
        radius = 4.5 if k % 2 == 0 else 4.3
        points.append(f"(xy {x + radius * math.cos(angle):.4f} {y + radius * math.sin(angle):.4f})")
    return (
        f"(gr_poly (pts {' '.join(points)})\n"
        '(stroke (width 0.01) (type solid)) (fill yes) (layer "F.Mask"))\n'
    )


def rectangle(layer: str, width: float, height: float, rest: str) -> str:
    return f'(gr_rect (start 0 0) (end {width:g} {height:g}) {rest} (layer "{layer}"))\n'


def board(corners: int, pile: bool) -> str:
    stars = corners // CORNERS
    places = [(0 if pile else i % ROW, 0 if pile else i // ROW) for i in range(stars)]
    width, height = 10 * ROW, 10 * max(1, (stars + ROW - 1) // ROW)
    return (
        '(kicad_pcb (version 20241229) (generator "pcbnew") (general (thickness 1.6))\n'
        '(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (25 "Edge.Cuts" user))\n'
        + rectangle("Edge.Cuts", width, height, "(stroke (width 0.05) (type solid)) (fill no)")
        + rectangle("F.Cu", width, height, "(stroke (width 0) (type solid)) (fill yes)")
        + "".join(star(10 * column + 5, 10 * row + 5) for column, row in places)
        + ")\n"
    )


def main(args: list[str]) -> int:
    pile = "--pile" in args
    args = [a for a in args if a != "--pile"]
    if len(args) != 2 or not args[0].isdigit() or not CORNERS <= int(args[0]) <= 1_000_000:
        print(
            "usage: art-budget-board.py CORNERS OUT.kicad_pcb [--pile] (1000 to 1000000 corners)",
            file=sys.stderr,
        )
        return 2
    with open(args[1], "x", encoding="utf-8") as out:
        out.write(board(int(args[0]), pile))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
