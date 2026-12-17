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
are checked against the track ends their pads connect to. We reconstruct signal polygon fills from saved boundaries as described below.
We note omitted pours and wires or SMDs outside the active stack.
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

## Signal polygon pours

We compute copper from signal polygon outlines, retaining the enclosing signal's
net and the saved copper layer. We compare the outline reader's segment ends
with the saved vertices within 0.001 mm, before width expansion or clearances.
The always-run CC0 checks cover f06-polygon and f08–f12; optional pinned public
board checks also compare signed curved edges. These checks measure XML outline
reading, not agreement with the complete Eagle pour engine.

All six CC0 boards save `pour="solid"`, `width="0.2"`, `isolate="0.5"`,
`spacing="1.27"`, and `thermals="yes"` on layer 1. Their four saved vertices are
(28.1,16.1), (39.9,16.1), (39.9,25.9), and (28.1,25.9). These numbers come from
the `.brd` files; f06's unchanged README distinguishes them from the scripted
outer copper edge. None saves vertex curves, rank, orphan switches, hatch,
cutout pours, or a separate computed fill. We use only the sources allowed by
[the source register](../eagle/sources.md).

| Attribute or kind | Applied behavior and notes |
|---|---|
| Vertex `x`, `y`, and optional `curve` | We close the outline and use the signed curve on the outgoing edge. Circular edges are sampled within 0.001 mm for fill operations. |
| `width` | We expand the outline by half the width; the CC0 rectangle reaches (28,16) through (40,26). |
| `isolate` | We clear other-net copper by at least this distance. We use the largest saved copper clearance rule if larger, with an Info note explaining the conservative policy. Board outlines and cutouts clip the result, with saved copper-to-Dimension clearance. |
| `pour="solid"` or absent | We reconstruct solid copper regions. The absent-value policy is not a measured application default. |
| `pour="hatch"`, `spacing` | We draw solid copper with a Warning because grid origin and orientation are unestablished. Spacing is validated but does not produce a grid. Solid pours need no spacing warning. |
| `pour="cutout"` and other styles | We omit the polygon with a Dropped note. We do not subtract it from neighboring pours; the current boards do not establish cutout-pour semantics. Physical board cutouts are handled separately. |
| `thermals` | Connections are solid. For enabled or absent thermals, a Warning reports missing reliefs when same-net pads or vias touch the final fill. The six CC0 pours have no such contacts, so their enabled switch does not verify relief geometry. `no` keeps solid connections. |
| `rank` | Smaller ranks (1–6) take priority over other-net pours; equal ranks do not clear each other. Absent rank uses 1. Synthetic tests cover this policy; the CC0 boards do not measure it. |
| `orphans` | Explicit `no` removes islands without same-net copper contact, with a counted Dropped note. Otherwise islands remain. This policy is tested synthetically. |
| Saved computed fill | No separate fill record occurs in these CC0 exports. We reconstruct their outlines; we do not claim support for unobserved Fusion fill records. Unsupported elements receive counted Dropped notes. |

Unavailable layers and failed or over-budget pour operations receive omission
notes. A missing board outline receives a Warning because clipping is unavailable.
See [the geometry evidence and limits](../eagle/format-notes.md#computed-signal-polygon-copper)
for rule details and the separate STEP area comparison.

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
