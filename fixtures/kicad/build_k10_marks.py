"""Writes the unsaved k10-marks board. KiCad then loads and saves it:

    python3 build_k10_marks.py k10-marks.kicad_pcb
    kicad-cli pcb upgrade --force k10-marks.kicad_pcb
"""

import sys


def ident(number):
    return f'(uuid "6d61726b-7300-4000-8000-{number:012d}")'


def xy(x, y):
    return f"{100 + x} {100 + y}"


def stroke(width):
    return f"(stroke (width {width}) (type solid))"


def pad(number, x, net, identity):
    return (
        f'(pad "{number}" smd rect (at {x} 0) (size 1 1.2) (layers "F.Cu" "F.Mask" "F.Paste")'
        f' (net "{net}") {ident(identity)})'
    )


def prop(name, value, layer, hidden, identity):
    hide = "(hide yes) " if hidden else ""
    return (
        f'(property "{name}" "{value}" (at 0 -2 0) (layer "{layer}") {hide}{ident(identity)}'
        " (effects (font (size 1 1) (thickness 0.15))))"
    )


def part(index, reference, x, y, words, extra="", body=None):
    base = index * 100
    if body is None:
        body = pad(1, -1, "A", base + 1) + pad(2, 1, "B", base + 2)
    return (
        f'(footprint "marks:{reference}" (layer "F.Cu") {ident(base)} (at {xy(x, y)}) {extra}\n'
        + prop("Reference", reference, "F.SilkS", False, base + 3)
        + prop("Value", f"V{index}", "F.Fab", True, base + 4)
        + (f"(attr {words})\n" if words else "")
        + body
        + ")\n"
    )


def main(path):
    parts = [
        ("R1", 6, 6, "smd"),
        ("R2", 14, 6, "smd exclude_from_bom"),
        ("R3", 22, 6, "smd exclude_from_pos_files"),
        ("R4", 30, 6, "smd board_only"),
        ("R5", 6, 12, "smd dnp"),
        ("R6", 14, 12, "smd allow_missing_courtyard"),
        ("R7", 22, 12, "smd allow_soldermask_bridges"),
        (
            "R8",
            30,
            12,
            "smd board_only exclude_from_pos_files exclude_from_bom allow_missing_courtyard dnp",
        ),
    ]
    out = [
        '(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0")\n'
        "(general (thickness 1.6))\n"
        '(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (13 "F.Paste" user) (15 "B.Paste" user)'
        ' (5 "F.SilkS" user) (7 "B.SilkS" user) (1 "F.Mask" user) (3 "B.Mask" user)'
        ' (25 "Edge.Cuts" user) (31 "F.CrtYd" user) (35 "F.Fab" user))\n'
    ]
    for index, (reference, x, y, words) in enumerate(parts, 1):
        out.append(part(index, reference, x, y, words))
    out.append(part(9, "J1", 38, 6, "smd", "(locked yes)"))
    # A net tie: two pads of two nets that a copper shape of the footprint joins.
    tie = (
        '(net_tie_pad_groups "1,2")\n'
        + pad(1, -1, "A", 1001)
        + pad(2, 1, "B", 1002)
        + "(fp_poly (pts (xy -1 -0.25) (xy 1 -0.25) (xy 1 0.25) (xy -1 0.25))"
        f' {stroke(0)} (fill yes) (layer "F.Cu") {ident(1005)})'
    )
    out.append(part(10, "NT1", 38, 12, "smd exclude_from_bom", body=tie))
    out.append(
        f'(gr_rect (start {xy(0, 0)}) (end {xy(44, 36)}) {stroke(0.1)} (fill no)'
        f' (layer "Edge.Cuts") {ident(2000)})\n'
        f'(gr_line (start {xy(4, 30)}) (end {xy(12, 30)}) (locked yes) {stroke(0.2)}'
        f' (layer "F.SilkS") {ident(2001)})\n'
        f'(gr_line (start {xy(4, 32)}) (end {xy(12, 32)}) {stroke(0.2)}'
        f' (layer "F.SilkS") {ident(2002)})\n'
        f'(gr_text "LOCKED" (locked yes) (at {xy(20, 31)} 0) (layer "F.SilkS") {ident(2003)}'
        " (effects (font (size 1 1) (thickness 0.15))))\n"
        f'(segment (start {xy(4, 20)}) (end {xy(14, 20)}) (width 0.3) (locked yes)'
        f' (layer "F.Cu") (net "A") {ident(3001)})\n'
        f'(arc (start {xy(14, 20)}) (mid {xy(16, 21)}) (end {xy(18, 20)}) (width 0.3)'
        f' (locked yes) (layer "F.Cu") (net "A") {ident(3002)})\n'
        f'(segment (start {xy(18, 20)}) (end {xy(24, 20)}) (width 0.3)'
        f' (layer "F.Cu") (net "A") {ident(3003)})\n'
        f'(via (at {xy(24, 20)}) (size 0.8) (drill 0.4) (layers "F.Cu" "B.Cu") (locked yes)'
        f' (net "A") {ident(3004)})\n'
        f'(zone (net "B") (locked yes) (layer "B.Cu") {ident(4001)} (name "plane")'
        " (hatch edge 0.5) (connect_pads (clearance 0.3)) (min_thickness 0.2)"
        " (fill (thermal_gap 0.5) (thermal_bridge_width 0.5))"
        f" (polygon (pts (xy {xy(28, 18)}) (xy {xy(40, 18)}) (xy {xy(40, 26)})"
        f" (xy {xy(28, 26)}))))\n"
    )
    # A locked group with a footprint, copper, a drawing and a group inside it.
    out.append(
        f'(group "Power" {ident(5001)} (locked yes) (members'
        ' "6d61726b-7300-4000-8000-000000000100"'
        ' "6d61726b-7300-4000-8000-000000003003"'
        ' "6d61726b-7300-4000-8000-000000003004"'
        ' "6d61726b-7300-4000-8000-000000002002"'
        ' "6d61726b-7300-4000-8000-000000005002"))\n'
        f'(group "Inner" {ident(5002)} (members'
        ' "6d61726b-7300-4000-8000-000000000200"'
        ' "6d61726b-7300-4000-8000-000000000300"))\n'
    )
    out.append(")\n")
    with open(path, "w", encoding="ascii", newline="\n") as file:
        file.write("".join(out))


if __name__ == "__main__":
    main(sys.argv[1])
