# Eagle / Fusion Electronics support

We read UTF-8 Eagle XML boards (versions 6–9), not binary pre-6 boards.

## Versions

We accept any `version` on the `eagle` element whose major number is 6, 7, 8, or 9;
anything else is refused by name. That covers binary boards from before 6, boards from
version 10 on, and boards whose version is missing or unreadable. Boards saved before 9.7 have their via rings raised to the design-rule
ring; from 9.7 on, saved diameters are kept.

| Version | Test board | Checked |
|---|---|---|
| 6.4 | RedBot (pinned public board) | Outline against its Dimension wires, copper layers |
| 6.5.0, 6.6.0 | Tiny AVR Programmer, WS2812 Breakout (pinned public boards) | Same |
| 7.3.0, 7.5.0 | Pro Micro, OpenLog (pinned public boards) | Same |
| 9.0.1, 9.2.0, 9.2.2, 9.6.2 | Qwiic Joystick, Artemis, Edge, LiPo Fuel Gauge, MicroMod ESP32 (pinned public boards) | Same |
| 9.7.0 | The committed Fusion boards (`tests/boards/fusion`) | Outline size and plated pad drill count from each README.txt, within 0.001 mm; every other feature against `expected.json` |

The pinned public boards are fetched, not committed, and carry no README.txt with
recorded numbers, so their outline is checked against their own Dimension wires.
Accepted without a test board: 6.0 to 6.3, 7.0 to 7.2, 7.4, 7.6 and later 7.x, all of 8.x,
9.1, 9.3 to 9.5, and 9.7.1 and later. We have no board saved by those versions, so we do
not know that they read correctly.
Version-specific blocks that carry no design data, such as the `compatibility` warnings older
boards save, are counted in a Dropped note.
Our CAM cross-check of the reader against published Gerbers was withdrawn, because the tool that ran it depended on OpenCascade and Shapely, which this project no longer uses. Independent checks will return later using SolidCraft's own tools. We have no general measured accuracy bound. The [pour tests](../../crates/eagle-brd/tests/fusion.rs) compare computed pours with the saved STEP references for the tested Fusion boards; this does not establish a bound for other boards.
We retain straight and circular Dimension wires as closed outlines, enclosed
cutouts, copper layer names, and order from the layer setup, and design-rule stack thickness.
Missing thickness uses 1.6 mm with an Info note.

Where the board's own Dimension wires leave the edge open, we close it with the Dimension
wires of placed packages (a slot connector can draw its slot that way), and a note names the
parts. A board whose edge is already closed stays as it is. We take no package wire that has a
free end, and none where more than two lines meet. When the edge still does not close, the
board has no outline. We search at most 10,000 package wires.

We read straight and curved signal tracks on stacked copper layers, placed
SMD rectangles with rounded corners, and round, square, and octagon through-pad
copper through all copper layers. We retain component names, packages,
values, positions, rotations, and mirrored side. We account for saved 3D links
as described below, with empty model lists.

We draw placed-package copper wires, rectangles, circles, and filled polygons as owned
geometry, including mirrored layer swaps. Missing packages retain placements;
repeated designators retain all elements with a counted warning.
A part saved with `locked="yes"` is locked in the new KiCad board too. An output that has no lock
says so in a note.

A pad without a saved diameter gets the ring of the board's annulus rules, and so does a pad
of a board saved before 9.7 whose saved diameter is smaller than that ring. A note counts
them. Without readable rules, a pad without a diameter gets 1.5 times its drill.
Surface pads have their own roundness or the one of the design rules
([rounded corners](../eagle/format-notes.md#rounded-corners-of-surface-pads)). A mask opening's
corner radius is larger in our output than in the program's plot, by less than the opening's growth.
Octagon dimensions follow our saved-file interpretation. Mirrored (bottom-side) parts
are checked against the track ends their pads connect to. We compute signal polygon fills from their saved boundaries, widths, ranks,
isolation, thermal reliefs, and supported clearance rules, as described below. We conservatively use the largest saved
copper clearance for obstacles, with a note. Hatch pours become solid fills. Thermal
contacts that we have not measured become solid connections with warnings. Unsupported styles and failed fills receive omission notes.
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
(including their edge width) and filled or ringed circles. `read --part-text names`
is the default: names on 25/26 are printed, and values on 27/28 are left out.
`all` keeps both, as before; `none` leaves both out. It covers free texts,
package placeholders, smashed attributes, and drawn lines on those layers, on
both sides using ordinary drawing layers. On those sides, layers 21/22 stay unchanged, including `>NAME` and `>VALUE` there.
The file does not save which layers its maker printed. One Info note counts
omitted name texts, value texts, and drawings, and names the option; there is no
omission note when nothing leaves. Part values, fields, model matching, and
bodies stay unchanged. `convert` and existing reader callers keep all part texts.
Other formats ignore an explicit `--part-text` with an Info note. See
[the export evidence](../eagle/format-notes.md#which-part-texts-are-printed).

`read --silk-from auto|drawing|made|both` defaults to `auto`. We consider only names
`_tsilk` and `_bsilk` (case ignored, any number). The extra layer replaces a side's
normal place/name/value layers when its lines and areas draw at least half the parts
again, within 0.5 mm of their own normal drawing boxes.
With no such parts, extra readable drawings must at least match that side's
place/name drawing count. Otherwise, as with labels or a logo, we print both, without the
normal name layer when the extra one writes half the names itself. This is our choice by name
and coverage; no source proves the exported print. `drawing` keeps the normal
layers; `made` prints only the extra layers, even when partial, `both` prints the two; `made` reports
missing artwork without an error. Each side gets an Info note with the layer,
omitted counts, coverage, and option. Explicit layer mappings win for their
side. `--part-text` has no effect on a side using only the extra layer; its note says
so when given. Mirrored package drawings keep the custom layer's named side,
an assumption stated in the note. The bounded coverage check keeps normal
layers if its cap is reached. `convert` retains editable and extra artwork,
with a note naming extra drawings. Bodies and stored values stay unchanged.
See [the policy and its limits](../eagle/format-notes.md#finished-silkscreen-layers).

Smashed name/value attributes
use board coordinates; unsmashed placeholders use package coordinates.
We draw copper text only on stacked layers. Fixed-font text is counted and omitted.

## Other layers

Drawings and texts on Measures (47), Document (48), Reference (49), tDocu, bDocu (51, 52), and
the layers a user or a program made (numbers above 52) are kept on a layer of the same name:
tDocu and bDocu as assembly drawings of their side, the others as mechanical layers. A user
layer whose name starts with a small `t` or `b` before a capital letter (`tArt`, `_bSilk`) has
that side. Circuit JSON has note layers only for the top and the bottom, so a layer without a
side is not in that file, with a note.

Each keepout and restrict layer (39 to 43) is left out with a note of its own, which names the
layer and the count: we do not know what it keeps out, so nothing is checked there. For
tRestrict and bRestrict (41 and 42) the note adds that a copper pour may cover these areas. Drawings on
Milling (46), and on the Dimension layer (20) other than the outline, get a warning, because
they may cut the board and we cut nothing there. Everything else that is not drawn is counted by
kind, layer, and reason: the layer, the fixed font, or a shape that we cannot read (among them
turned rectangles and lines without a width). A text with an empty value, such as the value of a
part that has none, is not written; one Info note counts them.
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

What reaches Circuit JSON, element by element, is in
[the Circuit JSON table](../neutral-format/eagle-to-tscircuit.md). Each other attribute of
a part is kept as a data field of the part, by name and value, also when the value is empty.
`display` rules its silkscreen text alone, so a shown attribute is drawn once. In KiCad the field
is hidden; in Circuit JSON only a manufacturer part number has a place
([KiCad writer](../neutral-format/kicad-writer.md#fitted-state-properties-and-variants),
[Circuit JSON writer](../neutral-format/tscircuit-writer.md#values-and-footprint-names)). A name
that a part has already, with another value, takes a number. An attribute without a name, with a
name over 256 bytes, or past the first 256 of its part is counted in a Dropped note.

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
| `width` | We expand the outline by half the width; the CC0 rectangle reaches (28,16) through (40,26). In every readable version, we shrink cleared solid fill by half the width and grow it back. We retain only removed patches needed for earlier connections, with a Warning. Unmeasured versions get an Info note stating the assumed round pen rule ([evidence and limits](../eagle/format-notes.md#circular-fill-pens)). |
| `isolate` | We clear other-net copper by at least this distance. We use the largest saved copper clearance rule if larger, with an Info note explaining the conservative policy. Board outlines and cutouts clip the result, with saved copper-to-Dimension clearance, counted from the edge of each Dimension line: half its width farther from its middle. The outline itself stays on the middle. Mixed widths, arcs, and cut-outs are [not measured](../eagle/format-notes.md#distance-to-the-boards-edge), and a KiCad refill keeps one distance, that of the widest line. |
| `pour="solid"` or absent | We reconstruct solid copper regions. The absent-value policy is not a measured application default. |
| `pour="hatch"`, `spacing` | We draw solid copper with a Warning because grid origin and orientation are unestablished. Spacing is validated but does not produce a grid. Solid pours need no spacing warning. |
| `pour="hatch"` outside a signal, on copper | We draw solid copper. One Warning names the part or the board, the layer, the place, the line width, and the spacing of the first ten polygons and counts the rest ([what is unknown](../eagle/format-notes.md#hatched-copper-of-no-signal)). |
| `pour="cutout"` in a signal | We take its area, grown by half of its line width, out of every pour on its layer; tracks, pads, and vias stay ([polygon cutouts](../eagle/format-notes.md#polygon-cutouts)). A line width other than 0.2032 mm follows the same rule by assumption, with an Info note. A read for a design also gives the area as a keepout of poured copper; Circuit JSON cannot hold that, and a note says so. Physical board cutouts are handled separately. |
| `pour="cutout"` outside a signal, and other styles | We omit the polygon with a Dropped note. A `cutout` polygon on copper outside a signal or in a package is no copper, and pours may cover its area: no test board shows what it removes. |
| `thermals` | Unless the polygon or the pad says `no`, pads of the pour's net get the design rule's gap (`slThermalIsolate`) and four spokes along the X and Y axes ([thermal reliefs](../eagle/format-notes.md#thermal-reliefs)). Vias join solidly when `slThermalsForVias` is 0. Turned pads, offset pads with a hole, and other via settings stay solid, with a counted Warning. |
| `rank` | Smaller ranks (1–6) take priority: a pour keeps out of the whole drawn area of an other-net pour with a smaller rank, filled or not ([pours of different ranks](../eagle/format-notes.md#pours-of-different-ranks)); equal ranks do not clear each other. Absent rank uses 1. Measured in a published board's Gerbers for ranks that differ; the CC0 boards do not measure it. |
| `orphans` | `no` removes islands without same-net copper contact, with a counted Dropped note; `yes` keeps them. Without the attribute, versions 6, 7, and 9.0 to 9.6 remove them as the program's exports do, version 8 removes them by assumption, and 9.7 and later keep them ([Islands of a pour](../eagle/format-notes.md#islands-of-a-pour)). |
| Saved computed fill | No separate fill record occurs in these CC0 exports. We reconstruct their outlines; we do not claim support for unobserved Fusion fill records. Unsupported elements receive counted Dropped notes. |

If fitting the fill pen would separate previously joined pads, vias, or tracks,
we retain necessary patches of earlier fill with a Warning naming their net,
layer, area, and location. Those pours stay fixed copper so a refill cannot cut
the neck. If the bounded check cannot finish, we retain the earlier fill for that
net and warn. Other solid zones keep the pen's minimum width. Unobstructed pours
keep their exact copper geometry. [Thermal reliefs](../eagle/format-notes.md#thermal-reliefs)
are cut before the pen is fitted.

Unavailable layers and failed or over-budget pour operations receive omission
notes. A missing board outline receives a Warning because clipping is unavailable.
See [the geometry evidence and limits](../eagle/format-notes.md#computed-signal-polygon-copper)
for rule details and the separate STEP area comparison.

## Closer to Eagle

- A part text saved as `>Name` or `>Value` shows the part's name or value, as `>NAME` does, also on
  parts with moved texts.
- A text saved at 180 or 270 degrees, mirrored or not, is printed turned by another half turn within the
  same box. The saved size includes the pen.
- A pad with `shape="offset"` keeps its drill and reaches from the hole along its own axis; a warning
  names what is missing. A rectangle turns about its middle.
- A polygon without `orphans` leaves loose islands out or keeps them by the version that saved the board
  ([islands of a pour](../eagle/format-notes.md#islands-of-a-pour)).
- A paste opening lies inside its surface pad by the cream frame of the design rules
  ([paste of each pad](../eagle/format-notes.md#paste-of-each-pad)).
- A polygon keeps out of the whole area of a polygon of another net with a smaller rank, also
  where that one is not filled
  ([pours of different ranks](../eagle/format-notes.md#pours-of-different-ranks)).
- Solid pours leave out corners and narrow copper that their saved round pen cannot reach, in every
  version we read, with an Info note where the version is unmeasured. We keep the neck patches that are
  needed to keep an earlier connection and report their places; those pours stay fixed copper
  ([circular fill pens](../eagle/format-notes.md#circular-fill-pens)).
- Pads in a pour of their own net get thermal reliefs
  ([the rule and what it leaves solid](../eagle/format-notes.md#thermal-reliefs)).
- A polygon cutout of a signal leaves its area free of poured copper
  ([polygon cutouts](../eagle/format-notes.md#polygon-cutouts)).
- A large dense pour is read faster, with the same result.
- A finished silkscreen layer that is not chosen is reported as an unread layer, not as broken geometry.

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

## Neutral-model coverage

We use the [coverage labels](coverage.md) for this compact inventory.
The descriptions above give the supported cases and limits.

| Neutral-model item | Coverage |
|---|---|
| Outline | read |
| Cutouts | read |
| Thickness | read |
| Stack | read |
| Track | read |
| TrackArc | read |
| Via | read |
| Pad | read |
| PolygonPad | read |
| Region | read |
| Pours | noted |
| Holes | read |
| Slots | noted |
| Mask | read |
| Paste | noted |
| Silkscreen | read |
| Courtyards | noted |
| Components | read |
| Nets | read |
| Text | read |
| Dimensions | noted |

## Design-rule evidence audit

We compared the current reader with the twelve committed CC0 Fusion
XML boards, f01–f06 and f08–f13. We use only the published boards and their
exports, as required by the [source register](../eagle/sources.md). A parameter
name or a saved value alone does not establish its effect on geometry.

| Saved parameters | Values in the CC0 XML | Current behavior and evidence limit |
|---|---|---|
| `rvPadTop`, `rlMinPadTop`, `rlMaxPadTop` | Ratio 0.25; limits 10mil/20mil, except f12: 0.2mm/0.2mm | Used for a pad without a saved diameter, and before 9.7 as the smallest ring; measured on published Gerbers (see "Pad rings" in `docs/eagle/format-notes.md`). These test boards save a diameter for every through pad, so they supply no comparison. |
| `rvPadInner`, `rlMinPadInner`, `rlMaxPadInner` | 0.25, 10mil, 20mil | Evaluated for boards with inner layers: each through pad gets a round ring of this size on every inner layer, measured on published Gerbers for round, square, octagon, and long pads (see "Pad rings" in `docs/eagle/format-notes.md`). |
| `rvPadBottom`, `rlMinPadBottom`, `rlMaxPadBottom` | 0.25, 10mil, 20mil | Compared with the top rule: where they differ, both sides get the top rule's ring, and a warning counts the pads. |
| `rvViaOuter`, `rlMinViaOuter`, `rlMaxViaOuter` | Ratio 0.25; limits 8mil/20mil, except f12: 0.15mm/0.15mm | Already used for automatic rings. f13 CAM measures the automatic 0.3 mm drill at 0.7064 mm diameter; explicit outer diameters are retained for Fusion. See [via-ring observations](../eagle/format-notes.md#via-rings). |
| `rvViaInner`, `rlMinViaInner`, `rlMaxViaInner` | 0.25, 8mil, 20mil | Already evaluated. f13 CAM measures 0.7064 mm inside for each 0.3 mm drill, regardless of explicit diameter. A counted warning reports differing inner rings because the model holds one via diameter. |
| `srRoundness`, `srMinRoundness`, `srMaxRoundness` | 0, 0mil, 0mil | Read: the corners of surface pads without a roundness of their own ([Rounded corners of surface pads](../eagle/format-notes.md#rounded-corners-of-surface-pads)). The minimum above zero is not measured. |
| `mvStopFrame`, `mlMinStopFrame`, `mlMaxStopFrame` | Multiplier 1; equal bounds 4mil, except f12: 0.1mm | Equal bounds give a 0.1016 mm or 0.1 mm expansion. Unequal bounds give each pad the multiplier times its smaller side, kept between them, measured on a published board's mask Gerber files; for drilled pads and vias below the maximum that is an assumption (see "Stop frames that differ by pad" in `docs/eagle/format-notes.md`). Missing, negative, or oversized bounds, and a minimum above the maximum, receive a Note. |
| `mlViaStopLimit` | 32mil | Already used as the via tenting drill threshold. No changed threshold in these boards establishes additional behavior. |
| `mvCreamFrame`, `mlMinCreamFrame`, `mlMaxCreamFrame` | 0, 0mil, 0mil | Read: the paste opening of a surface pad lies inside it by the multiplier times its smaller side, kept between the bounds, measured on a published board's paste file ([paste of each pad](../eagle/format-notes.md#paste-of-each-pad)). A minimum above the multiplied side is not measured. Both bounds zero give openings at the pad's size. |
| `psTop`, `psBottom`, `psFirst` | -1 | Unused, named in the rule omission Note. Shape overrides and the meaning of other values are unsourced; no board varies these settings. We retain supported explicit pad shapes. |
| `psElongationLong` | 100 | Already used. f04's STEP draws the explicit long pad about 0.12192 mm by 0.060959 mm for XML diameter 0.060959375 mm, consistent with twice the diameter. See [long-pad observations](../eagle/fusion.md#pour-reference-measurements). Other elongations have no independent measurement here. |
| `psElongationOffset` | 100 | Read: the copper of an offset pad extends by this percentage of its diameter ([Offset pads](../eagle/format-notes.md#offset-pads)). Measured at 100 only. |

We leave the reader unchanged: every additional effect above is either already
handled within its documented limits or lacks an independent geometry reference.
In particular, via CAM evidence does not establish automatic pad rules. We need
a published automatic-pad board with matching copper exports, varied shape
settings with matching exports, and nonzero cream settings with matching paste
exports before extending those interpretations. We have not changed any board
README or treated its intended design numbers as measured XML geometry.

## Saved XML inventory

We audited all 12 CC0 Fusion `.brd` exports and all ten public boards pinned in
`fixtures/eagle/boards.tsv`, with their SHA-256 checksums verified. This is an
inventory of observed XML names, not a claim of general Eagle support. Attributes
are listed once per element name across contexts; package artwork is transformed
only when placed. The `xml_audit` regression compares every element name in our CC0 `.brd` boards
with exactly the rows marked Fusion, including empty containers. Public-only
rows remain outside this regression because those boards are not committed.
Paths below are relative to `crates/eagle-brd/src/`.

“Read in part” includes retained reference points or identifiers without a drawing.
“Noted as dropped” means a counted element loss note, not preservation of each
attribute. **Silent** marks an existing omission without a corresponding loss note;
we expose it here rather than claiming that it is reported. Empty containers
are read structurally; that does not imply support for their children.

| Element (observed in) | Read attributes | Omitted attributes | Disposition and code path |
|---|---|---|---|
| `approved` (Public) | — | `hash` | Noted as dropped: `lib.rs::read_with_map` → `dropped` counts. |
| `attribute` (Fusion, Public) | `align`, `display`, `font`, `layer`, `name`, `ratio`, `rot`, `size`, `value`, `x`, `y` | — | Read in part: `lib.rs::read_with_map`; `copper.rs::Saved::{capture,draw}`; `silk.rs::{draw,draw_one}`; `pour.rs::draw`. |
| `attributes` (Fusion, Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `autorouter` (Fusion, Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `board` (Fusion, Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `circle` (Fusion, Public) | `layer`, `radius`, `width`, `x`, `y` | — | Read in part: `lib.rs::read_with_map`; `copper.rs::Saved::{capture,draw}`; `silk.rs::{draw,draw_one}`; `pour.rs::draw`. |
| `class` (Fusion, Public) | — | `drill`, `name`, `number`, `width` | Noted as dropped: `lib.rs::read_with_map` → `dropped` counts. |
| `classes` (Fusion, Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `compatibility` (Public) | — | — | Read in part: `lib.rs::read_with_map` XML traversal only; content silently ignored before board. |
| `contactref` (Public) | `element`, `pad` | — | Read: `copper.rs`: `Saved::capture` → `Saved::draw`. |
| `description` (Fusion, Public) | — | `language` | Noted as dropped: `lib.rs::read_with_map` → `dropped` counts. |
| `designrules` (Fusion, Public) | — | `name` | Noted as dropped: `lib.rs::read_with_map` → `dropped` counts. |
| `dimension` (Public) | `dtype`, `layer`, `textratio`, `textsize`, `unit`, `width`, `x1`, `x2`, `x3`, `y1`, `y2`, `y3` | `visible` | Read in part: `dimensions.rs::Saved::{capture,draw}`; one with a `dtype`, slanted ends, or a layer we do not draw is noted as omitted, and so are other settings. |
| `drawing` (Fusion, Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `drill` (Fusion) | — | `diameter` | Noted as dropped: `lib.rs::read_with_map` → `dropped` counts. |
| `drillsymbolsettings` (Fusion) | — | `symboldiameter`, `symbolwidth` | Noted as dropped: `lib.rs::read_with_map` → `dropped` counts. |
| `eagle` (Fusion, Public) | `version` | — | Read: `lib.rs::read_with_map`. |
| `element` (Fusion, Public) | `library`, `locked`, `name`, `package`, `package3d_urn`, `rot`, `smashed`, `value`, `x`, `y` | `base_value` | Read in part: `copper.rs`: `Saved::capture` → `Saved::draw`; omitted attributes are silent unless covered by a shape/body loss note. |
| `elements` (Fusion, Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `errors` (Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `grid` (Fusion, Public) | — | `altdistance`, `altunit`, `altunitdist`, `display`, `distance`, `multiple`, `style`, `unit`, `unitdist` | Read in part: `lib.rs::read_with_map` XML traversal only; content silently ignored before board. |
| `hole` (Fusion, Public) | `drill`, `x`, `y` | — | Read: `copper.rs`: `Saved::capture` → `Saved::draw`. |
| `layer` (Fusion, Public) | `active`, `name`, `number`, `visible` | `color`, `fill` | Read in part: `layers.rs::Inventory::{capture,prepare}`; omitted attributes are silent unless covered by a shape/body loss note. |
| `layers` (Fusion, Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `libraries` (Fusion, Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `library` (Fusion, Public) | `name` | — | Read: `copper.rs`: `Saved::capture` → `Saved::draw`. |
| `mfgpreviewcolor` (Fusion, Public) | — | `color`, `name` | Noted as dropped: `lib.rs::read_with_map` → `dropped` counts. |
| `mfgpreviewcolors` (Fusion, Public) | — | — | Noted as dropped: `lib.rs::read_with_map` → `dropped` counts. |
| `note` (Public) | — | `minversion`, `severity`, `version` | Read in part: `lib.rs::read_with_map` XML traversal only; content silently ignored before board. |
| `package` (Fusion, Public) | `name` | `locally_modified`, `urn` | Read in part: `copper.rs`: `Saved::capture` → `Saved::draw`; omitted attributes are silent unless covered by a shape/body loss note. |
| `package3d` (Public) | `urn` | `locally_modified`, `name`, `type` | Read in part: `copper.rs`: `Saved::capture` → `Saved::draw`; omitted attributes are silent unless covered by a shape/body loss note. |
| `packageinstance` (Public) | — | `name` | Read in part: `copper.rs::Saved::capture` accepts the record; package-instance names are silently ignored, and unavailable 3D bodies are counted by `Saved::draw`. |
| `packageinstances` (Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `packages` (Fusion, Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `packages3d` (Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `pad` (Fusion, Public) | `diameter`, `drill`, `name`, `rot`, `shape`, `stop`, `x`, `y` | — | Read in part: `copper.rs`: `Saved::capture` → `Saved::draw`. |
| `param` (Fusion, Public) | `name`, `value` | — | Read in part: `lib.rs::read_with_map`; `mask.rs::Rules`; `pour.rs::draw`. |
| `pass` (Fusion, Public) | — | `active`, `name`, `refer` | Noted as dropped: `lib.rs::read_with_map` → `dropped` counts. |
| `plain` (Fusion, Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `polygon` (Fusion, Public) | `isolate`, `layer`, `pour`, `rank`, `spacing`, `thermals`, `width` | — | Read in part: `lib.rs::read_with_map`; `copper.rs::Saved::{capture,draw}`; `silk.rs::{draw,draw_one}`; `pour.rs::draw`. |
| `rectangle` (Public) | `layer`, `rot`, `x1`, `x2`, `y1`, `y2` | — | Read: `lib.rs::read_with_map`; `copper.rs::Saved::{capture,draw}`; `silk.rs::{draw,draw_one}`; `pour.rs::draw`. |
| `setting` (Fusion, Public) | — | `alwaysvectorfont`, `keepoldvectorfont`, `verticaltext` | Read in part: `lib.rs::read_with_map` XML traversal only; content silently ignored before board. |
| `settings` (Fusion, Public) | — | — | Read in part: `lib.rs::read_with_map` XML traversal only; content silently ignored before board. |
| `signal` (Fusion, Public) | `name` | `class` | Read in part: `copper.rs`: `Saved::capture` → `Saved::draw`; omitted attributes are silent unless covered by a shape/body loss note. |
| `signals` (Fusion, Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `smd` (Fusion, Public) | `dx`, `dy`, `layer`, `name`, `rot`, `roundness`, `stop`, `x`, `y` | `cream` | Read in part: `copper.rs`: `Saved::capture` → `Saved::draw`; omitted attributes are silent unless covered by a shape/body loss note. |
| `text` (Fusion, Public) | `align`, `font`, `layer`, `ratio`, `rot`, `size`, `x`, `y` | — | Read in part: `lib.rs::read_with_map`; `copper.rs::Saved::{capture,draw}`; `silk.rs::{draw,draw_one}`; `pour.rs::draw`. |
| `variantdefs` (Fusion, Public) | — | — | Read: `lib.rs::read_with_map` container handling; attributes silent. |
| `vertex` (Fusion, Public) | `curve`, `x`, `y` | — | Read: `lib.rs::read_with_map`; `copper.rs::Saved::{capture,draw}`; `silk.rs::{draw,draw_one}`; `pour.rs::draw`. |
| `via` (Fusion, Public) | `alwaysstop`, `diameter`, `drill`, `extent`, `x`, `y` | — | Read in part: `copper.rs`: `Saved::capture` → `Saved::draw`. |
| `wire` (Fusion, Public) | `curve`, `layer`, `width`, `x1`, `x2`, `y1`, `y2` | `cap` | Read in part: `lib.rs::read_with_map`; `copper.rs::Saved::{capture,draw}`; `silk.rs::{draw,draw_one}`; `pour.rs::draw`; a saved `cap` or `style` of a drawn line is counted in a note. |

We retain dimension reference points and type in Dropped notes, with repeated
identical annotations counted. We omit their lines, arrows, labels, units, and
style; reference-point distances are not interpreted as dimension values. The
regression uses the first pinned Artemis annotation at 0.001 mm tolerance.

For shape rows, layer and context decide support: board layer-20 wires and circles
feed outlines and cutouts; signal wires and polygons feed copper and pours;
package pads feed owned copper and drills. Other board/package artwork goes
through `silk.rs::draw`; unsupported layers, paste, fixed fonts, and invalid
shapes receive counted omissions. Keepout and restrict artwork is omitted by
default, not enforced as a routing constraint.

`param` reads only the rule names selected in `lib.rs::read_with_map`; other
design rules receive a named loss note. `signal@class`, net-class widths/clearances,
autorouter passes, manufacturing preview colors, drill symbols,
approval hashes, descriptions, and compatibility notices do not affect geometry.
Class/pass child parameters are counted as unsupported elements. Library/package
descriptions and package-instance records do not supply 3D geometry.
