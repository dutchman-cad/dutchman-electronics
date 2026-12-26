Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Written by fixtures/board-data/formats.py, not by a board program. It is one small board in six
formats: parts.xml (IPC-2581), odbpp (an ODB++ job), parts.cad (GenCAD), librepcb (a LibrePCB
project), fritzing (the files of a sketch, which the tests pack into a .fzz), and
parts.circuit.json (tscircuit). The layouts of the files are those of our own boards in each
reader's tests/boards folder.

Lengths are in millimeters from the lower left corner, with Y up. The board is 50 x 30 and 1.6
thick, with two copper layers. No part is turned, and all are on top except TP2. A pad with a hole
is round, 1.8 with a hole of 1.0; the others are rectangles.

    J1    Header_3           pads with holes: 1 VIN (5, 17.54), 2 SIG (5, 15), 3 GND (5, 12.46)
    TP1   TestPoint          pad 1 SIG (15, 25), 1.5 x 1.5
    TP2   TestPoint_Hole     on the bottom: pad 1 GND (45, 5) with a hole
    BTN1  PushButton_NO      pads 1.2 x 1.2: 1 SIG (22, 25), 2 GND (28, 25)
    JP1   SolderJumper_Open  pads 1 x 1.5: 1 VIN (36, 25), 2 SIG (37.5, 25), 3 GND (39, 25)
    U1    Chip               pad 1 HEAT (25, 12), 4 x 3

Two parts are near misses. Neither may be taken for a connector:

    J9    Bracket            a connector's reference only: pad 1 GND (5, 5) with a hole
    R9    Header_2           a connector's footprint only: pads 1 x 1, 1 VIN (40, 15), 2 SIG (42, 15)

Under U1 (in all but GenCAD and Fritzing):

- Two vias of HEAT at (24, 12) and (26, 12), 0.8 with a hole of 0.4, covered by the solder mask.
- On the bottom, copper of HEAT from (19, 8) to (31, 16), and of GND from (31.5, 8) to (34, 16),
  both covered.
- LibrePCB files never hold the copper of a plane. There, a trace of HEAT 4 wide joins the vias on
  the bottom, and a GND plane goes from (1, 1) to (49, 29).

What differs:

- IPC-2581: the footprint of JP1 is SolderJumper, and the parts list gives it the value Open.
- Fritzing: a part's name is in small letters with hyphens, such as header-3.
- tscircuit: J1 has no footprint name; its kind is simple_pin_header.
- The GenCAD and Fritzing files do not state the thickness.

The tables: pins3.json and pins4.json are interfaces of 3 and 4 contacts in a row with a pitch of
2.54, socket.csv, plug.csv, and socket4.csv are module maps for J1, and heat.csv and
heat-altium.csv are heat sink maps.
