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

When the design rules give both arrays, the reader lists the sheets of the
stack: each copper layer, and below it, except for the last, a dielectric with
that layer's `mtIsolate` entry. A written board then has a physical stack. The
files name no material here, so none is given. A sheet of no thickness, or a
layer map, leaves the sheets out. Our `f03-smd` and `f08-4layer` boards test
this.

### Core or prepreg

`layerSetup` joins the copper layers with `*` and `+`. Our Fusion boards read `*`
as a core and `+` as a prepreg: `f03-smd` saves `(1*16)` for its one 1.5 mm core,
and `f08-4layer` and `f09-blind-buried` save `(1+2*15+16)` and
`([2:1+(2*15)+16])`, for which their design tables give a prepreg, a core, and a
prepreg. We give each dielectric of the stack that type when the rule joins
exactly the layers of the stack one by one. A rule with two cores around one
copper layer, such as `(1*2*15*16)`, is no build that can be made, so we leave
every type out and give a note. Parentheses and brackets say how vias are built
and do not change the type.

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
Dropped notes, including saved libraries, copper, holes, parts, and text.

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

## Pad rings

A through pad saves one `diameter` and one shape. On inner layers, its copper is not
that: it is a circle by the inner rule, drill + 2 x clamp(drill x `rvPadInner`,
`rlMinPadInner`, `rlMaxPadInner`), whatever is saved.

We measured this on the published Gerbers of SparkFun Edge (CC BY-SA 4.0, saved by
Eagle 9.2.2; commit and hashes in `fixtures/eagle/boards.tsv` and `gerbers.tsv`). Its
rules are 0.25, 3mil, and 20mil. All its 180 through pads are round.

| Drill, mm | Saved, mm | Flashed on GTL and GBL, mm | Flashed on GL2 and GL3, mm |
|---|---|---|---|
| 0.508 | 1.0 | 1.0 | 0.762 |
| 1.016 | 1.8796 | 1.8796 | 1.524 |

Each pad is flashed once, at its drill, on each of the two inner layers. This includes
the 18 pads that no signal names, and the pads that no track or pour of their net
reaches on that layer. So a pad keeps its ring where nothing connects to it.

We give every through pad of a board with inner layers this circle around its drill on
each inner layer, and our own fill clears or joins that circle there. When a rule is
missing or unreadable, the pad keeps its outer shape on the inner layers, and a
warning counts the pads. Two-layer boards are not affected.

Not measured, so an assumption until a test board shows it:

- An offset pad's inner ring lies around the drill, not around the middle of its outer
  shape.
- A saved diameter below the inner rule also takes the rule, as vias do.
- Fusion and Eagle 9.7 do the same as 9.2.2. They do for vias.

RAMBo 1.3L (CC BY-SA 3.0, saved by Eagle 6.5.0; see the provenance log) shows that square,
octagon, and long pads are round inside too, by the same rule. It also shows the outer
layers. Its outer rules are 0.25, 12mil, and 12mil on both sides, so each ring is the drill
plus 2 x 0.3048 mm:

| Shape | Drill, mm | Saved, mm | Drawn on GTL and GBL, mm | Ring by the outer rule, mm |
|---|---|---|---|---|
| Round | 1.016 | none | 1.626 | 1.626 |
| Round | 2.2 | none | 2.809 | 2.810 |
| Round | 0.7 | 1.27 | 1.311 | 1.310 |
| Octagon | 0.95 | 1.55 | 1.560 | 1.560 |
| Octagon | 0.95 | 1.6764 | 1.676 | 1.560 |
| Long | 1.016 | none | 1.626 wide, 3.251 long | 1.626 |
| Long | 1.397 | none | 2.007 wide, 4.013 long | 2.007 |

So a pad's outer diameter is the larger of the saved one and drill + 2 x clamp(drill x
`rvPadTop`, `rlMinPadTop`, `rlMaxPadTop`), and a long pad's length follows from that
diameter. We use this for boards saved before 9.7. From 9.7 on, we keep a saved diameter, as
we do for vias, and use the rule only where none is saved.

Not measured, so an assumption: a ring between the two limits (the inner rings and the vias
do follow the ratio), and Eagle 9.7 and Fusion. The model holds one size for both sides, so
a pad has the top rule's ring; where the bottom rule differs or is missing, a warning counts
the pads. Without a readable top rule, a pad without a diameter gets 1.5 times its drill,
with a note.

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
LiPo Fuel Gauge saves 100. The percentage is the corner diameter relative to the
shorter rectangle side (100 gives semicircular ends); see
[Rounded corners of surface pads](#rounded-corners-of-surface-pads).
Round through pads occur in these three boards; Tiny AVR Programmer also has
square and octagon pads, and RedBot has octagons. We use a regular octagon
with the saved diameter across flats. No long or offset pad occurs in the ten
boards; we omit unobserved shapes with a note rather than invent dimensions. The Fusion
Electronics test boards add the long pad, which we read as an oval (see
[Fusion Electronics](fusion.md)); the offset pad is described under [Offset pads](#offset-pads).

Tiny AVR Programmer, Qwiic Joystick, and MicroMod ESP32 contain pads without
diameter. The bytes leave an automatic annulus to design rules; they do not
supply a resolved size. They get the ring of the outer rule ("Pad rings" above), and an
Info note counts them. Each through pad is one pad on a layer that
stands for all copper, as in the other readers, with a round plated drill.

OpenLog, Qwiic Joystick, and LiPo Fuel Gauge signal polygons contain only vertex
children, with width/isolate settings, not clearance-resolved fill contours.
We reconstruct these boundaries as described in Computed signal polygon copper
below, including clearance subtraction and disclosed thermal approximations. Package graphics,
text, masks, and unsupported data continue to receive counted notes.
Copper input objects and expanded pad shapes are each limited to 200,000;
the existing XML element and input limits also apply to saved libraries.

A signal lists each pad that it joins as a `contactref`, so a pad that no
signal names is on no net. When two signals name one pad, its net is not known,
and the reader does not claim to know the nets of the board's copper.

## Rounded corners of surface pads

A surface pad without a `roundness` of its own takes its corners from the design rules.
The radius is `srRoundness` times half the pad's smaller side, at least
`srMinRoundness`, and at most `srMaxRoundness`. A pad with its own `roundness` has a
corner diameter of that percentage of its smaller side, and `srMaxRoundness` does not
limit it.

We measured this on RAMBo 1.3L (CC BY-SA 3.0, see the provenance log of 2026-12-29), whose
rules are 0.35, 0mil, and 10mil (0.254 mm). The Gerber files draw each rounded pad and its
mask opening with round strokes. We measured the radius at the corners of what they draw.
Sizes are in mm.

| Pad | Own roundness | Copper radius | By the rule | Mask opening | Mask radius |
|---|---|---|---|---|---|
| 0.3 x 1.5 | none | 0.052 | 0.053 | 0.452 x 1.651 | 0.079 |
| 0.381 x 1.27 | none | 0.068 | 0.067 | 0.536 x 1.425 | 0.093 |
| 0.6 x 0.8 | none | 0.106 | 0.105 | 0.805 x 1.003 | 0.141 |
| 1.2 x 1.2 | none | 0.210 | 0.210 | 1.405 x 1.405 | 0.245 |
| 1.6 x 3.2 | none | 0.257 | 0.254 | 1.806 x 3.406 | 0.289 |
| 2 x 2 | none | 0.251 | 0.254 | 2.202 x 2.202 | 0.276 |
| 0.74 x 1 | 40% | 0.149 | 0.148 | 0.942 x 1.206 | 0.189 |
| 1.27 x 1.27 | 100% | 0.635 | 0.635 | 1.473 x 1.473 | 0.737 |

The table gives examples. Every surface pad turned by a multiple of 90 degrees fits the
copper rule within 0.007 mm, which is what the stroke widths in the plot allow.

A mask opening keeps the pad's ratio of radius to smaller side: its radius is that ratio
times the opening's smaller side, within 0.007 mm. The paste openings do the same on their
own, smaller size. Our model says only how far a mask opening grows past its pad, which
grows the radius by that same distance. So our opening's corner radius is larger than the
measured one by the growth times (1 - 2 x ratio), which is less than the growth itself. The
sides are right.

Not measured, so an assumption, each with a counted Info note where it matters:

- `srMinRoundness` above zero limits the radius from below, as `srMaxRoundness` does from
  above.
- A pad whose own roundness is below what the rules give keeps its own.

## Drills, vias, and free holes

All ten boards save signal-local vias with x/y, drill, and extent. The aggregate
extents are 1-16 (1190), 1-15 (477), 1-2 (453), 15-16 (12). Artemis has
68 through, 39 top blind, and 12 bottom blind vias; Edge has 747 through,
477 spanning 1-15 and 414 spanning 1-2. MicroMod ESP32 has 144 through vias
and no blind vias. We map endpoints to the active stack indexes, preserving
blind depths; reversed or unavailable endpoints are omitted with a note.
Buried spans have no public-board coverage.

WS2812, Tiny AVR, OpenLog, Pro Micro, Qwiic Joystick, LiPo Fuel Gauge,
RedBot, MicroMod ESP32, and Artemis omit via diameter; Edge includes explicit
sizes on some vias. All ten save rvViaOuter=0.25 and rlMinViaOuter /
rlMaxViaOuter with mil suffixes. We approximate missing diameter as drill plus
twice clamp(drill * rvViaOuter, rlMinViaOuter, rlMaxViaOuter), converting mil
by 0.0254 mm. For example WS2812 drill 0.508 and minimum 10mil give 1.016 mm;
Artemis drill 0.15 and minimum 3mil give 0.3024 mm. See "Via rings" for saved
diameters. Missing/invalid rules omit only affected vias. No via in the set
has shape or alwaysstop attributes.
Nonround shapes, if encountered, receive a counted approximation note.

Free hole definitions occur only inside packages: RedBot 9, Edge 3, Tiny AVR
2, Pro Micro 2, WS2812 1, Qwiic Joystick 1; the other four have none.
No board/plain hole is present in this set; inline XML covers that location.
We use x/y/drill, transformed by the same rotation, mirror, and translation as
pads. A free drill becomes an unplated round pad the size of its drill with a
round hole, as in our neutral model's other readers, so no copper remains. Placed pad drills retain plating,
including octagonal copper pads. XML objects and expanded package holes share
the existing 200,000-object bounds. Invalid free holes are counted and omitted.

## Parts and package copper

We checked all ten pinned SparkFun boards. Element counts are Artemis 87,
Edge 1176, LiPo Fuel Gauge 29, MicroMod ESP32 53, OpenLog 26, Pro Micro 33,
Qwiic Joystick 43, RedBot 69, Tiny AVR 31, and WS2812 11. None repeats a
designator or saves populate or locked. We treat parts as fitted, retain value
as comment, and leave models empty. A bottom part (rotation `MR`) turns by
its angle and then mirrors X, as the pad transform above does. The neutral
model turns a bottom part's frame and then flips it about its own X axis, so we
report 180 minus the saved angle: MR0 is 180 degrees, MR90 is 90, and MR270 is
270, all on the bottom side.
Missing packages retain placements with one missing-package note. Invalid
element coordinates or references receive a note and do not abort other parts.

Package definitions contain copper wires in Tiny AVR (4), OpenLog (6),
Pro Micro (54), and MicroMod ESP32 (5 top and 5 bottom); copper rectangles
in Pro Micro (3) and Qwiic Joystick (2); copper polygons in LiPo Fuel Gauge
(3 top), MicroMod ESP32 (2 top, 1 bottom), and Artemis (1 layer 15).
These are definition counts, before expansion at each placement.
No package copper circle occurs in the set. We draw package polygons as filled
local artwork, distinct from signal pour boundaries, and stroke their edge with
the saved width (Artemis 0.0254, LiPo Fuel Gauge 0.0127, MicroMod ESP32 0.05),
so the copper reaches half the width past the vertices. Curved polygon edges use
the saved vertex curve; we do not invent signal clearances for package artwork.
Owned paths and areas rotate, mirror, and translate like pads; mirroring maps
copper layer n to 17-n, and unavailable layers receive counted notes.
Noncopper package graphics remain counted omissions for step 6, one note per
shape kind and layer.
LiPo Fuel Gauge saves one element package3d_urn; it remains a counted omission
for step 9. Element attributes and smashed flags remain counted for later work.

## Silkscreen and text (step 6)

We inspected only the ten registered SparkFun boards, without copying them.
WS2812 and Pro Micro declare tPlace/bPlace on 21/22 and tNames/bNames,
tValues/bValues on 25–28. The saved board does not establish which of these
layers its maker printed; our choice is described below.
Package wires, rectangles, polygons, and circles occur on 21; plain wires and
circles occur on 21/22. A zero-width circle is treated as a disc, positive width
as a stroked ring. This is an interpretation, without a measured rendering bound.
Rotated rectangles exist on other layers, but none on silkscreen 21/22 in any
of the ten boards; [Rotated rectangles](#rotated-rectangles) gives the point they turn about.
OpenLog has center text, Qwiic Joystick bottom-center/top-center, LiPo Fuel Gauge
top-right, RedBot center-left/center-right, and MicroMod top-left. Along with
bottom-left these cover all nine anchors. We map their names to model anchors;
font-box metrics are approximate. Tiny AVR saves SR0, LiPo saves SMR0, and
MicroMod saves SMR90: we retain spin text's saved angle and mirror, as
[Readable right-angle text](#readable-right-angle-text) describes.
A text turns and then mirrors X, as parts do. Inside a part the two compose:
turning past a mirror reverses the turn, so a mirrored text in a mirrored part
reads unmirrored at its own angle minus the part's. The model mirrors a text
before turning it, so a mirrored result reports the negative angle: board text
MR90 is a mirrored text turned 270 degrees.
All boards mix absent and explicit ratio; these bytes do not prove the absent
default. We use 8 percent as an explicitly disclosed approximation, not a format
fact. Explicit ratio is interpreted as percent of size; the measured stroke-size correction
is described below. We use our existing
Roman Simplex substitute, never Eagle font data. No glyph-width error bound is
established. Plain copper text occurs on 16 in MicroMod. Element NAME/VALUE
attributes use saved board positions; package >NAME/>VALUE use the part frame.
Capitals do not matter in these two words. The FreeSoc2, BlackBoard, and u-blox MAX-M10S
boards ([register](../../fixtures/eagle/MEASURED.md)) and the Edge and MicroMod ESP32 boards
([list](../../fixtures/eagle/boards.tsv)), all CC BY-SA 4.0, have packages with the texts
`>Name` and `>Value`. Of the 122 smashed parts with such a name text, all have a saved
`NAME` attribute, and for 120 it has the text's own position, turned with the part, its
size, and its layer (the other two were moved). So Eagle takes the text for the part's name.
Hidden display=off attributes are omitted. Unsupported layers and invalid legend
items are counted by kind and layer, with a 200,000 expanded-work limit.


## Which part texts are printed

An Eagle board separates the ordinary legend (layers 21/22), part names such
as `C5` (25/26), part values such as `0.1uF` (27/28), and documentation artwork
(51/52). Its maker chooses which layers to print when exporting the Gerber
legend files used to make the board. A saved layer's visible flag describes
the editor view; it does not tell us that export choice.

We compared saved boards with the Gerber legend files published beside them.
The table gives texts found in that legend divided by the texts on that layer
in the board. “None” means that layer was not printed; “no evidence” means
there were no value texts that could tell us. Layers 21/22 were printed in
every comparison. Makers and licenses are listed beside each source; exact
commits, paths, and SHA-256 checksums are in
[the measurement register](../../fixtures/eagle/MEASURED.md).

| Board (saved version), maker, and license | Names 25/26 | Values 27/28 | Documentation 51/52 |
|---|---|---|---|
| SparkFun boards in the measurement register; SparkFun Electronics, CC BY-SA 4.0 | None | None | None |
| Ai_Breakout_RN52 (7.1.0); Acrobotic, CC BY-SA 4.0 | 10/10 | No evidence | 0/4 |
| Ai_Breakout_TXB0108 panel (7.1.0); Acrobotic, CC BY-SA 4.0 | 60/60 | No evidence | 0/4 |
| BESCape (6.5.0); hendersa, CC0 1.0 | 11/11 | 18/18 | 0/5 |
| Project-Ophiura Switched_I2C (8.5.1); NorthernWidget, CC BY-SA 4.0 | 0/13 | 0/13 | 21/21 |
| Project-Ophiura BusBreakout (8.5.1); NorthernWidget, CC BY-SA 4.0 | 0/5 | 0/5 | 20/21 |
| Project-Ophiura BusBreakout Mini (9.4.2); NorthernWidget, CC BY-SA 4.0 | 3/3 | 0/3 | 13/13 |
| Project-Ophiura RS485 (9.1.3); NorthernWidget, CC BY-SA 4.0 | 0/7 | 0/2 | 64/64 |

None of these board files saves the export job. Their visible flags do not
predict the result: a SparkFun panel has layers 25–28 visible but prints neither
names nor values. We cannot recover the printed layer set from the board alone,
and these observations do not establish a rule for other boards or versions.

For `read`, we choose `--part-text names` by default: names stay, and values
leave. `--part-text all` keeps both, matching the original behavior;
`--part-text none` leaves both out. The choice follows source layers 25–28,
including package placeholders, smashed attributes, free texts, and drawn lines,
on either side and with explicit layer mappings. It does not change layers
21/22, even when their text says `>NAME` or `>VALUE`. Documentation layers are
unaffected; their existing layer mapping controls whether they become legend.

One Info note per board counts the name texts, value texts, and drawings left
out, explains that the file does not say which are printed, and names the option.
Empty texts and texts already hidden in the file do not increase that count.
No omission note is added when nothing leaves. Stored part values, fields,
model-map matching, and bodies stay as before. The ordinary Eagle reader API
defaults to keeping all part texts; `read` supplies its printing choice through
the reader's options. `convert` uses the original behavior so a design file
keeps values. Other formats ignore an explicit choice with an Info note because
they state what is printed.

### Finished silkscreen layers

We choose layers named `_tsilk` and `_bsilk`, ignoring case, as candidates for
finished top and bottom silkscreen. Their numbers do not decide this: 121 or
122 with another name, and `tSilk` or `bSilk` without the underscore, do not
qualify. We have no licensed drawing or exported legend that proves these
layers hold the finished print. This is our choice by name, not a format fact.

`read --silk-from auto|drawing|made|both` defaults to `auto`. Each side decides
independently. We place packages and smashed attributes first, then take each
part of that side with readable place drawings on 21/22 or printed name text
on 25/26. Its box surrounds its own normal place/name drawings. We count a part
as drawn again when a line or an area of the extra layer meets that box expanded by
0.5 mm. Texts do not count here: a layer that only labels connectors and pins leaves the
outlines of the parts to the normal layers. At least half must be drawn again for replacement; `COVERAGE_DENOMINATOR` names that threshold in
the code. Both the threshold and margin are our choices, not Eagle rules.
With no qualifying parts, readable extra drawings must number at least as many
as readable drawings on the side's place and name layers together. There must
always be at least one readable extra drawing for `auto` to replace anything.

Otherwise the extra layer adds to the normal layers, and we print both. When it writes the
names of at least half of the side's parts itself, as texts that equal them, we leave out the
name layer (25 or 26), so that no name is printed twice.

Counts are source drawings after placement, so a polygon counts once even when
its edge adds another graphic, and each placed part counts separately.

We sort extra drawing boxes along X before checking nearby ink against part
boxes. Lines, arcs, circles, filled areas, and polygon edges use their placed
geometry; strokes expand the test box by half their width. A part's own name counts
toward its box with a conservative rotated box for our approximate substitute font. Thus
these boxes and stroke corners can slightly overestimate coverage. We cap box comparisons
and geometry checks together at 1,000,000 per side. At the cap, `auto` keeps the
normal layers and the side's Info note says the coverage check stopped.
Existing expanded artwork and copied-text limits also bound storage and work.

When it is printed alone, the extra layer replaces 21/25/27 on top, or 22/26/28 on bottom.
It supports the same board and package drawings as 21, including curved wires,
texts, circles, rectangles, polygons, spin, and mirror. Existing limits still
apply, including unreadable turned rectangles and fixed-font text. No source
of ours establishes pairing of these custom layers. We assume mirrored package
drawings stay on the side the name states; the side's note says so when needed.

`drawing` retains the editable drawing layers as before. `made` prints only
the extra layers, even if partial, `both` prints them with the normal ones; `made` reports missing readable artwork with an
Info note rather than an error. An explicit mapping of any involved layer
wins over this automatic policy for that side. For example,
`--layer _tsilk=silkscreen-top --layer tPlace=left-out --layer tNames=left-out --layer tValues=left-out`
can give the same picture as automatic top replacement. `--part-text` still
selects ordinary name/value layers on the other side; it has no effect on a
side using finished artwork, which the note states if the option was given.

One Info note per side with extra drawings names the layer, counts readable
and normal drawings by layer, gives the parts drawn again and their total, explains our choice
by name, and names `--silk-from`. Unread artwork on an unselected extra layer
is reported as an unread layer with its name, number, and count, rather than
as broken geometry: layer selection is checked before geometry diagnostics.
When the layer is selected, actual geometry failures still receive their
ordinary reasons. Empty declared layers leave the default output unchanged.

`convert` and ordinary reader callers keep the original editable drawing layers
and extra documentation artwork. A note names any extra layer holding drawings.
Print choices do not change stored values, fields, model matching, bodies,
sizes, or board data. We test this policy only with
[our hand-written CC0 boards](../../crates/eagle-brd/tests/written-boards/made-silk/README.txt).

## Stop mask and cream (step 7)

We inspected the ten pinned SparkFun CC BY-SA 4.0 files again. All save
mvStopFrame=1, mdSmdStop=0mil, mvCreamFrame=0, minimum/maximum cream frames
0mil and srRoundness=0. Minimum and maximum stop frames are equal: 4mil
(0.1016 mm) except LiPo Fuel Gauge, 2.5mil (0.0635 mm). These files cannot
establish what dimension mvStopFrame multiplies: the equal clamp determines
the result. We use that result with a counted Info assumption. Unequal bounds
are read by the rule in "Stop frames that differ by pad" below. Negative
frames, frames over 10 mm, and a minimum above the maximum are rejected with a
counted note.

WS2812, Tiny AVR Programmer, OpenLog, Pro Micro, and RedBot save a 20mil
(0.508 mm) mlViaStopLimit; Qwiic Joystick, LiPo Fuel Gauge, MicroMod ESP32,
Artemis, and Edge save 25mil (0.635 mm). We interpret drills at or below it
as covered, larger drills as open. This is a saved-rule interpretation,
not an independently measured manufactured opening.

No board we read saves a `cap` or `style` on a wire, and no source we may use
lists their values. We draw every wire solid with round ends, and a counted
Warning says how many saved one of the two.

A via with `alwaysstop="yes"` is open at any drill: our own Fusion boards save
that switch on their vias next to a 32mil `mlViaStopLimit`, which alone would
cover them. This reads the saved switch as `stop="no"` is read on a pad; no
manufactured opening was measured.

Qwiic Joystick saves six pads with stop="no"; LiPo Fuel Gauge saves nine
SMDs and Artemis one with stop="no". We cover these pads (both faces of
through pads). Cream switches describe paste; they do not change mask. No thermals,
first, or alwaysstop attributes occur on these pads.

### Stop frames that differ by pad

When `mlMinStopFrame` is below `mlMaxStopFrame`, each mask opening grows past
each edge of its pad by `mvStopFrame` times the smaller side of the pad, kept
between the two bounds.

We measured this in the mask Gerber files that a maker published beside an
Eagle board (see the [provenance log](../provenance-log.md)), with a multiplier
of 0.2 and bounds of 0.0762 and 0.1016 mm. Surface pads show all three cases,
within 0.006 mm: a smaller side of 0.3 mm gives 0.076 mm (the minimum), 0.44 mm
gives 0.088 mm, 0.5 mm gives 0.1 mm, and 0.54 mm and larger give 0.102 mm (the
maximum).

Drilled pads and open vias there reach only the maximum, on the size of their
finished ring. That the multiplier takes the ring's diameter below the maximum
is our assumption, and a counted Info note names the drilled pads and open vias
where it matters. A `long` or `offset` pad is as wide as its diameter, so that
is its smaller side.

The maximum is the board's value: a via that reaches it keeps no value of its
own. A hole without a pad gets it too. No measurement shows what Eagle does
there, and a note says so. A pad with `stop="no"` stays covered, and a via with
a drill up to `mlViaStopLimit` stays covered unless it is `alwaysstop="yes"`.
Our [hand-written board](../../crates/eagle-brd/tests/written-boards/mask-stop/README.txt)
tests these cases.

### Paste of each pad

A surface pad has its paste on the face of its copper, and we say so on the pad
itself, without a drawing. A pad with `cream="no"` gets none. The opening lies inside
the pad by the same distance on all four edges: `mvCreamFrame` times the pad's smaller
side, at least `mlMinCreamFrame`, and at most `mlMaxCreamFrame`. The largest frame is
the board's rule, and a smaller one is the pad's own, as for the mask. When the rules
save a minimum and a maximum of zero, as our Fusion test boards do (both `0mil`), the
opening is the pad. `crates/eagle-brd/tests/paste.rs` checks this.

We measured this on RAMBo 1.3L (CC BY-SA 3.0, see the provenance log of 2026-12-30),
whose rules are 0.1, 1mil, and 4mil (0.0254 and 0.1016 mm). Its maker's top paste file
fits the rule on every surface pad with paste within 0.002 mm, rounded pads, and pads
with a `roundness` of their own too. A frame of each side on its own does not fit. The
board has no surface pads on the bottom. Sizes are in mm.

| Pad | By the rule | Inside the pad: x side; y side |
|---|---|---|
| 0.28 x 0.8 | 0.028 | 0.027 and 0.028 |
| 0.3 x 1.5 | 0.030 | 0.029 and 0.030 |
| 1.5 x 0.3 | 0.030 | 0.030 and 0.029 |
| 0.74 x 1 | 0.074 | 0.074 and 0.075 |
| 2 x 2 | 0.102 (maximum) | 0.102 and 0.102 |
| 7.5 x 1.8 | 0.102 (maximum) | 0.103 and 0.102 |

Not measured, so an assumption, with a counted Info note where it matters:
`mlMinCreamFrame` above the multiplied side limits the frame from below. No pad of the
board is that small. A rounded opening keeps the pad's ratio of radius to smaller side
(see [Rounded corners of surface pads](#rounded-corners-of-surface-pads)), and our
model says only how far the opening lies inside the pad.

Without all three rules, or with a negative one, one above 10 mm, or a minimum above the
maximum, we do not know the opening. We then draw each one at the size of its pad, say
nothing about the paste on the pad itself, and give a Dropped note.

Whether a pad with a hole gets paste is not read: no test board of ours shows
it. Such pads get no opening, and an Info note says so. Shapes on layers 31 and
32 belong to no pad and stay drawings.

Stop artwork occurs as Artemis wires and a circle, Edge a circle; LiPo
Fuel Gauge polygons and rectangles, MicroMod polygons on both faces,
OpenLog and Pro Micro rectangles, and Qwiic Joystick circles and a polygon.
We interpret 29 (tStop) and 30 (bStop) as openings, with the same package
transform as copper, exchanging faces on mirrored parts. Wire widths are
round-ended strokes; circles with zero width are discs, others rings;
polygons include half their edge width beyond their boundary, as in step 6.
A stroked shape gives several overlapping openings (its fill, and a
round-ended stroke per edge); the drawing code unites openings, so we keep
the pieces as they are, with exact arcs. Expansion work remains bounded. Layers 31/32 are cream artwork;
we retain their shapes as Paste graphics on their respective faces, separate
from mask openings. Mirrored packages exchange those faces.

## Layers that only document

We compared the layer declarations and drawings of ten openly licensed boards. All declare 1 to
52 under the standard names (some numbers missing); layers above 52 have names of their own,
which differ from board to board, so we take them as layers a user or a program made, and as
documentation: we keep their drawings on a layer of the same name. The finished-silkscreen
printing choice above is an exception by name; other user layers never become copper, mask,
paste, silkscreen, or a cut without an explicit mapping. So are Measures, Document, and Reference. Names that start with `t` or `b`
before a capital letter follow the standard names' way of stating a side, and we take that side.
A mirrored part's drawing stays on the saved user layer, with a warning when the layer has a
side: no board of ours shows whether it moves to a partner layer. A test board with one bottom
part whose package draws on a pair of user layers, with a picture of it in the program, would
settle it.

Not read, each left out with its note:

- What the keepout and restrict layers keep out (39 to 43): no source of ours says.
- A rectangle with a mirror flag in its own turn: no export establishes that flag
  ([Rotated rectangles](#rotated-rectangles)).
- A line without a width on a documentation layer: we do not know how thin it is drawn.
- A text with an empty value holds nothing to draw. The openly licensed boards save such texts
  as `VALUE` attributes, or `>VALUE` placeholders, of parts with an empty `value`.

## Dimensions

A `<dimension>` is a child of the board's `plain`. No board of ours has one, so this is what
openly licensed boards that agree show:

- The first point (`x1`/`y1`) and the second (`x2`/`y2`) are the two ends: they lie on corners,
  holes, and edges of the board. The third (`x3`/`y3`) lies to one side, at the middle between the two ends as measured along them. We take
  it as the place of the dimension line. This is what the points show; we have not seen the
  program draw one.
- Most have no `dtype`. The same bare element stands over level pairs of ends and beside upright
  ones, so without a `dtype` the distance between the two ends is measured. We have seen only
  level and upright ends, so one with slanted ends is left out with a note.
- `textsize` is always there. `textratio` and `width` are there on some boards only, and mean what
  they mean for a text and a wire. `unit="inch"` stands on boards whose distances are round in
  inches.

We compute the length from the two ends. The file states no arrowheads, extension lines, or
decimals that we know of, so those are our own: arrowheads and extension lines of half the text
size, and at most four decimals without zeros at the end.

These stay unread, with a note that gives the points and the reason:

- **`dtype`.** Only one board has the values `horizontal` and `vertical`, and there each of them
  stands on level and on upright pairs alike. A `horizontal` one that measured the horizontal
  distance would then say zero. We have seen no other value.
- **`visible`.** The dimension is kept, and the setting is named in a note.
- **A third point that is not beside the middle.**

One Fusion board of ours would settle all of this: each type of dimension once, on ends that are
neither level nor upright and lie on a circle for the types that need one, with one text moved by
hand, a README.txt that gives each number the program shows, and an image of the drawing.

## Layer declarations and listing (step 8)

We compared the saved `drawing/layers/layer` declarations in all ten pinned
SparkFun boards (WS2812, Tiny AVR Programmer, OpenLog, Pro Micro, Qwiic Joystick,
LiPo Fuel Gauge, RedBot, MicroMod ESP32, Artemis, and Edge). Each declares the
following numbers and names; a declaration alone does not prove fabrication use.

| Numbers | Saved names and interpretation |
|---|---|
| 1–16 | Top, numbered Route layers (some renamed power nets), Bottom; only layerSetup members occupy the copper stack |
| 17–20 | Pads, Vias, Unrouted, Dimension; aggregate pad/via metadata and unrouted artwork are omitted; Dimension defines the outline |
| 21–28 | tPlace/bPlace, tOrigins/bOrigins, tNames/bNames, tValues/bValues; origins are omitted; placement and names/values are silkscreen |
| 29–36 | tStop/bStop, tCream/bCream, tFinish/bFinish, tGlue/bGlue; stop is mask, cream is paste artwork; finish and glue are omitted metadata |
| 37–44 | tTest/bTest, tKeepout/bKeepout, tRestrict/bRestrict, vRestrict, Drills; omitted test, restriction, and drill documentation |
| 45–50 | Holes, Milling, Measures, Document, Reference, dxf; omitted mechanical/documentation artwork |
| 51–52 | tDocu/bDocu; assembly artwork on the top/bottom side |

Odd/even face pairs 21–42 and 51/52 follow the t/b names above. Copper mirrors
exchange 1/16, 2/15 and so on without activating unused copper. Other numbers
retain their saved names with unknown roles; WS2812 and Edge, for example, declare
150 Notes and many bitmap/user layers. Active/visible are saved metadata, not
CAM inclusion switches. Counts count saved shape records, including unresolved
polygon intentions, before geometry validation; package records expand at their
placements. Vias count on active stack members between their extent endpoints
(Artemis and Edge show blind spans); they never count on unused copper.

## 3D links (step 9)

We inspected all ten pinned SparkFun CC BY-SA 4.0 boards. Only LiPo Fuel
Gauge saves 3D data: its SparkFun-Jumpers library has a package3d named
SMT-JUMPER_3_2-NC_TRACE_SILK, urn `urn:adsk.eagle:package:39289/1`,
type `box`, locally_modified `yes`. Its packageinstances child contains
one packageinstance with that same name, without dimensions. The matching
2D package has urn `urn:adsk.eagle:footprint:39270/1`; this is not a model.
Element I2C at MR180 links the package urn through package3d_urn.
The other nine boards have no such references.

We match saved package3d records by urn and count linked parts, missing
records, and unused records separately. The record attributes and named
instance supply neither dimensions nor a model file, path, or geometry.
We leave model lists empty, never turn a urn into a filename and never
fetch or resolve it. The command can still supply its ordinary standard
replacement bodies where the placed pads/package are recognized. No
asymmetric 3D bounds can be tested from these records.

## Circular cut-outs from Fusion Electronics

A Fusion Electronics export saves a circular board cut-out as a `<circle>` in
`plain` on layer 20 (Dimension), not as wires: `<circle x="44" y="8"
radius="1.5" width="0" layer="20"/>` is the 3 mm cut-out at (44, 8) in
`crates/eagle-brd/tests/boards/fusion/f01-outline/f01-outline.brd` (and f02-track-via),
where the design was built with a 3 mm circle and the outline wires carry the rest of
the board. We read a Dimension circle with a positive radius and a width of zero or more as
an exact circular cut-out, a whole circle in the outline's holes, when its center and its four
extreme points lie inside the outer outline. Other Dimension circles (outside the outline,
negative width, unreadable numbers) are counted in a Dropped note, as before. This rests on
the two Fusion exports; we have not checked the public boards for Dimension circles.

## Computed signal polygon copper

The fill is saved copper in the board model. A polygon whose zone we can state also
becomes a designed pour, so a written KiCad board has a zone with that copper as its
saved fill (see [Pour zones](#pour-zones)). Every other polygon stays fixed copper,
with an Info note that says why.

The reader now computes a polygon fill rather than drawing a saved boundary as
copper. Evidence for the edge rule is our original CC0
`tests/boards/fusion/f06-polygon` in `crates/eagle-brd`: its saved width is
0.2 mm, with vertices at (28.1, 16.1) through (39.9, 25.9). Fusion's STEP
solid #132 spans (28, 16) through (40, 26). Its planar face #6445, edge loop
#1091, has 20 straight edges and area **119.99061173813615 mm²** after converting
centimeters to millimeters. Neither README.txt nor expected.json supplies a
pour area. The regression test uses this STEP area with a 0.5% tolerance and
also checks the bounding box within 0.001 mm.

Attribute handling and the limits of this reconstruction:

- `width`: expand the closed boundary outward by half the saved width, as the
  f06 comparison above establishes. Vertex `curve` uses the signed arc rule
  established by the boards in the outline observations above. Arcs are
  sampled to 0.001 mm chord error, subject to the sampling limit. For every readable version, we also remove places that this pen cannot reach after
  clipping and obstacle subtraction, while retaining patches needed for connections
  ([Circular fill pens](#circular-fill-pens)).
- `isolate`: f06's README.txt identifies the saved 0.5 as the isolation
  distance. Other-net tracks, pads, vias, and higher-priority polygon fills
  are expanded by at least that distance before subtraction. Same-net pad
  associations come from saved signal `contactref` element/pad names; vias
  inherit the enclosing signal, like wires.
- Clearance parameters `mdWireWire`, `mdWirePad`, `mdWireVia`, `mdPadPad`,
  `mdPadVia`, `mdViaVia`, and `mdCopperDimension` are present in f06's saved
  designrules (mil-valued lengths). We conservatively use the largest saved
  copper clearance for every obstacle, and inset the board, including its
  cut-outs, by `mdCopperDimension` when present
  ([Distance to the board's edge](#distance-to-the-boards-edge)). This can remove more copper
  than a pair-specific rule would. Package copper without a signal association
  is treated as an obstacle.
- `pour` and `spacing`: f06 saves `pour="solid"` and `spacing="1.27"`.
  Solid is implemented; a requested hatch is rendered solid with a Warning
  identifying the missing grid orientation and origin evidence. The spacing
  attribute alone does not settle those choices. A `cutout` polygon of a signal
  takes copper out of the pours of its layer ([Polygon cutouts](#polygon-cutouts)).
  Other pour styles are omitted with a Dropped note.
- `thermals`: unless the polygon says `thermals="no"`, pads of its own net get the
  reliefs of [Thermal reliefs](#thermal-reliefs).
- `rank` and `orphans` are absent in f06. The reconstruction policy requested
  for this reader uses smaller ranks first (1–6, absent rank treated as 1),
  keeps out of strictly higher-priority other-net polygons as under
  [Pours of different ranks](#pours-of-different-ranks), and drops
  islands without a same-net copper intersection for explicit
  `orphans="no"`, and for an absent `orphans` as described under
  [Islands of a pour](#islands-of-a-pour). These policies are covered by synthetic XML tests; the
  existing Fusion boards do not independently measure either attribute.
  Equal ranks retain their boundaries; no tie-breaking order is invented.
  Where the fills of two such polygons overlap or touch, the copper would short the two
  nets, so each fill loses everything within the larger of the two clearances of the
  other, both measured before either is cut. Neither gives way to the other. A Warning
  names the nets, the layer, the place, the gap, and the copper taken out, and asks to
  check the place before making the board. Where the gap cuts a net's tracks, vias, or
  pads apart, a second Warning names the net and a place. An island that the cut leaves
  without a connection is dropped when the polygon says `orphans="no"`. Such polygons are
  fixed copper, not zones, as their outlines meet, so a refill in KiCad does not change
  them. Fills that only come closer than the clearance keep their copper, with a Warning.
  None of our test boards shows which of the two Fusion lets give way.

These are reconstruction policies with the observations identified above,
not a claim of complete Eagle rule-engine equivalence. No installation DTD,
importer source, or new external format source was consulted. In particular,
we do not claim a published DTD establishes defaults absent from the fixtures.
The polygon Boolean and offset operations use the existing `geo` 0.33 library
(MIT or Apache-2.0), as Gerber already does; no new package is introduced.

The reader attempts up to 256 pours (over five times Edge's 45); polygons left
out by their style do not count. Each pour
has its own budget of 40,000 items reaching geometry construction. We first
filter by layer and conservative bounding boxes. Bounds are reused across pours.
Edge has 7,695 wires and vias and 2,700 contacts (10,395 combined), giving
almost four times that measured item count per pour; MicroMod has 4 pours
and 784 wires and vias, and RedBot has 10 pours and 784 wires and vias.
The vertex budget is 3,000,000 per accumulated batch or intermediate result:
about three times Edge's combined item count at 100 vertices per obstacle.
All pours of a board together may use 30,000,000 obstacle and anchor vertices.
Curves use 0.001 mm chord tolerance, with at most 10,000 samples per arc.
Obstacle disks and straight-track stadiums are constructed at their grown
radius and sampled outward, so their clearance never falls below the request.
Other sampled boundaries are expanded conservatively to cover their chord
error. Obstacles and same-net anchors are each united in a batch using
`geo::unary_union`; the obstacle union is subtracted once. Overlapping
clearances therefore remove copper only once. Explicit `orphans="no"` still
keeps exactly the islands intersecting same-net copper or earlier same-net
pours; neither clearance growth nor rank changes the anchor net association.

A limit, failed geometry operation, or geometry-engine panic omits only the
affected pour, with one Dropped note naming its net, Eagle layer number, and
specific reason. Each pour has its own panic boundary; later pours and the
rest of the board remain readable. Pours beyond the count budget are also
individually noted. Malformed attributes and invalid saved design rules may
still return ReadError. Computed regions retain the signal name and no
longer receive the unresolved-pour note.

### Pour zones

What a zone says, and where each value comes from:

- Boundary: the saved vertices moved out by half the saved `width`, with sharp
  corners. On f06-polygon this is (28, 16) to (40, 26). KiCad 10.0.9 refills that
  boundary with a minimum width of 0.2 mm to 119.990 mm², against 119.991 mm² in
  Fusion's STEP solid.
- Minimum width: the saved `width`. The f06 comparison shows the copper's edge drawn
  with a round pen of that width. We fit this pen for every readable version;
  [Circular fill pens](#circular-fill-pens) distinguishes measurements from assumptions.
  When we retain a neck to preserve a connection, we write that pour as fixed copper:
  filling it again with the pen's minimum width could cut the neck. Hatched pours
  always stay fixed copper. Older readable versions use the same pen policy, so no
  zone uses a smaller width derived from a neck, `msWidth`, or a track.
- Clearance: the larger of the saved `isolate` and the largest saved copper clearance,
  as in our fill.
- Pad connections: thermal reliefs with the design rule's gap, four spokes at 90 degrees,
  and twice the polygon's width, or solid where the polygon or the file gives no relief.
  A pad that differs carries its own setting: its spoke width, or a solid connection. A
  pad under two polygons that need different widths takes the narrower one, and an Info
  note says so. See [Thermal reliefs](#thermal-reliefs).
- Islands: removed as in our fill, see [Islands of a pour](#islands-of-a-pour).
- Priority: the smaller rank first, as in our fill. No test board shows the order of
  ranks.

A polygon stays fixed copper when it asks for a hatch, its width is under 0.0254 mm,
no clearance is saved for it, its moved-out edge is not one boundary without holes, or
it overlaps a polygon of another net with the same rank.

It also stays fixed copper when our fill of it lies closer to a polygon of another net
than its own clearance. KiCad 10.0.9 keeps a zone's clearance from fixed copper, and the
larger clearance of two zones from the one of lower priority, so a refill would cut one
of them back. Our fill can lie that close where two polygons of one rank do not
overlap.

It also stays fixed copper when filling it again could lose a connection. A refill in
KiCad 10.0.9 keeps at least 0.2 mm from other copper (its default net class clearance,
also when the zone states less), 0.25 mm from an unplated hole, and 0.5 mm from the
board's edge; we measured all three by filling zones again with `kicad-cli` under a
project that states no smaller value. We take those distances and the minimum width
from our fill, keep clear of copper text generously, and count how many separate
groups the net's tracks, vias, and pads form with the saved fill and with the reduced
one. A polygon whose reduced fill gives more groups is not a zone. This is a careful
estimate, not KiCad's own fill: it can keep copper fixed that KiCad would fill well.

A layer mapping that changes the copper also leaves every polygon as fixed copper.

A refill in KiCad keeps the edge distance and the distance from unplated holes of our fill by the
custom rules file written beside the board (see
[Zones that are filled again](../neutral-format/kicad-writer.md#zones-that-are-filled-again)).
We fit the round pen before writing solid pours. Each zone note states that pen's
width and that KiCad leaves out narrower copper when it fills the zone again.
Pours with retained necks stay fixed copper, as described in
[Circular fill pens](#circular-fill-pens).

### Thermal and hatch evidence audit

We audited the saved XML in all eleven CC0 Fusion boards (f01–f06 and
f08–f12) and measured both STEP pour caps in each of the six pour boards.
The following inventory comes from the saved files, not the scripts' intended
connectivity. All eleven save zero signal `contactref` elements.

| Board | Signal polygons | Same-net pads/vias inside a pour | Hatch requested |
|---|---|---|---|
| f01-outline | None | No pour | No |
| f02-track-via | None | No pour | No |
| f03-smd | None | No pour | No |
| f04-tht | None | No pour | No |
| f05-bottom-rotated | None | No pour | No |
| f06-polygon | One GND, Top | None | No |
| f08-4layer | One GND, Top | None | No |
| f09-blind-buried | One GND, Top | None | No |
| f10-custom-part | One GND, Top | None | No |
| f11-schematic | One GND, Top | None | No |
| f12-design-rules | One GND, Top | None | No |

Every polygon saves layer="1", width="0.2", spacing="1.27", pour="solid",
isolate="0.5", and thermals="yes". Each has the same four vertices:
(28.1, 16.1), (39.9, 16.1), (39.9, 25.9), and (28.1, 25.9) mm.
In all six pour boards, SIG's through via is at (24, 12) mm; f09–f12 also
have B1's blind via at (45, 14) mm. Neither belongs to GND, and both are
outside the pour. GND contains only the polygon, with no contactrefs or vias.
Every placed pad is also outside the pour, including U1's three small saved
pads near (38, 10) mm in f10–f12. Thus none of the eleven boards provides a
pad or via thermal relief case, even though all six polygons enable thermals.

The STEP measurements follow each solid's shell to its planar cap faces,
each face's sole bound to its EDGE_LOOP, and each ORIENTED_EDGE through its
EDGE_CURVE endpoints (VERTEX_POINT to CARTESIAN_POINT). Reverse endpoints
for a false orientation. All cap edges are LINE curves. Multiply centimeter
coordinates by ten before taking the shoelace sum.

| Board | Solid / shell | Cap faces | Face bounds | Cap loops | Edges per loop |
|---|---|---|---|---|---|
| f06-polygon | #132 / #6645 | #6445, #6446 | #707, #708 | #1091, #1092 | 20 |
| f08-4layer | #132 / #6645 | #6445, #6446 | #707, #708 | #1091, #1092 | 20 |
| f09-blind-buried | #134 / #6715 | #6514, #6515 | #717, #718 | #1106, #1107 | 20 |
| f10-custom-part | #150 / #7382 | #7154, #7155 | #797, #798 | #1228, #1229 | 20 |
| f11-schematic | #150 / #7382 | #7154, #7155 | #797, #798 | #1228, #1229 | 20 |
| f12-design-rules | #150 / #7382 | #7154, #7155 | #797, #798 | #1228, #1229 | 20 |

Every cap measures 119.99061173813615 mm², with bounds X 28–40 and Y 16–26 mm;
the first cap in each row is at Z 0.035 mm and the second at Z 0 mm.
There are no inner face bounds, relief slots, or hatch openings. The 20 edges
describe only the rectangle and its faceted rounded corners. For example,
f06's first loop uses oriented edges #5341–#5360.
The all-board regression checks each computed pour's area within 0.5%, bounds
within 0.001 mm, no holes, and no thermal or hatch fallback warning. It also
checks the saved polygon attributes, absent pad associations, via net names,
via positions, and pads outside the pours. Changing only `pour="solid"` to
`pour="hatch"` in each of the six saved boards checks the disclosed solid
fallback; these modified inputs do not measure Fusion's hatch geometry.

The boards of this audit cannot establish spoke count, width, orientation, thermal
isolation behavior, or differences between pad and via reliefs;
[Thermal reliefs](#thermal-reliefs) rests on another board. No board in this comparison
requests hatch, so grid orientation, origin, and the relationship between spacing and line
pitch also remain unmeasured. We keep the solid fallback for hatch, as required when a fact
is missing; we do not infer a grid from another program's convention.
Synthetic XML tests check fallback disclosure and contact detection only;
they are not independent evidence of Eagle's rendered geometry. A measured
Fusion export with a connected pad or via and a hatch variant is still needed to check
the relief rules on Fusion's own output.

### Hatched copper of no signal

A `polygon` in a `package` or in `plain`, on a copper layer, can save `pour="hatch"` too. Openly
licensed boards hold such polygons inside packages, with `width` and `spacing` and no other
attribute about the grid. None of our own boards has one. The file therefore gives two numbers
and leaves open:

- the angle of the lines, and whether they turn and mirror with the part;
- where the grid starts: the board's origin, the part's origin, or a corner of the polygon;
- whether `spacing` is measured between the middles of two lines or is the gap between them;
- whether a line runs along the polygon's edge.

So we draw no grid. The polygon stays solid, and one Warning says what the design asks for and, for
the first ten, the part or the board, the layer, the range of the corners on the board, the line
width, and the spacing. A polygon that is not drawn (its layer is not in the stack, or its shape is
broken) is not counted there; it has its own note.

One more Fusion board would settle this, `f14-hatch`, with its Gerber files and STEP export:

1. In `plain` on the top layer, two hatched 10 x 10 mm squares with width 0.2 and spacing 1. The
   first has its corner at (5, 5) mm and the second at (20.3, 5.4) mm: the grid's offset in each
   shows where it starts.
2. The same square in a package, placed four times: turned by 0 and by 30 degrees on the top, and
   by 0 and by 30 degrees on the bottom.
3. A square with width 0.3 and spacing 1: the step between the lines shows what `spacing` measures.
4. The first square again as a signal's polygon, for the pours above.

### A pour outline that crosses itself

No source that we may use says which rule fills a polygon that crosses itself, and no test board of
ours has one. The nonzero and even-odd rules both fill every lobe of a figure eight, so we fill
every lobe. Where the outline goes around an area twice, the two rules differ, and we keep what we
did before: the area is filled (the nonzero rule). Such a pour is written as fixed copper, not as a
zone, and a warning names the place. A pour outline with more crossings than the limit in
`docs/input-limits.md` is omitted, with a note.

### A solder mask outline that goes around an area twice

A polygon on a mask layer can hold holes, joined to its outline by slits, and one of them can turn
the same way as the outline, so that the outline goes around that area twice. No source that we may
use says whether the area is open. We open it (the nonzero rule, as for a pour), since leaving the
whole opening out loses much more, and a warning says to check the mask. The union has straight
edges in place of arcs; every other mask outline keeps its own. The
[test board](../../crates/eagle-brd/tests/boards/mask-twice/README.txt) has one such area. To settle
it we need the program's own Gerber of that board.

## Additional Fusion exports f08–f12

Source: the contributor's original CC0 boards and numeric design records in
`crates/eagle-brd/tests/boards/fusion/f08-4layer` through `f12-design-rules`.
We inspected their XML directly, without reading installation files, importer
code, or a vendor SDK. No DTD was needed or inspected for this change; these
observations do not establish undocumented rule semantics.

The refreshed `f08-4layer/f08-4layer.brd` saves `(1+2*15+16)`;
`f09-blind-buried/f09-blind-buried.brd` through f12 save
`([2:1+(2*15)+16])`. Both name copper 1, 2, 15, and 16. The existing
reader already handles these forms and the thickness arrays; no new DTD
interpretation is required. The sources are these CC0 exports and the earlier
pinned-board observations in this page's stack section, not an installation
DTD or another reader.

All five sixteen-entry `mtCopper` arrays start with 0.035, 0.0175, 0.0175,
and 0.035 mm; all remaining entries, including layer 15, are 0.035 mm.
Their fifteen-entry `mtIsolate` arrays start with 0.2, 1, and 0.2 mm, with
0.2 mm at entry 15. With the documented layer-number indexing, the saved
four-layer stack is 1.5225 mm, with all three expected dielectric gaps and
three of four expected foils. We do not move the third foil entry to layer
15 to match the design record. The bracket prefix does not add a fifth
copper layer or establish unobserved buried-via behavior.

The original CC0 `f06-polygon/f06-polygon.scr` scripts the rectangle
(28,16), (40,16), (40,26), (28,26), with width 0.2 mm. Its unchanged
`.brd` saves vertices (28.1,16.1), (39.9,16.1), (39.9,25.9), (28.1,25.9).
The test offsets those vertices outward by width/2 and compares them with
`expected.json`'s outer-edge outline within 0.001 mm. This verifies saved
boundary semantics for these rectangular fixtures, not computed pour fill.

f09–f12 add one signal B1 containing only a via at (45,14), extent 1-2,
drill 0.2, and diameter 0.45 mm. No export contains a buried extent. The neutral
via cannot retain a net name, so discarded via names now receive a counted
Note. The existing outer-ring approximation remains explicitly noted.

f10–f12 save a package FIXT3 with three SMDs, placed as U1 at (38,10), R0.
They contain no package3d record or model link. Its saved pad dimensions have
the same small scale as R0603 and TH2, already documented above; we retain them.

f12 saves all sixteen rule keys from its expected.json in board designrules
and in its `.dru`, including equal stop-frame limits 0.1mm, equal outer-via
annulus limits 0.15mm, equal top-pad annulus limits 0.2mm, nine clearances
0.2mm, and copper-to-Dimension 0.5mm. The clearances and that distance are
[carried as rules](#design-rules-and-net-classes). We measure the existing mask clamp and
via-ring behavior. Other rules now receive a Note naming each unrepresented
parameter, rather than a generic count. The pour solver uses the conservative clearance policy above; this adds no
sidecar reader or guessed pad-annulus behavior. The schematic remains
a separate file. See [the measurement report](fusion.md) for numeric gaps.

## Design rules and net classes

What we carry from `designrules` and `classes`, and why we take each to mean what it does:

| Saved | Carried as | Evidence |
|---|---|---|
| `mdWireWire`, `mdWirePad`, `mdWireVia`, `mdPadPad`, `mdPadVia`, `mdViaVia`, `mdSmdPad`, `mdSmdVia`, `mdSmdSmd` | Copper clearance between the two kinds of object in the name. When all nine are one value, one rule for the whole board | f12's README.txt lists all nine, at 0.2 mm, in a rule set it calls "clearances" |
| `mdCopperDimension` | Distance from copper to the board's edge. When the board has polygons, we add half the width of the widest outline line ([below](#distance-to-the-boards-edge)) | f12's README.txt, 0.5 mm in the same list |
| `class` with its `name` and `number`, and `class` on a `signal` | A net class and its nets. Class 0, which holds every other net, is left out | The file itself: the signal names the class by its number. Our boards have only class 0, so a small hand-made board tests the others |

When the clearances differ or some are zero, each stays a rule for its two kinds of object, and
the board-wide clearance of the converted board is the least of those above zero, with a note
(as for [Altium](../altium-design-rules.md)). A zero is left in the note of rules that are not
represented: no test board shows what Eagle does with it. A pair that asks for more than the
least is not held by KiCad's design rule check. Pours carry their own clearance in each zone.

Not carried, because no test board of ours confirms what they do:

- `msWidth`, `msDrill`, `mdDrill`, `mdViaViaSameLayer`, and every other parameter in the note.
  The KiCad project file gets the smallest track and hole measured on the board where they are
  below KiCad's own minimums.
- A class's `width`, `drill`, and `clearance` values. A note names the classes that save one that
  is not zero.

The pour guard (see [Pour zones](#pour-zones)) still assumes KiCad's 0.2 mm and 0.5 mm: a
`.kicad_pcb` can be opened without its project file, and then KiCad uses those.

## Via rings

We compared saved via diameters with the rings in fabrication files.

| Saved by | Outer layers | Inner layers |
|---|---|---|
| Fusion, Eagle 9.7.0 (f02 and f13) | The saved diameter, even below the rule's minimum or smaller than the hole. The outer rule only when no diameter is saved | Always the inner rule, whatever is saved |
| Eagle 9.2.2 (Edge's published Gerbers) | Raised to the rule: 0.254 saved on 0.2 mm and 0.508 mm holes is made 0.352 mm and 0.762 mm | The same rings as outside; Edge has the same rules for both |

A rule ring is drill + 2 x clamp(drill x ratio, minimum, maximum), with
`rvViaOuter`, `rlMinViaOuter`, and `rlMaxViaOuter` outside and `rvViaInner`,
`rlMinViaInner`, and `rlMaxViaInner` inside. On f13 (0.25, 8mil, 20mil), vias with a
0.3 mm hole saved at 0.4, 0.6, and 0.8 mm have those rings outside and 0.7064 mm inside.

We choose by the version in the file. From 9.7 on, we keep saved diameters. Before
9.7, we raise them, as 9.2.2 does. We have not measured a version in between, so the
exact change is unknown. We also have no fabrication files of a buried via; from 9.7
on we give it the inner rule, because both of its ends are on inner layers.

The model holds one diameter per via. We store the outer ring and add a counted
warning when the inner ring differs.

## Pours of different ranks

A pour keeps out of the whole drawn area of each pour of another net with a smaller rank:
the saved outline and half of that pour's width around it, whether that pour fills the
place or not. It stays the larger of the two `isolate` values from that area. So a place
that the first pour leaves empty, such as the ring around a via of the second net, or a
part that it drops as an island, stays empty. A cut back by the first pour's filled copper
alone leaves small pieces there that the program does not make.

We measured this on RAMBo 1.3L (CC BY-SA 3.0, see the provenance log of 2026-12-30). The
table gives the least distance from the saved outline of the first pour to the copper of
the second in the maker's Gerber files, to about 0.025 mm. The second pour states an
`isolate` of 0.2032 mm. Sizes are in mm.

| First pour's width | First pour's `isolate` | Least distance | Half width + larger `isolate` |
|---|---|---|---|
| 0.2032 | none | 0.29 to 0.30 | 0.305 |
| 0.2032 | 0.254 | 0.354 | 0.356 |
| 0.3048 | 0.254 | 0.39 to 0.41 | 0.406 |
| 0.4064 | 0.254 | 0.45 to 0.47 | 0.457 |
| 0.2032 | 0.4064 | 0.50 | 0.508 |
| 0.3048 | 0.4064 | 0.55 | 0.559 |
| 0.508 | 0.4064 | 0.65 | 0.660 |

KiCad 10.0.9 cuts a zone back only by the filled copper of the zones before it. So when it
fills our zones again, it puts copper into the places that the first pour leaves empty. On
the board above, that adds small pieces, nearly all of the ground net, and no connection is
lost. An Info note counts the zones that this can happen to.

Equal ranks are not covered by this rule. Not measured: files of other versions, a first
pour with a hatch, and a first pour that we could not fill, which keeps nothing out.

The plot also lacks some copper of pours that this rule does not explain, mostly small
parts that join their pour only through thermal spokes. Other such parts are in the plot,
and we found no rule that tells them apart, so we keep them all.

## Islands of a pour

An island is a piece of a filled polygon that touches no pad, via, or track of its net on its
layer. A via that does not reach the layer does not count. We compared our fill of SparkFun
boards with the Gerber files beside them ([the measured boards](../../fixtures/eagle/MEASURED.md)),
after matching pads and tracks, and looked up every such island in the export. For polygons
without `orphans`:

| Saved version | Boards | Islands missing from the export | Islands in it |
|---|---|---|---|
| 6 | `LilyTiny_PB` | 27 | 0 |
| 7 | `CCS811`, `Qwiic_Hat_for_Raspberry_Pi`, `Qwiic_GRIDEye`, `Qwiic_Magnetometer_MLX90393`, `Qwiic_Flex_Glove_Controller`, `Qwiic_Proximity_Sensor`, and `SAMD51_Thing_Plus` | 42 | 0 |
| 9.2 and 9.6 | `SparkFun_Edge` and `u-blox MAX-M10S` | 32 | 0 |

Copper that is drawn as such (rectangles and texts on a copper layer) is in the export and is not
counted. On the `u-blox MAX-M10S` one more piece of our fill touches nothing, but the export
joins it to the rest of the pour, so it is not an island there. So for versions 6, 7, and 9.0 to
9.6 an absent `orphans` means the same as `no`.

We have no export of a version 8 file. We assume the same rule for it and say so in a note. Files
of version 9.7 and later, which Fusion writes, keep their islands until an export shows otherwise.
An explicit `yes` keeps the islands in every version: the `BlackBoard` panel (9.5) saves it, and
its export has 32 such islands and lacks one. An explicit `no` removes them; no measured board
saves it. We still need our own CC0 board with one island for each of the three spellings, saved
and exported by each version.

## Part attributes

An `element` holds `attribute` children with `name` and, mostly, `value`; our Fusion boards write
eight with an empty `value` on each part ([fixtures](fixtures.md)), and openly licensed boards
fill them. `NAME` and `VALUE` place the part's name and value. Each other one is kept as a data
field of the part (`Placement::properties`), and `display` rules its silkscreen text alone. We
have seen no name twice on one part; a second value under a name takes a number. Attributes of
a library's device sets are not in a board file, and `variant` children of an `element` are not
read.

## Offset pads

A through pad with `shape="offset"` has a stadium of copper as high as its saved diameter, with
the hole at the center of one round end. It reaches along the pad's own x axis, after the pad's
turn and then the part's turn and mirror, by `psElongationOffset` percent of the diameter. So at
100 the pad is twice as long as it is high. Without an extension it is round.

We measured this on SparkFun's LilyTiny programming jig (`LilyTiny_PB`, saved by Eagle 6.1; see
[the measured boards](../../fixtures/eagle/MEASURED.md)) and the Gerber files beside it. Its 30
offset pads have diameter 1.8796 mm and the board's rule is 100. All sit in mirrored parts, with
pad turns of 90 and 270 degrees. On both sides each solder mask opening reaches 2.92 to 2.94 mm
from the drill center toward the pad's +x, and 1.04 to 1.06 mm the other ways: the stadium plus
the 0.1016 mm mask frame. All 30 point the way the rule above gives, 15 to the left and 15 to
the right. The copper outline agrees where no track leaves the pad, and the drill file has the
holes at the pads' saved positions.

Assumptions, until a board shows otherwise: the extension for a value other than 100; 100 when
the rule is missing; a pad without a saved diameter extends by the diameter we give it; inner
layers keep a ring around the drill.

## Rotated rectangles

A rectangle's `rot` turns it about the midpoint of its saved corners, before the part's turn,
mirror, and place. We compared two SparkFun boards with the Gerber files beside them
([the measured boards](../../fixtures/eagle/MEASURED.md)):

- `BlackBoard` panel (Eagle 9.5.2): 1323 board rectangles with `R270` on layer 22. All lie in the
  bottom legend turned about their midpoints, none turned about the origin, and only 477 are
  fully covered without the turn.
- `Qwiic_Flex_Glove_Controller` panel (Eagle 7.7.0): 27 board rectangles with `R180` on layer 1.
  All lie in the top copper about their midpoints, none about the origin. Its mask and paste
  rectangles with `R180` lie about their midpoints too.

A half turn about the midpoint leaves a rectangle where it was, and 270 degrees draws what 90
does. Oblique turns use the same transform: that is an extension by geometry, which no export of
ours measured. A missing turn keeps the saved corners. A turn that cannot be read, or one with a
mirror flag, leaves the rectangle out with a counted note: we have no board with that flag.

## Locked parts

An `element` can save `locked="yes"`. An openly licensed board outside the pinned set has it on
some parts and no `locked` at all on the others; our Fusion boards have it nowhere. We take `yes`
as the lock of the part (`Marks::locked`), and `no` and an absent attribute as no lock. Any other
value is noted as not interpreted. We have not made a board with a locked part ourselves, so the
meaning rests on the attribute's name and value.

## Readable right-angle text

We compared SparkFun boards with the Gerber files beside them
([the measured boards](../../fixtures/eagle/MEASURED.md)), after removing the CAM offset. For
each board text on the legend layers 21 and 22 we found the strokes around its anchor and
compared their letters with letters of upright texts, once as saved and once turned by a half
turn. The counts are texts, and the copies on a panel count each.

| Saved turn | Printed as saved | Printed a further half turn |
|---|---|---|
| 90 (mirrored or not; spin or not) | 533 | 0 |
| 180, no spin | 0 | 81, and 40 mirrored |
| 270, no spin | 0 | 14, and 136 mirrored |
| 180, spin | 1 | 0 |
| 270, spin | 8, and 16 mirrored | 0 |

The boards are the `Qwiic_IMU_BNO080` panel, `FreeSoc2` panel, `MAX31855K` panel, `RTC-Module`,
and `Qwiic_Hat_for_Raspberry_Pi` panel for the half turns, and `LilyTiny_PB` and the two panels
`Qwiic_Hat_for_Raspberry_Pi` and `MAX31855K` for the spin texts. Some texts could not be decided, because their letters look the same after a
half turn or we had no upright letter to compare with; none of them is counted.

The half turn happens inside the text's box: the strokes stay on the same side of the saved
anchor, and the gap that trails the last letter (below) moves to the other end. So we add the half
turn and reverse both anchor directions, which keeps the box and the point. It is not a turn
about the anchor. We apply this after composing the package and text turns.

Assumptions: texts in packages and attributes follow the same rule. The legends we compared print
board texts, and no package text or attribute in them could show a half turn. Turns between right
angles are not measured; we keep their saved turn and say so in the font note. No compared board
has one.

## Vector text size and stroke

In the same legends, the height between the centerlines of capitals and digits plus the pen is
the saved size: 1112 texts, all within 0.005 mm. The pen is the saved size times `ratio` percent,
drawn with a round aperture rounded to a multiple of 0.0254 mm (0.1219 mm becomes 0.127 mm).
All of these texts have ratio 15, so other ratios are an assumption. We keep the unrounded pen.

The box of a text reaches 0.2 of its saved size past the ink of its last letter. We measured this
at both right and center alignments (`MAX31855K`, `FreeSoc2`, `Qwiic_Magnetometer_MLX90393`,
`CCS811`, `Qwiic_Hat_for_Raspberry_Pi`, and `Qwiic_IMU_BNO080`): upright right-aligned ink ends
0.20 to 0.21 of the size before the anchor, and centered ink is 0.10 left of it. Left-aligned ink
starts at the anchor. After a half turn the gap leads the first letter instead: turned
right-aligned texts end at the anchor, and turned centered ones are 0.10 to the right. No turned
left-aligned text without spin is in these legends; the same box puts its gap before the first
letter.

We use `size - size * ratio / 100` for the substitute's capital centerline height and
`size * ratio / 100` for its pen. We remove the neutral model's extra box padding with a local
anchor offset, include the trailing gap, then mirror and turn the offset with the text. Bottom
and center alignments are measured. Top alignment uses the same box height and is not measured.
The compensated model anchor can differ from the saved XML coordinate.

The measured capitals and digits are about two thirds as wide as their centerline height, and
successive ones start about 1.08 heights apart. Our grid substitute approximates those
dimensions. Narrow characters, spacing, multiline layout, and descenders remain approximate; we
claim no general width error bound, and we copy no Eagle letter shapes. A zero pen or a pen
consuming the whole height cannot be drawn and receives the existing invalid-text note.

## Board edge drawn in a part

A package can hold wires on layer 20 (Dimension). We place them like the package's other
shapes: turned, mirrored for a bottom part, and moved to the element, with a mirrored arc's
`curve` reversed. Where the `<plain>` wires of the board leave its edge open, we take those
package wires that complete a closed loop with them, joining ends within 0.001 mm as we do for
`<plain>`. This is our rule: we know of no published statement of what a package's Dimension
wires mean. We test it with small boards that we wrote by hand
(`crates/eagle-brd/tests/outline_parts.rs`).

- The largest loop made this way must hold every contour that `<plain>` closes by itself, so a
  package cannot replace a closed edge.
- A wire with a free end, such as a mark on the edge, joins nothing and is not taken.
- Where more than two lines meet at one point, we cannot tell which way the edge runs, so we
  take none of that set.
- Package wires that we do not take are counted in the note on Dimension drawings.


## Circular fill pens

We compare only the CC BY-SA 4.0 XML and Gerber pairs pinned in
[the measurement register](../../fixtures/eagle/MEASURED.md). We check each input's
SHA-256 against that register before reading it. No third-party board enters the
repository. We keep per-input hashes, saved versions, offsets, individual results,
and measurement scripts with the local hand-off. The tests use only
[our written XML](../../crates/eagle-brd/tests/written-boards/pen-fit/README.txt).

For a solid pour with saved width `w`, the candidate pen rule is a circular opening:
shrink the available copper by `w/2`, then grow the surviving centers by `w/2`.
The starting area is the existing boundary expanded by `w/2`, clipped to the board,
and cleared around obstacles. This differs from shrinking the saved boundary
itself: the polygon vertices describe the middle of its edge pen. Fitting the pen
does not move an unobstructed outer edge inward by another half width.

We screened this rule on a 0.02 mm grid. We aligned Gerber flashes with saved
pad and via positions by bounded translation voting, followed by median refinement.
We rasterized round strokes and the observed flashes. We protected flashes and
saved straight tracks from pen removal. Changes were restricted to the polygon
boundary expanded by half its width. Curved polygon boundaries in this screening
use their vertex chords; the Rust reader still samples their arcs. These are
candidate-opening measurements of the existing converter's combined copper,
not a run of the new Rust fill or a claim of exact agreement with an export.
Drill holes, conservative clearances, thermal reliefs, panel details, and existing
reader limitations contribute to the remaining differences.

A case is a connected removed patch of at least 0.01 mm². A patch agrees when
less than 20% of it is copper in the export, disagrees when more than 80% is
copper there, and is otherwise ambiguous. Small removed patches still count in
area measurements. This is screening of combined copper, not exact per-polygon
opening: the opening of a union need not equal the union of individual openings.

### Why the first screening disagreed

We traced the large clusters to copper text and package jumper links that the
screening incorrectly treated as pour. Same-width export strokes are not enough
to distinguish them from pour strokes. In the 7.2.0 bottom export, the non-region
0.2032 mm strokes draw copper text; the pour uses regions. The saved copper text
includes `>VERSION`, whose position is near (36.322, 16.764) mm in one repeated
layout. Our approximate text has removed patches near x=35.06–36.32 mm and
y=12.92–16.84 mm, repeated at the layout offsets. Those patches compare font
shapes and text substitution, not fill pens.

The 7.7.0 bottom layer with a 0.2032 mm pen has saved mirrored `v10` text near
(7.239, 13.208) mm. The disputed patches lie in its letters, for example
(7.50, 13.20)–(8.14, 13.60) mm and (7.24, 15.18)–(8.50, 16.10) mm.
We exclude conservative windows around saved plain copper text rather than claim
that our approximate glyphs match the export. The windows and every patch's bounds,
area, export coverage, and overlap with each exclusion are in the local evidence.
These exclusions can hide nearby pour too; they are not additional agreeing cases.

The 7.7.0 bottom layer with a 0.254 mm pen has a disputed patch at
(3.64, 32.14)–(3.98, 32.38) mm. It is the 0.254 mm copper link of a pad-jumper
package centered at (3.810, 32.258) mm. Its saved endpoints are ±0.381 mm from the
package origin. The export has this link between the pads; our copper has it too.
Opening the combined layer falsely removes it. The other disputed locations are
copies of package links, including ones near (12.19, 42.418) mm. The 7.6.0 bottom
layer with a 0.254 mm pen has the same measuring error. We now protect package
wires after their element's rotation, reflection, and translation.

The following counts assign each original patch to its exclusion only when more
than 95% lies in that exclusion. Columns count patches, not input files.

| Saved version and bottom-layer pen | Cause | Agree | Disagree | Ambiguous |
|---|---|---:|---:|---:|
| 7.2.0, 0.2032 mm | Plain copper text windows | 79 | 144 | 129 |
| 7.7.0, 0.2032 mm | Plain copper text windows | 26 | 26 | 78 |
| 7.7.0, 0.254 mm | Plain copper text windows | 42 | 0 | 0 |
| 7.7.0, 0.254 mm | Package copper links | 0 | 9 | 0 |
| 7.6.0, 0.254 mm | Plain copper text windows | 72 | 0 | 0 |
| 7.6.0, 0.254 mm | Package copper links | 0 | 12 | 0 |

After excluding those windows and protecting those wires, we recompute patches,
including splits of patches at exclusion edges:

| Saved version and bottom-layer pen | Agree | Disagree | Ambiguous | Removed area absent in export (mm²) | Removed area present in export (mm²) |
|---|---:|---:|---:|---:|---:|
| 7.2.0, 0.2032 mm | 0 | 0 | 0 | 0.0000 | 0.0000 |
| 7.7.0, 0.2032 mm | 18 | 0 | 0 | 0.6960 | 0.0624 |
| 7.7.0, 0.254 mm | 17 | 0 | 0 | 0.6236 | 0.0212 |
| 7.6.0, 0.254 mm | 24 | 0 | 1 | 1.5904 | 0.0196 |

The affected saved pour boundaries are separated rectangles, with one polygon
per net on each layer. They have no hatch or cutout pour style, no differing ranks
within a layer, and no same-net polygon overlap. Those causes explain none of the
classified disputed patches. Independent bottom-flash translation medians equal
the top-derived translations to within floating-point rounding: (0, 0) mm for
7.2.0, (0.3556, 0.3556) mm for the 7.7.0 0.2032 mm case,
(7.3025, 7.3025) mm for the 7.7.0 0.254 mm case, and
(0.5715, 1.28524) mm for the 7.6.0 0.254 mm case. No layer offset correction is
needed for these patches. Conservative clearances remain relevant to necks;
these text and link counts do not measure clearance error or prove panel identity
outside the matched features. The small remaining area present in exports and the
one ambiguous patch are unresolved screening errors, not measured neck splits.

### Version scope

The large disagreement is not evidence for a version switch. We fit the pen in
**every version we read, from Eagle 6 onward**. Usable pour screening covers saved
versions **6.1, 6.6.0, 7.6.0, 7.7.0, and 9.6.2**. The 6.6.0 evidence is weak: one
agreeing patch and the edge measurements below. The 7.2.0 comparison becomes
uninformative after removing the text contamination; it does not establish a
different pen. Mixed widths prevent whole-layer screening of 9.5.2. Version 8,
other unlisted versions, and Fusion's pen behavior lack useful independent pour
measurements here. We assume the same rule for them: a polygon is drawn with a
round pen of its own width. Only unmeasured saved versions receive the per-file
Info note stating that assumption. Hatch fallbacks retain their earlier solid
geometry. Unreadable outlines, nonpositive copper dimensions, and legend expansion
limits remain excluded comparisons, never agreeing evidence.

We also compare long straight saved polygon edges with parallel Gerber strokes
of the polygon's width at the edge midpoint. With 0.015 mm alignment tolerance,
24 edge samples in 6.6.0 and 24 in 7.6.0 match the pen's middle; none matches only
an inward half-width shift. Other edge samples are clipped, curved, too short,
or lack a matching stroke, so they cannot settle an outer-edge rule. We retain
the existing half-width boundary expansion for every version, including the
unobstructed CC0 STEP regression described above.

The implementation uses round offsets with at most 0.001 mm chord error, lets the pen reach
0.003 mm farther so that an edge it reaches keeps its exact points, and
intersects the swept area with the input, so fitting adds no copper to a
clearance. Parts and holes under 0.000001 mm² that rounding leaves there are dropped. We bound the predicted offset vertex count before each offset. We check
intermediate coordinates and vertices. The existing geometry panic boundary
still applies. Before-pen geometry shares the total pour vertex budget. Unobstructed
pours bypass the opening and keep their exact copper geometry.

Fitting happens before island removal. For changed nets, we compare connected
pads, vias, and tracks before and after fitting across all pours and layers. A
pad can touch only the edge of the copper; its center need not lie in the fill.
A separate track or another pour can keep a connection without retaining a neck.

When fitting would split a previously joined group, we compute the connected
patches of earlier fill minus fitted fill. Starting with those patches available,
we first keep, from the smallest on, each one that brings separate copper together.
Of those we discard each patch if all the earlier contact groups remain joined without it.
We try large patches first. Every retained patch is necessary at the granularity
of these connected patches; this is not a shortest-path search within a patch.
We union only the retained patches with the fitted copper. We check the resulting
contact groups again before changing any pour. A Warning states each retained
patch's net, layer index, area, and location, and that our clearances may exceed
the export's. Such a pour stays fixed copper so a refill cannot cut its neck.
Earlier copper reserves clearance from lower-priority pours while we make this
check. Restoring a neck therefore cannot put it inside a later pour of another net.

Our hand-written clearance regression has a 1 mm geometric gap, 0.1 mm polygon
isolation, and a 0.6 mm pen. With 0.1 mm clearance the available neck is 0.8 mm;
with our conservative application of a saved 0.3 mm pad-clearance rule to every
obstacle it is only 0.4 mm. Both keep the connection. Another regression checks
that retaining a neck does not undo a remote corner cut or enter a clearance.
This establishes a conservative safeguard, not an exact Eagle clearance rule.
We have not run the new reader on the registered pairs: a local build was refused.
Consequently the list of actual split contacts and their joined-or-separated
export checks remains unverified. The raster patches above must not be reported
as that list. We do not infer a clearance correction from them.

The geometry and contact work remain bounded. If the safe connection check cannot
finish, we keep the earlier fill for that net with a Warning rather than publish
a new open circuit. That exceptional fallback can retain more than a neck and
says so. Unchanged nets need no patch search. Solid zones keep the pen's minimum
width; retained necks stay fixed. Unobstructed pours keep their exact geometry.
The requested read-only timing comparison against a932f9a36 remains blocked by
the refused build. Supplied converter timings include packaging and are not a
substitute for reader timings. We do not claim the 25% runtime limit has passed.

### Thermal reliefs

We measured how a board's Gerber files draw the pads under a pour of their own net. The
source is one openly licensed board with the maker's Gerber files of the same revision
(see [the provenance log](../provenance-log.md), 2026-12-29). Under a polygon with thermals on:

1. The gap around the pad's copper on that layer is `slThermalIsolate`, whatever the
   polygon's own `isolate` is.
2. Four spokes cross the gap through the pad's center, along X, and along Y.
3. On a pad with a hole, a spoke is twice the polygon's width, at most half the drill, long
   pads included ([Long pads](#long-pads-with-a-hole)).
4. On a surface pad, a spoke is twice the polygon's width, at most half the pad's smaller
   side, and never narrower than the polygon's width.
5. Vias join solidly when `slThermalsForVias` is 0.
6. `thermals="no"` on a pad, or on the polygon, joins solidly.

The board never reaches the lower limit of rule 4 on a pad with a hole. We apply it there
too, because no line that the pen draws is narrower than the pen. This is our assumption.

These cases are not measured, so they stay solid, and a Warning counts them by reason:

- pads turned by other than a multiple of 90 degrees (the pad's turn plus the part's);
- offset pads with a hole (the measured board has none);
- vias when `slThermalsForVias` is not 0 or is absent;
- a missing, zero, or unreadable `slThermalIsolate`, or one above 100 mm.

The round, octagon, and long pads with a hole were measured. A square pad with a hole follows
the same rule by assumption.

We take the ring minus the spokes out of the pour before fitting the [fill pen](#circular-fill-pens).
A spoke is drawn 0.004 mm wider than the rule, so that one as wide as the pen survives the
fit. Other copper's clearance and the board's edge still cut spokes. When a pad is left with
none, we keep what the rules give, and a Warning counts such pads and names the first ones.

A zone says the same: a relief with the gap, four spokes at 90 degrees, and twice the
width, with a pad's own setting where it differs. KiCad 10 keeps a spoke that is as wide
as the zone's minimum width; we checked this by filling a board of our own again with
`kicad-cli pcb drc --refill-zones`. The check that decides whether a polygon can be a zone
is careful about narrow spokes, so some such pours stay fixed copper.

We have no measurement of spokes on turned pads, of vias with `slThermalsForVias` set, or
of how Eagle treats a pad under two polygons.

### Long pads with a hole

The same board and Gerber files show the long pads (see
[the provenance log](../provenance-log.md), 2026-12-29). On the outer layers, such a pad
has its long shape, a stadium, and on the inner layers it has the round shape of
[Pad rings](#pad-rings). Both get the same relief: the gap of `slThermalIsolate` around the
copper of that layer, and four spokes through the pad's center. On the outer layers, two
spokes leave the rounded ends along the pad's axis, and two leave the middle of the straight
sides. There are no other spokes. Sizes are in mm; "long" is the outer shape, height by
length, and "round" the inner one.

| Pad on the layer | Drill | Polygon width | Spoke width drawn | By the rule |
|---|---|---|---|---|
| Long, 1.626 by 3.251 | 1.016 | 0.2032 | 0.406 to 0.408 | 0.406 |
| Long, 2.007 by 4.013 | 1.397 | 0.3048 | 0.610 | 0.610 |
| Long, 2.007 by 4.013 | 1.397 | 0.4064 | 0.698 to 0.700 | 0.699 |
| Long, 2.007 by 4.013 | 1.397 | 0.508 | 0.698 to 0.700 | 0.699 |
| Long, 2.007 by 4.013 | 1.397 | 0.6096 | 0.698 to 0.700 | 0.699 |
| Round, 1.524 | 1.016 | 0.2032 | 0.404 to 0.406 | 0.406 |
| Round, 1.524 | 1.016 | 0.254 | 0.506 to 0.510 | 0.508 |
| Round, 1.524 | 1.016 | 0.3048 | 0.510 | 0.508 |
| Round, 2.007 | 1.397 | 0.508 | 0.700 to 0.702 | 0.699 |

The middle of each spoke lies within 0.002 mm of the pad's center line, and the gap is 0.254
to 0.257 mm against a rule of 0.254 mm. Pads with their axis along X and along Y agree. Spokes
that other copper or a polygon cutout takes away are left out of the table, and so is one
stroke that reaches 1.016 mm across, where more copper than the spoke lies.

### Polygon cutouts

We measured where the copper of a pour ends around a polygon with `pour="cutout"`. The source is
one openly licensed board with the maker's Gerber files of the same revision (see
[the provenance log](../provenance-log.md), 2026-12-29).

1. A cutout cuts every pour on its layer, whatever the signal of the cutout or of the pour, and
   whatever the rank of the pour.
2. Copper stops at the cutout's outline moved outward by half of the cutout's own line width. The
   cutouts that we measured are all 0.2032 mm wide, on pours with line widths of 0.2032, 0.3048,
   0.508, and 0.6096 mm.
3. Thermal spokes stop there too. The maker's plot keeps a round end of a spoke up to about 0.2 mm
   inside the cutout. We leave that out.
4. Tracks, pads, and vias inside a cutout are not cut, and their clearances do not change.

A cutout with another line width follows rule 2 by our assumption, and an Info note counts them.
A read for a design also gives each free area as a keepout of poured copper only, so that a
program that fills the pours again keeps it free. A `cutout` polygon that belongs to no signal (on
the board itself or in a package) is not measured: a Dropped note counts them, and the pours may
cover their areas.

### Distance to the board's edge

Eagle counts `mdCopperDimension` from the edge of the Dimension line, not from its middle. The
board's outline, in every output, stays on the middle of the line. A pour therefore keeps
`mdCopperDimension` plus half the line's width from the middle.

We measured this on one openly licensed board with its maker's Gerber files (see the
[provenance log](../provenance-log.md), 2026-12-29). Its outline is 0.4064 mm wide and its
`mdCopperDimension` is 0.254 mm. On all four sides and all four copper layers, the pour copper
is 0.254 + 0.4064 / 2 = 0.457 mm from the middle of the line, within the rounding of the plot.

That board has straight outline lines of one width. These follow the same rule by assumption:

- Each line of the outline counts its own half width, also arcs, cut-outs (with Dimension
  circles), and lines that a package adds to the edge. A note says when the widths differ.
- A width of 0 keeps `mdCopperDimension` from the line itself. A width that is below 0, above
  10 mm, or no number counts as 0, with a note.
- Without `mdCopperDimension`, or with 0, pours still keep half the width.

A zone that KiCad fills again measures its edge distance from the middle of the edge line. We
checked this with `kicad-cli` 10.0 on a square board of our own: with 0.4572 mm in
`min_copper_edge_clearance`, a refill stops 0.458 mm from the middle of the edge line, whether
that line is 0.05 or 0.4 mm wide. So the edge clearance rule of a board with polygons is
`mdCopperDimension` plus half the widest line. The rule keeps the saved value in its fields. It
is one number for the whole board: where the widths differ, a refill leaves more room at the
narrower lines than our own fill does.
