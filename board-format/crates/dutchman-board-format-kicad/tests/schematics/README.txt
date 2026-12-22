Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

These are schematics, not boards. We wrote both .kicad_sch files with a small script of our own,
apart from the Rust writer, to state the exact form the writer must give. KiCad 10.0.9 then read
them as a program (kicad-cli sch export netlist) and gave the nets below. All lengths are
millimeters. Neutral coordinates have Y up; the files have Y down, y_file = 210 - y.

two-resistors.kicad_sch
  The neutral document is board-format/examples/valid/schematic-two-resistors.json. Its numbers
  are in board-format/examples/README.md.
  KiCad's nets: /IN = R1.1; /MID = R1.2, R2.1; /OUT = R2.2.

turned-symbols.json and turned-symbols.kicad_sch
  One symbol, corner, with pin 1 at (2, 1) and pin 2 at (5, 3). It is placed in all eight ways,
  first mirrored (x to -x), then turned counterclockwise. A label stands at each place where we
  worked out by hand that a pin must be. No wires. The label text is P (plain) or M (mirrored),
  the angle, and A (pin 1) or B (pin 2).

  Symbol  At         Angle  Mirror  Pin 1       Pin 2
  U1      (30, 150)  0      no      (32, 151)   (35, 153)
  U2      (50, 150)  90     no      (49, 152)   (47, 155)
  U3      (70, 150)  180    no      (68, 149)   (65, 147)
  U4      (90, 150)  270    no      (91, 148)   (93, 145)
  U5      (30, 120)  0      yes     (28, 121)   (25, 123)
  U6      (50, 120)  90     yes     (49, 118)   (47, 115)
  U7      (70, 120)  180    yes     (72, 119)   (75, 117)
  U8      (90, 120)  270    yes     (91, 122)   (93, 125)

  KiCad's nets: /P0A = U1.1, /P0B = U1.2, /P90A = U2.1, /P90B = U2.2, /P180A = U3.1,
  /P180B = U3.2, /P270A = U4.1, /P270B = U4.2, /M0A = U5.1, /M0B = U5.2, /M90A = U6.1,
  /M90B = U6.2, /M180A = U7.1, /M180B = U7.2, /M270A = U8.1, /M270B = U8.2.
