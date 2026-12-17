# Eagle / Fusion Electronics support

We read UTF-8 Eagle XML boards (versions 6–9), not binary pre-6 boards.
Our CAM cross-check of the reader against published Gerbers was withdrawn, because the tool that ran it depended on OpenCascade and Shapely, which this project no longer uses. Independent checks will return later using SolidCraft's own tools. We have no measured bound for any Eagle feature now.
We retain straight and circular Dimension wires as closed outlines, enclosed
cutouts, copper layer names, and order from the layer setup, and design-rule stack thickness.
Missing thickness uses 1.6 mm with an Info note.

We read straight and curved signal tracks on stacked copper layers, placed
SMD rectangles with rounded corners, and round, square, and octagon through-pad
copper through all copper layers. We retain component names, packages,
values, positions, rotations, and mirrored side. We account for saved 3D links
as described below, with empty model lists.

We draw placed-package copper wires, rectangles, and filled polygons as owned
geometry, including mirrored layer swaps. Missing packages retain placements;
repeated designators retain all elements with a counted warning.

We approximate missing pad diameters as 1.5 times drill and report the count.
Rounded corners and octagon dimensions follow our saved-file interpretations;
independent physical measurements remain pending. Mirrored (bottom-side) parts
are checked against the track ends their pads connect to. We omit
signal polygons because the files save boundaries rather than computed pours.
We count omitted pours by layer and wires or SMDs outside the active stack.
We cut plated through-pad drills and round vias at their saved layer spans,
including blind spans. We cut unplated board and placed-package holes. Missing
via diameters use a counted approximation from saved annulus rules. Saved
diameters are kept for boards from Fusion (Eagle 9.7 on); older boards raise
them to the rule ring, as Eagle does;
unavailable rules or invalid spans cause a counted omission. Part bodies, unsupported noncopper library
graphics, and other unsupported content receive Dropped notes. Open or degenerate outline chains are also noted.
Separate panel contours are noted; we currently keep the largest contour.
We have not established a single outer panel outline for Edge.

We test the [pinned public boards](../../fixtures/eagle/boards.tsv) without
committing them. See [format observations and limits](../eagle/format-notes.md)
and [the completed nine-step roadmap](../eagle/plan.md). Fusion Electronics exports are measured per
feature in [Fusion Electronics](../eagle/fusion.md).

We draw board and placed-package silkscreen wires, arcs, rectangles, polygons
(including their edge width) and filled or ringed circles. Names and values on
25–28 are included as silkscreen; CAM print selection is not saved. This policy
is controlled by DRAW_NAMES_VALUES in the reader. Smashed name/value attributes
use board coordinates; unsmashed placeholders use package coordinates.
We draw copper text only on stacked layers. Fixed-font text is counted and omitted.
We substitute the repository's Roman Simplex stroke font. Text size and explicit
stroke ratio are retained; absent ratio uses an unverified 8 percent approximation.
The nine anchors use the neutral model's text box, so glyph metrics, spin, and
readability orientation have no measured Eagle accuracy bound.


We draw explicit stop-layer 29/30 wires, circles, rectangles, and polygons on
their saved face, exchanging faces for mirrored packages. Polygon edge widths
are included; Boolean unions tessellate arcs within 0.001 mm. We use the equal
saved minimum/maximum stop frame as the board expansion (mil or mm), and note
that the multiplier's reference dimension is unmeasured. Missing, unequal,
negative, or greater-than-10 mm bounds receive one counted note and no reader
expansion. The drawing command's ordinary fallback still applies when no
expansion is known. Pads with stop="no" are covered; through pads are covered
on both faces. Vias at or below the saved via-stop drill limit are covered,
and larger vias are open on the faces their spans reach. Missing via-stop
limits leave tenting unknown with a note. Cream switches and cream-layer
31/32 shapes are counted as omitted paste, never drawn as mask.

## Layer listing and mapping

We list every saved layer with `layers board.brd --json`. Names are the mapping
keys; number, active, and visible flags are preserved in role-source metadata.
Counts include placed package artwork, pads on every copper layer, and vias only
on the active copper layers within their saved span. Unused copper has no stack
number. Unknown user layers keep their names and are left out by default.

We keep names and values (25–28) separate from placement artwork, so mappings
such as `tNames=none` can switch them off independently. We can draw saved
Documentation artwork using `Document=silkscreen-top`. Unsupported shapes and
switched-off artwork receive counted omission notes. Mapping does not compute
unresolved copper pours or turn documentation holes into physical drills.

## 3D links

| Saved content | Support |
|---|---|
| Copper net names | Read | Signal wires and vias keep their signal name; element pads take their net from contact references. Pads without a contact reference remain unspecified. |
| 3D package links | We match element package3d_urn to saved records by urn and count cloud-only links, missing records, and unused records. No model is fetched or resolved. |

We completed steps 1–9 for the tested XML boards, with the limitations on this
page. Only LiPo Fuel Gauge has a 3D link (I2C); its saved box record has no
dimensions or usable body. Standard replacement bodies remain available by
recognized placed pads/package under the command's default `--bodies standard`.
Cloud bodies, binary boards, and Fusion-specific exports remain unsupported or
untested; completing the plan does not establish their support.

The [CAM cross-check status](../eagle/crosscheck.md) says what the withdrawn comparison covered and what we know from reading the files. The unmeasured qualifications above still apply.

## Design-rule evidence audit

We compared the reader on `origin/main` with the twelve committed CC0 Fusion
XML boards, f01–f06 and f08–f13. We use only the published boards and their
exports, as required by the [source register](../eagle/sources.md). A parameter
name or a saved value alone does not establish its effect on geometry.

| Saved parameters | Values in the CC0 XML | Current behavior and evidence limit |
|---|---|---|
| `rvPadTop`, `rlMinPadTop`, `rlMaxPadTop` | Ratio 0.25; limits 10mil/20mil, except f12: 0.2mm/0.2mm | Unused, named in the rule omission Note. Automatic pad restring is unsourced: every saved through-hole pad has an explicit, positive diameter. f12 changes limits but supplies no automatic pad for comparison. |
| `rvPadInner`, `rlMinPadInner`, `rlMaxPadInner` | 0.25, 10mil, 20mil | Unused, named in the rule omission Note. Inner pad restring is unsourced; the model represents a through pad with one shape across copper layers. |
| `rvPadBottom`, `rlMinPadBottom`, `rlMaxPadBottom` | 0.25, 10mil, 20mil | Unused, named in the rule omission Note. Bottom pad restring and mirrored rule selection are unsourced. |
| `rvViaOuter`, `rlMinViaOuter`, `rlMaxViaOuter` | Ratio 0.25; limits 8mil/20mil, except f12: 0.15mm/0.15mm | Already used for automatic rings. f13 CAM measures the automatic 0.3 mm drill at 0.7064 mm diameter; explicit outer diameters are retained for Fusion. See [via-ring observations](../eagle/format-notes.md#via-rings). |
| `rvViaInner`, `rlMinViaInner`, `rlMaxViaInner` | 0.25, 8mil, 20mil | Already evaluated. f13 CAM measures 0.7064 mm inside for each 0.3 mm drill, regardless of explicit diameter. A counted warning reports differing inner rings because the model holds one via diameter. |
| `mvStopFrame`, `mlMinStopFrame`, `mlMaxStopFrame` | Multiplier 1; equal bounds 4mil, except f12: 0.1mm | Already used for equal bounds: 0.1016 mm or 0.1 mm expansion. The multiplier's reference dimension remains unsourced. Unequal, missing, negative, or oversized bounds receive a Note; no general multiplier formula is inferred. |
| `mlViaStopLimit` | 32mil | Already used as the via tenting drill threshold. No changed threshold in these boards establishes additional behavior. |
| `mvCreamFrame`, `mlMinCreamFrame`, `mlMaxCreamFrame` | 0, 0mil, 0mil | Unused, named in the rule omission Note. Nonzero expansion and the multiplier's reference dimension are unsourced. f13 has no SMDs, and its paste CAM files contain no flashes or draws; they cannot establish paste sizing. Zero settings alone do not establish a general cream rule. |
| `psTop`, `psBottom`, `psFirst` | -1 | Unused, named in the rule omission Note. Shape overrides and the meaning of other values are unsourced; no board varies these settings. We retain supported explicit pad shapes. |
| `psElongationLong` | 100 | Already used. f04's STEP draws the explicit long pad about 0.12192 mm by 0.060959 mm for XML diameter 0.060959375 mm, consistent with twice the diameter. See [long-pad observations](../eagle/fusion.md#pour-reference-measurements). Other elongations have no independent measurement here. |
| `psElongationOffset` | 100 | Unused, named in the rule omission Note. No saved offset pad in these boards supplies geometry to measure; offset elongation is unsourced. |

We leave the reader unchanged: every additional effect above is either already
handled within its documented limits or lacks an independent geometry reference.
In particular, via CAM evidence does not establish automatic pad rules. We need
a published automatic-pad board with matching copper exports, varied shape
settings with matching exports, and nonzero cream settings with matching paste
exports before extending those interpretations. We have not changed any board
README or treated its intended design numbers as measured XML geometry.
