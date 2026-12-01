"""Original CC0 probe boards for where KiCad's STEP writer starts its circle pass on a ring.

Run from the repository root with Python 3. No KiCad source or libraries needed.

Each board holds the 62 letters and digits of KiCad's default stroke font, one glyph per
text (size 1 mm, pen 0.15 mm) on a 3.5 mm grid, so every glyph is its own ring or rings. The
boards differ in one thing: the glyphs stand upright on the top silkscreen, are turned a
quarter turn, or are mirrored on the bottom silkscreen. Their README files say what KiCad
10.0.8's STEP export wrote; docs/kicad-step-outline.md explains the rule they show.
"""
from pathlib import Path

out = Path("crates/kicad-pcb/tests/boards")
cc0 = "Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/"
glyphs = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"

head = '''(kicad_pcb (version 20241229) (generator "dutchman-test")
(general (thickness 1.6))
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (7 "B.SilkS" user) (25 "Edge.Cuts" user))
(gr_rect (start 100 100) (end 150 140) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))
'''

# name: (layer, mirrored, angle in degrees, what KiCad 10.0.8 wrote)
boards = {
    "upright": (
        "F.SilkS", False, 0,
        "On every ring KiCad's circle over the top starts two kept vertices before the end of\n"
        "the kept ring's top row (the leftmost of equally high rows): on the n, one vertex\n"
        "before the top pair of the left stem's round cap; on the 8, at the end of the left\n"
        "curve. Where a vertex after that one is a corner, starting there gives the same edges.",
    ),
    "turned": (
        "F.SilkS", False, 90,
        "On the turned a, h, m and n the kept top row ends at the vertex where the chord pass\n"
        "starts, and that vertex is a corner (a long straight side meets a short cap chord):\n"
        "KiCad starts the circle pass there, so the cap after it is one circle and the two\n"
        "edges before it stay lines. Every other ring gets KiCad's edges with the circle pass\n"
        "started two kept vertices before the end of its top row, except the a's counter,\n"
        "where KiCad's STEP export has a vertex that KiCad's own polygon of the layer lacks.",
    ),
    "mirrored": (
        "B.SilkS", True, 0,
        "On the mirrored P and R the kept top row ends at the vertex where the chord pass\n"
        "starts, and that vertex is a corner: KiCad starts the circle pass there (one circle over\n"
        "the round end of the top bar). Every other ring gets KiCad's edges with the circle pass\n"
        "started two kept vertices before the end of its top row.",
    ),
}

for name, (layer, mirrored, angle, result) in boards.items():
    items = []
    for i, ch in enumerate(glyphs):
        x, y = 103 + (i % 10) * 3.5, 103 + (i // 10) * 3.5
        justify = " (justify mirror)" if mirrored else ""
        items.append(
            f'(gr_text "{ch}" (at {x:.4f} {y:.4f} {angle}) (layer "{layer}") '
            f"(effects (font (size 1 1) (thickness 0.15)){justify}))"
        )
    (out / f"silk-start-{name}.kicad_pcb").write_text(head + "\n".join(items) + "\n)\n")
    how = "mirrored, " if mirrored else ""
    (out / f"silk-start-{name}.README.txt").write_text(
        f"{cc0}\n\nOriginal synthetic board written by fixtures/kicad/silk_start_probe.py.\n"
        "50 by 40 mm rectangle from (100,100) to (150,140); thickness 1.6 mm.\n"
        "Coordinates are KiCad page coordinates, Y down; neutral model negates Y.\n"
        f"The 62 glyphs {glyphs} of KiCad's default stroke font, one per text,\n"
        f"in that order on {layer} ({how}turned {angle} degrees), size 1 mm, pen 0.15 mm, ten to a\n"
        "row from (103, 103), 3.5 mm apart in both directions.\n"
        "Measured with KiCad 10.0.8 STEP export on December 1, 2026.\n\n" + result + "\n"
    )
