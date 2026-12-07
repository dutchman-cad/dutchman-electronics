# Eagle XML outline and stack observations

We used only the ten pinned SparkFun CC BY-SA 4.0 boards in
[the fixture register](../../fixtures/eagle/boards.tsv); attribution remains in
[ATTRIBUTION.md](../../fixtures/eagle/ATTRIBUTION.md). We copied no boards.

All ten files have an `eagle` root, version 6.4 through 9.6.2, a drawing/board,
and a layer numbered 20 named Dimension. We read only board/plain wires on
that layer, never package-local wires. Coordinates are interpreted as mm:
Artemis has corners (0,0), (15,0), (15,10), (0,10); WS2812 is a 17.78 by 12.7 mm
rectangle. These values are consistent with metric design coordinates, while all
ten grids independently specify inch display units. Grid display units do not
rescale wire coordinates. Pro Micro's published size confirms millimeters
(see the end of this page).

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

All ten files have a designrules `layerSetup` parameter, observed as `(1*16)`
(WS2812, Tiny AVR Programmer, OpenLog, Pro Micro, Qwiic Joystick, LiPo Fuel
Gauge), `(1*2+15*16)` (RedBot), `(1*2*15*16)` (MicroMod ESP32),
`((1*2)+(15*16))` (Artemis) and `([15:(1*2)+15*16])` (Edge). We take the
copper stack from the layer numbers 1–16 it names, top to bottom in numeric
order, with names from the `layer` elements. RedBot's 2 is named 5V and 15 Gnd;
Artemis uses GND and VDD on its inner layers. In all ten files the layers marked
`active="yes"` among 1–16 are the same set; where they differ we follow
`layerSetup` and add an Info note. Without `layerSetup`, we use the active
layers. We do not force RedBot or Edge to two layers.

All ten include mtCopper (16 mm-valued entries) and mtIsolate (15 entries).
We select copper by layer number; the dielectric after a stacked copper layer
uses that layer's entry. For example MicroMod uses three 0.47751875 mm gaps
and four 0.035559375 mm copper layers. Artemis has 0.213359375, 1.0161,
and 0.213359375 mm gaps and four 0.035 mm foils. We sum the stacked foil and gap
thicknesses; mask and assembly planes are not established. Missing thickness
arrays use 1.6 mm with an Info note and evenly spaced copper depths.

We bound input by board-model MAX_INPUT_BYTES, XML nesting at 64, elements at
2,000,000, attributes per element at 128, each attribute at 65,536 bytes,
and dimension wires at 10,000 (also bounding quadratic chain matching).
Coordinates and radii are bounded at 100,000 mm; stack thickness at 100 mm.
We accept UTF-8 and major versions 6–9. We reject entity declarations and DTD
subsets (CDATA sections are read as text), and never load external DTDs. Other elements are counted by tag in
Dropped notes, including saved libraries, copper, holes, parts and text.

The generic tokenizer quick-xml 0.41.0 declares `license = "MIT"` in its
published Cargo metadata. Default features are disabled; its memchr dependency
declares `Unlicense OR MIT`, for which we use MIT. Neither is a format source.

Pro Micro's outline is 17.78 by 33.02 mm, which matches SparkFun's published
size of 0.7 by 1.3 inches ([hookup guide](https://learn.sparkfun.com/tutorials/qwiic-pro-micro-usb-c-atmega32u4-hookup-guide/hardware-overview));
a test checks it. The other boards are checked against their own Dimension
wire endpoints only.

MicroMod ESP32 saves one Dimension arc twice: (16.75,22) to (13.25,22),
curve -180. We read a wire that repeats another exactly, in either direction,
once and add an Info note; a closed loop of zero area is never a contour.

## Signal copper and placed pads

We observed signal-local wires with width and layer in OpenLog, Qwiic Joystick
and LiPo Fuel Gauge. We use the same signed curve construction as Dimension
wires and map the saved layer number through the active stack. Track arcs in
the neutral model run counter-clockwise, so negative sweeps exchange endpoints.

These three boards save libraries/packages and elements referring to library
and package names. Package pad coordinates are local to the element origin.
OpenLog C4 at (14.0462,8.509), R270, has pad 1 at (-0.85,0): we place it at
(14.0462,9.359). For a mirrored part (rotation `M`
prefix) we turn the local point by the angle first, then mirror it left to
right, then move it to the element origin. The order matters only for 90 and
270 degrees, and the boards settle it: pads of mirrored parts land on the ends
of their own signals' tracks. With this order, 22 of Pro Micro's 24 mirrored
contact pads sit on a track end of their signal (2 of 24 with the mirror applied
first), and 243 of Edge's 351 (126 the other way); on every board the share
matches the top-side parts'. Tests pin three of them to their track ends: Pro
Micro JP7 (MR90) pad 10 at (1.27,24.13), Qwiic Joystick JP7 (MR270) SMD 1 at
(3.81,44.196) and MicroMod ESP32 Q2 (MR90) SMD 3 at (19.095,10.3358), the last
two on the bottom copper. A mirror negates a pad's own turn. We exchange layers
1 and 16 for mirrored SMDs. We retain placements and values, with no models.

OpenLog saves SMD roundness 30 and 100; Qwiic Joystick also saves 30, while
LiPo Fuel Gauge saves 100. We interpret the percentage as corner diameter
relative to the shorter rectangle side (100 gives semicircular ends). This
interpretation is an approximation without an independently measured corner.
Round through pads occur in these three boards; Tiny AVR Programmer also has
square and octagon pads, and RedBot has octagons. We use a regular octagon
with the saved diameter across flats. No long or offset pad occurs in the ten
boards; we omit unobserved shapes with a note rather than invent dimensions.

Tiny AVR Programmer, Qwiic Joystick and MicroMod ESP32 contain pads without
diameter. The bytes leave an automatic annulus to design rules; they do not
supply a resolved size. We approximate these as 1.5 times drill and count that
assumption in an Info note. Each through pad is one pad on a layer that
stands for all copper, as in the other readers, without a hole or plating
yet; we count the omitted drills. Holes come in step 4.

OpenLog, Qwiic Joystick and LiPo Fuel Gauge signal polygons contain only vertex
children, with width/isolate settings, not clearance-resolved fill contours.
We draw none of these boundaries as copper and count omitted pours per saved
layer. We do not synthesize thermals or clearances. Package graphics, vias,
holes, text, masks and unsupported data continue to receive counted notes.
Copper input objects and expanded pad shapes are each limited to 200,000;
the existing XML element and input limits also apply to saved libraries.
