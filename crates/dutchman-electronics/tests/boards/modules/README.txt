Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Boards for the sockets and plugs in the board data file (docs/board-data.md).
fixtures/modules/build.py writes them from the numbers below. All lengths are in mm. Places are
those of the design, with Y up. All pads are round, 1.6 wide, with a 0.9 hole.

grid.json, the interface GRID16
Two rows of 8 positions, 2.54 apart in a row and 12.7 between the rows, seen looking down onto
the socket. Position k (from 0) is at x = 0 for k below 8 and x = 12.7 from there on, and at
y = -2.54 times the remainder of k by 8. The names in order: EN, MS1, MS2, MS3, RST, SLP, STEP,
DIR, then VM, GND, 2B, 2A, 1A, 1B, VDD, GND2. The grid also fits turned by half a turn, so it
needs an anchor.

modules.csv, the table for all of the boards. It has a column "source" that we do not use.

carrier.kicad_pcb: 100 x 60, thickness 1.6. With both mask layers and the default stack its top
is at 1.51 and its bottom at 0.
- Socket A, on top, is turned by 90 degrees. J1 has position k below 8 at (120 + 2.54 k, -130)
  on its pad k + 1. J2 has position 8 + i at (120 + 2.54 i, -117.3) on its pad i + 1. The nets
  are XA1 to XA15 in the order of the positions, and the last one, GND2, has no net. J1 has the
  silkscreen text X-AXIS.
- Socket B, on top, is turned by 180 degrees. J3 has position k below 8 at (170, -140 + 2.54 k)
  on its pad k + 1. J4 has position 8 + i at (157.3, -140 + 2.54 i) on its pad 8 - i: its
  footprint is not turned, so it counts from the other end. Nets XB1 to XB16.
- J5 is one part on the bottom, so from above it is a mirror image. Position k is on pad k + 1,
  at (195, -110 - 2.54 k) for k below 8, and at (182.3, -110 - 2.54 (k - 8)) from there on.
  Nets XC1 to XC16. Pad 1 calls its pin ENABLE. A pad without a number is at (188.65, -130).

module-down.kicad_pcb: 25 x 25, thickness 1, so its top is at 0.91. J1 is on top, the face of
the chip, and its pins stick out of the bottom. Position k is on pad 16 - k, at
(105, -102.5 - 2.54 k) for k below 8, and at (117.7, -102.5 - 2.54 (k - 8)) from there on. Nets
M1 to M16 in the order of the positions. Pad 16, on EN, calls its pin ENABLE.

module-up.kicad_pcb: the same outline and thickness. J1 and J2 are on the bottom, and their pins
stick out of the top, the face of the chip. J1 has position k below 8 at (117.7, -102.5 - 2.54 k)
on its pad k + 1, and J2 has position 8 + i at (105, -102.5 - 2.54 i) on its pad i + 1. Nets M1
to M16.

carrier-eagle.brd: 70 x 40. The design rules give 0.035 + 1.5 + 0.035 = 1.57 for the thickness.
- X1 and X2 are the two rows of one socket on top, turned by 90 degrees. X1 has position k below
  8 at (10 + 2.54 k, 10) on its pad k + 1, and X2 has position 8 + i at (10 + 2.54 i, 22.7) on
  its pad i + 1. Nets XA1 to XA16. Their package prints DRIVER.
- X3 is one part on the bottom. Position k is on pad P$(k + 1), at (60, 30 - 2.54 k) for k below
  8, and at (47.3, 30 - 2.54 (k - 8)) from there on. Nets XC1 to XC16.

The tests also change copies in memory: a missing pad, an extra pad, pads that share a number,
a missing thickness, and tables with a wrong side, a wrong anchor, or no anchor.
