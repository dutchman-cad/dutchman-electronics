Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

We wrote these files ourselves, as text and without a design tool. All
dimensions are in millimeters.

heat.kicad_pcb
The outline runs from (0,0) to (120,80). Thickness is 1.6. The board counts
Y down, and we give file coordinates here. The design has Y up, so (20,20)
becomes (20,-20). The setup covers all vias with solder mask on both sides.

U1 to U8 have the footprint HEAT_5x5: pad 9 is 5 by 5 at the center on the
net HEAT1 to HEAT8, and pads 1 and 2 are 0.8 by 2 at X offsets -3.2 and 3.2
without a net. Except for U6 each has four vias of its net at the offsets
(+-1.5,+-1.5), 0.6 wide with a 0.3 drill. The copper named below is a filled
pour of the same net on the other face.
- U1 at (20,20), with the text HOT. Copper from (14,16) to (26,24), under
  the mask. A track of the net NEAR, 0.2 wide at X = 26.6, is 0.5 beside the
  copper. A track of the net FAR at X = 10.9 is 3 away.
  Surface: center (20,20), 12 by 8.
- U2 at (50,20). Copper from (40,10) to (60,30). The mask is open from
  (41,11) to (59,29). The pad grown by 5 on each side cuts the copper.
  Surface: center (50,20), 15 by 15, bare.
- U3 at (80,20). Copper from (74,16) to (86,24). The mask is open from
  (80,14) to (88,26), over the right half.
  Surface: center (80,20), 12 by 8, half bare.
- U4 at (105,20), turned by 30 degrees. Copper 10 by 6 about the same
  center, turned by 30 degrees too. Surface: center (105,20), 10 by 6.
- U5 at (20,45) on the bottom. Copper on top from (16,42) to (26,48).
  Surface: center (21,45), 10 by 6, facing up.
- U6 at (50,45) has copper from (44,41) to (56,49) and no via.
- U7 at (80,45) has a pour from (74,41) to (86,49) that is saved unfilled.
- U8 at (105,45) has vias and no other copper.

The outer copper is 0.035 thick on a board body from 0 to 1.51. The copper
faces are at 1.545 on top and -0.035 on the bottom.

U11 at (20,68) on top, turned by 90 degrees, and U12 at (50,68) on the bottom
have the footprint SOIC_8: eight pads of 0.6 by 1.5, 1.27 apart, in two rows
at Y offsets -2.65 and 2.65. Its standard body is 4.9 by 3.9 and its top is
1.55 above the plane of the part. These planes are at 1.595 on top and -0.085
on the bottom, so the lids are at 3.145 and -1.635.

heat.csv
The table for this board. It names the HEAT_5x5 parts for copper, and U11 and
U12 for the lid.

heat.brd
The outline runs from (0,0) to (40,30), with Y up. U1 at (20,15) has the pad
EP, 5 by 5, on the net HEAT, and four vias as above. A polygon of the net on
the bottom has corners at (14.1,11.1) and (25.9,18.9) and is drawn 0.2 wide,
so its copper reaches from (14,11) to (26,19) with corners of radius 0.1. The
file holds no fill. We work it out. The rules cover vias with a drill up to
0.6 with solder mask. A track of the net NEAR, 0.2 wide at X = 26.6, is 0.5
beside the copper. Surface: center (20,15), 12 by 8 less the round corners.
