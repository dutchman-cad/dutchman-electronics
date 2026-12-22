# Circuit JSON writer

We write one deterministic JSON array from a validated neutral document with
`dutchman-board write-tscircuit INPUT --out FILE`. We perform no compilation,
resource loading, or fill calculation. `--strict` refuses inherited and encode
loss before publishing the artifact. The public `encode` function returns bytes,
a digest, and notes; invalid documents and exhausted budgets refuse output.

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
[the model](model.md) describes.

## Envelope and losses

We accept at most one board. Straight closed outlines become polygon boards
(rectangles are four-point polygons), with known nominal thickness. Arcs in an
outline or cutout become chords with sagitta at most 0.0001 mm and a
`geometry.approximated` note at the boundary path. Circular and polygon boundary
holes become cutouts; a hole drawn as arcs of one full circle stays an exact circle. Stand-alone unplated round through
drills become holes. Circular plated through pads, circular through vias,
SMT pads with circular or rectangular shapes, fixed-width straight traces, polygon copper
regions without holes, board silkscreen line paths, and named component
placements are the initial geometry envelope. Copper and silk use top or bottom
layers. Element fields follow their corresponding vendored `src/pcb/pcb_*.ts`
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
Unknown drill spans and plating never become through holes. Missing nominal
thickness refuses a polygon board. Multiple boards refuse rather than becoming
an ambiguous array. This scope makes no claim that Circuit JSON cannot express
the omitted semantics. Designed zones and stale saved fills are not exported.

Canonical JSON serialization and ordered neutral maps provide identical bytes
on repeated encoding. The format crate depends only on other format crates.
The cross-boundary reader comparison lives under the repository command tests.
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
oval plated pads with centered, unrotated local slots. Plated shapes must agree
across represented layers. Rounded rectangular SMT pads support all four corners,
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
| Named nets and component pad assignments | source_net, source_trace, source_port, and pcb_port; pad port links, trace source links, and via net and source links | Aliases, ties, classes, unnamed pad ports, and nonconnected assignment intent |
| Board text on top or bottom copper or silk | Editable copper or silkscreen text, nine anchors, position, size, rotation, mirror, and knockout | Fixed target font, pen width, bold, italic, spacing, wrapping, expressions, ownership, and visibility |
| Silk graphics | Straight path runs, axis-aligned rectangular areas, and complete circles | Other curves, area holes, styling, ownership, and process intent |

We preserve a single straight silk segment as a line for compatibility. Longer
straight paths become individual path runs so disconnected segments never gain
invented joins. Rectangles are recognized only as four axis-aligned corners;
other areas remain outside the envelope. Footprint-local annotations remain
outside the envelope and receive encode notes. Graphic notes conservatively
retain the source object's loss accounting even when its geometry survives.
A pad with a number carries it in `port_hints`, with or without a net, as tscircuit's own
exports do. We never invent a port name for an absent pad number. The connectivity example
records known coordinates in the examples README and exercises reader recovery.

The existing reader renders silk text as strokes and does not recover editable
text or copper text. We check text anchor coordinates directly in the encoded
elements; reader comparisons check silk geometry and named copper membership.

## Paths and counts

Loss notes use the neutral document's own paths, such as
`/boards/b/components/c/pads/p`, so each note leads to its object. `num_layers` counts
copper layers of the stack; a copper layer with the side `none` stands for all copper and
is not counted.
