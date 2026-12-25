Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Hand-written LibrePCB project of file version 2, in the form that published projects have (see
docs/librepcb/sources.md). No program made or opened it. All numbers are in millimeters and degrees.

Project "Lamp", version "v3", one board "main".

Board: 1.2 thick, four copper layers (top_cu, in1_cu, in2_cu, bot_cu).
Outline: (0,0) to (40,20). The corner at (40,20) is rounded: an arc of radius 2 about (38,18).
Cutout: (18,13) to (22,16).

Rules: mask 0.1 for every size. Paste shrinks by 0.1 of the shorter side. Via ring: a quarter of the
drill, from 0.2 to 2.0. Vias with a drill up to 0.5 can be covered. Net class "power" (net GND) has a
via drill of 0.8; net OUT takes the board's 0.3.

Part U1 at (10,10), turned 90, on the top, locked. Part U2 at (30,10), turned 90, on the bottom.
Their footprint, before it is placed:
  pad 1 (-2,1)   2.0 by 1.0, corners of 0.25, paste by the rule: 0.1 smaller on each side
  pad 2 (2,1)    round, 1.2 across, turned 30, plated hole of 0.6
  pad 3 (-2,-1)  octagon, 2.0 by 1.0, mask opens by 0.2, no paste, clearance 0.3
  pad 4 (2,-1)   own outline: a square of 1.0 with a half circle of radius 0.5 on its right side;
                 the mask covers it
  silkscreen     a line 0.2 wide from (-3,2) to (3,2), then a clockwise quarter circle of radius 1
                 to (4,1)
  courtyard      (-4,-2) to (4,2), line of width 0
  hidden grab    (-1,-1) to (1,1)
  copper dot     0.5 across at (0,0)
  bare hole      1.0 across at (0,-1)
On the board U1's pads are at (9,8), (9,12), (11,8), and (11,12), and its bare hole at (11,10).
U2's are at (29,12), (29,8), (31,12), and (31,8), and its bare hole at (31,10).
Nets: U1 pad 1 GND, pad 2 OUT; U2 pad 1 OUT; all others none.
U1's value is "{{NAME}} of {{PROJECT}}": "U1 of Lamp". Its field RESISTANCE is 10 kiloohm.

GND: trace 0.5 wide on top_cu from U1 pad 1 (9,8) to (9,5), one from (12,5) to (9,5), and one 0.25
wide on in1_cu from (12,5) to (15,5).
  via at (12,5): drill 0.8 from the net class, ring by the rule: 1.2 across. Its mask setting is off, but the
                 drill is too large to cover, so the mask opens 0.1 around the drill: 1.0 across.
  via at (15,5): drill 0.4, 0.9 across, from in1_cu to bot_cu, mask opens by 0.15.
OUT:
  via at (20,5): drill 0.3 from the board, 0.8 across, mask by the rule.
  pad at (24,5): on the bottom, oval, 2.5 by 1.0, turned 20, with a plated slot 0.6 wide and 1.4 long along it.

Plane on bot_cu, net GND, (1,1) to (39,19): priority 3, narrowest copper 0.2, clearance 0.25 (0.5 to
the edge, 0.4 to bare holes), thermal gap 0.3, spokes 0.35 wide, islands removed.
Keepout (33,13) to (37,17) on top_cu and in2_cu: no copper, no planes.

Bare holes: 2.0 across at (3,17), mask opens by 0.5; a slot 1.0 wide from (5,17) to (7,17), covered; a bent
slot from (9,17) to (11,17), which we leave out.

Texts, 1.0 high with a line of 0.2:
  "U1" at (8,12), turned 270. It turns itself upright: turned 90, with its right top at the same point.
  "Lamp v3" at (20,18), centered.
  "Back" on the bottom at (30,2), mirrored, turned 180. It turns itself upright: turned 0, right top.
