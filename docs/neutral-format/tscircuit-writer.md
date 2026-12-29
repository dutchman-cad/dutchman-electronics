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
holes become cutouts, also where they cross the outline, since a cutout removes only board
that is there; a hole drawn as arcs of one full circle stays an exact circle. Stand-alone unplated round through
drills become holes. Circular plated through pads, circular through vias,
SMT pads with circular or rectangular shapes, fixed-width straight traces, polygon copper
regions without holes, board silkscreen line paths, and named component
placements are the initial geometry envelope. Silk uses top or bottom
layers; the copper areas section adds inner copper. Element fields follow their corresponding vendored `src/pcb/pcb_*.ts`
definitions. Names use the `source_component` link demonstrated by our CC0
component fixtures. Component width and height are zero because neutral
placements do not supply bounding boxes; we do not infer a package body. The document holds no
size or kind of a package, so there is no note about one.

Every omitted field or object group receives `target.feature_dropped` at encode
stage, with its path. A note always names something that was lost:
[What a note names](#what-a-note-names) says how. Layer definitions, padstack clearances,
thermal settings, plating thickness, resources, and other semantics are outside this geometry
projection even when geometry survives.
[What the board says beside its geometry](#what-the-board-says-beside-its-geometry) lists what
we write of the project and the board, and where the notes about the rest stand. Strict mode
therefore commonly refuses populated designs.
Unsupported curves remain omitted with notes; trace arc point runs are reported
as approximations as described below.
Unknown drill spans and plating never become through holes. When the nominal
thickness is missing, we use the distance between the outer faces of the outer
copper layers, with a `source.recovery_applied` note at `nominal_thickness`. When
those faces are unknown too, the board element has no thickness, and a note says that Circuit JSON
then takes 1.4 mm (the default in `pcb_board.ts`). The board element can have a thickness, a
material, and a number of layers, but no list of sheets. We write the thickness and the number of
layers, and each sheet that says more has a note at those fields. Multiple boards refuse rather than becoming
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
oval plated pads with centered slots along either axis of the pad. A pad whose
layers differ [keeps its hole](#plated-pads-that-no-element-holds). The [last section](#more-pad-shapes-and-curved-silkscreen) adds more. Rounded rectangular SMT pads support all four corners,
with an explicit radius or a radius ratio; polygons become board-coordinate
point arrays, including placement and pad rotation. [Surface pads of any other shape](#surface-pads-that-no-plain-shape-holds)
become polygons. Copper with a padstack layer offset or rotation is drawn about the pad's middle,
so it is written as a polygon of the same copper. A plated through hole that lies off the middle of
its pad becomes the pad's place in the file, so the hole and the copper both stay where they are.
[Solder paste](#more-pad-shapes-and-curved-silkscreen) openings keep their offset and rotation.
[Mask openings of a pad's own](#solder-mask-of-pads-and-vias) become a margin or leave the pad
uncovered. Other bore profiles remain outside this envelope and receive encode loss notes. A mask,
paste, margin, number, or name that we cannot write never takes a pad's copper or hole with it.
A plating thickness, the meaning of a drill size, and padstack settings without a field here
receive loss notes.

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
| Board text on top or bottom copper or silk | Editable copper or silkscreen text, nine anchors, position, size, rotation, mirror, and knockout | Fixed target font (the note names the font that is lost; a TrueType text is written at the size KiCad would state, not its em), pen width, bold, italic, spacing, wrapping, and expressions. A hidden text is left out, because Circuit JSON shows every text |
| Drawings on copper | See [Drawings on copper](#drawings-on-copper) | See there |
| Silk graphics | Straight path runs, rectangular areas at any turn, other filled areas as rectangles, complete circles, and circular arcs as chords | Other curves in paths, splines, areas with holes that are not filled, and stroke styles other than solid |
| Courtyard, fabrication, and mechanical drawings and texts | See [Other drawings](#other-drawings) | See there |

We preserve a single straight silk segment as a line for compatibility. Longer
straight paths become individual path runs so disconnected segments never gain
invented joins. [Filled silkscreen areas](#filled-silkscreen-areas) says which areas are written. Footprint-local annotations remain
outside the envelope and receive encode notes. A drawing that is written with its
ink gets no note of its own.
A pad with a number carries it in `port_hints`, with or without a net, as tscircuit's own
exports do. The last section says what a pad without a number gets. The connectivity example
records known coordinates in the examples README and exercises reader recovery.

The existing reader renders silk text as strokes and does not recover editable
text or copper text. We check text anchor coordinates directly in the encoded
elements; reader comparisons check silk geometry and named copper membership.
Our board adapter sends most text on copper as copper regions, not as text: see
[Text on copper](adapters.md#text-on-copper).

## Paths and counts

Loss notes use the neutral document's own paths, such as `/boards/b/vias/v`, so each note leads to
its object. A pad is in its footprint, so what is lost of it is at `/boards/b/footprints/f/pads/p`,
listed once, however many parts use the footprint. The net of a pad is in the part, at
`/boards/b/components/c/pad_nets/p`. A `~` or a `/` in an ID is `~0` or `~1` in a path. One helper,
`paths.rs` of `dutchman-board-model`, makes these paths for both writers. The hole of an unplated pad
belongs to one part, so its `pcb_hole_id` names the part: `/boards/b/components/c/pads/p/drills/0`.

`num_layers` counts
copper layers of the stack; a copper layer with the side `none` is not counted. Its side is
not known, so we never write its copper on other layers: each route, via, pad, area, and
graphic with copper there is written without it or left out, with a note.

## Copper areas, inner layers, and holes

The element shapes come from four vendored files under `src/pcb`: `pcb_copper_pour.ts`,
`pcb_hole.ts`, `properties/brep.ts`, and `properties/layer_ref.ts`.

| Neutral content | Circuit JSON output | Left out with a note |
| --- | --- | --- |
| Copper region with straight edges and no holes | `pcb_copper_pour` of shape `polygon` | |
| Copper region with arcs, circles, or holes | `pcb_copper_pour` of shape `brep`, one ring per contour | Ellipses, Béziers, splines, and regions that need a fill rule |
| Copper region whose contours cross, or with a hole that reaches more than 0.001 mm past the outline or lies wholly on it | The contours joined: one pour for each piece of copper, with arcs as chords and `geometry.approximated`, and `target.intent_flattened` | A region with too much to join |
| Zone with a current saved fill | One pour for each filled region | The designed boundary and all pour rules, with `target.intent_flattened` at the zone |
| Zone with no fill, or with a stale or unknown one | Nothing | The whole zone |
| Net of a region or zone | `source_net_id` of the pour | A region or zone whose net is unknown gets a note at its `net`; one on no net has no `source_net_id` and no note |
| Inner copper | `inner1` to `inner8`, from the top down | [Inner layers past the eighth](#more-than-eight-inner-layers), inner layers whose order is unknown, and inner layers that are not in the stack |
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
IDs. The strata must run from the top copper to the bottom copper and list no layer twice.
An inner copper layer that the strata do not list is not in the board: it takes no `inner` name,
`num_layers` does not count it, and it changes nothing for the other layers. When something has
copper on it, that copper is left out with one `target.feature_dropped` note at the layer, which
gives the layer's name and the number of objects. Layers are told apart by their IDs, so two layers
with the same name stay two layers.

Traces, surface pads, and pours name their layer. Through vias and plated pads list
the layers where their padstack has copper. They also list an inner layer without a ring when a
copper region or a current zone fill of the same net covers the hole there, as an
[internal plane](planes.md) does. Where one area of that copper holds the whole ring, the ring adds
no copper and there is no note; where the ring reaches past it, there is a `target.intent_flattened`
note at `padstack/layers`. A footprint is
described as if its component were on the top ([frames and sides](model.md#frames-and-sides)), so
for a part on the bottom side we mirror all its copper layers back, the inner ones too. Shapes on a plane with negative
polarity are gaps, not copper, and are left out: the `layers` of a pad or via do not list that plane. Holes of one area that cross are joined first. We look
for crossings on chords within 0.0005 mm of each arc, or on 1,024 chords for one with a radius
above about 100 mm. [Internal planes](planes.md)
lists the planes of our boards with their areas. The next section covers blind and buried vias.

**Holes.** A footprint pad that is only unplated holes, with no copper left on any layer it names,
becomes holes that belong to the component. A layer has none left when the padstack says so, or
when the pad's one hole takes away all it draws there: a circle in a round hole, or a circle or an
oval in a slot. A hole has no number, so the pad's number gets a note. When copper is left around
the unplated holes, we write them too, and a surface pad for the copper of each layer. We do not write the `square`
and `oval` hole shapes: the definitions replace the first with `rect`, and they do not say how
an oval differs from a pill.

An unplated hole is written even when we can write none of the pad's copper: a pad that states copper
on no layer, or only on a layer that the file cannot name. Each copper shape gets a note. A hole that
is not stated to be plated and has no `pcb_hole` in the file gets a note of its own, at the drill,
whatever left it out: its shape, its span, or a part that we leave out. A board made from the file
would lack that hole.

Tests write one six-layer board with known numbers
(`board-format/crates/dutchman-board-format-tscircuit/tests/support/areas_board.rs`) and read
it back with our reader, comparing position, area, layer, and net within 0.001 mm.

## Fitted state, properties, and variants

The only field for any of these in the vendored definitions is `do_not_place` of
`pcb_component.ts`. We write it when the fitted state is known: `true` for a part that is not
fitted, and `false` for one that is. An unknown state writes no field.

The definitions we hold have no field for a free property of a part or for an assembly
variant. Each variant, and each property that [no field holds](#values-and-footprint-names), gets a `target.feature_dropped` note at its own path, such as
`/boards/b/variants/v`.

Our reader takes `do_not_place` of a `pcb_component` as the fitted state; a part without the
field is fitted. The tests write `k10-dnp`, where only R2 is not fitted, and read it back.

## Values and footprint names

The fields come from the vendored `src/source/base/source_component_base.ts`,
`src/source/source_simple_resistor.ts`, `src/source/source_simple_capacitor.ts`,
`src/source/source_simple_inductor.ts`, `src/common/kicadFootprintMetadata.ts`, and `src/cad/cad_component.ts`.

| Neutral content | Circuit JSON output | Definition |
| --- | --- | --- |
| Value of any part | `display_value`, the text unchanged | Base line 32, `display_value: z.string().optional(),` |
| Property `manufacturer_part_number`, `MANUFACTURER_PART_NUMBER`, or `MPN`, the first of these that holds text | `manufacturer_part_number` | Base line 28, `manufacturer_part_number: z.string().optional(),` |
| Property `source_kind` of `simple_resistor`, and a value that is a resistance | That `ftype`, with `resistance` in ohms and the value also in `display_resistance` | Resistor lines 11 and 12, `resistance,` and `display_resistance: z.string().optional(),` |
| Property `source_kind` of `simple_capacitor`, and a value that is a capacitance | That `ftype`, with `capacitance` in farads and the value also in `display_capacitance` | Capacitor lines 11 and 13, `capacitance,` and `display_capacitance: z.string().optional(),` |
| Property `source_kind` of `simple_inductor`, and a value that is an inductance | That `ftype`, with `inductance` in henries and the value also in `display_inductance` | Inductor, `inductance,` and `display_inductance: z.string().optional(),` |
| Footprint name of any part | `metadata.kicad_footprint.footprintName` of its `pcb_component`, the text unchanged | PCB component line 89, `kicad_footprint: kicadFootprintMetadata.optional(),` and footprint metadata, `footprintName: z.string().optional(),` |
| Footprint name of a part that has a `source_kind` | A `cad_component` with the name in `footprinter_string` | CAD component line 35, `footprinter_string: z.string().optional(),` |

The `cad_component` stands at the part's place, half the board's thickness from its middle, as
those of our CC0 board
[components.circuit.json](../../crates/tscircuit-json/tests/boards/components.circuit.json) do:
R1 at z 0.8 on a 1.6 mm board, C1 turned 90 degrees, and R2 on the bottom at z -0.8, turned 180
degrees about Y.

Every other property that holds text gets a note at its own path; an empty one states nothing and
gets none.

We never guess a kind from a designator, and we write a part number only where the document
states one under a name that says it plainly. `supplier_part_numbers` is keyed by supplier names
that the vendored definitions import and do not include, so we do not write it. A typed value must be a quantity from end to end: digits with at most
one decimal point, then an SI prefix. A resistance may end in `Ω` or `ohm`, a capacitance
must end in `F`, and an inductance in `H`. A value over 32 bytes is not read as a quantity. Every other part stays a
`simple_chip` with its value text, and with a note at `properties/source_kind` when it has a kind.

The footprint name is the source's name, as our KiCad writer also writes it. The field is
called KiCad footprint metadata, but the name may be another program's library name. We write
only the name in that object. A part whose document states no name, or an empty one, gets no
`metadata`. A name over 256 bytes is not written, with a note at the footprint's `name`. We write
no footprint library: a footprint with the `library` attribute gets a note at its `attributes`.

The definition lists `footprinter_string` under the ways to generate a 3D model (line 34), so
only the name of a part with a `source_kind` goes there too. A board without an outline, and a
turned part on the bottom, get no `cad_component`: our board shows only an unturned one.

A part's height has no place: `width` and `height` of `pcb_component.ts` (lines 56 and 57) are
lengths in the plane of the board, and the neutral component states no height.

## 3D models

Each model of a part that the document holds as a STEP file gets a `cad_component` of its own,
and its file goes into the folder `3dmodels` beside the Circuit JSON file, each different file
once, named as in [the KiCad output](kicad-writer.md#3d-models). The command also makes files
for bodies without one, and on a KiCad board takes the STEP files that the board's links lead
to. A part with a written model gets no `footprinter_string`: tscircuit's 3D viewer 0.0.611
draws the generated body then, and not the model. Its footprint name stays in `metadata`.

| Field | What we write |
| --- | --- |
| `model_step_url` | `./3dmodels/name-digest.step`, from the folder of the file |
| `position` | Where the STEP file's origin stands, in the board's millimeters, z from the middle of the board |
| `rotation` | Degrees; the point `v` of the file lands at `position + Rx Ry Rz (scale v - model_origin_position)`, so the turn about Z comes first |
| `model_origin_position` | Zero, always written: without it, programs guess an origin from the model's box |
| `model_unit_to_mm_scale_factor` | A scale other than 1 that is the same on all three axes |

We write no `size`: tscircuit fits a model to it. On the bottom, a part is turned half round
about X, so a part that is only turned reads `{"x": 180, "y": 0, "z": -turn}`. One case
differs: the 3D viewer moves a CAD component of a bottom part whose `position.z` is 0 or more
to the other side. A model whose origin stands there keeps `position.z` on the board's face,
and `model_origin_position` takes the height.

**The link.** `circuit-json` types `model_step_url` as any text (`model_step_url:
z205.string().optional(),` in `dist/index.mjs` of 0.0.574). `circuit-json-to-gltf` 0.0.169
takes a relative one: `resolveModelUrl` joins it to the caller's `projectBaseUrl`, or under
Node to the current folder. The tscircuit CLI's `build --glbs` turns it into a `file://`
address first ([cli#5876](https://github.com/tscircuit/cli/pull/5876): "That turns a relative
model path like `./libraries/cap.step` into a `file://` URL the converter can `fetch()`.").
So the link works for a tool that is told the board's folder. A program that reads the array
alone does not know the folder: a web viewer resolves the link against its own page, and Node's
own `fetch` reads no `file://` address. A `data:` address would need no folder, but it repeats
the whole file, a third larger, for every part that uses it, so we do not write one.

**Frame and turns, checked.** We loaded STEP files through `circuit-json-to-gltf` 0.0.169 with
known angles, origin, and scale and compared the vertices of its glTF: the file's axes are the
board's, `Rx Ry Rz` as above, `position` in board millimeters, and the origin subtracted after
the scale. Its glTF is `(-x, z, y)` of the board. The 3D viewer 0.0.611 sets the same angles on
a three.js object, whose default order is the same. Then on three openly licensed boards, all
written models loaded (top and bottom), and every corner of each model's box was within
0.001 mm of where the document puts it.

**What differs.** `circuit-json-to-step`, tscircuit's STEP export, applies the turn about X
first and Z last. It agrees where only one angle is not zero, as for a part on the top that is
turned about Z. For a turned part on the bottom it draws the model turned the other way. No
angles give the same place in both, and we write what the viewer and the glTF export draw.

Models that are only linked, and are not beside a KiCad board, stay a note at the part, and
no path of the source goes into the file.

Our reader takes `display_value` as the part's value, or else `display_resistance` or
`display_capacitance`.

## More than eight inner layers

The definitions name eight inner layers. Documented:
[`layer_ref.ts`](../../third_party/circuit-json/src/pcb/properties/layer_ref.ts) lists
`"inner8",` as the last entry of `all_layers`. So the file holds at most ten copper layers: `top`,
`inner1` to `inner8`, and `bottom`. On a board with more, the inner layers below the eighth are
left out. Nothing moves from them to another layer.

One `target.feature_dropped` note comes before the other notes of the writer. It gives the number
of copper layers, names the layers that are left out, and has their paths. `num_layers` still
counts all copper layers of the stack, so `bottom` stays below all of them. Our reader then also
makes the layers past `inner8`, which hold nothing.

| Object | What the file holds |
|---|---|
| Track, copper region, or saved zone fill on such a layer | Nothing |
| Surface pad with copper on such a layer only | Nothing, and no port |
| Surface pad with copper on other layers too | Its copper on those |
| Through via or plated pad | The hole and the copper on the named layers. A shape of a lost layer does not choose its diameter or outline when a named layer has one |
| Blind, buried, or micro via with an end on such a layer | Nothing: the file cannot name its span |
| Blind via whose two ends have names, such as `inner8` to `bottom` | The via with that span. `layers` lists the named layers only |

There is one note for each kind of loss, with the number of objects and
[their paths](#notes-that-count-objects). One more note lists the nets that lose copper this way,
and its sentence names the first ten. Those nets may not join all their pads in the
file. The file's `source_trace` still lists the ports of each net.

A part on the bottom side mirrors its inner layers over the whole stack, so what its footprint has
on `In1` may lie on a lost layer, and the other way around.

Tests in `board-format/crates/dutchman-board-format-tscircuit/tests/many_inner_layers.rs` write
hand-made boards of 10, 11, and 18 copper layers. No test board of ours in another format has more
than ten.

## Via spans and pad nets

The fields come from the vendored `src/pcb/pcb_via.ts`, `src/pcb/pcb_trace.ts`, and
`src/pcb/pcb_port.ts`.

| Neutral content | Circuit JSON output | Left out with a note |
| --- | --- | --- |
| Through via | `pcb_via` with `through_hole` set to true | Fill, each stated value of `protection`, and a stated span that does not run from the top to the bottom |
| Blind or buried via | `pcb_via` with `topmost_drill_layer`, `bottommost_drill_layer`, and `through_hole` set to false | Fill, and each stated value of `protection` |
| Microvia with a partial span | The same | That it is a microvia, at `via_type` |
| Via with an unknown span | Nothing | The whole via |
| Net of a pad with a number | A port named by that number | |
| Unknown net of a via or pad, also when `pad_nets` leaves the pad out | No net | A note at the `net` of the via, or at the pad in `pad_nets` |
| Net of a pad without a number | A port with a generated name | A `source.recovery_applied` note at the pad's `number` |

**Vias.** We write a partial span only when the source states it and nothing contradicts it: the
via's span and its one round plated drill name the same layers, the type fits them, every ring
has one diameter, and no copper lies outside the span. The strata must give the order of the
copper, and both ends of the span need a name. `layers` lists the named layers in the span where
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

**Net names.** The file joins by ID, but a reader can know a net by its name, as ours does: it
drops the connections of a net without a name, and makes two nets of one name one. So we give
new names as the [KiCad writer](kicad-writer.md) does, such as `Net-1` and `GND_2`, with the same
note.

A pad that states an empty number has `port_hints: [""]`. Its generated port name needs no note.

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
| Surface pad of any other shape | One `polygon` for each piece of its copper: see [below](#surface-pads-that-no-plain-shape-holds) |
| Oval plated pad with a slot along or across it | `pill`. A slot across the pad exchanges the width and height of the hole |
| Round plated pad with a slot at any angle | `pill`, as wide as it is high. A circle looks the same at any angle, so the pad takes the turn of its slot |
| Oval plated pad with a round hole, or with a slot at another angle | As a rectangular one, with half its shorter side in `rect_border_radius`. That is the same shape |
| Rectangular plated pad with a slot at any angle | `rotated_pill_hole_with_rect_pad`, with one angle for the pad and one for the hole |
| Plated pad with four corners rounded alike, with a round hole or a slot | `circular_hole_with_rect_pad` or `rotated_pill_hole_with_rect_pad`, with the radius in `rect_border_radius` |
| Plated pad of any other shape, with a round hole or a slot | `hole_with_polygon_pad`. The outline is given from the hole, so its offset is zero. Arcs become chords, sagitta at most 0.0001 mm, with a `geometry.approximated` note. Contours that overlap become one outline |
| Silkscreen circle, also when it is drawn as arcs that go round once | `pcb_silkscreen_circle` |
| Other silkscreen arcs | `pcb_silkscreen_path` with chords, sagitta at most 0.0001 mm, and a `geometry.approximated` note |
| Rectangular silkscreen area at any turn | `pcb_silkscreen_rect`, with `ccw_rotation` when it is not upright |

**Surface pads on several layers.** A `pcb_smtpad` lies on one layer, which may be the face its part is
not on. A pad without a hole and with copper on several layers becomes one element for each. The first
has the pad's own ID, and each other one adds its layer, such as `b/c/pads/p/bottom`. All of them share
the pad's port, which lists their layers, and a `target.intent_flattened` note at `padstack/layers` says
so.

**Solder paste.** A surface pad whose paste is known gets a `pcb_solder_paste` with the ID of the pad
and `/paste`, from the vendored `src/pcb/pcb_solder_paste.ts`. An opening of its own shape on the
paste layer is the paste, at its own offset and rotation. A margin of the pad's own beside such an
opening is not applied, and gets a note. Without an opening, the paste is the copper with the paste
margin around it. A side with several paste layers gets the paste of each of them: the later ones end
in `/paste/1` and so on. Two layers in a row that say the same are one paste. Paste that we cannot
work out is left out, with a note at the pad's `padstack`, which holds its paste layers and margins.

A plated pad with a hole (pin in paste) gets a `pcb_solder_paste` on each side that states paste, with
the same shapes, around that side's copper. It has the ID of the pad, `/paste/`, and the side, names
the pad's part in `pcb_component_id`, and has no `pcb_smtpad_id`, which is for surface pads.

**Drawings on paste.** A drawing of the top or bottom paste layer gets a `pcb_solder_paste` with the
drawing's path as its ID, and its part in `pcb_component_id` when it has one. A filled circle or
rectangle is a `circle`, `rect`, or `rotated_rect`, grown by half its stroke width, with
`corner_radius` where a stroke rounds a rectangle's corners. A filled area without a stroke of any
other shape is a `polygon`, with its `holes`, and arcs as chords with a `geometry.approximated` note.
One stroked straight line is a `rotated_pill`. Every other paste drawing, and every paste text, is
left out with a note. This is how pads that are only paste arrive.

**What a margin does.** The neutral model says that a positive margin grows the opening. We move
every edge of the pad by the margin, outward or, for a negative one, inward. A rounded corner's
radius changes by the margin and does not go below zero. A sharp corner stays sharp: its new corner
is where the two moved edges meet.

| Paste | Element |
|---|---|
| Circle, rectangle, or oval | `circle`, `rotated_rect`, or `rotated_pill` |
| Rectangle with four round corners | `rotated_rect` with `corner_radius`; `rotated_pill` when the radius is half the shorter side; no radius when the margin takes it all |
| Rectangle with some round corners | `polygon`, with chords at most 0.0001 mm from the arcs and a `geometry.approximated` note |
| Polygon, trapezoid, or chamfered rectangle | `polygon`. A convex one is exact for every margin |
| The copper of any other shape, with a margin of zero | The `polygon` of each piece of the copper |
| An opening of any other shape | One `polygon` for each of its pieces |

These get no paste and a note at the pad's `paste`:

- A margin given as a ratio: the neutral model does not say which length of the pad it is a share of.
- A polygon that is not convex, where the margin would remove an edge or make edges cross.
- A margin other than zero around a shape of arcs or of several contours, or around a polygon of more
  than 2,000 corners.

A margin that leaves nothing of the pad gives no paste and no note. When the document does not say
whether a pad gets paste, we write no paste element, and there is no note, because nothing is lost.

When only some of the copper layers of such a pad can be written, each of the others has a note at
`padstack/layers` and its own name.

Our reader finds the part of a pad through the `pcb_component_id` of the pad itself. A polygon surface
pad has no position to look it up by, and two pads may share one.

## Surface pads that no plain shape holds

A pad that is missing cannot be soldered. So a surface pad with arcs, with only some of its corners
rounded or cut, or with several contours becomes `polygon` pads. The fields come from the vendored
`src/pcb/pcb_smtpad.ts`, where a polygon is one list of points, `points: z.array(point),`, without
holes.

| Pad | What we write | The note |
|---|---|---|
| It has arcs | Chords, sagitta at most 0.0001 mm | `geometry.approximated`, one at the pad |
| Its contours touch or overlap | One outline around all of them | None |
| Its copper lies in pieces that do not touch | One element for each piece, with the same number, port, mask, and paste | `target.intent_flattened`, one at `padstack/layers` |
| Its copper has a gap | An outline that goes straight to the gap, around it, and back the same way. The cut has no width, so the copper is the same | `target.intent_flattened`, at `padstack/layers` and the layer |
| A step of its shape takes copper away | The outline of what is left after all steps, in their order | None |
| A contour with a fill rule or with a curve that is not an arc or a circle, or cut corners larger than half the shorter side | Nothing: no test board shows this copper | At the pad |

We never join two pieces with copper of our own, and never fill a gap. A piece may lie in a gap of
another one, such as a dot inside a ring. The first piece has the ID of its element, and each other
one adds the layer and its number, such as `b/c/pads/p/top/1`. The port lists the layer once.

Where chords stand for arcs, two contours that share an arc may leave slivers thinner than the
chords are exact. We leave out such slivers and such gaps.

Tests in `board-format/crates/dutchman-board-format-tscircuit/tests/surface_pads.rs` draw each row.
`crates/dutchman-electronics/tests/neutral_tscircuit_surface_pads.rs` writes our own KiCad boards
`pad-shapes`, `pad-arcs`, and `copper-rule-ring-w0.2-d0`, and reads their pads back.

## Filled silkscreen areas

Two of the vendored silkscreen elements can say that they are filled.

| Element | What it can say |
|---|---|
| `pcb_silkscreen_rect` | Documented: `src/pcb/pcb_silkscreen_rect.ts` line 20, `is_filled: z.boolean().default(true).optional(),`, line 21, `has_stroke: z.boolean().optional(),`, and line 23, `ccw_rotation: z.number().optional(),` |
| `pcb_silkscreen_circle` | Documented: `src/pcb/pcb_silkscreen_circle.ts` line 25, `is_filled: z.boolean().optional(),`. It has no `has_stroke` |
| `pcb_silkscreen_path` | Documented: `src/pcb/pcb_silkscreen_path.ts` line 18, `route: z.array(point),`, and line 19, `stroke_width: length,`. It has no field for a fill |

So this is what we write:

| Area | What we write | The note |
|---|---|---|
| Filled circle or rectangle | The element with `is_filled` set to true | None |
| Filled and stroked rectangle | The same, with `has_stroke` set to true and the width of the stroke | None |
| Filled and stroked circle | The filled circle | At `stroke` |
| Any other filled area, with holes or without, whose edges are straight and all parallel or square to one another | Filled rectangles without a stroke that cover it exactly | None |
| Any other filled area | Thin filled rectangles without a stroke: strips | `geometry.approximated` at the drawing, with `error_bound` |
| A stroke around an area of the last two rows | Its strokes, along the outer edge and along each hole, as well as the rectangles | None |
| Filled area with a spline edge, or past a bound below | Nothing for the fill; its strokes, if it has a stroke | At the drawing, or at `filled` when its strokes are written |
| Stroked area that does not say whether it is filled, without holes | Its strokes | At `filled` |
| Area with holes that is not marked as filled | Nothing | At the drawing |

No vendored silkscreen element has a field for a hole, and only the rectangle and the circle have a
fill, so these areas become rectangles. `has_stroke` is false, so no line is drawn between them.
We join holes that touch or overlap first. Rectangles with the same left and right sides that lie on
one another are one.

**Exact rectangles.** When all edges are straight and square to one another, we turn the area so
that they are level and plumb, and cut it at the height of each corner.

**Strips.** Elsewhere we cut the area into parallel strips, each as wide as the area at the middle
of the strip, also cutting at the top and bottom of each contour and at each level edge. Curves
become chords first, at most 0.001 mm from them. The strips are level, or go along the longest
straight edge when that needs fewer rectangles. The written edge lies within 0.025 mm of the true
edge, or within 0.05 mm when 0.025 would need more rectangles than the bounds allow. The note
states the distance that was reached: half the highest strip, plus how far the chords lie from
their curves.

Why that bounds the distance: where the strips and the area differ, at a point, the point straight
across the strip on its middle line is in both or in neither. So the true edge passes between the
two, at most half a strip away, however level that edge is. For the same reason the areas differ by
no more than that distance times the length of the edge. A sharp tip, or another part of the area
that is thinner than a strip may come out shorter or narrower than it is.

**Bounds.** One area may have 10,000 corners, counting the ends of the chords, and become 4,096
rectangles. All filled areas of a board may become 20,000 rectangles, taken in the order of their
IDs. One area may also take at most half of the work that the board has left of its limit, so an
area that is slow to cut up is left out and does not stop the whole board.

We do not draw the edge of a filled area in place of its fill. An edge needs a stroke width, and the
drawing states none, so every width would be our invention. A width of zero is no way out either:
our own reader leaves such a line out.

When a drawing has an arc that would need more than 50,000 chords, only that arc is left out, with a
note at its place in the drawing, such as `geometry/path/1`.

`crates/dutchman-electronics/tests/neutral_tscircuit_silk.rs` writes our own Altium board
`overlay-region-fill` and our own KiCad board `k10-silk-filled`, and reads the areas and strokes back
within 0.001 mm. It also checks the paste sizes of our board `paste`.

## Plated pads that no element holds

A missing hole is worse than a wrong ring of copper, so we always write a plated pad that has
a round hole or a slot at its own position. The fields come from the vendored
`src/pcb/pcb_plated_hole.ts`. Each element there has one shape for all layers.

| Pad | What we write | The note |
|---|---|---|
| Its copper differs between layers, and one of its shapes lies inside all the others | That shape as the plated hole, and a `pcb_smtpad` over it on each layer with more copper | `target.intent_flattened`, at `padstack/layers` |
| Centered circles, rectangles, ovals, or evenly rounded rectangles cross, but a common circle surrounds the drill | That circle as the plated hole, and each layer as a surface pad sharing its port | `target.intent_flattened`, at `padstack/layers` |
| Its copper differs between layers in any other unsupported way | The shape that is right on the most layers. When two are right on equally many, the smaller one | At `padstack/layers` and each layer that differs |
| Its copper has a gap or lies in pieces | The outline of the piece around the hole, with its gaps filled | At each layer |
| None of these stays clear of other nets, or an element holds none of them | The wall of the hole: a pad exactly as wide as the hole | At each layer |
| It states no copper on any layer | The wall of the hole, on both outer layers and on the inner ones where copper of its net joins it | `target.intent_flattened`, at `padstack/layers` |
| The hole is square or has a contour of its own | Nothing. No element has such a hole, and a round one would be wrong | At the pad |

**Surface pads over the hole.** Where one shape of the pad lies inside all the others, each element
has exactly copper that the pad has, so the file is exact and no layer gets a loss note. Each surface
pad lies on one layer (`pcb_smtpad.ts`, `layer`), inner ones included, and has the part, number, port,
and net of the plated hole, and on an outer layer the mask settings of that face. The other shapes
must be circles, ovals, rectangles, or rounded rectangles with one corner radius. A
reader that does not put the two together sees more than one pad with that number.
Our ordinary read and design read make one pad of the hole and its surface pads again, so such a pad survives the
way from KiCad to Circuit JSON and back.
A pad of no part and no net has no port or part to share: there each surface pad's ID is the plated
hole's ID, then its layer, and that is how our readers put the two together.

**Common circular ring.** When the source shapes cross, we use the largest centered circle
inside their common copper, provided it leaves a positive ring around the round drill or the
whole slot. We check centered convex shapes analytically, without an outward chord tolerance.
Each layer then keeps its full source shape over that ring. For example, 2.0 mm top, 1.5 mm
inner, and 3.0 mm bottom circles with a 0.9 mm drill use a 1.5 mm plated pad, plus 2.0 mm top
and 3.0 mm bottom surface copper. The net and port stay the same. Equal padstacks keep their
existing bytes. Solder mask and paste retain their existing policy.

**What the note says.** Unsupported layer differences keep the existing fallback. One note
per reusable pad kind names its pad paths and every differing side, with the source and written
shape and size. Uniform padstacks keep their existing notes. A gap or disconnected copper
retains the existing conservative fallback when a common ring cannot be established.

**Copper that reaches too far.** On a layer that differs, the written copper may be larger than its
own. So we look at everything of another net on that layer: pads, vias, tracks, copper regions,
filled zones, and text. If any of it is closer than 0.02 mm, we do not use this shape and try
the next one. Copper whose net is unknown counts as another net, and so does copper on no net. The
message of the note says whether the written copper reaches farther than the layer's own.
The mask of the pad opens around the written copper.

**One turn for two things.** `hole_with_polygon_pad` has one turn (`pcb_plated_hole.ts` line 271,
`ccw_rotation: rotation.optional(),`), and a `rotated_pill` hole (line 246,
`hole_shape: z.enum(["circle", "oval", "pill", "rotated_pill"]),`) has none of its own in it. We take it as the turn of the hole and the outline together, as our
reader does: we turn the element with its slot and give the outline turned back. A slot along or
across the board needs no turn: it is a `pill`. The one polygon pad among our exports has a round hole
and a turn of zero, so this meaning is checked only against our own reader.

**A plated hole without copper.** The drill files of a Gerber set give such holes, and
[the Gerber notes](gerber-end-to-end.md#the-plated-holes) list those of our boards. The pad we write
is as wide as the hole, so it claims no copper that the source does not state. A pad that says
nothing at all about its copper is left out with a note, because it may have some.

Tests in `board-format/crates/dutchman-board-format-tscircuit/tests/lost_holes.rs` place copper of
another net near a pad. `crates/dutchman-electronics/tests/neutral_tscircuit_holes.rs` writes our own
Altium and KiCad boards, and reads each kind of pad back within 0.001 mm.

## Pads of no part

A component that the document marks as
[holding only pads of no part](model.md#components-pads-and-drilling) is not written: there is no
`source_component` and no `pcb_component` for it. Each pad is written with its `source_port`,
`pcb_port`, paste, and net, and none of these elements has a `pcb_component_id` or a
`source_component_id`. The vendored definitions make both optional (`pcb_smtpad.ts`,
`pcb_port.ts`, and `source_port.ts`, `z.string().optional()`). Our reader gives such a pad no part.

## Solder mask of pads and vias

The fields come from the vendored `src/pcb/pcb_via.ts`, `src/pcb/pcb_smtpad.ts`, and
`src/pcb/pcb_plated_hole.ts`. How tscircuit's own view draws them is measured in the "Look" section
of [the reader notes](../tscircuit.md).

| Neutral content | Circuit JSON output | Left out with a note |
|---|---|---|
| Tenting of a via, for each side | `tented_on_top` and `tented_on_bottom`. A side that is unknown gets no field | |
| Margin of a via | Nothing: the mask opens at the edge of its copper | A margin that is not zero |
| Tented surface pad | `is_covered_with_solder_mask` set to true | A margin that is kept under the mask |
| Surface pad with a margin | The same field set to true, and `soldermask_margin` | |
| Surface pad that opens at its own edge | The same field set to false | |
| Surface pad, the face without its copper | Nothing | A setting of the pad's own that differs from the face with its copper |
| Plated pad, both faces open by one margin | As for a surface pad | |
| Plated pad that is tented, or whose faces differ | Nothing | The tenting, and each margin that is not zero. tscircuit's view always opens the mask over a plated pad |
| Pad that is written as a hole without copper | An opening that reaches past the hole, alike on both faces: `is_covered_with_solder_mask` set to true, and `soldermask_margin` from the edge of the hole, on each `pcb_hole`. The margin is around the copper inside the hole, or around the hole of a pad without any. An opening inside the hole needs nothing | Tenting of a side; an opening past the hole that is tented or differs between the faces, or around copper that is not one circle about the hole |
| Margin that is a share of the pad's size | Nothing | The margin |
| Solder paste of a surface pad, on a face with copper | See [solder paste](#more-pad-shapes-and-curved-silkscreen) | |
| Other solder paste settings | Nothing | The setting, except the board's own rule on a face where a surface pad has no copper |

**Unplated pads with copper on one outer face.** The surface pad opens the mask on its face. On the
other face only the hole is open, so a margin of that face, also one of the whole board, has a
`target.feature_dropped` note at `padstack/margins`.

**Openings of a pad's own.** A padstack can draw its opening as a shape on a mask layer. The
elements have a margin and no shape for it. An opening that is the copper with one margin on every
side, at the same offset and rotation, is written as that margin; for a plated pad, both faces have
to open by the same one. Every other opening leaves the pad uncovered
(`is_covered_with_solder_mask` set to false), with a `target.feature_dropped` note at the opening:
the mask then opens over all of the copper, also where the source covers it, and not beyond the
copper. That opens no less than the source does over the pad. A plated pad has one setting for both
faces. When one face draws its opening exactly at the copper and the other has a margin, we write the
margin, with a note at the opening. When one face draws another opening, the margin of the other face
is left out, with a note at `padstack/margins`. We do not write the per-side margins
of a rectangle: the definitions do not say in which frame a turned rectangle reads them.

A margin that comes from a rule of the board is written like one of the pad's own. Where it came from
gets no note, because the opening is the same.

**Mask openings that are drawn.** A board can also have openings in its solder mask that are drawn as
areas and belong to no pad. One of them has a field: an opening with the outline of a copper area under
it. When a filled area without a stroke, on the top or bottom solder mask, has the same outline and holes
as a copper region or a saved zone fill on that side, curve for curve, and that area is written as one
pour of the same shape, we write the pour with `covered_with_solder_mask` set to false, and the drawing
needs no note. Anything else the drawing says, such as its owner, gets a note at that field.

- Documented: `src/pcb/pcb_copper_pour.ts` line 16, `covered_with_solder_mask: z.boolean().optional().default(true),`.

Every other drawn opening gets a note: an opening elsewhere, of another shape, over contours that we join,
or with a stroke. No vendored element holds one. The elements there say only how the mask treats copper
or a hole, so a copper area or a pad in place of the opening would add copper that the board does not
have:

- Documented: `src/pcb/pcb_smtpad.ts` lines 20 and 21, `is_covered_with_solder_mask: z.boolean().optional(),`
  and `soldermask_margin: z.number().optional(),`. `pcb_plated_hole.ts` and `pcb_hole.ts` have the same two.
- Documented: `src/pcb/pcb_via.ts` line 36, `tented_on_top: z.boolean().optional(),`.

## What the board says beside its geometry

A board with nothing to lose gets no note. Each note stands at the field that holds what is lost,
in the neutral document. The fields of the vendored `src/pcb/pcb_board.ts` hold these:

| Neutral content | Field | Definition |
| --- | --- | --- |
| Solder mask color | `solder_mask_color`, as `#rrggbb` or `#rrggbbaa`, or as the source's word when it states no red, green, and blue | Line 60, `solder_mask_color: z.string().optional(),` |
| Silkscreen color | `silkscreen_color`, written the same way | Line 61, `silkscreen_color: z.string().optional(),` |
| Material of the substrate: FR-4, FR-1, or flex, when every dielectric sheet that states a material states that one | `material` | Line 59, `material: z.enum(["fr4", "fr1", "flex"]).default("fr4"),` |
| Every via of the board is plugged, from both sides where its `protection` says so | `default_via_plugged` set to true | `default_via_plugged: z.boolean().optional(),` |
| Preferred width of the only track width rule for every object that states one | `default_nominal_trace_width` | Line 29, `default_nominal_trace_width: length` |

The format has one color for both sides. We write the top's, or else the bottom's, and a side
with another color has a note. A side that states no color gets no note.

| Neutral content | A note when | Path |
| --- | --- | --- |
| Project | It has a name or attributes. Its ID is the document's own handle, like the IDs of other objects, and is no loss | `/project/name`, `/project/attributes/KEY` |
| Extension | Always: we do not know what it holds | `/extensions/KEY` |
| Board name | It is not empty | `/boards/b/name` |
| Frame | The origin is not at zero, or there is a source transform other than the identity | `/boards/b/frame/origin`, `.../source_transform` |
| Appearance | A color differs from the one written, loses its name or a part of a 256th step, or is a surface finish or a board edge | `/boards/b/appearance/...` |
| Design rule | It is not the width rule above, at the rule. For that rule, at each other field it states | `/boards/b/rules/ID` |
| Layer | Circuit JSON names layers only as `top`, `bottom`, and `inner1` to `inner8`. A layer of another kind or side is not in the file. A layer that is keeps its kind and side, and has a note at its name and each other field it states. Two layers of one kind on the top and bottom need no `paired_layer`, and a mapping origin of `source` is no loss. An inner layer that the stack does not have is [not part of the board](#copper-areas-inner-layers-and-holes) | `/boards/b/layers/ID` |
| Sheet of the stack | It states a name, material, dielectric constant, loss tangent, thickness, position, copper weight, finish, or other field. The material `copper` of a copper sheet, and the material we write, are no loss | `/boards/b/stackup/strata/N/FIELD` |
| Footprint | No part uses it. The pads of a used one are written at each part, and what else it says has its note at the part | `/boards/b/footprints/ID` |

A board without an outline has no `pcb_board`, so its colors, rules, material, and thickness have
notes. `board-format/crates/dutchman-board-format-tscircuit/tests/board_notes.rs` checks a board
of 20 by 10 mm that loses nothing, and then each kind of note.

## What a note names

A loss note stands at the smallest thing that was lost. When an object is written whole, it has none.

| Object | It has a note when |
|---|---|
| Via or pad | It is not written at all: at its own path |
| Its padstack | A layer is drawn that the element does not list, whose copper differs from what is written, or that is not copper, at `padstack/layers` and that layer. A clearance or thermal setting, at its field. A mask setting, as the last section says |
| Its drill | The source gives a plating thickness, a backdrill, or what the size means. A surface pad has no drill, so it has no such note |
| Drawing | It is not written at all, for example because it is not on a silkscreen layer: at its own path. When only a part of it is lost, the note is at that part: a piece, `filled`, or `stroke`, as [the table of areas](#filled-silkscreen-areas) says. A dashed or dotted stroke has its note at `stroke/style`, unless every element of it says that it is dashed |
| Component | For its height above the board only when that is not zero, and for its body only when the source says whether one is shown |

An outer layer that the padstack of a through via or pad does not mention is still listed, because the
barrel ends there. That is our assumption, so a `source.recovery_applied` note at `padstack/layers`
says so.

`board-format/crates/dutchman-board-format-tscircuit/tests/true_notes.rs` checks objects that
are written whole and have no note, and objects with one real loss that keep theirs. `crates/dutchman-electronics/tests/neutral_tscircuit_notes.rs` writes our own Altium
boards and reads tenting, margins, rounded corners, turned slots, and a bare hole back within
0.001 mm.

### Notes that count objects

One note can stand for many objects, such as the copper on a layer that the stack does not have, or
the drawings of a layer that has no element. Its `count` counts every time the same is said, so a
pad of a footprint that two parts use counts twice. Its `field_paths` lists each path once, and
`omitted_examples` is the difference. After 10,000 paths the list stops, and the sentence says that
it is cut.

## Keepouts

The element comes from the vendored `src/pcb/pcb_keepout.ts`. A `pcb_keepout` keeps out tracks,
vias, poured copper, and parts with their pads. `allow_traces` lets tracks in, and
`allow_placements` lets parts, their pads, and plated holes in. Both say that "copper pours remain
excluded", and no field lets vias in. That vias are kept out is what our reader takes the element
to mean; the definitions name routing and copper, not vias.

| Keepout of the document | What we write |
|---|---|
| Prohibits vias and poured copper, and pads and parts both or neither; each area is exactly one circle or one upright rectangle without holes | One `pcb_keepout` of shape `circle` or `rect` for each area. `layers` has its copper layers, all of them when it names no layer. `allow_traces` is true when it does not keep out tracks, and `allow_placements` when it keeps out neither pads nor parts. A name becomes `description` |
| Other rules, such as only poured copper, or pads without parts, or a rule area that allows | Nothing, with a note that names the rules |
| Any other shape, a turned rectangle, or an area with holes | Nothing, with a note. The definitions do not say whether an `outline` keepout is the area inside or its stroked line |
| A layer that the file cannot name | The keepout on its other layers, with a note at `layers`; nothing, with a note, when no layer is left |
| Rule overrides inside the area | A note at `rule_overrides` |
| A keepout that belongs to a part (`owner`) | The same element, with `pcb_component_id` of the part. A note at `owner` when the part is not in the file |
| A keepout that a footprint holds (`rule_areas`) | One keepout for each part that uses the footprint, moved, turned, and mirrored with the part, with its `pcb_component_id`. A rectangle must stand upright on the board after the turn |

The note of a keepout that we leave out gives its name and the designator of its part, if it has
them.

We never write a keepout that keeps out more or less than the source, and never only some of its
areas. The document holds no Altium keepout, because we do not read what one keeps out: see
[the KiCad writer](kicad-writer.md#copper-regions-zones-and-keepouts). Our Eagle and Fusion reader
reads no keepouts.

Tests: `board-format/crates/dutchman-board-format-tscircuit/tests/keepouts.rs`, and
`crates/dutchman-electronics/tests/neutral_tscircuit_keepouts.rs`, which reads the keepouts back.
The same file checks that a KiCad zone and an Eagle pour reach the file as their saved copper, once,
with their net and holes.

## What the file does not hold

The document holds these, and we write no element or field for them. Each has a note.

| Neutral content | Why |
|---|---|
| Plugging of single vias, filling, capping, and covering, also where the document says no | `pcb_via.ts` has no field. `default_via_plugged` of `pcb_board.ts` is true only when every via of the board is plugged |
| Netclasses, and clearance, hole, and via size rules | A class or rule value may be a default or a limit, and no vendored field says the same. `pcb_board.ts` takes its other limits from `manufacturing_drc_properties`, which is not vendored |
| Tracks of changing width | The wire points of `pcb_trace.ts` have `start_width`, `end_width`, and `width_interpolation_mode`; we have not established how our width stations map to them |
| Drawings and texts that a footprint holds | Not written yet. Our conversions put these on the board |
| Courtyard texts, areas with holes, splines, and ellipses | No element: see [Other drawings](#other-drawings) |
| Height of a part | No field takes a height |
| A 3D model that the board only links to, is not STEP, is bent or stretched, or is hidden | See [3D models](#3d-models) |
| Variants, free properties, and groups | No vendored element for them. One note names the component classes |

## Drawings on copper

A line, arc, or filled shape drawn on a copper layer is copper on no net. Eagle and Fusion boards
can have them outside every signal and inside packages, and KiCad boards have curves drawn on
copper. Lines and filled shapes drawn on copper in Altium and KiCad boards reach the document as
tracks and copper regions, so they are written as those, once.

| Drawing | Circuit JSON output |
| --- | --- |
| Line or arc with a width | `pcb_trace` without `source_trace_id`, arcs as chords. A path that does not go on where it was starts another trace |
| Filled shape | `pcb_copper_pour` without `source_net_id`, as a copper region of the same shape, with its holes |
| Filled shape with a width | Both: the traces along its contours widen the copper |

A trace of a part's drawing has the part's `pcb_component_id`. A pour has no such field, so a
filled shape of a part has a note at its `owner`. Left out, with a note: a drawing with no width
that is not filled, a curve that is not a line, arc, or circle, and copper on a layer that the file
cannot name, including a plane with negative polarity, where a drawing or a text is a gap. Stroke styles
other than solid get a note, and the copper is written solid.

## Other drawings

A drawing or text of a courtyard, fabrication, or mechanical layer on the top or the bottom is written as
these elements. Arcs become chords, with the note that silkscreen arcs get.

| Drawing | Courtyard | Fabrication | Mechanical |
|---|---|---|---|
| Line | `pcb_courtyard_outline` of two points | `pcb_fabrication_note_path` | `pcb_note_line` |
| Arc | One outline for each chord | `pcb_fabrication_note_path` | `pcb_note_path` |
| Circle | `pcb_courtyard_circle` | A path of chords | A path of chords |
| Upright rectangular area | `pcb_courtyard_rect` | `pcb_fabrication_note_rect` if a part has it | `pcb_note_rect` |
| Turned rectangular area | `pcb_courtyard_rect` with `ccw_rotation` | A closed path | A closed path, not filled |
| Other area without holes | `pcb_courtyard_polygon` if filled, else an outline | A closed path | A closed path, not filled |
| Text | Left out | `pcb_fabrication_note_text` | `pcb_note_text` |

Left out, with a note: a courtyard drawing without a written part, a drawing with no stroke width that no
element can fill, an area with holes, a spline or an ellipse, a note text anchored at the middle of a side,
and anything on a layer on neither the top nor the bottom. We choose no side for such a layer. A courtyard
has no pen width, a `pcb_note_text` has no turn, and a `pcb_fabrication_note_text` has no mirroring.
A `pcb_note_*` element holds the name of its mechanical layer in `name`, and when none of the drawings
and texts of such a layer is written, the name has a note; the definitions do not say what
`name` means.

An area with a stroke that does not say whether it is filled is written as not filled, with a note at its
`filled`, on these layers and on copper. The outline of a courtyard says nothing about a fill, so it needs
no note.

An outline that crosses itself needs a fill rule to say what lies inside it, and no element has one. A
board outline, a courtyard area, or a filled fabrication or mechanical area with such a rule is written as
its lines, with a note at its `fill_rule`. A paste area with one is left out, as a copper area is.

Drawings and texts that are left out, and text fields such as the font and the pen width, share one note
for each layer and reason, with drawings and texts apart. It names the layer, the count, and which of the
two they are, and [lists them](#notes-that-count-objects). Drawn solder mask openings, paste drawings that no shape
holds, drawings on outline and unclassified layers, and drawings on copper layers without a name in the
file, are counted the same way.

Our own reader reads courtyard elements when a layer mapping asks for them, including an outline of two
points. It does not read `pcb_fabrication_note_*` or `pcb_note_*` elements and counts them as not read, so
round trips do not compare those. `scripts/circuit_json_acceptance.py` compares the written elements with
the source.

| Fields | Documented in `third_party/circuit-json/src/pcb` |
|---|---|
| Courtyard part and layer | `pcb_courtyard_rect.ts`: `pcb_component_id: z.string(),` and `layer: visible_layer,` |
| Courtyard outline and polygon | `pcb_courtyard_outline.ts`: `outline: z.array(point).min(2),`; `pcb_courtyard_polygon.ts`: `points: z.array(point).min(3),` |
| Courtyard circle and turn | `pcb_courtyard_circle.ts`: `radius: length,`; `pcb_courtyard_rect.ts`: `ccw_rotation: rotation.optional(),` |
| Fabrication path | `pcb_fabrication_note_path.ts`: `pcb_component_id: z.string().optional(),`, `route: z.array(point),`, `stroke_width: length,`, `is_filled: z.boolean().optional(),`, and `has_stroke: z.boolean().optional(),` |
| Fabrication rectangle | `pcb_fabrication_note_rect.ts`: `pcb_component_id: z.string(),` and `is_stroke_dashed: z.boolean().optional(),`. It has no turn |
| Fabrication text | `pcb_fabrication_note_text.ts`: `ccw_rotation: z.number().optional(),` and `.enum(["center", "top_left", "top_right", "bottom_left", "bottom_right"])` |
| Note line | `pcb_note_line.ts`: `x1: distance,`, `is_dashed: z.boolean().optional(),`, and `name: z.string().optional(),` |
| Note path and rectangle | `pcb_note_path.ts`: `route: z.array(point),`; `pcb_note_rect.ts`: `is_filled: z.boolean().optional(),`. The path has no fill, and the rectangle no turn |
| Note text | `pcb_note_text.ts`: `is_mirrored_from_top_view: z.boolean().optional(),` |
