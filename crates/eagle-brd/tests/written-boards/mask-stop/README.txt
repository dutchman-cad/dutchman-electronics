Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

We wrote this XML for our solder mask tests. No CAD program saved it, so it
establishes our rule, not an export of Eagle. All lengths are millimeters.

mask-stop.brd: outline 40 by 30. Rules: mvStopFrame 0.2, mlMinStopFrame 3mil
(0.0762), mlMaxStopFrame 4mil (0.1016), mlViaStopLimit 0.35.

Each opening grows past its pad by mvStopFrame times the smaller side of the
pad, kept between the two bounds. Part U1 at (10,10), not turned:

| Pad | At (in U1) | Size dx by dy | Face | Growth per side |
|---|---|---|---|---|
| 1 | (0,0) | 1.5 by 0.3 | top | 0.0762 (smallest bound) |
| 2 | (3,0) | 1.6 by 0.44 | top | 0.088 |
| 3 | (6,0) | 0.5 by 0.7 | top | 0.1 |
| 4 | (9,0) | 0.6 by 0.54 | top | 0.1016 (largest bound) |
| 5 | (12,0), R90 | 1.6 by 0.5 | top | 0.1 |
| 6 | (15,0) | 1 by 0.44 | bottom | 0.088 |
| 7 | (18,0), stop="no" | 1 by 1 | top | covered, no opening |
| 8 | (0,4), drill 0.8 | diameter 1.5 | both | 0.1016 (largest bound) |
| 9 | (3,4), drill 0.2 | diameter 0.45 | both | 0.09 |

One hole without a pad, drill 1, at (6,4) in U1. Its opening is not measured;
we give it the board's value, 0.1016.

Vias, in signal N: (10,20), drill 0.2, diameter 0.45, covered; (12,20),
drill 0.4, diameter 1, open by 0.1016; (14,20), drill 0.36, diameter 0.45,
open by 0.09.

That Eagle multiplies the ring's diameter for drilled pads and vias is our
assumption: only the largest bound was measured there.
