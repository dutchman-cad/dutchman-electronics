Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Hand-written XML, not saved or exported by Eagle. All lengths are millimeters.
Outline: (0,0) to (60,50). Two copper layers; no pads, holes, or bodies.
Every text has size 1. Plain text anchors: x=5, y=layer-15 on 21, 22,
25, 26, 27, and 28. Each layer also has a line x=8 to 9 at that y, width 0.2.
Plain 21 says >VALUE and plain 22 says >NAME; these remain literal texts.
Package P has >NAME on 25 at (0,0), >VALUE on 27 at (0,2), >VALUE on 21
at (0,4), and >NAME on 22 at (0,6). Literal package-name on 26 at (0,8)
and package-value on 28 at (0,10) are drawn for smashed parts too.
Package lines on 25 and 27 run x=0 to 1 at y=12 and 14, width 0.2.
R1 (15,5), R0, and R2 (40,5), MR0, are unsmashed, values 1k and 2k.
R3 (15,30), R0, and R4 (40,30), MR0, are smashed, values 3k and 4k.
Their NAME attributes use the part origins; VALUE attributes sit 2 mm above.
Attributes are on 25/27 for R3 and 26/28 for R4, in board coordinates.

All: 26 texts and 14 lines. Names: 16 texts and 8 lines, omitting 10 value
texts and 6 lines. None: 6 texts and 2 lines, omitting 10 name texts,
10 value texts, and 12 lines. The 6 retained texts belong to layers 21/22:
the two literal plain texts and the name/value placeholders of R1 and R2.
Each choice has equal counts on each face. Part values never change.
