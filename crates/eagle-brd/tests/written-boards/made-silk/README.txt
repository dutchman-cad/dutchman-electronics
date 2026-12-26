Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

We wrote this XML for our printing policy tests, using the documented shape syntax.
No CAD program saved it. It establishes our choices, not a format export rule.
All positions, sizes, and widths below are millimeters; rotations are degrees.

full.brd: outline 60 by 40. Package P has one 1 mm line, width 0.2, on 21;
a name at (0,1), size 1, on 25; a value at (0,3), size 1, on 27.
A, B, C, D: (10,10), (20,10), (30,10), (40,10), no turn.
E, F: (10,25), (20,25), MR0. Each placement counts separately.
Normal plain revision texts: (5,3) on 21, (5,33) on 22, size 1.
_tsilk, number 121: four matching 1 mm lines,
width 0.2, at y=10 and x=10,20,30,40; REV-MADE-TOP at (5,5), SR180.
_bsilk, number 122: matching lines (9,25)-(10,25), (19,25)-(20,25);
REV-MADE-BOTTOM at (5,30), SMR180. Revision text sizes are 1.
Coverage: top 4/4, bottom 2/2. Normal drawing counts: top 5 on 21, 4 on 25,
4 on 27; bottom 3 on 22, 2 on 26, 2 on 28. Extra counts: top 5, bottom 3.

top.brd and bottom.brd: remove only the opposite extra layer's drawings.
empty.brd: both extra layers listed but empty; all normal drawings unchanged.
other-name.brd: 121 named tSilk, 122 named Other; neither qualifies.
other-number.brd: 121 becomes 203 named _TSILK; still qualifies.
half.brd: omit the extra lines at x=30 and 40; top coverage exactly 2/4.
partial.brd: replace all extra top drawings by one disc at (55,35), radius 1;
top coverage 0/4. The bottom remains full.
labels.brd: partial.brd with the disc replaced by three texts of size 1 on 121:
VBB (10,10), GND (20,10), 5V (30,10). They lie on parts A, B, and C, but no
outline is drawn again: coverage 0/4, and no part name is written.
own-names.brd: the texts are A (10,12), B (20,12), and 5V (30,10): 2 of the 4
part names, coverage 0/4.
no-parts.brd: full.brd with no placements; top extra/normal counts 5/1.
no-parts-partial.brd: add five normal top discs at (1,1), (3,1), (5,1),
(7,1), (9,1), radius 1; top extra/normal counts 5/6.

shapes.brd: T at (10,10), R90; B at (40,10), MR90, both use P.
Package P, layer 121: wire (0,0)-(2,0), curve 90, width 0.2;
ring center (0,2), radius 1, width 0.2; rectangle (0,4)-(2,5);
polygon (0,6),(2,6) with outgoing curve 90,(2,8), edge width 0.2;
NEW at (0,10), SR180, size 1. BOTTOM at (0,12), SMR180, size 1, on 122.
Plain OLD at (1,1), size 1, on 21. No normal package ink, so no qualifying parts.
The top extra layer has 10 readable source drawings after placement; the bottom has 2.
We keep each custom layer on its named side even for B. Wire start/end after placement:
T (10,10)-(10,12), B (40,10)-(40,12), with reversed curve on B.

ring.brd: partial.brd with the extra top disc replaced by a ring centered on
(10,10), radius 8, width 0.2. Its box encloses A but its ink misses every part;
coverage remains 0/4.
unreadable.brd: top.brd with extra wire widths zero and extra text size zero.
There are 5 extra source drawings, none readable; normal layers must remain.
