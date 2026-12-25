Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Three boards made for the questions that the boards in crates/kicad-pcb/tests/boards leave open:
where a turn goes, what a negative coordinate looks like, and what ORIGIN means.
fixtures/gencad/build_boards.py makes them from two of those boards by changing only the text
named here.

KiCad shows coordinates in millimeters with Y pointing down. The numbers below are KiCad's page
coordinates (X, Y). The reader gives Y up: model x = X, model y = -Y.

gencad-negative: k10-one-resistor.kicad_pcb moved to negative coordinates.
- Outline: rectangle (-50,-30) to (0,0).
- R1 (test:R_0603, value 10k) on top at (-25,-15), not turned. Its pads, 0.9 x 0.95 rectangles, are
  at (-25.8,-15) and (-24.2,-15).

gencad-turned: k10-one-resistor.kicad_pcb with its part turned by 30 degrees.
- Outline: rectangle (100,100) to (150,130).
- R1 on top at (125,115), turned 30 degrees counter-clockwise on the screen. Its pads are 0.8 from
  the center along the turned axis: "1" at (124.30718,115.4), "2" at (125.69282,114.6), both turned
  30 degrees.

gencad-origin: k10-one-track-arc-via.kicad_pcb with that turned part, and with the drill and place
file origin at (110,125).
- Outline: rectangle (100,100) to (150,130).
- R1 as in gencad-turned.
- Net SIG: a track on F.Cu from (110,110) to (120,110), 0.5 wide; an arc on F.Cu from (130,110)
  through (133.535533,111.464466) to (135,115), 0.3 wide, its center at (130,115).
- Net GND: a track on B.Cu from (110,120) to (130,120), 0.4 wide; a via at (140,120), 0.8 across,
  drill 0.4.
