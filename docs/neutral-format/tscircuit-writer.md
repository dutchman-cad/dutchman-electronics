# Circuit JSON writer

We write one deterministic JSON array from a validated neutral document with
`dutchman-board write-tscircuit INPUT --out FILE`. We perform no compilation,
resource loading, or fill calculation. `--strict` refuses inherited and encode
loss before publishing the artifact. The public `encode` function returns bytes,
a digest, and notes; invalid documents and exhausted budgets refuse output.
[The limits](interfaces.md#work-and-size-limits) cover work, output, and notes.

## Sources and coordinates

We use the ISC-licensed Circuit JSON definitions vendored in
[third_party/circuit-json](../../third_party/circuit-json/README.md), commit
`878683fc6c22e787b35c9257f05a0a62e7a43417`. Its copyright and license notice
remain in [LICENSE](../../third_party/circuit-json/LICENSE). We execute none of
that code. Existing dependencies construct JSON and canonical bytes; we add no
external dependency.

The coordinate evidence is `src/pcb/pcb_component.ts`, lines 114–116 in the
vendored source: `footprint_origin` uses the board-world frame, millimeters,
positive X right, positive Y up, and positive Z above the board. The numeric
millimeter convention is independently recorded in our CC0 Circuit JSON
[fixture README](../../crates/tscircuit-json/tests/boards/README.txt), line 11.
The unit helper's `Length` comment says meters, so we rely on those explicit
PCB coordinates and measured fixtures for numeric PCB lengths. We preserve
millimeters without scaling. `ccw_rotation` fields in the pad and hole
definitions establish counterclockwise rotation; neutral degrees need no
conversion. Component-local pads are transformed into board coordinates,
including the bottom-side flip, which negates local Y before the turn as
[the model](model.md) describes. [Sums of angles](interfaces.md#angles) stay within one turn.

## Envelope and losses

We accept at most one board. Straight closed outlines become polygon boards
(rectangles are four-point polygons), with the thickness of the board. Arcs in an
outline or cutout become chords with sagitta at most 0.0001 mm and a
`geometry.approximated` note at the boundary path. Circular and polygon boundary
holes become cutouts; a hole drawn as arcs of one full circle stays an exact circle. Stand-alone unplated round through
drills become holes. Circular plated through pads, circular through vias,
SMT pads with circular or rectangular shapes, fixed-width straight traces, polygon copper
regions without holes, board silkscreen line paths, and named component
placements are the initial geometry envelope. Silk uses top or bottom
layers; the copper areas section adds inner copper. Element fields follow their corresponding vendored `src/pcb/pcb_*.ts`
definitions. Names use the `source_component` link demonstrated by our CC0
component fixtures. Component width and height are zero because neutral
placements do not supply bounding boxes; we do not infer a package body.

Every omitted field or object group receives `target.feature_dropped` at encode
stage, with its path. Layer definitions, padstack process intent, drill intent,
footprint definitions, project metadata, rules, resources,
appearance, and other semantics are outside this geometry projection even when
geometry survives. Strict mode therefore commonly refuses populated designs.
Unsupported curves remain omitted with notes; trace arc point runs are reported
as approximations as described below.
Unknown drill spans and plating never become through holes. When the nominal
thickness is missing, we use the distance between the outer faces of the outer
copper layers, with a `source.recovery_applied` note at `nominal_thickness`. When
those faces are unknown too, we refuse a polygon board. The board element has a thickness, a
material, and a number of layers, but no list of sheets. We write the thickness and the number of
layers, and a note at `/stackup/strata` says that the sheets are left out. Multiple boards refuse rather than becoming
an ambiguous array. This scope makes no claim that Circuit JSON cannot express
the omitted semantics. Designed zones and stale saved fills are not exported;
the copper areas section covers current fills.

Canonical JSON serialization and ordered neutral maps provide identical bytes
on repeated encoding. The format crate depends only on other format crates.
The cross-boundary reader comparison lives under the repository command tests. CI also
[compares every written file with its source](circuit-json-acceptance.md).
The CC0 neutral fixture's known numbers are in
[examples/README.md](../../board-format/examples/README.md). Tests check JSON
shape, numeric geometry within 0.001 mm, deterministic bytes, strict refusal,
output budgets, and existing-reader recovery. Independent application loading
remains unverified.

## Second-step envelope

We read geometry through typed neutral fields and enums. JSON serialization is
used only to account for omitted fields and to construct output elements. We
freeze the initial example's canonical bytes in a regression fixture.

We additionally write rectangular plated pads with centered round holes and
oval plated pads with centered slots along either axis of the pad. Plated shapes must agree
across represented layers. The [last section](#more-pad-shapes-and-curved-silkscreen) adds more. Rounded rectangular SMT pads support all four corners,
with an explicit radius or a radius ratio; polygons become board-coordinate
point arrays, including placement and pad rotation. Selectively rounded corners,
nonzero padstack layer offsets, nonzero padstack layer rotations, other bore profiles, and custom
pad operations remain outside this envelope and receive encode loss notes.
Drill process intent and padstack settings still receive loss notes.

We render circular trace arcs, including trimmed and reversed uses, as point
runs. Pieces that meet share one point. Each chord has sagitta at most 0.0001 mm; we report
`geometry.approximated`. We refuse arcs requiring more than 50,000 segments.
Other trace curves remain omitted. We never label point runs as exact arcs.

The shape-extension example records exact
numbers in the examples README; the cross-boundary test reads the result back
with the existing Circuit JSON reader and checks coordinates within 0.001 mm.

## Third-step envelope

| Neutral content | Circuit JSON output | Remaining loss |
| --- | --- | --- |
| Named nets and component pad assignments | source_net, source_trace, source_port, and pcb_port; pad port links, trace source links, and via net and source links | Aliases, ties, and classes. An unknown net gets a note; copper on no net loses nothing and gets none |
| Board text on top or bottom copper or silk | Editable copper or silkscreen text, nine anchors, position, size, rotation, mirror, and knockout | Fixed target font, pen width, bold, italic, spacing, wrapping, expressions, ownership, and visibility |
| Silk graphics | Straight path runs, axis-aligned rectangular areas, complete circles, and circular arcs as chords | Other curves, area holes, styling, ownership, and process intent |

We preserve a single straight silk segment as a line for compatibility. Longer
straight paths become individual path runs so disconnected segments never gain
invented joins. Rectangles are recognized only as four axis-aligned corners;
other areas remain outside the envelope. Footprint-local annotations remain
outside the envelope and receive encode notes. Graphic notes conservatively
retain the source object's loss accounting even when its geometry survives.
A pad with a number carries it in `port_hints`, with or without a net, as tscircuit's own
exports do. The last section says what a pad without a number gets. The connectivity example
records known coordinates in the examples README and exercises reader recovery.

The existing reader renders silk text as strokes and does not recover editable
text or copper text. We check text anchor coordinates directly in the encoded
elements; reader comparisons check silk geometry and named copper membership.
Our board adapter sends most text on copper as copper regions, not as text: see
[Text on copper](adapters.md#text-on-copper).

## Paths and counts

Loss notes use the neutral document's own paths, such as
`/boards/b/components/c/pads/p`, so each note leads to its object. `num_layers` counts
copper layers of the stack; a copper layer with the side `none` stands for all copper and
is not counted.

## Copper areas, inner layers, and holes

The element shapes come from four vendored files under `src/pcb`: `pcb_copper_pour.ts`,
`pcb_hole.ts`, `properties/brep.ts`, and `properties/layer_ref.ts`.

| Neutral content | Circuit JSON output | Left out with a note |
| --- | --- | --- |
| Copper region with straight edges and no holes | `pcb_copper_pour` of shape `polygon` | |
| Copper region with arcs, circles, or holes | `pcb_copper_pour` of shape `brep`, one ring per contour | Ellipses, Béziers, splines, and regions that need a fill rule or whose contours cross |
| Zone with a current saved fill | One pour for each filled region | The designed boundary and all pour rules, with `target.intent_flattened` at the zone |
| Zone with no fill, or with a stale or unknown one | Nothing | The whole zone |
| Net of a region or zone | `source_net_id` of the pour | A region or zone whose net is unknown gets a note at its `net`; one on no net has no `source_net_id` and no note |
| Inner copper | `inner1` to `inner8`, from the top down | Inner layers past the eighth, and inner layers whose order is unknown |
| Unplated round hole or slot | `circle`, `pill`, or `rotated_pill` | |
| Unplated square hole, or a custom upright rectangle | `rect` | Squares and rectangles not turned by a multiple of 90 degrees: `rect` has no rotation |
| Custom hole that is one full circle | `circle` | Every other custom profile |

**Rings.** The definitions ask for clockwise outer rings and counterclockwise inner rings, the
opposite of ours, so we write each contour backward. An arc becomes edges of at most 90
degrees, each with a `bulge` on its first vertex. This is exact and needs no approximation
note. The definitions name `bulge` but do not define it. We write what
our reader expects: the tangent of a quarter of the edge's sweep, positive when
counterclockwise. No Circuit JSON export among our test boards contains a bulge, so that
meaning is checked only against our own reader.

**Layers.** The order of the inner layers comes from the strata of the stack, never from layer
IDs. The strata must run from the top copper to the bottom copper and list every inner copper
layer once. Traces, surface pads, and pours name their layer. Through vias and plated pads list
the layers where their padstack has copper. They also list an inner layer without a ring when a
copper region of the same net covers the hole there, as an [internal plane](planes.md) does, with
a `target.intent_flattened` note at `padstack/layers`. Zone fills are not looked at for this. For a
part on the bottom side the model does not
say whether inner layers mirror, so a surface pad on an inner layer is left out, and a through
pad lists inner layers only when mirroring makes no difference. Shapes on a plane with negative
polarity are gaps, not copper, and are left out. [Internal planes](planes.md)
lists the planes of our boards with their areas. The next section covers blind and buried vias.

**Holes.** A footprint pad that is only unplated holes, with every copper layer it names marked
as having no copper, becomes holes that belong to the component. We do not write the `square`
and `oval` hole shapes: the definitions replace the first with `rect`, and they do not say how
an oval differs from a pill.

Tests write one six-layer board with known numbers
(`board-format/crates/dutchman-board-format-tscircuit/tests/support/areas_board.rs`) and read
it back with our reader, comparing position, area, layer, and net within 0.001 mm.

## Fitted state, properties, and variants

The only field for any of these in the vendored definitions is `do_not_place` of
`pcb_component.ts`. We write it when the fitted state is known: `true` for a part that is not
fitted, and `false` for one that is. An unknown state writes no field.

The definitions we hold have no field for a free property of a part or for an assembly
variant. Each property and each variant gets a `target.feature_dropped` note at its own path, such as
`/boards/b/variants/v`.

Our reader takes `do_not_place` of a `pcb_component` as the fitted state; a part without the
field is fitted. The tests write `k10-dnp`, where only R2 is not fitted, and read it back.

## Via spans and pad nets

The fields come from the vendored `src/pcb/pcb_via.ts`, `src/pcb/pcb_trace.ts`, and
`src/pcb/pcb_port.ts`.

| Neutral content | Circuit JSON output | Left out with a note |
| --- | --- | --- |
| Blind or buried via | `pcb_via` with `topmost_drill_layer`, `bottommost_drill_layer`, and `through_hole` set to false | Fill, tenting, and other process fields |
| Microvia with a partial span | The same | That it is a microvia, at `via_type` |
| Via with an unknown span | Nothing | The whole via |
| Net of a pad with a number | A port named by that number | |
| Unknown net of a via or pad, also when `pad_nets` leaves the pad out | No net | A note at the `net` of the via, or at the pad in `pad_nets` |
| Net of a pad without a number | A port with a generated name | A `source.recovery_applied` note at the pad's `number` |

**Vias.** We write a partial span only when the source states it and nothing contradicts it: the
via's span and its one round plated drill name the same layers, the type fits them, every ring
has one diameter, and no copper lies outside the span. The strata must give the order of the
copper, and every layer of the span needs a name. `layers` lists the layers in the span where
the padstack has copper, and those where a copper region of its net covers the hole. A via with no
ring on any layer of its span gets the diameter of its hole. We also write `from_layer` and `to_layer`: the definitions mark them
as deprecated, but the exports among our test boards still carry them.

**Reading back.** Our reader takes a span from the two drill layer fields and from nothing else.
No export among our test boards has a blind or buried via, so their meaning rests on the
definitions and is checked only against our own writer. A pair that names no span on the board
is noted, and that via is read as a through via.

**Traces.** We write one trace for each route. The definitions let one trace change layers at a
`via` route point, and our feature-sweep export has such a trace. A neutral route has one
layer, though, and names no via, so the document never says that two routes join. We do not
infer it from ends that meet, and no note is needed: nothing the document says is lost. The
traces and the via still share their net.

**Ports.** Circuit JSON ties a pad to a net only through a port, and a port must have a name. A
pad on a net that has no number, or a blank one, gets `unnumbered-` and its ID, such as
`unnumbered-pad-3`. If a pad of the same footprint has that name as its number, we add hyphens
until none does. A known number is always used. A pad without a net gets no port.

Tests write `examples/valid/four-layer-vias.json` and read it back with our reader, comparing
position, diameters, span, and net within 0.001 mm.

## More pad shapes and curved silkscreen

The fields come from the vendored `src/pcb/pcb_smtpad.ts`, `src/pcb/pcb_plated_hole.ts`,
`src/pcb/pcb_silkscreen_circle.ts`, and `src/pcb/pcb_silkscreen_path.ts`. Our feature-sweep export
has each of these pad shapes.

| Neutral content | Circuit JSON output |
|---|---|
| Oval surface pad | `rotated_pill`, with half the shorter side as its radius |
| Surface pad of one contour with straight edges | `polygon`, in board coordinates |
| Oval plated pad with a slot along or across it | `pill`. A slot across the pad exchanges the width and height of the hole |
| Rectangular plated pad with a slot at any angle | `rotated_pill_hole_with_rect_pad`, with one angle for the pad and one for the hole |
| Plated pad of one contour with straight edges and a round hole | `hole_with_polygon_pad`. The outline is given from the hole, so its offset is zero |
| Silkscreen circle, also when it is drawn as arcs that go round once | `pcb_silkscreen_circle` |
| Other silkscreen arcs | `pcb_silkscreen_path` with chords, sagitta at most 0.0001 mm, and a `geometry.approximated` note |

**Surface pads on several layers.** A `pcb_smtpad` lies on one layer, which may be the face its part is
not on. A pad without a hole and with copper on several layers becomes one element for each. The first
has the pad's own ID, and each other one adds its layer, such as `b/c/pads/p/bottom`. All of them share
the pad's port, which lists their layers, and a `target.intent_flattened` note at `padstack/layers` says
so.

**Solder paste.** A surface pad whose paste is known gets a `pcb_solder_paste` with the ID of the pad
and `/paste`. The definitions we keep do not include this element, so its fields are those of our
compiled board `feature-sweep`. The paste margin is added to each side of the pad.

| Pad | Paste |
|---|---|
| Circle | `circle` |
| Rectangle | `rotated_rect` |
| Oval | `rotated_pill` |
| Polygon with a margin of zero | `polygon` |
| Rounded rectangle, polygon with another margin, margin given as a ratio, or an opening of its own shape | None, with a note at the pad's `paste` |

A margin that leaves nothing of the pad gives no paste and no note. When the document does not say
whether a pad gets paste, we write no paste element, and there is no note, because nothing is lost.

An oval pad with a slot at another angle, a contour with arcs, and a pad of several contours stay
outside the envelope, each with a note at the pad.

Our reader finds the part of a pad through the `pcb_component_id` of the pad itself. A polygon surface
pad has no position to look it up by, and two pads may share one.
