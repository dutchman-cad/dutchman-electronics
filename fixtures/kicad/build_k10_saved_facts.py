"""Builds the KiCad 10 boards that settle four facts: which thickness counts, footprint mask and
paste margins, arcs in a zone's fill, and a round drill with an offset.

Run it with KiCad 10.0.9's own Python inside the pinned image:
`python3 build_k10_saved_facts.py OUTPUT_FOLDER`. The text below follows KiCad's published
file-format documentation; KiCad then loads each board and saves it (pcbnew LoadBoard and
SaveBoard), so the committed file is KiCad's own writing. The zones are filled and the footprints
turned and flipped with KiCad's scripting. Positions are millimeters from the board's top left
corner at page position (100, 100), Y down.
"""
import os
import sys

import pcbnew
from pcbnew import FromMM, VECTOR2I

OUT = sys.argv[1] if len(sys.argv) > 1 else "."
X0, Y0 = 100.0, 100.0

LAYERS = """(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user)
  (13 "F.Paste" user) (15 "B.Paste" user) (25 "Edge.Cuts" user))"""


def page(x, y):
    return "%g %g" % (X0 + x, Y0 + y)


def board(body, width, height, thickness=1.6, setup="(pad_to_mask_clearance 0)", nets=""):
    return (
        '(kicad_pcb (version 20241229) (generator "pcbnew") (generator_version "9.0")\n'
        "(general (thickness %g))\n(paper \"A4\")\n%s\n(setup %s)\n%s\n"
        '(gr_rect (start %s) (end %s) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))\n'
        "%s)\n" % (thickness, LAYERS, setup, nets, page(0, 0), page(width, height), body)
    )


def footprint(ref, x, y, inside):
    return (
        '(footprint "test:%s" (layer "F.Cu") (at %s)\n'
        '(property "Reference" "%s" (at 0 -4) (layer "F.Cu") (hide yes))\n%s)\n'
        % (ref, page(x, y), ref, inside)
    )


def save(name, text):
    path = os.path.join(OUT, name + ".kicad_pcb")
    with open(path, "w") as f:
        f.write(text)
    b = pcbnew.LoadBoard(path)
    b.Save(path)
    return path


# The stack-up adds up to more (2.0) and to less (1.2) than the general thickness (1.6).
def stack(dielectric):
    return """(stackup
  (layer "F.Mask" (type "Top Solder Mask") (thickness 0.01))
  (layer "F.Cu" (type "copper") (thickness 0.035))
  (layer "dielectric 1" (type "core") (thickness %g) (material "FR4") (epsilon_r 4.5) (loss_tangent 0.02))
  (layer "B.Cu" (type "copper") (thickness 0.035))
  (layer "B.Mask" (type "Bottom Solder Mask") (thickness 0.01))
  (copper_finish "None") (dielectric_constraints no))
  (pad_to_mask_clearance 0)""" % dielectric


save("k10-stack-over", board("", 30, 20, setup=stack(1.91)))
save("k10-stack-under", board("", 30, 20, setup=stack(1.11)))


# Mask and paste margins of a footprint and of its pads.
def smd(number, x, own):
    return (
        '(pad "%s" smd rect (at %g 0) (size 2 1) (layers "F.Cu" "F.Mask" "F.Paste") %s)\n'
        % (number, x, own)
    )


def margins(ref, y, mask, paste):
    own = ""
    if mask is not None:
        own += "(solder_mask_margin %g) (solder_paste_margin %g)\n" % (mask, paste)
    pads = smd("1", 0, "")
    pads += smd("2", 5, "(solder_mask_margin 0.25) (solder_paste_margin -0.2)")
    pads += smd("3", 10, "(solder_mask_margin 0) (solder_paste_margin 0)")
    pads += smd("4", 15, "(solder_mask_margin -0.08) (solder_paste_margin 0.12)")
    return footprint(ref, 5, y, own + pads)


save(
    "k10-footprint-margins",
    board(
        margins("U1", 5, 0.1, -0.1)
        + margins("U2", 10, 0, 0)
        + margins("U3", 15, -0.06, 0.07)
        + margins("U4", 20, None, None),
        30,
        25,
        setup="(pad_to_mask_clearance 0.04) (pad_to_paste_clearance -0.03)",
    ),
)


# Zones whose outlines are round or rounded, filled by KiCad.
def zone(name, net, polygon, fill=""):
    return (
        '(zone (net %d) (net_name "%s") (layer "F.Cu") (name "%s") (hatch edge 0.5)\n'
        "(connect_pads (clearance 0.3)) (min_thickness 0.2) (filled_areas_thickness no)\n"
        "(fill yes (thermal_gap 0.3) (thermal_bridge_width 0.3) %s)\n(polygon (pts %s)))\n"
        % (net, "GND", name, fill, polygon)
    )


def arc(a, m, b):
    return "(arc (start %s) (mid %s) (end %s))" % (page(*a), page(*m), page(*b))


def rect(x0, y0, x1, y1):
    return " ".join("(xy %s)" % page(*q) for q in ((x0, y0), (x1, y0), (x1, y1), (x0, y1)))


circle = arc((4, 10), (10, 4), (16, 10)) + arc((16, 10), (10, 16), (4, 10))
body = zone("round", 1, circle)
body += zone("fillet", 1, rect(20, 4, 32, 16), "(smoothing fillet) (radius 3)")
body += zone("hole", 1, rect(36, 4, 48, 16))
body += footprint(
    "P1", 42, 10, '(pad "1" smd circle (at 0 0) (size 3 3) (layers "F.Cu") (net 2 "A"))\n'
)
path = save(
    "k10-zone-arcs",
    board(body, 52, 20, nets='(net 0 "") (net 1 "GND") (net 2 "A")'),
)
b = pcbnew.LoadBoard(path)
pcbnew.ZONE_FILLER(b).Fill(b.Zones())
b.Save(path)


# Round drills whose pad copper is set off from the hole.
def thru(number, x, shape, size, offset, angle=0):
    return (
        '(pad "%s" thru_hole %s (at %g 0 %g) (size %s) (drill 0.8 (offset %s))'
        ' (layers "*.Cu" "*.Mask") (remove_unused_layers no))\n'
        % (number, shape, x, angle, size, offset)
    )


def offsets(ref, x, y):
    return footprint(
        ref,
        x,
        y,
        thru("1", 0, "rect", "3 2", "0.5 0.3")
        + thru("2", 6, "circle", "2 2", "0.4 0")
        + thru("3", 12, "oval", "3 1.8", "0 -0.4", 90),
    )


path = save(
    "k10-round-drill-offset",
    board(offsets("U1", 8, 6) + offsets("U2", 8, 16) + offsets("U3", 8, 30), 30, 40),
)
b = pcbnew.LoadBoard(path)
for fp in b.GetFootprints():
    if fp.GetReference() == "U3":
        fp.Flip(fp.GetPosition(), False)
    if fp.GetReference() in ("U2", "U3"):
        fp.SetOrientationDegrees(30)
b.Save(path)
