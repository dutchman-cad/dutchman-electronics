#!/usr/bin/env python3
"""Writes a made-up KiCad board that spends the work limit of a conversion, to time it.

A conversion to KiCad or Circuit JSON stops at 2,000,000,000 units of work. This board's outline is
a comb of long, thin teeth: it does not cross itself, but telling that compares almost every edge
with every other one, one unit for each pair. That is about 7 times the square of the number of
teeth, so 16,000 teeth (about 1,800,000,000 units in one look) stay under the limit and 18,000
teeth (about 2,270,000,000) reach it.

    python3 scripts/work-limit-board.py 16000 under.kicad_pcb
    python3 scripts/work-limit-board.py 18000 over.kicad_pcb
    time dutchman-electronics convert under.kicad_pcb --to kicad --out under-out.kicad_pcb
    time dutchman-electronics convert over.kicad_pcb --to kicad --out over-out.kicad_pcb

The second run has to end with the refusal that names max_work_units. Each step of a conversion
counts its own work, so the run under the limit can take several times as long as that one.
"""

import sys

# The distance between the edges of a tooth and between two teeth, and how far a tooth reaches, mm.
GAP = 0.01
REACH = 100


def board(teeth: int) -> str:
    points = [(0.0, 0.0)]
    for tooth in range(teeth):
        low, high = 2 * tooth * GAP, (2 * tooth + 1) * GAP
        points += [(REACH, low), (REACH, high), (1, high), (1, high + GAP)]
    points.append((0.0, 2 * teeth * GAP))
    corners = "".join(f"(xy {x:g} {y:.2f})\n" for x, y in points)
    return (
        '(kicad_pcb (version 20241229) (generator "pcbnew") (general (thickness 1.6))\n'
        '(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))\n'
        f"(gr_poly (pts\n{corners})\n"
        '(stroke (width 0.05) (type solid)) (fill no) (layer "Edge.Cuts")))\n'
    )


def main(args: list[str]) -> int:
    if len(args) != 2 or not args[0].isdigit() or not 1 <= int(args[0]) <= 100_000:
        print("usage: work-limit-board.py TEETH OUT.kicad_pcb (1 to 100000 teeth)", file=sys.stderr)
        return 2
    with open(args[1], "x", encoding="utf-8") as out:
        out.write(board(int(args[0])))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
