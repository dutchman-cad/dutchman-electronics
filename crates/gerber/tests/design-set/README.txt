Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

A Gerber set written by hand from Ucamco's Gerber Layer Format Specification, for what a design file keeps: solder paste, assembly and fabrication drawings, and part data fields (crates/gerber/tests/design.rs). Coordinates are mm, Y up. The board is 20 x 10 mm from (0, 0), with one copper layer.

Pads (design-F_Cu.gbr):
- R1 pad 1 at (5, 5) and pad 2 at (7, 5): rectangles 1.0 x 1.2.
- U1 pad 1 at (12, 5): a circle of 1.0.
- U1 pad 2 at (15, 5): a macro of two circles of 0.6 at x -0.5 and +0.5 and a 1.0 x 0.6 rectangle between them.

Solder paste, top (design-F_Paste.gbr), 6 openings:
- at R1 pad 1, R1 pad 2, and U1 pad 2: each the pad's own shape, so the pad has paste.
- at (12, 5): a circle of 0.8 (area 0.502655 mm2), smaller than U1 pad 1, so it is drawn and that pad has no paste of its own.
- at (10, 2): a region 1 x 1 (area 1 mm2).
- from (2, 2) to (4, 2): a draw with a circle of 0.5 (area 1.196350 mm2).

Drawings: design-F_Fab.gbr (AssemblyDrawing, top) has one line of 0.1 from (4, 7) to (8, 7); design-Fabrication.gbr (FabricationDrawing) one from (1, 9) to (3, 9). They cover 0.407854 and 0.207854 mm2.

Parts (design-Components.gbr): R1 at (6, 5), value 10k, footprint R_0603, manufacturer Acme, part number R-10K, mount type SMD, package 0603 ("chip resistor"), library passives ("our library"), suppliers Shop (123) and Other (456). U1 at (13.5, 5), with no data fields.
