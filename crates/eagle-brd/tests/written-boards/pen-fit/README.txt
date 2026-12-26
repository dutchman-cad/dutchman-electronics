Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

We wrote this XML by hand. The saved version is 7.7.0 so we can exercise the round
pen policy. It is a geometry regression, not an export from Eagle.

The outline is 12 mm by 8 mm. The GND polygon's centerline rectangle is (1, 1) to
(11, 7) mm, its round pen is 0.6 mm wide, and its isolation is 0.1 mm.
Its unobstructed outer copper bounds are (0.7, 0.7) to (11.3, 7.3) mm.
Two copper rectangles of no signal run from x=5 to x=7 mm, from y=0 to y=3.8 mm,
and from y=4.2 to y=8 mm. After isolation there is a neck no wider than 0.2 mm
between y=3.9 and y=4.1 mm. A 0.6 mm pen cannot pass through it.
The GND SMDs are 1 mm squares centered at (3, 4) and (9, 4) mm. Before pen fitting
they are joined by the neck; fitting alone would separate them. We keep only the needed removed neck patch
and issue a warning. The pour stays fixed copper so a refill cannot cut it.
The polygon has thermals=no and orphans=yes.

Tests also change just the saved version, the pen width, the neck width, or the
orphan switch; remove the two copper rectangles; and add a 0.1 mm GND track from
(3, 4) to (9, 4) mm. That track preserves the connection independently of the pour.
We test the same geometry with thermals=yes: until relief geometry is established,
we keep the solid connection and its existing warning.

We also move J2 from (9, 4) mm to (6, 4) mm, so its only pour contact is in the
narrow neck. Fitting alone would remove that contact. We retain its neck patch too.

conservative.brd is another hand-written board. It has the same dimensions, pads,
polygon, and pen. Its copper rectangles end at y=3.5 and start at y=4.5 mm, leaving
1 mm between them. The polygon isolation is 0.1 mm. It saves mdPadPad=0.3mm;
our existing conservative policy applies that largest clearance to these obstacles,
leaving only a 0.4 mm neck. The test compares a version with mdPadPad=0.1mm, whose
neck is 0.8 mm and fits the 0.6 mm pen. Both must keep the GND pads joined. Only
the conservative case needs the retained-neck warning. This is a geometry reference,
not a measured Eagle export or a claim about the program's clearance selection.

Another test adds a plain copper rectangle from (0, 6) to (4, 8) mm to narrow.brd.
The available copper corner near (0.7, 5.9) mm must still be rounded away while
we retain the remote neck at (6, 4) mm. Points (6, 3.89) and (6, 4.11) mm remain
inside the obstacle clearances and must receive no restored copper.

The overlapping-pour variant adds a same-net 0.1 mm pen polygon with centerline
corners (2.5, 3.97) and (9.5, 4.03) mm. It joins both pads through the gap, so
we need not restore the wider pour's removed neck. The rank variant instead adds
an OTHER-net rank-2 polygon of width and isolation 0.1 mm, with centerline corners
(5.3, 3.95) and (6.7, 4.05) mm. It must not occupy the earlier GND neck or short it.

Two more variants of narrow.brd: a plain copper ring at (9, 2) mm, radius 0.1 and width
0.4 mm, whose clearance the pen reaches all around, so its hole keeps its points; and a
second GND polygon, 0.1 mm wide with orphans=no, with centerline corners (5.6, 3.97) and
(6.4, 4.03) mm, while J2 moves to (3.5, 4) mm. Nothing is joined through the neck then, so
the second polygon touches no copper that is drawn, and it goes.
