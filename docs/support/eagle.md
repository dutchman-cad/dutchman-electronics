# Eagle / Fusion Electronics support

We read UTF-8 Eagle XML boards (versions 6–9), not binary pre-6 boards.
Our CAM cross-check of the reader against published Gerbers was withdrawn, because the tool that ran it depended on OpenCascade and Shapely, which this project no longer uses. Independent checks will return later using SolidCraft's own tools. We have no general measured accuracy bound. The [pour tests](../../crates/eagle-brd/tests/fusion.rs) compare computed pours with the saved STEP references for the tested Fusion boards; this does not establish a bound for other boards.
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
are checked against the track ends their pads connect to. We compute signal polygon fills from their saved boundaries, widths, ranks,
isolation, and supported clearance rules. We conservatively use the largest saved
copper clearance for obstacles, with a note. Hatch pours become solid fills, and
thermal contacts become solid connections with warnings; their complete geometry
is unmeasured. Unsupported styles and failed fills receive omission notes.
The [pour regressions](../../crates/eagle-brd/tests/copper.rs) cover clearances,
net connections, orphan islands, ranks, and failure isolation. We count wires
or SMDs outside the active stack.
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

We retain wires, rectangles, circles, and polygons on tDocu (51) and bDocu
(52) as assembly graphics on their respective sides, including placed and
mirrored package artwork. Unsupported or invalid items keep omission notes.

We keep names and values (25–28) separate from placement artwork, so mappings
such as `tNames=none` can switch them off independently. We can draw saved
Documentation artwork using `Document=silkscreen-top`. Unsupported shapes and
switched-off artwork receive counted omission notes. Mapping does not turn documentation holes into physical drills.
Layers 31/32 retain the paste kind and 51/52 retain the assembly purpose in the
[layer table](../../crates/eagle-brd/src/layers.rs); this metadata does not itself
establish that their artwork is drawn.

## 3D links

| Saved content | Support |
|---|---|
| Copper net names | Signal wires, vias, and computed pours keep their signal name; element pads take their net from contact references. Missing or contested contact references leave the pad net unspecified, as checked by the [net tests](../../crates/eagle-brd/tests/fusion.rs). |
| 3D package links | We match element package3d_urn to saved records by urn and count cloud-only links, missing records, and unused records. No model is fetched or resolved. |

We completed steps 1–9 for the tested XML boards, with the limitations on this
page. Only LiPo Fuel Gauge has a 3D link (I2C); its saved box record has no
dimensions or usable body. Standard replacement bodies remain available by
recognized placed pads/package under the command's default `--bodies standard`.
Cloud bodies and binary boards remain unsupported. The [Fusion regressions](../../crates/eagle-brd/tests/fusion.rs) cover the saved CC0 exports; completing the plan does not establish every Fusion feature.

The [CAM cross-check status](../eagle/crosscheck.md) says what the withdrawn comparison covered and what we know from reading the files. The unmeasured qualifications above still apply.
