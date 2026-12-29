Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

mask-twice.brd was written by hand. It is 10 x 10 mm with its lower left corner at (0, 0), and has
one polygon on tStop (layer 29), pen 0.2 mm, and nothing else.

The polygon is a square from (3, 3) to (7, 7), drawn clockwise. Two slits go down from its top edge
to two circles of radius 0.4 mm, at (4, 5) and (6, 5). The circle at (6, 5) turns the other way than
the square (curve 180), so it is a hole. The circle at (4, 5) turns the same way (curve -180), so the
outline goes around that area twice. The two sides of its slit cross each other: they are at
x = 3.999 at one end and 4.001 at the other.

We open the area at (4, 5) and keep the hole at (6, 5). No file from Eagle shows what Eagle does.
