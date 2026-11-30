"""Original CC0 glyph probes. Each pair changes only the pen width."""
from pathlib import Path

out = Path("crates/kicad-pcb/tests/boards")
cc0 = "Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/"
for glyph in ("R", "g", "1"):
    for width in (0.1, 0.2):
        name = f"rim-glyph-{glyph}-{int(width * 100)}"
        board = f'''(kicad_pcb (version 20241229) (generator "dutchman-test")
(general (thickness 1.6))
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (25 "Edge.Cuts" user))
(gr_rect (start 100 100) (end 150 130) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))
(gr_text "{glyph}" (at 125 115) (layer "F.SilkS") (effects (font (size 3 3) (thickness {width}))))
)
'''
        (out / f"{name}.kicad_pcb").write_text(board)
        (out / f"{name}.README.txt").write_text(
            f"{cc0}\n\nOriginal synthetic board written by fixtures/kicad/rim_glyph_probe.py.\n"
            f"50 by 30 mm rectangle from (100,100) to (150,130), thickness 1.6 mm.\n"
            f"One centered default-font {glyph} at (125,115), size 3 by 3 mm.\n"
            f"F.SilkS pen width {width} mm; its partner changes only width.\n"
            "Coordinates use KiCad page coordinates, Y down.\n")
