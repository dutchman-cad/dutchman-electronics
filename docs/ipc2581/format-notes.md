# Measured export observations

We use only the CC0 XML exports in crates/ipc2581/tests/boards and tests/twins,
with the source boards and numbers in their README files. We use no standard,
schema, or exporter source.

F1 has root IPC-2581, namespace http://webstds.ipc.org/2581 and revision C.
CadHeader and dictionaries declare MILLIMETER. F1 profile corners are
(100,-100), (150,-100), (150,-130), (100,-130): the exported frame already
matches x=100+X, y=-(100+Y). We retain these coordinates without reflection.

F2 Profile tessellates its corner and circle, including a circle approximation
that differs from the measured radius by about 0.0026 mm. Edge.Cuts instead
contains Line startX/startY/endX/endY and Arc with centerX/centerY and
clockwise=true: (146,-100) to (150,-104), radius 4. Reversing the outer
contour to the model's counterclockwise convention gives an arc from 0 to 90
degrees, counterclockwise, centered at (146,-104).

We select the profile enclosing the other profiles as the outer contour.
Every closed exact edge chain replaces its profile twin by matching a shared
vertex within 0.01 mm; edge ordering and direction need not agree. The tolerance
is a reader matching policy, not a claim about export precision. Open chains
and unmatched chains are errors. F2's rectangle and triangle remain separate
cutouts. DictionaryUser EntryUser Circle diameter=3 and the Edge.Cuts
UserPrimitiveRef at Location (110,-115) retain the exact circle; vertices of
its profile twin must lie within 0.01 mm of that circle. We retain a single
360-degree arc, never fit arcs to tessellation.

F1 and F10 Stackup overallThickness is 1.60. StackupLayer sequence orders
layerOrGroupRef entries; Layer layerFunction and side describe their roles.
F10 thicknesses are mask 0.01, copper 0.035, prepreg 0.2, copper 0.0175,
core 1.075, copper 0.0175, prepreg 0.2, copper 0.035, mask 0.01.
Zero-thickness silk/paste entries do not create planes. DIELPREG/DIELCORE
contribute to the body only. As in our own KiCad reader, we build upward
from the bottom copper's upper face. Inner copper contributes to the body;
outer copper and mask do not. F10 body_top is 1.51; copper depths, top first,
are -0.035, 0.2, 1.2925, 1.51. Stack stores both outer copper and mask
thicknesses. Thickness disagreement uses the sum with a Warning; an absent
stack uses reported thickness or 1.6 and default copper/mask with an Info note.
The neutral model cannot retain individual dielectric material records.

F1/F10 CadData Layer declarations include SILKSCREEN, SOLDERPASTE,
SOLDERMASK, CONDUCTOR, GLUE, DOCUMENT, BOARD_OUTLINE, COURTYARD, and ASSEMBLY.
We list these layers with the declared top/bottom side (no side for internal,
ALL or NONE). Glue, courtyard, and assembly map to model purposes; DOCUMENT
keeps its declared purpose in lowercase. Only copper has stack positions.
Copper follows stack sequence rather than alphabetical layer names.

Omitted elements are counted by design category, including descendants, not
as an asserted number of physical objects. Read copper and round drills do not
produce blanket omissions. Parts/packages, BOM/sourcing, drawing/mask features,
material properties, and electrical grouping remain counted. Unknown elements
produce a counted note containing their names.

The following bookkeeping was inspected in F1 and compared with F2/F10:

| Elements ignored without a note | Evidence that these records add no design geometry or material data |
| --- | --- |
| IPC-2581 | Revision, namespace, and schema-location wrapper; validated, never fetched. |
| Content | Owner role and dictionary/reference container; children still processed. |
| FunctionMode | ASSEMBLY export mode marker. |
| StepRef, LayerRef | Name-only index of the Step and Layer declarations read separately. |
| Ecad | Design container; children still processed. |
| CadData | Layer, stack, and step container; children still processed. |
| CadHeader | Unit declaration, validated; material children counted separately. |
| StackupGroup | Stack grouping; layer children still processed. |
| HistoryRecord | Export timestamp and writing program. |
| FileRevision | Revision identifier with NO COMMENT and NO LABEL. |
| SoftwarePackage | Writing program name, revision, and vendor. |
| Certification | SELFTEST export status. |
| LogisticHeader | Sender identity container. |
| Role | Owner/SENDER identity. |
| Enterprise | UNKNOWN/NONE sender identity. |
| Person | UNKNOWN sender identity and role links. |

No external resource is loaded. These observations establish support for our
exports, not general revision-C compliance.

## Initial copper and drill observations

We observe F3 (`k10-one-track-arc-via.xml`) copper `Line` and `Arc`
coordinates in the same board frame as the profile. Their nested `LineDesc`
gives width; its ends are ROUND. The clockwise arc reverses its endpoints
when mapped to the neutral counterclockwise track arc.

F3 and F4 (`k10-via-tenting-spans.xml`) repeat via pads on copper layers,
while one drill-layer Hole supplies the drill. Set geometry names the padstack;
Layer Span names its endpoints. We join by padstack and exact exported center.
A via's size is that of its round pad on the topmost layer of its span that has
one, and each other layer whose pad has another size keeps that size. A layer of
the span without a pad is not listed, so it has the via's size.
F7 (`k10-one-thru-hole-pads.xml`) distinguishes PLATED and NONPLATED holes.
Its standard dictionary has Circle and Oval sizes; F5/F6/F11 standard
RectCenter entries give the rectangular pad sizes. LayerFeature pads carry
board-space locations and optional Xform rotation separately from packages.

F8 (`k10-one-zone.xml`) has saved fill under Contour/Polygon. The via
clearance is connected to the outer perimeter by a narrow slit in that saved
polygon; it is not a separate Cutout. We preserve that polygon instead of
substituting the rectangular zone boundary or inventing a circular cutout.
Dictionary polygon pads retain the exported straight segments; no arc is fitted to tessellation.

## Reference validation follow-up

F1 indexes declared layers with Content/LayerRef name; F3/F4 refer to drill
and copper layers with LayerFeature layerRef and Span fromLayer/toLayer.
F5/F7 use separate EntryStandard and EntryUser id namespaces, with
StandardPrimitiveRef/UserPrimitiveRef id uses, and Pad padstackDefRef names
PadStackDef name. We now validate these uses throughout the document, including
packages and graphics that are not yet emitted. Duplicate definitions in a
namespace and missing targets are errors naming the id. Validation collects
bounded definitions and uses before resolving them; forward ordering therefore
works without a second interpretation of the XML. A bounded dependency graph
rejects cycles without recursive calls. Cycle and forward-order tests are
synthetic hostile-input variations of our CC0 exports, not evidence that an
export uses nested primitive definitions. Via span order is checked against the
physical copper order established by F4's stack.

## Final copper acceptance observations

All eleven dictionaries were inspected. F2 and F9 contain UPOLY_1, a
UserSpecial/Contour/Polygon with PolyBegin and PolyStepSegment records. These
are straight closed contours; none contains a polygon arc record. Pad uses of
this representation become PolygonPad contours transformed by location and
rotation. No unobserved polygon-arc syntax is inferred.

F7 plated holes join to pads at (120,-115) and (125,-115), on both copper
faces. The free nonplated 2 mm hole is at (130,-115). F8's SIG via is at
(125,-115); saved fill remains inside (105,-125)–(145,-105). Its clearance
vertices approximate radius 0.9 mm within 0.005 mm, the acceptance tolerance
for this exported tessellation (not a general format precision).

Read copper, padstack, and round-hole records no longer generate blanket loss
notes. Loss counts name unsupported elements or shapes; nonzero plus/minus
tolerances are counted separately. Electrical grouping remains a loss even
where track and arc net names are retained. Counts describe exported records,
not necessarily distinct physical objects.

## Shapes and polylines drawn outside pads

Our exports draw dictionary shapes outside pads through UserPrimitiveRef after a Location, and
polylines with PolyBegin, PolyStepSegment and a LineDescRef. We read three more forms by the same
records seen elsewhere in them: a StandardPrimitiveRef outside a pad resolves in the standard
dictionary as in a pad; an Xform rotation turns the shape as it turns a pad; and a polyline may
carry its own LineDesc, as F3's Line does. A standard shape on a copper layer is copper of its
Set's net. A PolyStepCurve is a circular arc about `centerX`, `centerY` from the point before it to
its own `x`, `y`, with `clockwise` as in an `Arc` (`k10-drawings`, in the outline of a package). We read
it so in a polyline, and keep a pour's edge straight, with a note. Mirrors and other Xform settings here, turns of lines and
fills, and standard shapes of other kinds are counted in notes.

## Step 5: measured placement and BOM joins

F5 (k10-one-resistor.xml), F6 (k10-one-bottom-resistor.xml) and F11
(k10-model-placements.xml) use Component refDes/packageRef/layerRef, Location
in the board frame and optional Xform rotation. Package names are R_0603_1
and Part_1; we retain those exported names, rather than reconstructing the
original library identifier. Package Pin Locations are local coordinates.
F11 pins are (-2,-0.5) and (1,1.5). Top rotation is counterclockwise.
A bottom part has mirror=true, and its rotation is not the model's: see
[back parts](#back-parts). F6 uses 90 degrees; F11 uses
90 and 270 degrees on bottom, 0 and 90 on top. We normalize 270 to -90.
A part with another mirror/scale combination is left out with a note. No body records were observed.

F5/F6 BomItem Characteristics/Textual names Value and contains 10k.
F11 Value is empty. RefDes name joins Component refDes; BOM packageRef is
R_0603/Part, unlike the Component's suffixed package definition, so it is not
used as a package-definition reference. Quantity equals the RefDes count.
All observed populate values are true; false is read as not fitted, which no
export shows yet. BOM-only references never
create components. Procurement data remains a loss.
Copper Pad PinRef identifies componentRef and pin; ownership retains designator, and pin
is the pad number. k10-one-thru-hole-pads writes pin NPTH0 for the pad its board leaves
unnumbered, so NPTH and a count is read as no number.
A via's pads (their padstack's hole says VIA) name no PinRef (k10-one-track-arc-via).
That is no loss; only other copper pads without one are counted.

## Steps 6–7: silk strokes and explicit mask pads

F9's SILKSCREEN layer carries exact Line/Arc records and dictionary references.
UPOLY_1 is a hollow triangle with width 0.15; UCIRCLE_2 is a hollow diameter-4
circle with width 0.15. HELLO carries a TEXT attribute, but its rendering is
Line/Polyline geometry using LINE_1 (0.2 mm). The exported stroke centerlines
span x=126.892856–133.178572 and y=-122.683528–-121.183528: height 1.5 mm.
We preserve strokes rather than invent font and anchor fields. The string is
available as metadata, unlike the missing font semantics.

F5 R1's label likewise uses TEXT-tagged strokes, LINE_2 width 0.15, in board
coordinates already transformed through the placement. componentRef supplies
ownership, not an instruction to apply the component transform a second time.
Package Outline is a separate documentation feature: see [Package outlines](#package-outlines).

F4/F5/F7 mask LayerFeature pads use the same dictionary shapes and board-space
locations as copper pads. We retain explicit contours; no expansion is guessed.
Via tenting is determined by mask-pad presence at its exported center on each
side. Paste and coating remain counted omissions. Documentation layers are not promoted to silk.

F4 explicit mask openings are top (115,-115), (125,-115), bottom
(115,-115), (120,-115). Thus its seven vias, ordered by increasing X,
are tented on [both, both, neither, top, bottom, both, both]. F5 mask
rectangles are top-only at (124.2,-115) and (125.8,-115). F7 has both-side
openings at (120,-115), (125,-115), (130,-115), including the nonplated hole.

F5 R1’s stroke begins at (124.788333, -115.579271), already in board coordinates. Its LINE_2 dictionary specifies 0.158750 mm, rather than the README’s nominal 0.15 mm; we retain the exported width. Mask pads are read directly as openings, independently of copper pad roles. A missing mask layer leaves that side’s via tenting unknown.

## Step 8: layer inventory

We list all CadData Layer declarations, including dielectric records and DRILL
spans. StackupLayer sequence takes priority; declarations outside the stack
retain their XML order. Opposite TOP/BOTTOM declarations with the same function
are paired. We retain the function verbatim, even for an unknown function.
Unsupported functions have an explicit not-drawn reason.

Counts describe layer-feature records, including omitted artwork: Line, Arc,
Contour/Polygon/Polyline, Pad, and Hole. Nested contour vertices and pad shape
references are not additional objects. Set padUsage=VIA counts its pads as vias
on each exported copper layer. Hole records count in the drill layer's pads
column because the shared listing has no separate hole column. Individual
hole plating remains in the read result. Dictionary user references outside pads use their measured shape: rectangles
count four lines, circles one arc, and polygons one area. Counts are inventory
counts, not a claim that every record was drawn. The listing uses the validated
read path so its roles and input rejection match read.

## Bodies

F12 is F11 with each part's 3D model resolvable from KiCad's own library (a VRML export of
the same board grows from 50620 to 75367 bytes, so the bodies are found). Its IPC-2581 export
is identical to F11's apart from names taken from the file name and the write time: the export
carries no body, model reference, or part height. A footprint property named "Height" (or
"HEIGHT", "Component Height") appears only as a BOM `Textual` characteristic under that name,
the same as any other property; we do not read a body or height from it. So the reader leaves
every placement's models empty, with one note per package, and the command supplies bodies as
it does for other formats without them.

## Via protection observed in k10-via-fill

We observe HOLEFILL layers F.Cu_2 and B.Cu_2 with no Span and pads at
(110,-120): these match the README's front and back plugged via. Spanned
HOLEFILL layers F.Cu_B.Cu_1 and F.Cu_In1.Cu_1 contain pads at (120,-110),
(130,-110), and (120,-120), matching the filled vias. The spanned COATINGCOND
layer F.Cu_B.Cu_2 contains (130,-110), matching the capped via. Padstack
references associate these pads with the drilled vias. We retain only positive
declarations; missing pads do not establish false values. We observe no per-via
protection attributes in this export.

The fixture README's statement that the XML carries no protection disagrees
with these layer features. We preserve the README unchanged and base this
mapping on the actual XML and its known via list. We consulted no standard or XSD.

### Each protection alone, in k10-via-protection

`crates/ipc2581/tests/cases/k10-via-protection-c.xml` has one row of vias for each setting. Filling,
plugging, and capping are written as above. A via that is covered and a via that is tented by its
own setting are each a pad on a `COATINGNONCOND` layer without a `Span`, on the side `TOP` or
`BOTTOM`. The covering and the tenting layers have the same function, polarity, side, and pad
size; only the number at the end of their names differs, and a board with tenting alone counts from
the same number (`k10-via-tenting-spans.xml`). So the file does not say which of the two it means.
We leave `covered` unknown, take tenting from the solder mask, and count these pads in a note.

## Part fields

KiCad 10.0.9 exported our board `k10-all-features`, with a manufacturer, a distributor number,
and an empty field put on two parts, with `--bom-col-mfg`, `--bom-col-mfg-pn`, `--bom-col-dist`,
and `--bom-col-dist-pn`:

- each field of a part is a `Textual` of its `BomItem`'s `Characteristics`, an empty one too;
- the `Avl` has an `AvlItem` whose `OEMDesignNumber` is the `BomItem`'s `OEMDesignNumberRef`;
- it holds one `AvlVmpn` for the manufacturer's number and one for the distributor's, each with
  `AvlMpn name` and `AvlVendor enterpriseRef`;
- `LogisticHeader` names each referenced company as an `Enterprise` with `id` and `name`. The
  distributor's name is the `--bom-col-dist` argument.

The export does not say which entry is the manufacturer's, so the field names say only that
they are from this list. Other elements of a vendor list are not established.

## Real-size boards: `k10-fab-cases`

Read from `crates/ipc2581/tests/cases/k10-fab-cases.xml` against its source board; openly licensed
boards agree for the first three.

- A routed slot is a `SlotCavity` (`platingStatus` `PLATED` or `NONPLATED`) on a `ROUT` layer,
  with `Location`, `Xform rotation` and `Oval width height`. Width is the length along x, the
  rotation counter-clockwise, on the board. It has no `Hole`. An unplated slot has no copper pad.
- A filled dictionary shape is two contours: the plain polygon and a second one marked
  `fillProperty="HOLLOW"`, with a `LineDesc` when stroked. We take the plain one as the area and
  the hollow one, when it has a width, as the stroke.
- Text in an outline font is `UserSpecial`, `Outline`, `Polygon`, with a `LineDescRef` of width 0:
  each polygon is a filled letter. A zero `lineWidth` also appears inside dictionary entries, and
  means no stroke.
- A `Contour` in a `SOLDERMASK` layer (a zone there, on an openly licensed board) is a drawing on
  that layer, not copper.
- On openly licensed boards, via pads have no `PinRef` (they belong to no part), and the outline
  layer can hold a `Line` whose ends are equal.
- A `RectRound` with a radius has all four corner settings true, one without has all four false,
  and a pad's `Xform` holds only `rotation` (our boards and openly licensed boards). Square
  corners beside a radius, and a mirror or any other Xform setting on a pad, are counted in notes:
  nothing we have shows what they draw.
- A `RectCham` is a rectangle of `width` x `height` that loses `chamfer` along both sides of each
  corner it names with `true`: `upperLeft`, `upperRight`, `lowerRight`, `lowerLeft`, before the
  pad's turn and as seen from the front, also on the back (`tests/cases/k10-cut-corners-b.xml` and
  `-c.xml`, against KiCad's own Gerber files of the board). A corner that is not cut is not named.
  KiCad can round the other corners of such a pad, and the file does not say so
  (`tests/cases/k10-pad-kinds-c.xml`: rounded by 0.2 on the board), so they are read as sharp, with
  a note. A `RectCham` that names no corner is in none of our files and is left out.
- Not seen in any of these, so left out or counted: a `Cutout` in a dictionary shape (the whole
  shape is left out), and a `LineDesc` written inside an `Outline` (no stroke is drawn from it). A
  `HOLLOW` fill there is read as it is in the dictionaries: the outline is not filled.
- A via's center inside the box of an area or line drawn on a mask layer may be open there, so
  that side is not said to be tented.

## Back parts

`crates/ipc2581/tests/twins/k10-drawings.C.mm.xml` has three back parts at the turns 0, 30, and 90 of
the source, exported as `Xform rotation` 180, 150, and 90 with `mirror="true"`. We placed every
`Package` `Pin` of this board and of our other boards with parts and compared it with the copper pad of
the same `PinRef`:

- a front pin meets its pad when it is turned counter-clockwise by the rotation and moved to `Location`;
- a back pin meets its pad when it is turned by the rotation, **then** mirrored left to right, and then
  moved. Our model mirrors a back part top to bottom before it turns it, which is the same place for a
  turn of 180 degrees less the rotation. The first back parts we measured were at 90 and 270 degrees,
  where both numbers agree, so this was read wrong for every other turn.
- Two pads of `k10-oval-drills` meet no pin by either rule. We have no explanation, and read no pad from a pin.

## Units: millimeters and inches

Read from 38 pairs of exports of 19 of our boards (KiCad 10.0.9 with `--units mm`, then `--units in`; both
revisions), six boards of which are in `crates/ipc2581/tests/twins`. The two files of a pair have the
same elements and attributes. They differ in the word (`MILLIMETER`, `INCH`) and in these numbers, each
the one in mm divided by 25.4 and rounded to six decimals (0.000013 mm at most): `x`, `y`, `startX`,
`startY`, `endX`, `endY`, `centerX`, `centerY`, `diameter`, `width`, `height`, `radius`, `chamfer`,
`lineWidth`, `thickness`, and `overallThickness`. Rotations, sequence numbers, counts, and the values of
material properties are the same text.

- `CadHeader`, `DictionaryStandard`, `DictionaryUser`, and `DictionaryLineDesc` each state `units`, always
  the same one in a file of ours. We take each at its word, so a dictionary in inches in a file in
  millimeters is read as it says. A dictionary with content, or a header, that states none is refused.
- We have seen no other unit, so any other one is refused by name.
- Hole tolerances (`plusTol`, `minusTol`) are zero in all of them. Whether they follow the unit is not known.
- A corner radius of half the shorter side is rounded on its own: 0.035433 inch wide and 0.017717 round.
  A radius within 0.0001 mm of the half counts as the half.
- One position is the same text wherever it is written, in inches too, so holes, slots, and pads still meet.

## Drawings

Measured on `crates/ipc2581/tests/twins/k10-drawings.C.mm.xml` and its twins, against the source board:

- The drawings of courtyard (`COURTYARD`), fabrication (`ASSEMBLY`), and user layers (`DOCUMENT`, side
  `NONE`) are in a `LayerFeature` each, on the board and not in the frame of the part. `componentRef` names
  the part they belong to. The layer names are those KiCad shows: `User.Drawings` is its `Dwgs.User`.
- A text is strokes. Its words are only in a `NonstandardAttribute` named `TEXT`, with no size or place.
- `lineProperty` on a `LineDesc` is the pattern: `DASHED`, `DOTTED`, `CENTER` for dash-dot, and `PHANTOM`
  for dash-dot-dot (`line-styles.C.mm.xml`). A solid line has none.

## Package outlines

`Package` holds an `Outline`: a `Polygon` in the frame of its pins with Y up, and a `LineDescRef`. We placed
the outlines of the five parts of `k10-drawings` as we place their pins and compared them with the courtyards:

- Where the footprint has a courtyard, the outline is that courtyard drawn 0.005 mm further in on each
  side: every corner is 0.0071 mm or less from the courtyard's. Its line is 0.05 mm wide. Without a
  courtyard it is a hull around the part, with a line of width 0.
- An `OtherSideView` can hold a second `Outline`. For the one back part of `k10-drawings` that has both, the
  one in `OtherSideView` fits its courtyard to 0.0071 mm and the other one only to 0.027 mm. We draw the
  one in `OtherSideView` for a back part and the package's own one for every other part.
- `AssemblyDrawing` repeats the drawings of the fabrication layer in the frame of the pins: its points
  meet those of that layer. We do not read them twice.

## Back parts

`crates/ipc2581/tests/twins/k10-drawings.C.mm.xml` has three back parts at the turns 0, 30, and 90 of
the source, exported as `Xform rotation` 180, 150, and 90 with `mirror="true"`. We placed every
`Package` `Pin` of this board and of our other boards with parts and compared it with the copper pad of
the same `PinRef`:

- a front pin meets its pad when it is turned counter-clockwise by the rotation and moved to `Location`;
- a back pin meets its pad when it is turned by the rotation, **then** mirrored left to right, and then
  moved. Our model mirrors a back part top to bottom before it turns it, which is the same place for a
  turn of 180 degrees less the rotation. The first back parts we measured were at 90 and 270 degrees,
  where both numbers agree, so this was read wrong for every other turn.
- Two pads of `k10-oval-drills` meet no pin by either rule. We have no explanation, and read no pad from a pin.

## Revision B

We measured these differences in our CC0 exports under `crates/ipc2581/tests/twins`;
that folder's README files hold the export commands, hashes, and source measurements. We use neither the
IPC-2581 standard nor its schema. Against a revision C twin, a revision B file

- says `revision="B"`, with the same namespace;
- has a `Step` without `type`. We accept that in revision B only, and any type other than `BOARD` in neither;
- has no `geometryUsage` on a `Set`. The `NonstandardAttribute` named `TEXT` marks a text in both;
- has **no `Location` in a `SlotCavity`** (`tests/twins/k10-oval-drills.B.mm.xml`): the file does not say where a
  slotted hole is. Nothing else in it does, so the slot is left out and the note says why;
- has `level="3"` on `FunctionMode`, no `stackupStatus`, and no `DictionaryFillDesc`;
- puts the `AssemblyDrawing` of a back part directly in its `Package`, where revision C has an
  `OtherSideView` around it, and leaves out the back part's `Outline`;
- leaves out the surface finish: its `Spec` and the `COATING_TOP` and `COATING_BOTTOM` layers;
- writes `_` in a name for each character that is no letter, digit, dot, or hyphen: `Top_assembly`, `REF__`.

Everything else that we read is the same: profile, layers, stack, padstacks, copper, holes, masks, paste,
silkscreen, parts, BOM, and nets.

We keep revision C's existing `geometryUsage="TEXT"` note counting. For revision B,
we count `NonstandardAttribute` records named `TEXT` on layers whose drawings we
read. An unplaced revision B slot receives a note explaining the missing location;
we do not infer a slot position from another record. Other revisions remain unsupported.
These observations describe the recorded exports, not general revision compliance.
