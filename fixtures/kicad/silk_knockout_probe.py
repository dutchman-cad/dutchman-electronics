"""Original CC0 knockout probes; KiCad is used only to export their STEP faces.

Run from the repository root with Python 3. No KiCad source or libraries needed.
The two boards differ only in the knockout flag of their one text.
"""
from pathlib import Path

out = Path("crates/kicad-pcb/tests/boards")
cc0 = "Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/"
head = '''(kicad_pcb (version 20241229) (generator "dutchman-test")
(general (thickness 1.6))
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
(gr_rect (start 100 100) (end 150 140) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))
'''
for knockout in (False, True):
    name = "silk-knockout-O" if knockout else "silk-plain-O"
    flag = " knockout" if knockout else ""
    item = f'(gr_text "O" (at 125 110) (layer "F.SilkS"{flag}) (effects (font (size 2 2) (thickness 0.15))))'
    (out / f"{name}.kicad_pcb").write_text(head + item + "\n)\n")
