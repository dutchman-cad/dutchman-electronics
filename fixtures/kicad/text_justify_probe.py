"""Original CC0 probe board for where KiCad puts a stroke text vertically; KiCad is used only
to export it.

Run from the repository root with Python 3. No KiCad source or libraries needed.

The board holds one top-silkscreen text per cell of a 12 mm grid (6 across). Cells differ in
one thing at a time: the vertical justification (top, bottom, or the default center), the size
(1, 2, 3 mm) or the pen width (0.1 to 0.6 mm; KiCad draws a pen thicker than a quarter of the
size at a quarter of the size), and a last group has two lines ("H" over "H"). Every text is
centered horizontally. The README lists each cell and the bottom and top of the ink KiCad 10.0.8
wrote for it into its STEP export (`kicad-cli pcb export step --include-silkscreen`), relative
to the text's position, Y up; docs/kicad-text-metrics.md ("Vertical justification") explains
the rule they show.
"""
from pathlib import Path

out = Path("crates/kicad-pcb/tests/boards")
cc0 = "Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/"

cells = []
for v in ("top", "bottom", ""):
    for size in (1, 2, 3):
        for th in (0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6):
            cells.append(("H", size, th, v))
for v in ("top", "bottom"):
    for size in (1, 3):
        for th in (0.1, 0.25):
            cells.append(("H\\nH", size, th, v))

# KiCad 10.0.8's STEP export of this board: (bottom, top) of each cell's ink in mm, relative to
# the text's position, Y up, within the cell (a two-line text's far line reaches past its cell
# only where the value is the cell's edge, -6 or 6).
measured = [
    (-1.09242, 0.00758), (-1.11481, 0.03517), (-1.13722, 0.06278), (-1.15962, 0.09038),
    (-1.15702, 0.09298), (-1.15182, 0.09818), (-1.14662, 0.10338), (-1.14142, 0.10858),
    (-2.14004, -0.04004), (-2.16243, -0.01245), (-2.18484, 0.01516), (-2.20724, 0.04276),
    (-2.22915, 0.07034), (-2.27397, 0.12510), (-2.31874, 0.18027), (-2.31354, 0.18547),
    (-3.18766, -0.08766), (-3.21005, -0.06007), (-3.23246, -0.03246), (-3.25486, -0.00486),
    (-3.27677, 0.02273), (-3.32159, 0.07748), (-3.36636, 0.13265), (-3.41116, 0.18785),
    (0.07758, 1.17758), (0.05519, 1.20517), (0.03278, 1.23278), (0.01038, 1.26038),
    (0.01298, 1.26298), (0.01818, 1.26818), (0.02338, 1.27338), (0.02858, 1.27858),
    (0.19996, 2.29996), (0.17757, 2.32755), (0.15516, 2.35516), (0.13276, 2.38276),
    (0.11085, 2.41034), (0.06603, 2.46510), (0.02126, 2.52027), (0.02646, 2.52547),
    (0.32234, 3.42234), (0.29995, 3.44993), (0.27754, 3.47754), (0.25514, 3.50514),
    (0.23323, 3.53273), (0.18841, 3.58748), (0.14364, 3.64265), (0.09884, 3.69785),
    (-0.50742, 0.59258), (-0.52981, 0.62017), (-0.55222, 0.64778), (-0.57462, 0.67538),
    (-0.57202, 0.67798), (-0.56682, 0.68318), (-0.56162, 0.68838), (-0.55642, 0.69358),
    (-0.97004, 1.12996), (-0.99243, 1.15755), (-1.01484, 1.18516), (-1.03724, 1.21276),
    (-1.05915, 1.24034), (-1.10397, 1.29510), (-1.14874, 1.35027), (-1.14354, 1.35547),
    (-1.43266, 1.66734), (-1.45505, 1.69493), (-1.47746, 1.72254), (-1.49986, 1.75014),
    (-1.52177, 1.77773), (-1.56659, 1.83248), (-1.61136, 1.88765), (-1.65616, 1.94285),
    (-6.0, 0.00758), (-6.0, 0.09038), (-6.0, -0.08766), (-6.0, -0.00486),
    (0.07758, 2.78752), (0.01038, 2.87032), (0.32234, 6.0), (0.25514, 6.0),
]

cols, pitch = 6, 12
rows = (len(cells) + cols - 1) // cols
width, height = cols * pitch, rows * pitch
head = f'''(kicad_pcb (version 20241229) (generator "dutchman-test")
(general (thickness 1.6))
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
(gr_rect (start 100 100) (end {100 + width} {100 + height}) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))
'''
items, lines = [], []
for i, ((text, size, th, v), (bottom, top)) in enumerate(zip(cells, measured, strict=True)):
    x, y = 100 + pitch / 2 + pitch * (i % cols), 100 + pitch / 2 + pitch * (i // cols)
    justify = f" (justify {v})" if v else ""
    items.append(
        f'(gr_text "{text}" (at {x:g} {y:g} 0) (layer "F.SilkS") '
        f"(effects (font (size {size} {size}) (thickness {th})){justify}))"
    )
    lines.append(
        f"- Cell {i}: \"{text.replace(chr(92) + 'n', ' over ')}\" at ({x:g}, {y:g}), size {size} mm, "
        f"thickness {th} mm, justify {v or 'center'}. KiCad's ink: bottom {bottom:+.5f}, top {top:+.5f}."
    )
(out / "text-justify-probe.kicad_pcb").write_text(head + "\n".join(items) + "\n)\n")
(out / "text-justify-probe.README.txt").write_text(
    f"{cc0}\n\nOriginal synthetic board written by fixtures/kicad/text_justify_probe.py.\n"
    f"{width} by {height} mm rectangle from (100,100) to ({100 + width},{100 + height}); thickness 1.6 mm.\n"
    "Coordinates are KiCad page coordinates, Y down; the ink values below are relative to the\n"
    "text's position with Y up, read from KiCad 10.0.8's STEP export on December 1, 2026 (the\n"
    "silkscreen faces, clipped to the cell; -6 or +6 is the cell's edge). One \"H\" per cell,\n"
    "centered horizontally, on F.SilkS; cells differ in one of: vertical justification, size,\n"
    "pen width, or two lines.\n\n" + "\n".join(lines) + "\n"
)
