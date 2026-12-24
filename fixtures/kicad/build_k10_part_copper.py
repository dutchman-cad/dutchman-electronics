"""Writes the unsaved k10-part-copper board. KiCad then loads and saves it:

    python3 build_k10_part_copper.py k10-part-copper.kicad_pcb
    kicad-cli pcb upgrade --force k10-part-copper.kicad_pcb
"""

import sys


def ident(number):
    return f'(uuid "70617274-6375-4000-8000-{number:012d}")'


def stroke(width):
    return f"(stroke (width {width}) (type solid))"


def pad(number, x, net, side, identity):
    return (
        f'(pad "{number}" smd rect (at {x} 0 {{turn}}) (size 1 1)'
        f' (layers "{side}.Cu" "{side}.Mask" "{side}.Paste") (net "{net}") {ident(identity)})'
    )


def prop(name, value, layer, mirror, identity):
    justify = " (justify mirror)" if mirror else ""
    hide = "(hide yes) " if name == "Value" else ""
    return (
        f'(property "{name}" "{value}" (at 0 -4 0) (layer "{layer}") {hide}{ident(identity)}'
        f" (effects (font (size 1 1) (thickness 0.15)){justify}))"
    )


def part(index, reference, x, turn, side):
    base = index * 100
    mirror = side == "B"
    corners = "(pts (xy -1 1) (xy 2 1) (xy 2 2) (xy 0 2) (xy 0 3) (xy -1 3))"
    mask = "(pts (xy -1 -1) (xy 1 -1) (xy -1 0.5))"
    return (
        f'(footprint "part-copper:{reference}" (layer "{side}.Cu") {ident(base)}'
        f" (at {x} 110 {turn})\n"
        + prop("Reference", reference, f"{side}.SilkS", mirror, base + 1)
        + prop("Value", f"V{index}", f"{side}.Fab", mirror, base + 2)
        + "(attr smd)\n"
        + f'(fp_poly {corners} {stroke(0)} (fill yes) (layer "{side}.Cu") {ident(base + 3)})\n'
        + f'(fp_line (start -2 -2) (end 3 -2) {stroke(0.25)} (layer "{side}.Cu")'
        + f' (net "A") {ident(base + 4)})\n'
        + f'(fp_poly {mask} {stroke(0)} (fill yes) (layer "{side}.Mask") {ident(base + 5)})\n'
        + pad(1, -3, "A", side, base + 6).format(turn=turn)
        + "\n"
        + pad(2, 3, "B", side, base + 7).format(turn=turn)
        + ")\n"
    )


def main(path):
    out = [
        '(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0")\n'
        "(general (thickness 1.6))\n"
        '(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (13 "F.Paste" user) (15 "B.Paste" user)'
        ' (5 "F.SilkS" user) (7 "B.SilkS" user) (1 "F.Mask" user) (3 "B.Mask" user)'
        ' (25 "Edge.Cuts" user) (35 "F.Fab" user) (33 "B.Fab" user))\n',
        part(1, "U1", 110, 90, "F"),
        part(2, "U2", 126, 30, "B"),
        f"(gr_rect (start 100 100) (end 136 120) {stroke(0.1)} (fill no)"
        f' (layer "Edge.Cuts") {ident(900)}))\n',
    ]
    with open(path, "w", encoding="utf-8", newline="\n") as board:
        board.write("".join(out))


if __name__ == "__main__":
    main(sys.argv[1])
