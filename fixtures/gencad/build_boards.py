#!/usr/bin/env python3
"""Makes the three source boards in crates/gencad/tests/boards/sources from two boards of
crates/kicad-pcb/tests/boards, each by one or two changes of text. Their README.txt has the numbers.
Usage: python3 fixtures/gencad/build_boards.py"""
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BOARDS = ROOT / "crates/kicad-pcb/tests/boards"
OUT = ROOT / "crates/gencad/tests/boards/sources"


def change(text, old, new):
    if text.count(old) != 1:
        raise SystemExit(f"expected exactly one {old!r}")
    return text.replace(old, new)


def write(name, text):
    (OUT / f"{name}.kicad_pcb").write_text(text, encoding="utf-8", newline="\n")


resistor = (BOARDS / "k10-one-resistor.kicad_pcb").read_text(encoding="utf-8")

# The whole board left of and above the page's corner.
negative = change(resistor, "(at 125 115)", "(at -25 -15)")
negative = change(negative, "(start 100 100)", "(start -50 -30)")
write("gencad-negative", change(negative, "(end 150 130)", "(end 0 0)"))

# The part turned by 30 degrees. A pad's angle in the file includes the footprint's.
turned = change(resistor, "(at 125 115)", "(at 125 115 30)")
turned = change(turned, "(at -0.8 0)", "(at -0.8 0 30)")
turned = change(turned, "(at 0.8 0)", "(at 0.8 0 30)")
write("gencad-turned", turned)

# The turned part beside tracks, an arc, and a via, with a drill origin.
copper = (BOARDS / "k10-one-track-arc-via.kicad_pcb").read_text(encoding="utf-8")
rule = "(allow_soldermask_bridges_in_footprints no)"
origin = change(copper, rule, rule + "\n\t\t(aux_axis_origin 110 125)")
start = turned.index('\t(footprint "test:R_0603"')
part = turned[start : turned.index("\t(gr_rect", start)]
at = origin.index("\t(gr_rect")
write("gencad-origin", origin[:at] + part + origin[at:])
