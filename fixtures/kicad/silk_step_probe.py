"""Original CC0 test boards; KiCad is used only to export their STEP faces.

Run from the repository root with Python 3. No KiCad source or libraries needed.
Each board changes only the width from its partner.
"""
from pathlib import Path

out = Path("crates/kicad-pcb/tests/boards")
cc0 = "Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/"
for kind in ("line", "text", "arc", "join"):
    for width in (0.15, 0.2):
        name = f"silk-step-{kind}-{int(width * 100)}"
        head = '''(kicad_pcb (version 20241229) (generator "dutchman-test")
(general (thickness 1.6))
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
(gr_rect (start 100 100) (end 150 140) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))
'''
        stroke = f'(stroke (width {width}) (type default)) (layer "F.SilkS")'
        if kind == "text":
            item = f'(gr_text "|" (at 125 110) (layer "F.SilkS") (effects (font (size 2 2) (thickness {width}))))'
            description = 'One centered default-font | at (125,110), size 2 by 2 mm.'
        elif kind == "arc":
            item = f'(gr_arc (start 115 110) (mid 113.535534 106.464466) (end 110 105) {stroke})'
            description = 'Quarter arc about (110,110), radius 5 mm, from (115,110) through (113.535534,106.464466) to (110,105).'
        else:
            item = f'(gr_line (start 110 110) (end 115 110) {stroke})'
            description = 'One line from (110,110) to (115,110).'
            if kind == "join":
                item += f'\n(gr_line (start 115 110) (end 115 115) {stroke})'
                description += ' A second line from (115,110) to (115,115) forms a right-angle join.'
        (out / f"{name}.kicad_pcb").write_text(head + item + '\n)\n')
        (out / f"{name}.README.txt").write_text(f'{cc0}\n\nOriginal synthetic board written by fixtures/kicad/silk_step_probe.py.\n50 by 40 mm rectangle from (100,100) to (150,140); thickness 1.6 mm.\nCoordinates are KiCad page coordinates, Y down; neutral model negates Y.\n{description}\nInk on F.SilkS, width {width} mm. Its partner changes only width.\nWe measured these values with KiCad 10.0.8 STEP export, November 30, 2026.\n')
