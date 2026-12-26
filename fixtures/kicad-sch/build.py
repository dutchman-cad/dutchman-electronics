#!/usr/bin/env python3
"""Writes the test schematics of crates/kicad-sch. Usage: build.py FOLDER

`run.sh` calls it, and then KiCad to save one schematic itself and to export every netlist.
Our own schematics, released under CC0 1.0: each one tries the rules its name says.
"""
import pathlib
import re
import sys

from schematic import Sheet, Symbol, pin, power, resistor

OUT = pathlib.Path(sys.argv[1])
R = resistor()
VCC, GND, AAA, ZZZ = power("VCC"), power("GND"), power("AAA"), power("ZZZ")
LOCAL = power("LOC", "(power local)")
LOCAL2 = power("LOC2", "(power local)")
OLD = power("OLD", "(power)")
G, H = "global_label", "hierarchical_label"


def folder(name):
    path = OUT / name
    path.mkdir(parents=True, exist_ok=True)
    return path


def first(name):
    sheet = Sheet(name, name)
    sheet.root = True
    return sheet


def below(project, above, file, name, x, y, pins=(), more="", path=None):
    """A new file under a sheet symbol; `path` holds the identifiers down to it."""
    sheet = Sheet(project, file)
    up = above.path if hasattr(above, "path") else f"/{above.uuid}"
    uuid = above.sheet(name, f"{file}.kicad_sch", x, y, pins, paths={up: "2"}, more=more)
    sheet.path = f"{up}/{uuid}"
    return sheet


class Row:
    """Places parts in rows; the pins of one row share a wire."""

    def __init__(self, sheet):
        self.sheet, self.x, self.y = sheet, 10, 20

    def __call__(self, parts, labels=()):
        s, points = self.sheet, []
        if self.x + 4 * (len(parts) + len(labels)) > 300:
            self.x, self.y = 10, self.y + 25
        for lib, ref in parts:
            y = self.y - 3 if lib.power else self.y
            paths = {s.path: (ref, 1)} if hasattr(s, "path") else None
            value = None
            if isinstance(ref, tuple):
                ref, value = ref
                paths = {s.path: (ref, 1)} if hasattr(s, "path") else None
            s.place(lib, ref, self.x, y, paths=paths, value=value)
            points.append((self.x, self.y - 3))
            self.x += 4
        for kind, text in labels:
            s.label(text, self.x, self.y - 3, kind)
            points.append((self.x, self.y - 3))
            self.x += 4
        s.wire(*points)
        self.x += 6


def one_pin(name, pin_name, kind="passive", hide=False, number="1"):
    return Symbol(f"test:{name}", "U", {(1, 1): [pin(number, pin_name, 0, 3, 270, kind, hide)]})


def pin_names():
    s = first("pin-names")
    ic = Symbol("test:IC", "U", {(1, 1): [
        pin("1", "OUT", 0, 3, 270, "output"), pin("2", "IN", 0, -3, 90, "input"),
        pin("3", "~{RST}", 5, 0, 180, "input"), pin("4", "A/B", -5, 0, 0, "input"),
        pin("5", "5", -5, 1, 0, "input"), pin("6", "SP ACE", 5, 1, 180)]})
    s.place(ic, "U1", 20, 20)
    s.place(R, "R1", 40, 20)
    s.wire((20, 17), (40, 17))
    s.place(ic, "U2", 20, 40)
    s.place(ic, "U3", 40, 40)
    s.wire((20, 37), (40, 37))
    s.wire((20, 43), (40, 43))
    row = Row(s)
    row.y = 60
    row([(R, "R10"), (R, "R9")])
    twice = Symbol("test:TWICE", "U",
                   {(1, 1): [pin("1", "GND", 0, 3, 270), pin("2", "GND", 5, 0, 180)]})
    plain, named = one_pin("PLAIN", ""), one_pin("NAMED", "Q")
    row([(twice, "U11"), (plain, "Z11")])
    row([(twice, "U12"), (plain, "A12")])
    row([(twice, "U13"), (named, "Z13")])
    kinds = ["input", "output", "bidirectional", "tri_state", "passive", "free", "unspecified",
             "power_in", "power_out", "open_collector", "open_emitter"]
    for i, kind in enumerate(kinds):
        row([(one_pin(f"K{i}", "K", kind), f"U{20 + i}"), (one_pin("B", "B", "output"), f"U{40 + i}")])
    apart = one_pin("APART", "A", "no_connect")
    row([(apart, "U60"), (plain, "U61")])
    row([(apart, "U62"), (plain, "U63"), (plain, "U64")])
    row([(R, "R70"), (R, "#R1")])
    row([(R, "R 71"), (R, "R/72")])
    s.write(folder("pin-names"))


def label_names():
    s = first("label-names")
    row = Row(s)
    cases = [
        [("label", "ZED1"), ("label", "ABE1")], [("label", "AB2"), ("label", "ABCDEF2"), ("label", "B2")],
        [("label", "a3"), ("label", "B3")], [("label", "A10_4"), ("label", "A9_4")],
        [("label", "Ab5"), ("label", "AB5")], [("label", "A-6"), ("label", "A+6")],
        [("label", "~{A7}"), ("label", "Z7")], [("label", "é8"), ("label", "z8")],
        [("label", "ABE9"), (G, "ZG9")], [(G, "b10"), (G, "B10")],
        [("label", "ZED11"), (H, "AH11")], [(H, "H12")], [("label", "X13"), (G, "X13")],
        [("label", "A{slash}B14")], [("label", "A B/C15")], [("label", "L16 ")],
        [("label", "a\nb17")], [("label", "")],
    ]
    for i, labels in enumerate(cases):
        row([(R, f"R{2 * i + 1}"), (R, f"R{2 * i + 2}")], labels)
    # The same name in two places joins; a label joins through its second name too.
    row([(R, "R61"), (R, "R62")], [("label", "SAME")])
    row([(R, "R63"), (R, "R64")], [("label", "SAME")])
    row([(R, "R65")], [("label", "SAME2")])
    row([(R, "R66")], [(G, "SAME2")])
    row([(R, "R67")], [(H, "SAME2")])
    row([(R, "R71")], [("label", "P"), ("label", "Q")])
    row([(R, "R72")], [("label", "Q")])
    row([(R, "R73")], [(G, "P"), (G, "0P")])
    s.label("explains only", 10, 5, "text")
    s.write(folder("label-names"))


def power_symbols():
    s = first("power-symbols")
    row = Row(s)

    def p(lib, ref, value):
        return (lib, (ref, value))

    row([(R, "R1"), p(VCC, "#PWR01", "VCC1")], [(G, "ZG1")])
    row([(R, "R2"), p(VCC, "#PWR02", "VCC2"), p(GND, "#PWR03", "GND2")])
    row([(R, "R3"), p(LOCAL, "#PWR04", "LOC3")], [("label", "ABE3")])
    row([(R, "R4"), p(LOCAL, "#PWR05", "LOC4")], [(G, "ZZ4")])
    row([(R, "R5"), p(VCC, "#PWR06", "VCC5"), p(LOCAL, "#PWR07", "AAA5")])
    row([(R, "R6"), p(OLD, "#PWR08", "OLD6")])
    row([(R, "R7"), p(VCC, "#PWR09", "+3.3V/A")])
    row([(R, "R8"), p(LOCAL, "#PWR10", "LOC8")], [(H, "AAA8")])
    # A local power symbol joins the labels of its name on the sheet.
    row([(R, "R9"), p(LOCAL, "#PWR11", "LOC9")])
    row([(R, "R10")], [("label", "LOC9")])
    row([(R, "R11"), p(LOCAL, "#PWR12", "LOC9")])
    row([(R, "R12")], [(H, "LOC9")])
    row([(R, "R13"), p(VCC, "#PWR13", "VCC13")])
    row([(R, "R14")], [("label", "VCC13"), ("label", "AB13")])
    row([(R, "R15")], [("label", "AB13")])
    # Hidden power pins.
    for i, (vdd, extra) in enumerate([
            ("VDD20", []), ("VDD21", [(G, "AAB21")]), ("VDD22", [("label", "AA22")])]):
        hidden = Symbol(f"test:H{i}", "U", {(1, 1): [
            pin("1", vdd, 0, 3, 270, "power_in", hide=True), pin("2", "IN", 0, -3, 90, "input"),
            pin("3", "VSS", 5, 0, 180, "power_in")]})
        row([(hidden, f"U{2 * i + 20}"), (R, f"R{2 * i + 20}")], extra)
        row([(hidden, f"U{2 * i + 21}")])
        row([(R, f"R{2 * i + 21}")], [("label", vdd)])
    for i, (lib, value) in enumerate([(AAA, "AAA30"), (ZZZ, "ZZZ31")]):
        row([(one_pin(f"HP{i}", f"VDD{30 + i}", "power_in", True), f"U{30 + i}"), (R, f"R{30 + i}"),
             p(lib, f"#PWR3{i}", value)])
    spaced = one_pin("HS", "A B/C", "power_in", True)
    row([(spaced, "U40"), (R, "R40")])
    # The pins of a power symbol that are no power inputs name nothing.
    for i, kind in enumerate(["power_out", "passive"]):
        odd = Symbol(f"test:ODD{i}", "#FLG", {(1, 1): [pin("1", "PNAME", 0, 0, 90, kind)]},
                     power="(power)")
        row([(R, f"R{50 + i}"), (odd, f"#FLG0{i}")])
    pair = Symbol("test:PAIR", "PW", {(1, 1): [pin("1", "PNAME", 0, 0, 90, "power_in"),
                                              pin("2", "Q", 5, 0, 180, "power_in")]},
                  power="(power global)")
    row([(R, "R52"), (pair, "PW1")])
    s.write(folder("power-symbols"))


def wires():
    s = first("wires")

    def two(a, b, x, y, wire=True):
        s.place(R, a, x, y)
        s.place(R, b, x + 10, y)
        if wire:
            s.wire((x, y - 3), (x + 10, y - 3))

    two("R1", "R2", 20, 20)  # crossed by a wire, not joined
    s.wire((25, 10), (25, 30))
    s.place(R, "R3", 25, 33)
    two("R4", "R5", 50, 20)  # the same with a junction
    s.wire((55, 10), (55, 30))
    s.place(R, "R6", 55, 33)
    s.junction(55, 17)
    two("R7", "R8", 80, 20)  # a wire that ends in the middle of another, without a junction
    s.wire((85, 17), (85, 30))
    s.place(R, "R9", 85, 33)
    two("R10", "R11", 110, 20)  # a pin in the middle of a wire
    s.place(R, "R12", 115, 20)
    two("R13", "R14", 140, 20)  # the same with a junction
    s.place(R, "R15", 145, 20)
    s.junction(145, 17)
    s.place(R, "R16", 170, 20)  # pins on pins
    s.place(R, "R17", 170, 26)
    s.place(R, "R18", 173, 23, 90)
    two("R19", "R20", 200, 20)  # a label where wires cross
    s.wire((205, 10), (205, 30))
    s.place(R, "R21", 205, 33)
    s.label("CROSSED", 205, 17)
    two("R22", "R23", 20, 60, False)  # wires that lie on each other
    s.wire((20, 57), (26, 57))
    s.wire((24, 57), (30, 57))
    s.place(R, "R24", 50, 60)  # marks at a pin, in a wire, at a wire's end
    s.no_connect(50, 57)
    two("R25", "R26", 60, 60)
    s.no_connect(65, 57)
    two("R27", "R28", 80, 60)
    s.no_connect(80, 57)
    s.place(R, "R29", 100, 60)
    s.wire((100, 57), (104, 57))
    s.no_connect(104, 57)
    s.place(R, "R30", 110, 60)
    s.label("MARKED", 110, 57)
    s.no_connect(110, 57)
    s.place(R, "R31", 130, 60)  # a slanted wire
    s.place(R, "R32", 140, 70)
    s.wire((130, 57), (140, 67))
    s.label("SLANTED", 135, 62)
    s.place(R, "R33", 135, 80)
    s.wire((135, 77), (135, 62))
    s.place(R, "R34", 160, 60)  # a corner, and a label beside a pin
    s.place(R, "R35", 170, 60)
    s.wire((160, 57), (160, 50), (170, 50), (170, 57))
    s.label("BESIDE", 160, 56.5)
    for i, off in enumerate((0.00004, 0.00006)):  # nearly at the pin, in millimeters
        y = 57 + 10 * i
        s.place(R, f"R{36 + i}", 200, y + 3)
        s.label(f"NEAR{i}", 210, y)
        s.add(f"(wire (pts (xy {200 * 1.27 + off:.6f} {y * 1.27:.4f}) (xy {210 * 1.27:.4f} "
              f"{y * 1.27:.4f})) (stroke (width 0) (type default)) (uuid \"{s.new_uuid()}\"))")
    s.write(folder("wires"))


def turns():
    s = first("turns")
    lib = Symbol("test:AS", "U", {(1, 1): [pin("1", "E", 7, 0, 180), pin("2", "N", 0, 5, 270),
                                           pin("3", "NE", 3, 2, 270)]})
    places = {"r7": (7, 0), "l7": (-7, 0), "u7": (0, -7), "d7": (0, 7),
              "r5": (5, 0), "l5": (-5, 0), "u5": (0, -5), "d5": (0, 5)}
    for a in (3, -3):
        for b in (2, -2):
            places[f"{a}_{b}"], places[f"{b}_{a}"] = (a, b), (b, a)
    i = 0
    for mirror in ("", "x", "y"):
        for turn in (0, 90, 180, 270):
            x, y = 30 + 30 * (i % 4), 30 + 30 * (i // 4)
            i += 1
            s.place(lib, f"U{i}", x, y, turn=turn, mirror=mirror)
            for name, (dx, dy) in places.items():
                s.label(f"c{i}_{name}", x + dx, y + dy)
    s.write(folder("turns"))


def units():
    s = first("units")
    many = Symbol("test:MANY", "U", {
        (0, 1): [pin("9", "COM", 5, 0, 180)],
        (1, 1): [pin("1", "OUT", 0, 3, 270, "output"), pin("2", "IN", 0, -3, 90, "input")],
        (2, 1): [pin("3", "OUT", 0, 3, 270, "output"), pin("4", "IN", 0, -3, 90, "input")],
        (3, 1): [pin("5", "V+", 0, 3, 270, "power_in"), pin("6", "V-", 0, -3, 90, "power_in")]},
        fields=[("Footprint", "lib:footprint"), ("Description", "library text"), ("Lib", "l")])
    s.place(many, "U1", 20, 20, unit=1, paths={f"/{s.uuid}": ("U1", 2)})
    s.place(many, "U2", 40, 20, unit=2, value="second", fields=[("Footprint", "f2"), ("X", "2")])
    s.place(many, "U2", 60, 20, unit=1, value="first", fields=[("Footprint", "f1"), ("Y", "1")])
    s.label("COM_A", 45, 20)
    s.label("COM_B", 65, 20)
    s.place(many, "U3", 80, 20, unit=2, value="only two", fields=[("X", "")])
    s.place(many, "U3", 100, 20, unit=3, value="three",
            fields=[("Footprint", "f3"), ("X", "3"), ("Datasheet", "ds"), ("Description", "d3")])
    s.place(R, "R1", 104, 20)
    s.wire((100, 17), (104, 17))
    flags = "(exclude_from_sim no) (in_bom {}) (on_board {}) (dnp {})"
    s.place(many, "U4", 120, 20, unit=1, value=" ", flags=flags.format("yes", "yes", "no"))
    s.place(many, "U4", 140, 20, unit=2, value="v4", flags=flags.format("no", "yes", "yes"))
    for i, words in enumerate([("no", "yes", "no"), ("yes", "no", "no"), ("yes", "yes", "yes")]):
        s.place(R, f"R{11 + i}", 20 + 10 * i, 50, flags=flags.format(*words))
    s.wire((20, 47), (30, 47), (40, 47))
    # The part that stays off the board is first in the alphabet, yet does not name the net.
    s.place(R, "A1", 60, 50, flags=flags.format("yes", "no", "no"))
    s.place(R, "R14", 70, 50)
    s.wire((60, 47), (70, 47))
    styles = Symbol("test:STYLES", "U", {
        (1, 1): [pin("1", "OUT", 0, 3, 270), pin("2", "IN", 0, -3, 90)],
        (1, 2): [pin("1", "OUTB", 0, 5, 270), pin("2", "INB", 0, -5, 90)],
        (0, 1): [pin("3", "ANY", 5, 0, 180)], (0, 0): [pin("4", "ALL", -5, 0, 0)]},
        more="(body_styles demorgan)")
    s.place(styles, "U5", 100, 50, style=2)
    s.label("STYLE2", 100, 45)
    s.place(styles, "U6", 120, 50)
    s.label("STYLE1", 120, 47)
    other = Symbol("test:OTHER", "U", {(1, 1): [
        pin("1", "PA0", 0, 3, 270, "bidirectional", more='(alternate "SDA" input line)'),
        pin("2", "IN", 0, -3, 90)]})
    s.place(other, "U7", 20, 80, more='(pin "1" (uuid "00000000-0000-4000-8000-00000000abcd") '
                                      '(alternate "SDA"))')
    s.place(R, "R15", 24, 80)
    s.wire((20, 77), (24, 77))
    stacked = Symbol("test:STACKED", "U", {(1, 1): [
        pin("[3-5]", "K", 0, 3, 270), pin("[7,9]", "M", 0, -3, 90)]})
    s.place(stacked, "U8", 40, 80)
    s.place(R, "R16", 44, 80)
    s.wire((40, 77), (44, 77))
    # A symbol with its own copy in the file.
    s.place(resistor("R_1"), "R17", 60, 80)
    s.items[-1] = s.items[-1].replace('(lib_id "R_1")', '(lib_name "R_1") (lib_id "test:R")')
    # No library symbol in the file: KiCad leaves it out.
    s.place(one_pin("GONE", "Z"), "U9", 80, 80)
    s.place(R, "R18", 84, 80)
    s.wire((80, 77), (84, 77))
    del s.libs["test:GONE"]
    # Several projects list the symbol; without a project file the last one counts.
    s.place(R, "R19", 100, 80)
    here = f'(path "/{s.uuid}" (reference "{{}}") (unit 1))'
    s.items[-1] = re.sub(r"\(instances .*$", lambda _: (
        f'(instances (project "one" {here.format("R91")}) (project "two" {here.format("R92")})))'),
        s.items[-1], flags=re.S)
    s.write(folder("units"))


def sheets():
    s = first("sheets")
    out = folder("sheets")
    c = below("sheets", s, "sheets-sub", "Sub", 60, 20, [
        ("IN", "input", 60, 25), ("OUT", "output", 60, 30), ("LBL", "output", 60, 35),
        ("NONE", "output", 60, 38)])
    row = Row(s)
    row.y = 28
    row([(R, "R1"), (R, "R2")])
    s.wire((14, 25), (60, 25))
    s.place(R, "R3", 40, 33)
    s.wire((40, 30), (60, 30))
    s.label("ZZ", 50, 35)
    s.place(R, "R4", 50, 38)
    s.wire((50, 35), (60, 35))
    s.place(R, "R5", 58, 41)
    s.wire((58, 38), (60, 38))
    row = Row(c)
    row([(R, "R11"), (R, "R12")], [(H, "IN")])
    row([(R, "R13")], [(H, "OUT"), ("label", "LOCALC")])
    row([(R, "R14")], [(H, "LBL"), ("label", "AAA")])
    row([(R, "R15")], [("label", "ONLY")])
    row([(R, "R16")], [(H, "NOPIN")])
    row([(R, "R17")], [("label", "COMMON")])
    row([(R, "R18")], [(H, "CASE")])
    s.place(R, "R6", 100, 20)
    s.label("COMMON", 100, 17)
    # Power, global labels, and local power over sheets.
    row([(R, "R19"), (VCC, "#PWR11")])
    row([(R, "R20")], [(G, "BUSY")])
    row([(R, "R21")], [("label", "VCC")])
    row([(R, "R22"), (LOCAL, "#PWR12")])
    s.place(R, "R7", 110, 20)
    s.place(VCC, "#PWR01", 110, 17)
    s.place(R, "R8", 120, 20)
    s.label("BUSY", 120, 17, G)
    s.place(R, "R9", 130, 20)
    s.place(LOCAL, "#PWR02", 130, 17)
    s.place(R, "R10", 140, 20)
    s.label("VCC", 140, 17)
    # Three sheets deep, and a sheet pin in the middle of a wire.
    d = below("sheets", c, "sheets-deep", "Deep/1", 60, 60, [
        ("Q", "input", 60, 65), ("ZL", "input", 60, 70), ("P", "input", 60, 75)])
    c.place(R, "R31", 50, 68, paths={c.path: ("R31", 1)})
    c.wire((50, 65), (60, 65))
    c.place(R, "R32", 50, 73, paths={c.path: ("R32", 1)})
    c.wire((50, 70), (60, 70))
    c.label("CL", 55, 70)
    c.wire((60, 74), (60, 80))
    c.place(R, "R33", 60, 83, paths={c.path: ("R33", 1)})
    row = Row(d)
    row([(R, "R41")], [(H, "Q")])
    row([(R, "R42")], [(H, "ZL"), ("label", "DL")])
    row([(R, "R43")], [(H, "P")])
    row([(R, "R44"), (R, "R45")])
    row([(R, "R46")], [("label", "DEEP")])
    # Two sheets side by side.
    e = below("sheets", s, "sheets-z", "ZC", 160, 60, [("X1", "input", 160, 65), ("Y1", "input", 160, 70)])
    f = below("sheets", s, "sheets-a", "AD", 160, 100, [("X2", "input", 160, 105), ("Y2", "input", 160, 110)])
    s.wire((160, 65), (150, 65), (150, 105), (160, 105))
    s.wire((160, 70), (155, 70), (155, 110), (160, 110))
    Row(e)([(R, "R51"), (R, "R52")], [(H, "X1")])
    row = Row(e)
    row.y = 60
    row([(R, "R53")], [(H, "Y1"), ("label", "LC")])
    Row(f)([(R, "R54"), (R, "R55")], [(H, "X2")])
    row = Row(f)
    row.y = 60
    row([(R, "R56")], [(H, "Y2"), ("label", "LD")])
    # A stronger name below: power against a label, and against a global label above.
    g = below("sheets", s, "sheets-power", "A0", 200, 20, [
        ("K1", "input", 200, 25), ("K2", "input", 200, 30), ("K3", "input", 200, 35)])
    for y, (kind, text) in zip((25, 30, 35), (("label", "ZW"), (G, "ZV"), (H, "ZU"))):
        s.label(text, 195, y, kind)
        s.wire((195, y), (200, y))
    row = Row(g)
    row([(R, "R61"), (AAA, "#PWR21")], [(H, "K1")])
    row([(R, "R62"), (GND, "#PWR22")], [(H, "K2")])
    row([(R, "R63")], [(H, "K3")])
    # Sheets that are not on the board, not in the parts list, or not populated.
    flags = "(exclude_from_sim no) (in_bom {}) (on_board {}) (dnp {})"
    for i, words in enumerate([("no", "yes", "no"), ("yes", "no", "no"), ("yes", "yes", "yes")]):
        x = below("sheets", s, f"sheets-flag{i}", f"Flag{i}", 240, 20 + 30 * i, more=flags.format(*words))
        Row(x)([(R, f"R{71 + 2 * i}"), (R, f"R{72 + 2 * i}")])
        x.write(out)
    for sheet in (s, c, d, e, f, g):
        sheet.write(out)


def repeated_sheet():
    s, c = first("repeated-sheet"), Sheet("repeated-sheet", "sub/channel")
    out = folder("repeated-sheet")
    (out / "sub").mkdir(exist_ok=True)
    a = s.sheet("Left", "sub/channel.kicad_sch", 60, 20, [("IN", "input", 60, 25), ("OUT", "output", 60, 30)])
    b = s.sheet("Right", "sub/channel.kicad_sch", 60, 50, [("IN", "input", 60, 55), ("OUT", "output", 60, 60)])
    s.wire((60, 25), (50, 25), (50, 55), (60, 55))
    s.place(R, "R1", 40, 33)
    s.wire((40, 30), (60, 30))
    left, right = f"/{s.uuid}/{a}", f"/{s.uuid}/{b}"

    def place(lib, name, x, y):
        c.place(lib, name.format(1), x, y, paths={left: (name.format(1), 1), right: (name.format(2), 1)})

    for i, (kind, text) in enumerate([(H, "IN"), (H, "OUT"), ("label", "INNER")]):
        x = 20 + 20 * i
        place(R, "R{}" + f"0{2 * i}", x, 20)
        place(R, "R{}" + f"0{2 * i + 1}", x + 4, 20)
        c.wire((x, 17), (x + 4, 17))
        c.label(text, x, 17, kind)
    place(R, "R{}06", 90, 20)
    place(VCC, "#PWR{}01", 90, 17)
    place(R, "R{}07", 100, 20)
    place(LOCAL, "#PWR{}02", 100, 17)
    # A file below is found from the folder of the file that names it.
    d = Sheet("repeated-sheet", "sub/inner")
    u = c.sheet("Inner", "inner.kicad_sch", 60, 40, [("IN", "input", 60, 45)], paths={left: "4", right: "5"})
    c.label("IN", 60, 45, H)
    d.place(R, "R108", 20, 20, paths={f"{left}/{u}": ("R108", 1), f"{right}/{u}": ("R208", 1)})
    d.label("IN", 20, 17, H)
    for sheet in (s, c, d):
        sheet.write(out)


def crow(s, x, names, number, y=30):
    """A resistor under a label for each name: which net does the name belong to?"""
    for i, name in enumerate(names):
        ref = f"R{number + i}"
        paths = {s.path: (ref, 1)} if hasattr(s, "path") else None
        s.place(R, ref, x + 6 * i, y, paths=paths)
        s.label(name, x + 6 * i, y - 3)


def buses():
    s = first("buses")
    # A global label on a bus makes each of its nets global: the name shows what is a member.
    forms = [
        ("DA[0..3]", ["DA0", "DA3", "DA4"]), ("DB[3..0]", ["DB0", "DB3"]), ("DC[00..01]", ["DC0", "DC00"]),
        ("DD[0..1]P", ["DD0P"]), ("DE[0..1]PN", ["DE1PN"]), ("DF[0..1]-", ["DF1-"]),
        ("DG[0..1]_N", ["DG0_N"]), ("DH[0..1]A", ["DH0A"]), ("DI[2]", ["DI2"]), ("DJ[0..]", ["DJ0"]),
        ("DK [0..1]", ["DK 0"]), ("~{DL[0..1]}", ["~{DL0}"]), ("~{DM}[0..1]", ["~{DM}1"]),
        ("DN_[0..1]", ["DN_0"]), ("DO[-1..1]", ["DO0"]), ("DP[0..1] x", ["DP0 x"]),
        ("+E[0..1]", ["+E1"]), ("E.B[0..1]", ["E.B1"]),
        ("{GA  GB}", ["GA", "GB"]), ("{GC,GD}", ["GC", "GD"]), ("GE{A B}", ["GE.A", "GE.B", "A"]),
        ("GF{D[0..1] Q}", ["GF.D1", "GF.Q"]), ("GG{A{slash}X B}", ["GG.A/X"]), ("GH{B{C D}}", ["GH.B.C"]),
        ("GI_{B C}", ["GI_.B"]), ("GJ {B C}", ["GJ .B"]), ("GK[0]{B C}", ["GK[0].B"]), ("{GL GM", ["GL"]),
        ("{~{GN} GO}", ["~{GN}", "GO"]), ("{ALIAS}", ["RD", "WR0", "WR1"]), ("AL{ALIAS X}", ["AL.RD", "AL.WR1", "AL.X"]),
    ]
    s.add('(bus_alias "ALIAS" (members "RD" "WR[0..1]"))')
    number, x, y = 1, 10, 30
    for form, names in forms:
        if x + 6 * len(names) + 10 > 300:
            x, y = 10, y + 20
        s.bus((x, y - 10), (x + 8, y - 10))
        s.label(form, x, y - 10, G)
        crow(s, x, names, number, y)
        number += len(names)
        x += 6 * len(names) + 10

    def lines(labels, names):
        nonlocal number, x, y
        if x + 6 * len(names) + 10 > 300:
            x, y = 10, y + 20
        s.bus((x, y - 10), (x + 20, y - 10))
        for i, label in enumerate(labels):
            s.label(label, x + 2 * i, y - 10)
        crow(s, x, names, number, y)
        number += len(names)
        x += 6 * len(names) + 10

    # Several labels on one bus.
    lines(["HA[0..1]", "HB[4..7]"], ["HA0", "HA1", "HB4", "HB5", "HB6", "HB7"])
    lines(["{HC HD}", "{HD HC}"], ["HC", "HD"])
    lines(["{HE HF}", "{HG HH}"], ["HE", "HF", "HG", "HH"])
    lines(["HI[0..1]", "{HJ HK}"], ["HI0", "HI1", "HJ", "HK"])
    lines(["HL{A B}", "HM{B A}"], ["HL.A", "HL.B", "HM.A", "HM.B"])
    # Entries, wires at a bus, and a bus label on a wire.
    y += 40
    s.bus((20, y), (20, y + 60))
    s.label("JA[0..7]", 20, y)
    s.bus_entry(20, y + 10)
    s.wire((22, y + 12), (30, y + 12))
    s.label("JA0", 24, y + 12)
    s.place(R, "R201", 30, y + 15)
    s.bus_entry(20, y + 20)
    s.bus_entry(20, y + 20, -2, 2)
    s.place(R, "R202", 22, y + 25)
    s.place(R, "R203", 18, y + 25)
    s.wire((20, y + 30), (30, y + 30))
    s.place(R, "R204", 30, y + 33)
    s.wire((60, y), (70, y))
    s.bus_entry(70, y)
    s.place(R, "R205", 60, y + 3)
    s.place(R, "R206", 72, y + 5)
    s.wire((90, y), (100, y))
    s.label("JB[0..1]", 90, y, G)
    s.place(R, "R207", 100, y + 3)
    crow(s, 110, ["JB0"], 208, y + 3)
    s.write(folder("buses"))


def bus_sheets():
    s = first("bus-sheets")
    out = folder("bus-sheets")
    cases = [
        ("KA[0..3]", ["KA0", "KA1"], ["KA[0..3]"], ["KA0", "KA2", "KA9"]),
        ("KB[4..7]", ["KB4", "KB5"], ["LB[0..3]", "MB[8..11]"], ["LB0", "LB1", "MB8", "MB11"]),
        ("KC[3..0]", ["KC0", "KC1"], ["LC[0..3]"], ["LC0", "LC1", "LC3"]),
        ("KD[0..3]", ["KD0", "KD3"], ["LD[0..1]"], ["LD0", "LD1"]),
        ("KE{A B}", ["KE.A", "KE.B"], ["LE{B A}"], ["LE.A", "LE.B"]),
        ("{KF1 KF2}", ["KF1", "KF2"], ["{LF1 LF2}"], ["LF1", "LF2"]),
        ("{KG2 D[5..4] KG1}", ["KG2", "D4", "D5", "KG1"], ["LG[0..3]"], ["LG0", "LG1", "LG2", "LG3"]),
    ]
    for i, (label, above, names, inside) in enumerate(cases):
        y = 20 + 35 * i
        c = below("bus-sheets", s, f"bus-sheets-{i}", f"S{i}", 100, y, [(names[0], "input", 100, y + 5)])
        s.bus((80, y + 5), (100, y + 5))
        s.label(label, 80, y + 5)
        crow(s, 20, above, 10 * i + 1, y + 10)
        c.bus((20, 10), (40, 10))
        c.label(names[0], 20, 10, H)
        for name in names[1:]:
            c.label(name, 24, 10)
        crow(c, 50, inside, 100 + 10 * i)
        c.write(out)
    s.write(out)


def text_variables():
    s = first("text-variables")
    out = folder("text-variables")
    s.add('(title_block (title "T1") (date "2026-01-01") (rev "R2") (company "Co") (comment 1 "c1"))')
    c = below("text-variables", s, "text-variables-sub", "Sub ${TITLE}", 60, 20,
              [("T${TITLE}", "input", 60, 30)])
    c.add('(title_block (title "CT"))')
    keys = ("TITLE REVISION COMPANY ISSUE_DATE COMMENT1 COMMENT2 SHEETNAME SHEETPATH FILENAME SHEETFILE # ## "
            "UNIT REFERENCE VALUE FOOTPRINT DATASHEET DESCRIPTION PROJECTNAME title Reference reference "
            "R2:VALUE R9:VALUE R9:K SYMBOL_NAME SYMBOL_LIBRARY SYMBOL_DESCRIPTION SYMBOL_KEYWORDS DNP "
            "EXCLUDE_FROM_BOM EXCLUDE_FROM_SIM PV OWN NOPE").split()
    fields = [("_" + k, "${" + k + "}") for k in keys] + [("OWN", "own"), ("Footprint", "f:p")]
    lib = Symbol("test:LIB", "R", R.units, fields=[("Description", "text"), ("ki_keywords", "k1 k2")])
    s.place(lib, "R1", 20, 20, value="${MPN}", fields=fields + [("MPN", "m-${REFERENCE}-${TITLE}")])
    c.place(lib, "R2", 20, 20, value="two", fields=fields, paths={c.path: ("R2", 1)},
            flags="(exclude_from_sim yes) (in_bom no) (on_board yes) (dnp yes)")
    s.place(R, "R3", 30, 20, fields=[
        ("A", "x${B}"), ("B", "y${C}"), ("C", "z"), ("D", "${X${B}}"), ("E", "$ {B} ${B"), ("F", "{slash} a/b"),
        ("G", "${b}"), ("H", "\\${X} ~{q} é \"q\" ${NOPE}")])
    s.label("N_${TITLE}", 30, 17)
    s.place(R, "R4", 40, 20)
    s.label("N_${NOPE}", 40, 17)
    s.place(R, "R5", 50, 33)
    s.wire((50, 30), (60, 30))
    s.place(R, "R6", 70, 60)
    s.place(VCC, "#PWR1", 70, 57, value="${TITLE} ${PV}")
    c.place(R, "R7", 30, 20, paths={c.path: ("R7", 1)})
    c.label("TT1", 30, 17, H)
    c.place(R, "R8", 40, 20, paths={c.path: ("R8", 1)})
    c.label("TCT", 40, 17, H)
    c.place(R, "R9", 50, 20, paths={c.path: ("R9", 1)}, fields=[("K", "k9")])
    c.label("G${TITLE}", 50, 17, G)
    for sheet in (s, c):
        sheet.write(out)
    (out / "text-variables.kicad_pro").write_text(
        '{\n  "text_variables": {\n    "PV": "from the project"\n  }\n}\n', encoding="utf-8")


def old_header():
    """The header of an older file: `~` is an empty text, and `convert` the body style."""
    s = first("old-header")
    lib = Symbol("test:OLDER", "U", {
        (1, 1): [pin("1", "~", 0, 3, 270), pin("2", "IN", 0, -3, 90)],
        (1, 2): [pin("1", "OUTB", 0, 5, 270), pin("2", "~", 0, -5, 90)]})
    s.place(lib, "U1", 20, 20, fields=[("K", "~"), ("Datasheet", "~")])
    s.place(lib, "U2", 40, 20, style=2, value="~")
    s.place(R, "R1", 20, 14, value="10k")
    s.label("S2", 40, 15)
    out = folder("old-header")
    s.write(out)
    path = out / "old-header.kicad_sch"
    text = path.read_text(encoding="utf-8").replace("20260306", "20230121")
    text = text.replace(' (generator_version "10.0")', "").replace("(body_style 2)", "(convert 2)")
    path.write_text(text.replace(" (body_style 1)", ""), encoding="utf-8")


def saved_by_kicad():
    """A small two-stage circuit as a person would draw it; run.sh lets KiCad save it."""
    name = "saved-by-kicad"
    s = first(name)
    out = folder(name)
    amp = Symbol("test:DUAL_AMP", "U", {
        (1, 1): [pin("1", "", 6, 0, 180, "output"), pin("2", "-", -6, -2, 0, "input"), pin("3", "+", -6, 2, 0, "input")],
        (2, 1): [pin("7", "", 6, 0, 180, "output"), pin("6", "-", -6, -2, 0, "input"), pin("5", "+", -6, 2, 0, "input")],
        (3, 1): [pin("8", "V+", 0, 6, 270, "power_in"), pin("4", "V-", 0, -6, 90, "power_in")]})
    s.add('(title_block (title "Two stages") (rev "A"))')
    s.place(amp, "U1", 40, 30, unit=1, value="Dual amplifier", fields=[("Footprint", "test:SO8"), ("MPN", "T-1")])
    s.place(R, "R1", 24, 32, 90, value="1k", fields=[("Footprint", "test:R0603")])
    s.wire((27, 32), (34, 32))
    s.label("INPUT", 21, 32, G)
    s.place(R, "R2", 40, 38, 90, value="10k", fields=[("Footprint", "test:R0603")])
    s.wire((30, 32), (30, 38), (37, 38))
    s.junction(30, 32)
    s.wire((43, 38), (50, 38), (50, 30), (46, 30))
    s.junction(50, 30)
    s.place(GND, "#PWR01", 32, 28)
    s.wire((34, 28), (32, 28))
    c = below(name, s, f"{name}-stage", "Second stage", 60, 26, [("IN", "input", 60, 30), ("OUT", "output", 80, 30)])
    s.wire((50, 30), (60, 30))
    s.place(R, "R3", 90, 33, value="100")
    s.wire((80, 30), (90, 30))
    s.label("OUT", 84, 30)
    s.place(GND, "#PWR02", 90, 36)
    s.place(amp, "U1", 110, 30, unit=3, value="Dual amplifier", fields=[("Footprint", "test:SO8")])
    s.place(VCC, "#PWR03", 110, 24, value="+5V")
    s.place(GND, "#PWR04", 110, 36)
    one = {c.path: ("U1", 2)}
    c.place(amp, "U1", 40, 30, unit=2, value="Dual amplifier", fields=[("Footprint", "test:SO8")], paths=one)
    c.label("IN", 30, 28, H)
    c.wire((30, 28), (34, 28))
    c.wire((34, 32), (34, 38), (46, 38), (46, 30))
    c.wire((46, 30), (52, 30))
    c.junction(46, 30)
    c.label("OUT", 52, 30, H, "output")
    for sheet in (s, c):
        sheet.write(out)


for build in (pin_names, label_names, power_symbols, wires, turns, units, sheets, repeated_sheet, buses,
              bus_sheets, text_variables, old_header, saved_by_kicad):
    build()
