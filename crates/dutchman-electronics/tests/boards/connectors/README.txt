Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

We wrote these boards by hand. All lengths are in mm. We use design coordinates below.

ports.kicad_pcb and ports.kicad_sch
The rectangle runs from (100,-140) to (160,-100). The stated thickness is 1.6.
With both mask layers, the default stack gives a board top at 1.51 and bottom at 0.
Each pad is a 1 mm square. J1 and CN2 have local pads at (0,0) and (2,0).
J1 turns 90 degrees on top about (110,-110), faces up, and centers on (110,-109).
Pin 1 is RETURN on GND at (110,-110). Pin 2 on BUS is at (110,-108).
CN2 turns -90 degrees on the bottom about (120,-110), faces down, and centers on
(120,-111). Pin 1 on BUS is at (120,-110). Pin 2 at (120,-112) has no net.
P3 on top at (130,-110) has no turn. Its Conn_02 symbol alone identifies it.
Pin 1 is RX on SIG at (129,-110). Pin 2 is TX on N1 at (131,-110).
The symbol at (25.4,25.4) has pins 3.81 above and below it in the schematic.
X4 at (140,-110) has only a reference prefix. R5 at (145,-110) has only
a connector footprint. Neither qualifies. We also check a copy where J1 pin 2
shares number 1 with pin 1, so the number has no single point or net.

sockets.brd and sockets.sch
The rectangle runs from (0,0) to (40,30). The default thickness is 1.6.
Both packages have 1 mm square pads at (0,1) and (2,1) and turn 90 degrees.
X1 at (10,10) mirrors across X after turning. It faces horizontally on the
bottom, centered at (11,11,0). Pin 1 at (11,10) is on BUS. Pin 2 at (11,12)
has no net. Neither has a pin name.
P2 at (20,10) on top has center (19,11,1.6). Its symbol CONN2 alone identifies
it. The gate connects RX to pad 1 at (19,10) without a net and TX to pad 2
at (19,12) on BUS. The symbol pins are 2.54 apart. Facing is unknown.

We also check copies of the KiCad layout with P3 changed to package Other
and with P3 pin 1 called TX in the layout while the schematic says RX.

For the pin limit we make a 520 by 10 rectangle in memory, thickness 1.6.
J1 is on the bottom at (1,-5) with no turn. Pads 0 through 512 are squares
0.5 on a side, spaced 1 apart along X, centered together at (257,-5,0).
We expect 512 pins and a note for the remaining pin.
