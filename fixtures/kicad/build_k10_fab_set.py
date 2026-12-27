"""Writes k10-fab-set.kicad_pcb, our board for the files that lie beside a Gerber set: the
IPC-D-356 netlist and the placement file. It writes the board as text and imports nothing of KiCad.

    python3 fixtures/kicad/build_k10_fab_set.py OUT.kicad_pcb [VARIANT]

Each VARIANT differs from the plain board in one thing, so that comparing two exports shows which
column holds it: renamed, moved, via, short-names, long-ref, long-pin. The exports themselves are made
by export_k10_fab_set.sh.
"""

import sys
import uuid

LAYERS = """(0 "F.Cu" signal) (2 "B.Cu" signal) (9 "F.Adhes" user "F.Adhesive")
(11 "B.Adhes" user "B.Adhesive") (13 "F.Paste" user) (15 "B.Paste" user)
(5 "F.SilkS" user "F.Silkscreen") (7 "B.SilkS" user "B.Silkscreen") (1 "F.Mask" user)
(3 "B.Mask" user) (17 "Dwgs.User" user "User.Drawings") (19 "Cmts.User" user "User.Comments")
(25 "Edge.Cuts" user) (27 "Margin" user) (31 "F.CrtYd" user "F.Courtyard")
(29 "B.CrtYd" user "B.Courtyard") (35 "F.Fab" user) (33 "B.Fab" user) (39 "User.1" user)"""

LONG = "/Power stage/SUPPLY_24V_FILTERED"
variant = sys.argv[2] if len(sys.argv) > 2 else ""
count = 0


def uid():
    """The same identifiers on every run, so two variants differ only where they should."""
    global count
    count += 1
    return f'(uuid "{uuid.uuid5(uuid.NAMESPACE_URL, f"k10-fab-set/{count}")}")'


def text(name, value, layer):
    return (
        f'(property "{name}" "{value}" (at 0 0 0) (layer "{layer}") (hide yes) {uid()} '
        "(effects (font (size 1 1) (thickness 0.15))))"
    )


def box(layer, w, h):
    return (
        f"(fp_rect (start {-w / 2} {-h / 2}) (end {w / 2} {h / 2}) "
        f'(stroke (width 0.05) (type solid)) (fill no) (layer "{layer}") {uid()})'
    )


def part(ref, value, name, x, y, turn, bottom, pads, w, h, attr="smd"):
    side = "B" if bottom else "F"
    glue = (
        f"(fp_circle (center 0 0) (end 0.2 0) (stroke (width 0) (type solid)) (fill yes) "
        f'(layer "{side}.Adhes") {uid()})'
    )
    return "\n".join(
        [
            f'(footprint "fab:{name}" (layer "{side}.Cu") {uid()} (at {x} {y} {turn})',
            text("Reference", ref, f"{side}.SilkS"),
            text("Value", value, f"{side}.Fab"),
            f"(attr {attr})",
            box(f"{side}.Fab", w, h),
            box(f"{side}.CrtYd", w + 0.5, h + 0.5),
            glue,
            *pads,
            ")",
        ]
    )


def smd(number, x, net, turn, bottom, y=0.0):
    side = "B" if bottom else "F"
    net = f'(net "{net}")' if net else ""
    return (
        f'(pad "{number}" smd rect (at {x} {y} {turn}) (size 0.8 0.9) '
        f'(layers "{side}.Cu" "{side}.Mask" "{side}.Paste") {net} {uid()})'
    )


def through(number, x, net, drill="1", size="1.8 1.8", shape="circle"):
    net = f'(net "{net}")' if net else ""
    return (
        f'(pad "{number}" thru_hole {shape} (at {x} 0) (size {size}) (drill {drill}) '
        f'(layers "*.Cu" "*.Mask") {net} {uid()})'
    )


def track(x1, y1, x2, y2, net, layer="F.Cu"):
    return (
        f"(segment (start {x1} {y1}) (end {x2} {y2}) (width 0.25) "
        f'(layer "{layer}") (net "{net}") {uid()})'
    )


def via(x, y, net):
    return (
        f'(via (at {x} {y}) (size 0.8) (drill 0.4) (layers "F.Cu" "B.Cu") (net "{net}") {uid()})'
    )


sig = {"renamed": "ALERT", "short-names": "S"}.get(variant, "SIG")
long_net = "V24" if variant == "short-names" else LONG
moved = 1.0 if variant == "moved" else 0.0
ref = "R1_LONGNAME" if variant == "long-ref" else "R1"
pin = "ANODE1" if variant == "long-pin" else "1"

out = [
    '(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0")',
    "(general (thickness 1.6) (legacy_teardrops no))",
    '(paper "A4")',
    f"(layers {LAYERS})",
    "(setup (pad_to_mask_clearance 0) (allow_soldermask_bridges_in_footprints no) "
    "(tenting (front yes) (back yes)) (aux_axis_origin 100 130))",
    part(ref, "10k", "R_0603", 110, 110, 0, False,
         [smd(pin, -0.8 - moved, "VCC", 0, False), smd("2", 0.8, sig, 0, False)], 1.6, 0.8),
    part("R2", "4k7", "R_0603", 120, 110, 30, True,
         [smd("1", -0.8, sig, 30, True), smd("2", 0.8, "GND", 30, True)], 1.6, 0.8),
    part("C1", "100n, X7R", "C 0603", 110, 120, 90, False,
         [smd("1", -0.8, "VCC", 90, False), smd("2", 0.8, "GND", 90, False)], 1.6, 0.8),
    part("D1", "", "SOT", 120, 120, -45, True,
         [smd("A", -1, long_net, -45, True), smd("K", 1, "GND", -45, True),
          smd("3", 0, "", -45, True, 1.5)], 3, 4),
    part("J1", "PIN", "Header", 130, 110, 0, False,
         [through("1", 0, "VCC"), through("2", 2.54, "GND"), through("3", 5.08, "")], 9, 3,
         "through_hole"),
    part("J2", "DC", "Jack", 140, 120, 0, False,
         [through("1", 0, long_net, "oval 1 2", "2 3", "oval")], 4, 4, "through_hole"),
    f'(footprint "fab:Hole" (layer "F.Cu") {uid()} (at 146 104)',
    text("Reference", "H1", "F.SilkS"),
    text("Value", "", "F.Fab"),
    "(attr exclude_from_pos_files exclude_from_bom)",
    f'(pad "" np_thru_hole circle (at 0 0) (size 3.2 3.2) (drill 3.2) (layers "*.Cu" "*.Mask") {uid()})',
    ")",
    '(gr_rect (start 100 100) (end 150 130) (stroke (width 0.1) (type solid)) (fill no) '
    f'(layer "Edge.Cuts") {uid()})',
    '(gr_rect (start 101 101) (end 149 129) (stroke (width 0.1) (type solid)) (fill no) '
    f'(layer "User.1") {uid()})',
    '(gr_line (start 102 128) (end 112 128) (stroke (width 0.2) (type solid)) '
    f'(layer "Cmts.User") {uid()})',
    '(gr_line (start 102 126) (end 112 126) (stroke (width 0.2) (type solid)) '
    f'(layer "F.SilkS") {uid()})',
    # SIG: R1.2 to a via, then on the bottom to R2.1 (at 119.3072, 110.4 once turned over).
    track(110.8, 110, 114, 110, sig),
    via(114, 110, sig),
    # VCC: R1.1, C1.1 and J1.1.
    track(109.2, 110, 109.2, 114, "VCC"),
    track(109.2, 114, 130, 114, "VCC"),
    track(130, 114, 130, 110, "VCC"),
]
if variant == "via":
    out.append(via(116, 126, sig))
out.append(")")

with open(sys.argv[1], "w", encoding="utf-8", newline="\n") as f:
    f.write("\n".join(out) + "\n")
