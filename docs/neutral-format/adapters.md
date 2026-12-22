# Reader board adapter

We convert reader output with `board_neutral::convert(&board, &notes)`. This repository
crate depends on both models; the standalone format crates remain independent.
We return a validated document or an error, never a partial invalid document.
The command is unchanged. This is a limited milestone 2 envelope.

| Reader field | Neutral mapping or encode loss |
|---|---|
| Name | Board name |
| Outline and cutouts | Boundary region with normalized winding and exact lines and circular arcs |
| Thickness | Nominal stackup thickness; no inferred dielectric material |
| Layers | Stable index IDs, names, kinds, and sides; planes become copper. Inner copper of the stack has the side `internal`; the layer that stands for all copper has the side `none` |
| Layer position, purpose, pair, and counts | `target.feature_dropped` at the layer path |
| Tracks and track arcs | Routes with fixed widths and explicit nets; absent nets stay unknown |
| Vias | Position, circular copper on each layer of the span, plated drill, and explicit span. The type (through, blind, or buried) follows from the span in stack order; the reader does not mark microvias, so one reads as blind, with a note |
| Via protection, tenting, and mask expansion | `target.feature_dropped` at the copper item path |
| Filled copper regions | Plain copper regions with exact boundaries and holes; no invented zone intent |
| Pad and polygon-pad holes | Attached through drills preserving local position, rotation, profile, and plating |
| Pad copper and ownership | Component footprint pads with local positions, explicit nets, and per-layer padstacks: circles, rectangles, rounded rectangles, ovals, and exact custom unions. A plain pad carries its own turn, and its hole turns with it; a bottom-side footprint is described as if placed on top. Bottom and inner overrides survive. Missing pad numbers stay absent with an encode note |
| Physical stack | Explicit copper layer positions and thicknesses become ordered strata; an unresolved interior stratum keeps dielectric thickness unknown. Body planes and mask coat thickness remain encode losses |
| Graphics | Exact paths and filled regions on their original layers; ownership gets an encode-loss note |
| Mask openings | Explicit filled regions on mask layers; pad tenting and absolute margins on existing mask layers. Margin inheritance and settings without matching layers retain encode notes |
| Editable text | Literal string, layer, position, rotation, height, mirror, line spacing, wrap width, and knockout flag. Font metrics, baseline anchoring, ownership, and knockout geometry retain encode notes |
| Components | Designator, nonempty value, footprint name, position, rotation, and side; bodies, height, source kind, and fitted state get encode-loss notes when present |
| Variants | Outside this envelope: `target.feature_dropped` |
| Free models, appearance, and board mask expansion | Outside this initial envelope: `target.feature_dropped` per populated field |
| Design rules | A rule that is on, applies to every object, and has values we read becomes a neutral rule (`clearance` or `track_width`), with its source kind and scope as attributes. Every rule keeps its source record in the extension `board_neutral.source_rules`. Rules without a neutral form get counted `rule.opaque_retained` notes with their names, kinds, and scopes. Only the [Altium reader](../altium-design-rules.md) supplies rules |
| Reader notes | Decode notes: `source.unsupported_dropped` for dropped data; `legacy.unclassified` for other diagnostics |

We split major arcs and full turns into two exact arcs of at most 180 degrees.
Winding normalization reverses traversal without changing the curve carrier.
We keep coordinates in millimeters and degrees, Y up, without recentering.
IDs follow collection order; net IDs use the reader's explicit net names. We do
not infer connectivity from touching geometry. Net classes, differential pairs, designed pour
boundaries, pad numbers, and reusable padstack definitions absent from the reader remain unknown.

We test all committed Altium boards for conversion, validation, route counts,
and via counts. The one-track board supplies independent README.txt checks for
outline size, thickness, track endpoints, and width, plus repeatable canonical
JSON bytes. Fusion f03-smd and f04-tht add expected.json placement and unplated-hole checks.
We also check resistor pad count, local positions, and dimensions, including rotated and bottom placements, plus the plated-pad hole and copper dimensions. Fusion checks also retain expected plated-pad drill counts and diameters. This adapter makes no lossless claim.

## Tolerance

The converted document sets its linear tolerance to 0.001 mm: the readers join outline pieces whose ends meet within that distance, so a finer tolerance would report their joins as gaps.

## Unknown reader fields

We keep an absent neutral pad number distinct from a known nonempty pin name.
The reader model does not carry pin numbers, dielectric strata, dielectric thickness,
or material names, so we cannot reconstruct them from a component or copper drawing.
We retain an unresolved interior stratum instead of inventing dielectric data.
Pads without a resolved owner use individual generated carrier footprints and components
with an encode note; these generated designators do not claim source identities.
Paste artwork already represented as graphics stays on its original layer; the reader
model has no separate pad paste-margin field. Custom contours remain exact curves;
we do not tessellate their arcs. Mask margins remain settings rather than invented openings.

## Altium end to end

We read every committed Altium test board, convert it, write it with both writers, and read
the results back with our KiCad and Circuit JSON readers
(`crates/dutchman-electronics/tests/altium_neutral_round_trip.rs`). Each object must come
back within 0.001 mm, or a loss note must name that object. An object inside the envelope
below must come back, and nothing may come back that the source does not have. Numbers from
the boards' README.txt are also checked directly on the final read.

| Altium content | In KiCad | In Circuit JSON |
|---|---|---|
| Outline and cutouts | Lines and arcs | Lines; arcs become chords within 0.0001 mm, with a `geometry.approximated` note. Round cutouts stay exact |
| Thickness | Kept | Kept |
| Tracks and track arcs | Kept on outer copper, and on inner copper of a four-layer stack, when they have a net | Kept on outer copper, with or without a net; arcs become chords |
| Vias | Through, blind, and buried vias with a net, on a two- or four-layer stack | Through vias, with or without a net |
| Surface pads | Round, oval, rectangular, and rounded rectangular pads on the part's own face | Round, rectangular, and rounded rectangular pads |
| Through-hole pads | One shape on all copper, with a round hole or a slot along either pad axis, plated or not | Plated only: round or rectangular with a round hole, and oval with a slot along the pad |
| Net names | Kept, including the nets of pads | Kept for tracks and vias |
| Components | Designator, place, turn, side, value, and footprint name | Designator, place, turn, and side |
| Filled copper regions | Filled shapes with their net, on outer copper and on inner copper of a two- or four-layer stack. Straight holes join the edge through zero-width bridges, with a `target.intent_flattened` note. A region with holes and an arc in any contour is not written | Straight-sided regions without holes, on outer copper, without their net |

Everything else in these rows is left out with a `target.feature_dropped` note at the
object's path, such as `/boards/board/routes/copper-3`. That covers inner copper in Circuit
JSON, tracks and vias without a net in KiCad, square holes, polygon pads, and pads whose
shape differs between layers. Graphics, mask openings, and texts also carry a note each.

The Altium reader model has no pad numbers, and we do not make them up. A KiCad pad gets an
empty name and keeps its net. A Circuit JSON pad gets no port, so its net is lost. Both
carry a note at the pad's `number`. A pad without a component is carried by a generated
component named `loose-pad-` and its index, with a note at the pad's `owner`.
