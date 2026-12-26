Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Hand-written Eagle XML arithmetic fixture, not saved or exported by Eagle.
All lengths are millimeters. Every text has size 1 and anchor (10,20).
Plain texts have saved turns 0, 90, 180, 270, SR180, MR180, and 135 degrees.
The plain right-angle texts have model turns 0, 90, 0, and 90. The latter two swap
bottom-left to top-right while keeping the saved anchor. Spin keeps 180, the mirrored
180 text flips to model turn 0, and the oblique text keeps 135.
An unsmashed part at (10,20), R90, has text at its origin, R90: total 180.
A smashed part at (30,40), R90, has an attribute at (10,20), R180: total 180.
Both become model turn 0, top-right. Attribute coordinates are already on the board.
The tests generate each alignment at 180, check both reversed anchors, and
check that spin preserves all nine alignments. These are arithmetic checks;
we still need the CC0 program exports listed in docs/eagle/format-notes.md.
Tolerance: 0.001 mm and 0.001 degree.

Model coordinates also compensate for neutral text-box padding at ratio 8.
At size 1 the centerline height is 0.92 and the pen is 0.08.
The local correction for bottom-left is (-0.05664,-0.0796);
for top-right it is (-0.14336,-0.0032), before mirror and rotation. The top-right value
includes the 0.2 mm that an Eagle text box of size 1 reaches past its ink.
