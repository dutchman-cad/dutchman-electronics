Original test board made for Dutchman Electronics. Released under CC0 1.0 (public domain): https://creativecommons.org/publicdomain/zero/1.0/

We made these sources for testing. Circuit JSON was generated from the adjacent
TSX with @tscircuit/cli 0.1.2491, tscircuit 0.0.3303, circuit-json 0.0.564.
All lengths below are mm; angles are counterclockwise degrees, Y up.
Tests read the generated JSON without installing or executing tscircuit.

feature-sweep: 100 x 80, centered at (0,0), thickness 2, four copper layers.
Cutouts: 6 x 4 at (-40,28); radius 2 at (-30,28); 6 x 4 rotated 30 at
(-20,28); triangle (-10,26),(-6,26),(-8,30). Nonplated holes: 4 x 2 pill
at (10,-28), 4 x 2 oval at (20,-28), diameter 2 at (0,28).
Plated holes at y=15: circle outer 2 / drill 1 at x=-40; pill outer 2 x 4 /
drill 1 x 3 at x=-30; oval outer 4 x 2 / drill 3 x 1 at x=-20; rectangle
4 x 3 rotated 30 / drill 1 at x=-10; rectangle 5 x 4 and pill drill 1 x 3,
both rotated 30, at x=0. A polygon plated pad centered (-40,-12) has local
corners (+/-2,+/-2), drill diameter 1, hole offset (+0.5,0): drill center
(-39.5,-12), copper bounds (-42,-14)..(-38,-10). Copper area before its
drill is 16; drill area pi/4. Both faces retain this copper and drill.
SMT pads at y=2: 4 x 2 rectangle rotated 30 at x=-40; pill 4 x 2, radius 1
at x=-30; same pill rotated 45 at x=-20; triangle (-12,0),(-8,0),(-10,4).
Silkscreen: filled 6 x 4 rectangle at (15,28), area 24, bounds
(12,26)..(18,30); rounded 6 x 4 rectangle radius 1 / pen 0.2 at (25,28);
circle radius 2 at (35,28); path (10,16),(14,20),(18,16), pen 0.3.
Text ANCHOR at (20,10), top_left, 30 degrees, size 2; BOTTOM at (35,10),
bottom_right, 45 degrees, size 2, bottom side. Nine Ab1 labels at y=-33,
x=-35+9*i, size 1, angle 15*i, enumerate the nine anchor alignments.
Trace: width 0.4 from (10,0) to (20,0) on top, via at (20,0) drill 0.7 /
outer 1.3, then to (30,0) on bottom. Explicit via at (35,0), drill 0.5 /
outer 1. The routed via appears in both the route and an explicit pcb_via.
Inner1 pour request (5,-25)..(25,-15) exports a 19.6 x 9.6 ring after the
0.2 clearance. Both pours connect to GND (source_net_0). Top masked pour request (28,-25)..(43,-15). Courtyard 8 x 6
at (-30,-15), courtyard circle radius 3 at (-15,-15). Fabrication FAB at
(0,-15), rectangle 4 x 2 at (5,-10), path (10,-10),(15,-10),(15,-7).

panel: 60 x 30 panel with two 20 x 20 boards centered (-15,0) and (15,0),
thickness 1.6, centered drill diameters 2 and 3 respectively. The generated
JSON has two pcb_board records and one pcb_panel. We read one board at a
time (one-based --board index). Each board has one hole, zero pads and zero
traces; the panel substrate is omitted with a note.

Exporter limitations observed: cutout cornerRadius is not emitted; silkscreen
circle isFilled is not emitted. The source preserves the latter request to
record the distinction. courtyardpill is unregistered despite a public prop
type; we exclude that rejected element from the executable probe. Board outline
points expose coordinates and castellations, but no arc field in props 0.0.746.
See docs/tscircuit-feature-gaps.md for comparison results and remaining gaps.
