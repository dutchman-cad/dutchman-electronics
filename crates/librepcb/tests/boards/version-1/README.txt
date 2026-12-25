Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

Hand-written LibrePCB project of file version 1, in the form that published projects have (see
docs/librepcb/sources.md). No program made or opened it. All numbers are in millimeters.

Project "Pair", version "v1", with two boards, "first" and "second". Each is 1.6 thick, has two copper layers,
and opens the mask by a tenth of the size, from 0.05 to 0.2. Vias with a drill up to 0.5 can be covered.

"first" is a square of 10 at (0,0).
  via at (2,2): drill 0.3, 0.7 across, mask by the rule: opens by 0.07.
  via at (4,2): drill 0.3, 0.7 across, covered.
  via at (6,2): drill 1.0, 3.0 across, mask opens by 0.25.
  Plane on top_cu, no net, a triangle (1,1), (9,1), (9,9): clearance 0.3, joins no pad, keeps islands.
"second" is a square of 20 at (0,0) with a bare hole of 1.0 at (5,5), whose mask opens by 0.1.
