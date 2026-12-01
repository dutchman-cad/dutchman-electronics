"""Original CC0 custom-pad ring probes. The pair changes only the ring's width."""
from pathlib import Path

out = Path("crates/kicad-pcb/tests/boards")
cc0 = "Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/"
for width in (0.3, 0.2):
    name = f"ring-fit-{int(round(width * 100))}"
    board = f'''(kicad_pcb (version 20241229) (generator "dutchman-test")
(general (thickness 1.6))
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (13 "F.Paste" user) (25 "Edge.Cuts" user))
(setup (pad_to_mask_clearance 0))
(gr_rect (start 100 100) (end 150 130) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))
(footprint "test:Ring" (layer "F.Cu") (at 125 115)
  (pad "1" smd custom (at 0 0) (size 0.5 0.5) (layers "F.Cu" "F.Mask" "F.Paste")
    (options (clearance outline) (anchor circle))
    (primitives (gr_circle (center 0 0) (end 1.2 0) (width {width}) (fill no)))))
)
'''
    (out / f"{name}.kicad_pcb").write_text(board)
    (out / f"{name}.README.txt").write_text(
        f"{cc0}\n\nOriginal synthetic board written by fixtures/kicad/ring_fit_probe.py.\n"
        f"50 by 30 mm rectangle from (100,100) to (150,130), thickness 1.6 mm.\n"
        f"One surface-mount custom pad on F.Cu at (125,115): a circle anchor of diameter 0.5 mm\n"
        f"and an unfilled gr_circle primitive centered on the pad, radius 1.2 mm, width {width} mm:\n"
        f"a ring from radius {1.2 - width / 2:.2f} to {1.2 + width / 2:.2f} mm. Its partner changes only the width.\n"
        "The mask opens at the pad's edge (pad_to_mask_clearance 0).\n"
        "Coordinates use KiCad page coordinates, Y down; the reader gives the pad center (125,-115).\n")
