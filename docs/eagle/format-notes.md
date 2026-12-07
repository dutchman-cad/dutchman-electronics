# Eagle XML outline and stack observations

We used only the ten pinned SparkFun CC BY-SA 4.0 boards in
[the fixture register](../../fixtures/eagle/boards.tsv); attribution remains in
[ATTRIBUTION.md](../../fixtures/eagle/ATTRIBUTION.md). We copied no boards.

All ten files have an `eagle` root, version 6.4 through 9.6.2, a drawing/board,
and a layer numbered 20 named Dimension. We read only board/plain wires on
that layer, never package-local wires. Coordinates are interpreted as mm:
Artemis has corners (0,0), (15,0), (15,10), (0,10); WS2812 has a 10.16 mm
square. These values are consistent with metric design coordinates, while all
ten grids independently specify inch display units. Grid display units do not
rescale wire coordinates. Independent published-size verification remains
outstanding; tests compare an independent XML endpoint pass instead.

RedBot's lower-left corner runs from (236.22,-3.81) to (238.76,-6.35)
with curve=90. The tangent joins its vertical left and horizontal bottom
edges when positive curve means counter-clockwise included angle in degrees.
MicroMod ESP32 has both signs and a -180 notch, confirming that curve is a
signed sweep rather than a radius. We derive circular centers from the chord
and signed half-angle, retaining exact circular segments. Endpoint chaining
uses 0.001 mm tolerance. Degenerate arcs and open chains receive counted notes.
Largest absolute enclosed area selects the outer contour. Ray intersections with straight and circular edges classify inner contours.
Separate contours are noted rather than merged into invented geometry.

Edge contains multiple individual board contours and rectangular rails on layer
20. We have not established one enclosing panel boundary: we retain the largest
closed contour and note all separate contours. A full panel solid is not yet
supported. This is a limitation of this outline step.

All ten files declare active copper with layer elements and designrules
layerSetup. WS2812, Tiny AVR Programmer, OpenLog, Pro Micro, Qwiic Joystick,
and LiPo Fuel Gauge use 1 and 16. Artemis, MicroMod ESP32, **RedBot and Edge**
use 1,2,15,16. RedBot's 2 is named 5V and 15 Gnd; Artemis uses GND and PWR
on its inner layers. We retain active copper names in numeric stack order.
We do not force RedBot or Edge to two layers.

All ten include mtCopper (16 mm-valued entries) and mtIsolate (15 entries).
We select copper by layer number; the dielectric after an active copper layer
uses that layer's entry. For example MicroMod uses three 0.47751875 mm gaps
and four 0.035559375 mm copper layers. Artemis has 0.213359375, 1.0161,
and 0.213359375 mm gaps and four 0.035 mm foils. We sum active foil and gap
thicknesses; mask and assembly planes are not established. Missing thickness
arrays use 1.6 mm with an Info note and evenly spaced copper depths.

We bound input by board-model MAX_INPUT_BYTES, XML nesting at 64, elements at
2,000,000, attributes per element at 128, each attribute at 65,536 bytes,
and dimension wires at 10,000 (also bounding quadratic chain matching).
Coordinates and radii are bounded at 100,000 mm; stack thickness at 100 mm.
We accept UTF-8 and major versions 6–9. We reject entity declarations and DTD
subsets, and never load external DTDs. Other elements are counted by tag in
Dropped notes, including saved libraries, copper, holes, parts and text.

The generic tokenizer quick-xml 0.41.0 declares `license = "MIT"` in its
published Cargo metadata. Default features are disabled; its memchr dependency
declares `Unlicense OR MIT`, for which we use MIT. Neither is a format source.
