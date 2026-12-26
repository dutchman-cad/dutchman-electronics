Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

We wrote this XML by hand. The saved version is 7.7.0 so we can exercise the measured
pen policy. It is a geometry regression, not an export from Eagle.

The outline is 12 mm by 8 mm. The GND polygon's centerline rectangle is (1, 1) to
(11, 7) mm, its round pen is 0.6 mm wide, and its isolation is 0.1 mm.
Its unobstructed outer copper bounds are (0.7, 0.7) to (11.3, 7.3) mm.
Two copper rectangles of no signal run from x=5 to x=7 mm, from y=0 to y=3.8 mm,
and from y=4.2 to y=8 mm. After isolation there is a neck no wider than 0.2 mm
between y=3.9 and y=4.1 mm. A 0.6 mm pen cannot pass through it.
The GND SMDs are 1 mm squares centered at (3, 4) and (9, 4) mm. Before pen fitting
they are joined by the neck; afterward they are separate and receive a warning.
The polygon has thermals=no and orphans=yes.

Tests also change just the saved version, the pen width, the neck width, or the
orphan switch; remove the two copper rectangles; and add a 0.1 mm GND track from
(3, 4) to (9, 4) mm. That track preserves the connection independently of the pour.
We test the same geometry with thermals=yes: until relief geometry is established,
we keep the solid connection and its existing warning.

We also move J2 from (9, 4) mm to (6, 4) mm, so its only pour contact is in the
narrow neck. Fitting removes that contact and still reports the separated pad.
