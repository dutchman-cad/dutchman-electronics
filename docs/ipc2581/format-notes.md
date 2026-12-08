# Measured export observations

Evidence is solely the eleven CC0 XML exports in crates/ipc2581/tests/boards,
not the standard, schema or exporter source.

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
SOLDERMASK, CONDUCTOR, GLUE, DOCUMENT, BOARD_OUTLINE, COURTYARD and ASSEMBLY.
We list these layers with the declared top/bottom side (no side for internal,
ALL or NONE). Glue, courtyard and assembly map to model purposes; DOCUMENT
keeps its declared purpose in lowercase. Only copper has stack positions.
Copper follows stack sequence rather than alphabetical layer names.

Omitted elements are counted by design category, including descendants, not
as an asserted number of physical objects: material properties (F1/F10),
copper features (F3/F8), pads and padstacks (F4/F7), holes (F3/F4), parts and
packages and BOM/sourcing references (F5/F6/F11), drawing and mask features
(F9/F7), reusable graphic definitions (F1/F2), and design metadata (F1).
Set net attributes in F3/F5/F7 are counted as omitted net assignments.
Unknown elements produce one counted note containing all their names.

The following bookkeeping was inspected in F1 and compared with F2/F10:

| Elements ignored without a note | Evidence that these records add no design geometry or material data |
| --- | --- |
| IPC-2581 | Revision, namespace and schema-location wrapper; validated, never fetched. |
| Content | Owner role and dictionary/reference container; children still processed. |
| FunctionMode | ASSEMBLY export mode marker. |
| StepRef, LayerRef | Name-only index of the Step and Layer declarations read separately. |
| Ecad | Design container; children still processed. |
| CadData | Layer, stack and step container; children still processed. |
| CadHeader | Unit declaration, validated; material children counted separately. |
| StackupGroup | Stack grouping; layer children still processed. |
| HistoryRecord | Export timestamp and writing program. |
| FileRevision | Revision identifier with NO COMMENT and NO LABEL. |
| SoftwarePackage | Writing program name, revision and vendor. |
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
F7 (`k10-one-thru-hole-pads.xml`) distinguishes PLATED and NONPLATED holes.
Its standard dictionary has Circle and Oval sizes; F5/F6/F11 standard
RectCenter entries give the rectangular pad sizes. LayerFeature pads carry
board-space locations and optional Xform rotation separately from packages.

F8 (`k10-one-zone.xml`) has saved fill under Contour/Polygon. The via
clearance is connected to the outer perimeter by a narrow slit in that saved
polygon; it is not a separate Cutout. We preserve that polygon instead of
substituting the rectangular zone boundary or inventing a circular cutout.
We leave tenting unknown pending mask interpretation. Unsupported dictionary
reference graphs and polygon pads still need acceptance work.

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
