"""Writes the boards as text after KiCad's published file format, unsaved by KiCad:
    python3 build_k10_own_cases.py FOLDER
KiCad 10.0.9 then loads and saves each one: kicad-cli pcb upgrade --force NAME.kicad_pcb
Positions below are millimeters from the board's top left corner at page (100, 100), Y down.
"""
import sys
import uuid

TWO = [(0, "F.Cu", "signal"), (2, "B.Cu", "signal")]
FOUR = [(0, "F.Cu", "signal"), (4, "In1.Cu", "signal"), (6, "In2.Cu", "signal"), (2, "B.Cu", "signal")]
REST = [(9, "F.Adhes"), (11, "B.Adhes"), (13, "F.Paste"), (15, "B.Paste"), (5, "F.SilkS"), (7, "B.SilkS"),
        (1, "F.Mask"), (3, "B.Mask"), (17, "Dwgs.User"), (19, "Cmts.User"), (25, "Edge.Cuts"),
        (27, "Margin"), (31, "F.CrtYd"), (29, "B.CrtYd"), (35, "F.Fab"), (33, "B.Fab")]


class Out:
    def __init__(self, name, w, h, copper=TWO, edge=0.1):
        self.name, self.n, self.items = name, 0, []
        self.head = ('(kicad_pcb (version 20260206) (generator "pcbnew") (generator_version "10.0")\n'
                     '(general (thickness 1.6))\n(layers ' +
                     " ".join(f'({i} "{n}" {k})' for i, n, k in copper) + " " +
                     " ".join(f'({i} "{n}" user)' for i, n in REST) + ")\n"
                     "(setup (pad_to_mask_clearance 0))\n")
        self.add(f'(gr_rect (start 100 100) (end {n(100 + w)} {n(100 + h)}) {stroke(edge)} (fill no)'
                 f' (layer "Edge.Cuts") {self.id()})')

    def id(self):
        self.n += 1
        return f'(uuid "{uuid.uuid5(uuid.NAMESPACE_DNS, f"{self.name}-{self.n}")}")'

    def add(self, text):
        self.items.append(text)

    def save(self, folder):
        with open(f"{folder}/{self.name}.kicad_pcb", "w", encoding="utf-8", newline="\n") as f:
            f.write(self.head + "\n".join(self.items) + "\n)\n")


def n(v):
    return f"{v:.6f}".rstrip("0").rstrip(".")


def p(x, y):
    return f"{n(100 + x)} {n(100 + y)}"


def stroke(w):
    return f"(stroke (width {n(w)}) (type solid))"


def pts(points):
    return "(pts " + " ".join(f"(xy {p(*q)})" for q in points) + ")"


def footprint(o, ref, x, y, turn, side, body):
    mirror = " (justify mirror)" if side == "B" else ""
    text = f'(footprint "test:{ref}" (layer "{side}.Cu") {o.id()} (at {p(x, y)} {n(turn)})\n'
    for key, value in (("Reference", ref), ("Value", "test")):
        text += (f'(property "{key}" "{value}" (at 0 0 {n(turn)}) (layer "{side}.Fab") (hide yes) {o.id()}'
                 f' (effects (font (size 1 1) (thickness 0.15)){mirror}))\n')
    o.add(text + "(attr smd)\n" + "\n".join(body) + ")")


def polygons(folder):
    """Filled polygons drawn on copper, with a net and without, on both sides."""
    o = Out("k10-copper-polygons", 40, 20)
    shapes = [("F.Cu", "GND", 0, [(4, 4), (12, 4), (12, 7), (8, 7), (8, 12), (4, 12)]),
              ("F.Cu", None, 0, [(16, 4), (24, 4), (20, 10)]),
              ("B.Cu", "GND", 0.2, [(4, 4), (10, 4), (10, 9), (4, 9)]),
              ("B.Cu", None, 0.3, [(28, 4), (36, 4), (36, 12), (32, 14), (28, 12)])]
    for layer, net, width, points in shapes:
        net = f' (net "{net}")' if net else ""
        o.add(f'(gr_poly {pts(points)} {stroke(width)} (fill yes) (layer "{layer}"){net} {o.id()})')
    o.save(folder)


def zero(folder):
    """Strokes without a width, without a length, and without both, on each kind of layer."""
    o = Out("k10-zero-strokes", 50, 44)
    for row, layer in enumerate(["F.Cu", "F.SilkS", "F.Mask", "F.Paste", "Cmts.User", "Edge.Cuts"]):
        y = 4 + 4 * row
        tail = f'(layer "{layer}")'
        for x, length, width in ((4, 4, 0), (12, 0, 0.4), (16, 0, 0)):
            o.add(f'(gr_line (start {p(x, y)}) (end {p(x + length, y)}) {stroke(width)} {tail} {o.id()})')
        # a quarter circle of radius 2 about (22, y + 1), then an arc whose three points are one
        m = 2 ** 0.5
        o.add(f'(gr_arc (start {p(24, y + 1)}) (mid {p(22 + m, y + 1 - m)}) (end {p(22, y - 1)}) {stroke(0)} {tail} {o.id()})')
        if layer != "Edge.Cuts":
            o.add(f'(gr_arc (start {p(28, y)}) (mid {p(28, y)}) (end {p(28, y)}) {stroke(0.4)} {tail} {o.id()})')
        o.add(f'(gr_circle (center {p(34, y)}) (end {p(35.5, y)}) {stroke(0)} (fill no) {tail} {o.id()})')
        o.add(f'(gr_rect (start {p(40, y - 1)}) (end {p(44, y + 1)}) {stroke(0)} (fill no) {tail} {o.id()})')
    for row, layer in enumerate(["F.Cu", "B.Cu"]):
        y = 32 + 6 * row
        for x, length, width in ((4, 4, 0), (12, 0, 0.4), (16, 0, 0)):
            o.add(f'(segment (start {p(x, y)}) (end {p(x + length, y)}) (width {n(width)}) (layer "{layer}") (net "A") {o.id()})')
        m = 2 ** 0.5
        o.add(f'(arc (start {p(24, y + 1)}) (mid {p(22 + m, y + 1 - m)}) (end {p(22, y - 1)}) (width 0) (layer "{layer}") (net "A") {o.id()})')
        o.add(f'(arc (start {p(28, y)}) (mid {p(28, y)}) (end {p(28, y)}) (width 0.4) (layer "{layer}") (net "A") {o.id()})')
    o.save(folder)


def rules(folder):
    """Copper and holes on either side of three custom rules."""
    o = Out("k10-custom-rules", 30, 20)
    for x, y, size, drill in ((6, 6, 0.9, 0.4), (6.65, 6, 0.9, 0.4), (14, 6, 0.9, 0.4), (14.75, 6, 0.9, 0.4),
                              (6, 12, 0.6, 0.4), (14, 12, 0.76, 0.4)):
        o.add(f'(via (at {p(x, y)}) (size {n(size)}) (drill {n(drill)}) (layers "F.Cu" "B.Cu") (net "A") {o.id()})')
    # from the board edge at x = 30 to the edge of the copper: 0.4 and 0.6
    for y, gap in ((4, 0.4), (12, 0.6)):
        x = 30 - gap - 0.1
        o.add(f'(segment (start {p(x, y)}) (end {p(x, y + 4)}) (width 0.2) (layer "F.Cu") (net "A") {o.id()})')
    o.save(folder)
    with open(f"{folder}/k10-custom-rules.kicad_dru", "w", encoding="utf-8", newline="\n") as f:
        f.write('(version 1)\n'
                '(rule "holes apart"\n\t(constraint hole_to_hole (min 0.3mm)))\n'
                '(rule "ring"\n\t(constraint annular_width (min 0.15mm)))\n'
                '(rule "edge"\n\t(constraint edge_clearance (min 0.5mm)))\n')


KINDS = ["tracks", "vias", "pads", "copperpour", "footprints"]


def keepouts(folder):
    """One restriction for each rule area: on one layer, on all, and in a footprint."""
    o = Out("k10-keepouts", 50, 40, FOUR)

    def area(kind, layers, points, name):
        rules = " ".join(f"({k} {'not_allowed' if k == kind else 'allowed'})" for k in KINDS)
        return (f'(zone (layers {layers}) {o.id()} (hatch edge 0.5) (connect_pads (clearance 0))'
                f' (min_thickness 0.25) (keepout {rules}) (fill (thermal_gap 0.5) (thermal_bridge_width 0.5))'
                f' (polygon {pts(points)}))')

    for i, kind in enumerate(KINDS):
        x = 4 + 9 * i
        box = [(x, 4), (x + 6, 4), (x + 6, 10), (x, 10)]
        o.add(area(kind, '"In1.Cu"', box, kind))
        o.add(area(kind, '"F.Cu" "In1.Cu" "In2.Cu" "B.Cu"', [(a, b + 11) for a, b in box], kind))
    # U1 is turned 90 degrees at (25, 32); a zone in a footprint has board coordinates
    body = [area(kind, '"B.Cu"', [(4 + 9 * i, 28), (10 + 9 * i, 28), (7 + 9 * i, 36)], kind)
            for i, kind in enumerate(KINDS)]
    footprint(o, "U1", 25, 32, 90, "F", body)
    o.save(folder)


# name, shape word, extra tokens
SHAPES = [
    ("circle", "circle", (2.4, 2.4), ""),
    ("oval", "oval", (3, 2), ""),
    ("rect", "rect", (3, 2), ""),
    ("roundrect", "roundrect", (3, 2), "(roundrect_rratio 0.25)"),
    ("chamfer", "roundrect", (3, 2), "(roundrect_rratio 0.1) (chamfer_ratio 0.2) (chamfer top_left bottom_right)"),
    ("trapezoid", "trapezoid", (3, 2), "(rect_delta 0.6 0)"),
    ("custom", "custom", (2, 2), "(options (clearance outline) (anchor rect)) (primitives (gr_poly (pts (xy -1 -1)"
     " (xy 1.8 -1) (xy 1.8 0.5) (xy 1 1) (xy -1 1)) (width 0) (fill yes)))"),
]
HOLES = [("smd", ""), ("thru_hole", "(drill 0.8)"), ("thru_hole", "(drill oval 1.2 0.6)"),
         ("np_thru_hole", "(drill 0.8)"), ("np_thru_hole", "(drill oval 1.2 0.6)")]


def pad(o, number, kind, shape, x, y, turn, size, drill, layers, more):
    return (f'(pad "{number}" {kind} {shape} (at {n(x)} {n(y)} {n(turn)}) (size {n(size[0])} {n(size[1])})'
            f' {drill} (layers {layers}) {more} {o.id()})')


def pad_kinds(folder):
    """Every pad shape with every kind of hole, then every shape on the front and on the back only."""
    o = Out("k10-pad-kinds", 50, 50)
    body = []
    for row, (kind, drill) in enumerate(HOLES):
        for col, (_, shape, size, more) in enumerate(SHAPES):
            number = "" if kind == "np_thru_hole" else f"{row + 1}{'ABCDEFG'[col]}"
            layers = '"F.Cu" "F.Mask" "F.Paste"' if kind == "smd" else '"*.Cu" "*.Mask"'
            body.append(pad(o, number, kind, shape, 6 * col, 6 * row, 0, size, drill, layers, more))
    # U1 lies at the first pad
    footprint(o, "U1", 7, 5, 0, "F", body)
    # surface pads of a front part on the back copper only
    body = [pad(o, f"B{'ABCDEFG'[c]}", "smd", s, 6 * c, 0, 30, size, "", '"B.Cu" "B.Mask" "B.Paste"', more)
            for c, (_, s, size, more) in enumerate(SHAPES)]
    # a plated hole with copper on one side only
    body.append(pad(o, "F", "thru_hole", "roundrect", 0, 5, 0, (3, 2), "(drill 0.8)", '"F.Cu" "F.Mask"', SHAPES[3][3]))
    body.append(pad(o, "B", "thru_hole", "roundrect", 6, 5, 0, (3, 2), "(drill 0.8)", '"B.Cu" "B.Mask"', SHAPES[3][3]))
    footprint(o, "U2", 7, 35, 0, "F", body)
    # a part on the back, turned 20 degrees: its pads are mirrored
    body = [pad(o, str(c + 1), "smd", s, 5 * c - 10, 0, 20, size, "", '"B.Cu" "B.Mask" "B.Paste"', more)
            for c, (_, s, size, more) in enumerate(SHAPES[3:])]
    footprint(o, "U3", 34, 42, 20, "B", body)
    o.save(folder)


SETTINGS = ["(solder_mask_margin 0.1)", "(solder_paste_margin -0.05)", "(solder_paste_margin_ratio -0.1)",
            "(solder_paste_margin -0.05) (solder_paste_margin_ratio -0.1)", "(clearance 0.3)",
            "(zone_connect 1)", "(thermal_gap 0.35)", "(thermal_bridge_width 0.45)", "(thermal_bridge_angle 45)",
            "(zone_connect 1) (thermal_bridge_width 0.45) (thermal_gap 0.35)"]


def pad_settings(folder):
    """One pad setting at a time, on the front and on the back."""
    o = Out("k10-pad-settings", 50, 20)
    for ref, y, side in (("U1", 6, "F"), ("U2", 14, "B")):
        layers = f'"{side}.Cu" "{side}.Mask" "{side}.Paste"'
        body = [pad(o, i + 1, "smd", "roundrect", 4.5 * i, 0, 0, (3, 2), "", layers, "(roundrect_rratio 0.25) " + s)
                for i, s in enumerate(SETTINGS)]
        footprint(o, ref, 4.5, y, 0, side, body)
    o.save(folder)


def flags(name, front, back):
    return f"({name} (front {'yes' if front else 'no'}) (back {'yes' if back else 'no'}))"


def vias(folder):
    """Blind, buried, and micro vias, and each protection on one side and on both."""
    o = Out("k10-via-protection", 50, 30, FOUR)

    def via(x, y, word="", span=("F.Cu", "B.Cu"), size=0.8, drill=0.4, more=""):
        o.add(f'(via {word} (at {p(x, y)}) (size {n(size)}) (drill {n(drill)}) (layers "{span[0]}" "{span[1]}")'
              f' {more} (net "A") {o.id()})')

    via(5, 5, "blind", ("F.Cu", "In1.Cu"))
    via(11, 5, "blind", ("In2.Cu", "B.Cu"))
    via(17, 5, "buried", ("In1.Cu", "In2.Cu"))
    via(23, 5, "micro", ("F.Cu", "In1.Cu"), 0.3, 0.1)
    via(29, 5, "micro", ("In2.Cu", "B.Cu"), 0.3, 0.1)
    via(35, 5)
    for row, name in enumerate(["tenting", "covering", "plugging"]):
        for col, (front, back) in enumerate([(1, 0), (0, 1), (1, 1), (0, 0)]):
            via(5 + 6 * col, 11 + 6 * row, more=flags(name, front, back))
    for row, name in enumerate(["filling", "capping"]):
        for col, word in enumerate(["yes", "no"]):
            via(29 + 6 * col, 11 + 6 * row, more=f"({name} {word})")
    via(29, 23, more="(capping yes) (filling yes)")
    o.save(folder)


def main(folder):
    for make in (polygons, zero, rules, keepouts, pad_kinds, pad_settings, vias):
        make(folder)


if __name__ == "__main__":
    main(sys.argv[1])
