Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Hand-written LibrePCB project of file version 0.1, in the form that published projects have (see
docs/librepcb/sources.md). No program made or opened it. All numbers are in millimeters and degrees.

Project "Old", version "v1", one board "main" with two copper layers. The file gives no thickness.
Outline: a square of 20 at (0,0). Cutout: a circle of radius 1 about (16,4), also on the outline layer.

Rules: mask 0.1 for every size; paste shrinks by 0.1 of the shorter side; vias with a drill up to 0.5 are covered.

Part J1 "Plug" at (10,10), mirrored to the bottom, with a stored turn of -90. This version stores the turn of a
mirrored part the other way, so it is turned 90. Its footprint, before it is placed:
  pad 1 (-2,0)  oval, 2.0 by 1.5, plated hole of 0.8, net GND
  pad 2 (2,0)   rectangle on the top, 1.0 by 2.0, turned 90
  pad 3 (0,2)   octagon on the bottom, 1.0 by 1.0
  silkscreen    a line 0.2 wide from (-3,-2) to (3,-2)
  bare hole     1.0 across at (1,-3)
On the board: pad 1 at (10,12), pad 2 on the bottom at (10,8) turned 0, pad 3 on the top at (8,10), the line on
the bottom from (12,13) to (12,7), and the bare hole at (13,9).

GND: trace 0.5 wide on bot_cu from pad 1 (10,12) to (5,5).
  via at (5,3): drill 0.3, 0.7 across, covered.
  via at (7,3): square, drill 1.0, 1.6 across, mask opens 0.1 around the ring.
Plane on top_cu, net GND, (1,1) to (19,19): clearance 0.3, joins pads solidly, islands removed.
Bare hole: 3.0 across at (3,17).
Text "J1" on the bottom at (12,12), mirrored, with a stored turn of -30: turned 30.
