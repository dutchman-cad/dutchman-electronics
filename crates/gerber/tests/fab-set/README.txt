Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

k10-fab-set: our board for what lies beside a Gerber set, the IPC-D-356 test netlist and the placement file, and for the layers a set can hold besides copper, mask, and silkscreen. fixtures/kicad/build_k10_fab_set.py writes the board, and fixtures/kicad/export_k10_fab_set.sh makes every file here with KiCad 10.0.9 (kicad-cli).

The board (k10-fab-set.kicad_pcb), in mm with KiCad's Y down; the Gerber files have Y up, so (110, 110) is (110, -110) there. Two copper layers, 1.6 thick, 50 x 30 from (100, 100) to (150, 130). The drill and place origin is at (100, 130).

Parts (place, turn, side) and pads (net). Surface pads are 0.8 x 0.9 rectangles.
- R1, 10k, R_0603: (110, 110), 0, top. 1 (VCC) at (109.2, 110), 2 (SIG) at (110.8, 110).
- R2, 4k7, R_0603: (120, 110), 30, bottom. 1 (SIG) at (119.30718, 110.4), 2 (GND) at (120.69282, 109.6).
- C1, "100n, X7R", "C 0603": (110, 120), 90, top. 1 (VCC) at (110, 120.8), 2 (GND) at (110, 119.2).
- D1, no value, SOT: (120, 120), -45, bottom. A (the long net) at (119.292893, 119.292893), K (GND) at (120.707107, 120.707107), 3 (no net) at (118.93934, 121.06066).
- J1, PIN, Header: (130, 110), 0, top. Round pads of 1.8 with holes of 1: 1 (VCC) at x 130, 2 (GND) at 132.54, 3 (no net) at 135.08.
- J2, DC, Jack: (140, 120), 0, top. 1 (the long net): an oval pad of 2 x 3 with a slot of 1 x 2.
- H1: an unplated hole of 3.2 at (146, 104), not in placement files.
The long net is "/Power stage/SUPPLY_24V_FILTERED".

Copper besides pads: a via (SIG) of 0.8 with a hole of 0.4 at (114, 110), covered by the mask; a top track (SIG) from R1.2 to the via; top tracks (VCC) from R1.1 by (109.2, 114) and (130, 114) to J1.1. All tracks are 0.25 wide. The other pads of a net are not joined.

Drawings:
- F.Fab and B.Fab: a rectangle around each part, lines of 0.05. R1, R2, and C1 1.6 x 0.8; D1 3 x 4; J1 9 x 3; J2 4 x 4.
- F.CrtYd and B.CrtYd: the same, 0.5 longer and wider.
- F.Adhes and B.Adhes: a filled circle of radius 0.2 at each part's place: 4 on top, 2 on the bottom.
- User.1: a rectangle from (101, 101) to (149, 129), line 0.1. User.Comments: a line from (102, 128) to (112, 128), 0.2 wide. F.Silkscreen: a line from (102, 126) to (112, 126), 0.2 wide.

full/: every layer as Gerber X2 with the job file, the drill files with their maps in Gerber form, and the component layers of both sides.
plain/: the same layers without any attribute (exported with --no-x2 --no-netlist, and every "#@!" comment line taken out of the Gerber and drill files), without the job file, and beside them k10-fab-set.d356 (the netlist) and k10-fab-set.pos (the placement file, in mm). KiCad measures the netlist from the drill and place origin, and the Gerber files from the corner of the page.
netlists/k10-all-features.d356: the netlist of crates/kicad-pcb/tests/boards/k10-all-features.kicad_pcb, which has no drill and place origin, so it is measured as that board's Gerber files are.
placements/: more placement files of this board. mm.csv and in.csv: CSV in mm and in inches (the files do not say which). in.pos: text in inches. neg.pos and neg.csv: in mm with --bottom-negate-x. origin.pos: in mm with --use-drill-file-origin.

Exported component courtyard: KiCad uses a 0.1 mm circular pen and places its centerline 0.005 mm inside our courtyard rectangle. For R1 the 2.1 x 1.3 rectangle centered at (110, 110) therefore has Gerber centerline corners (111.045, -109.355), (111.045, -110.645), (108.955, -110.645), and (108.955, -109.355), in that order.
The surface pads total 9, the plated pads total 4, and SIG has one via. Tracks join R1.2 to the via and R1.1 to J1.1; the other terminals stay apart, giving 10 named copper areas and 2 areas without a net. IPC-D-356 rounds coordinates to 0.00254 mm steps, so comparison with the source has up to 0.00127 mm rounding per coordinate.
