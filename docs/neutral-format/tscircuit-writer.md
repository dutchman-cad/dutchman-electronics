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
including bottom-side mirroring.

## Envelope and losses

We accept at most one board. Straight closed outlines become polygon boards
(rectangles are four-point polygons), with known nominal thickness. Circular
and polygon boundary holes become cutouts. Stand-alone unplated round through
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
footprint definitions, project metadata, rules, connectivity, resources,
appearance, and other semantics are outside this geometry projection even when
geometry survives. Strict mode therefore commonly refuses populated designs.
Unsupported curves remain omitted with notes; we never replace arcs with lines.
Unknown drill spans and plating never become through holes. Missing nominal
thickness refuses a polygon board. Multiple boards refuse rather than becoming
an ambiguous array. This scope makes no claim that Circuit JSON cannot express
the omitted semantics. Designed zones and stale saved fills are not exported.

Canonical JSON serialization and ordered neutral maps provide identical bytes
on repeated encoding. The format crate depends only on other format crates.
The cross-boundary reader comparison lives under the repository command tests.
The CC0 neutral fixture's known numbers are in
[examples/README.txt](../../board-format/examples/README.txt). Tests check JSON
shape, numeric geometry within 0.001 mm, deterministic bytes, strict refusal,
output budgets, and existing-reader recovery. Independent application loading
remains unverified.
