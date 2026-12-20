# Reader board adapter

We convert reader output with `board_neutral::convert(&board, &notes)`. This repository
crate depends on both models; the standalone format crates remain independent.
We return a validated document or an error, never a partial invalid document.
The command is unchanged. This is an initial, limited milestone 2 envelope.

| Reader field | Neutral mapping or encode loss |
|---|---|
| Name | Board name |
| Outline and cutouts | Boundary region with normalized winding and exact lines and circular arcs |
| Thickness | Nominal stackup thickness; no inferred dielectric material |
| Layers | Stable index IDs, names, kinds, and sides; planes become copper |
| Layer position, purpose, pair, and counts | `target.feature_dropped` at the layer path |
| Tracks and track arcs | Routes with fixed widths and explicit nets; absent nets stay unknown |
| Vias | Position, circular copper, plated drill, and explicit span; unknown via type |
| Via protection, tenting, and mask expansion | `target.feature_dropped` at the copper item path |
| Filled copper regions | Plain copper regions with exact boundaries and holes; no invented zone intent |
| Pad and polygon-pad holes | Stand-alone through drills preserving position, rotation, profile, and plating; copper and ownership get `target.feature_dropped` per item |
| Pad copper | Outside this envelope: the reader has no pad numbers, which neutral pads require. We do not invent pin identities |
| Physical stack | Explicit copper layer positions and thicknesses become ordered strata; an unresolved interior stratum keeps dielectric thickness unknown. Body planes and mask coat thickness remain encode losses |
| Graphics | Exact paths and filled regions on their original layers; ownership gets an encode-loss note |
| Mask openings and text | Outside this envelope: `target.feature_dropped` per populated collection |
| Components | Designator, nonempty value, footprint name, position, rotation, and side; bodies, height, source kind, and fitted state get encode-loss notes when present |
| Variants | Outside this envelope: `target.feature_dropped` |
| Free models, appearance, and board mask expansion | Outside this initial envelope: `target.feature_dropped` per populated field |
| Reader notes | Decode notes: `source.unsupported_dropped` for dropped data; `legacy.unclassified` for other diagnostics |

We split major arcs and full turns into two exact arcs of at most 180 degrees.
Winding normalization reverses traversal without changing the curve carrier.
We keep coordinates in millimeters and degrees, Y up, without recentering.
IDs follow collection order; net IDs use the reader's explicit net names. We do
not infer connectivity from touching geometry. Rules, designed pour boundaries,
pad numbers, and reusable padstack definitions absent from the reader remain unknown.

We test all committed Altium boards for conversion, validation, route counts,
and via counts. The one-track board supplies independent README.txt checks for
outline size, thickness, track endpoints, and width, plus repeatable canonical
JSON bytes. Fusion f03-smd and f04-tht add expected.json placement and unplated-hole checks.
The wider Altium pad and component README measurement matrix remains outside this envelope. This adapter makes no lossless claim.

## Tolerance

The converted document sets its linear tolerance to 0.001 mm: the readers join outline pieces whose ends meet within that distance, so a finer tolerance would report their joins as gaps.
