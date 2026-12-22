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
| Layers | Stable index IDs, names, kinds, and sides; planes become copper |
| Layer position, purpose, pair, and counts | `target.feature_dropped` at the layer path |
| Tracks and track arcs | Routes with fixed widths and explicit nets; absent nets stay unknown |
| Vias | Position, circular copper, plated drill, and explicit span; unknown via type |
| Via protection, tenting, and mask expansion | `target.feature_dropped` at the copper item path |
| Filled copper regions | Plain copper regions with exact boundaries and holes; no invented zone intent |
| Pad and polygon-pad holes | Attached through drills preserving local position, rotation, profile, and plating |
| Pad copper and ownership | Component footprint pads with local positions, explicit nets, and per-layer padstacks: circles, rectangles, rounded rectangles, ovals, and exact custom unions. Bottom and inner overrides survive. Missing pad numbers stay absent with an encode note |
| Physical stack | Explicit copper layer positions and thicknesses become ordered strata; an unresolved interior stratum keeps dielectric thickness unknown. Body planes and mask coat thickness remain encode losses |
| Graphics | Exact paths and filled regions on their original layers; ownership gets an encode-loss note |
| Mask openings | Explicit filled regions on mask layers; pad tenting and absolute margins on existing mask layers. Margin inheritance and settings without matching layers retain encode notes |
| Editable text | Literal string, layer, position, rotation, height, mirror, line spacing, wrap width, and knockout flag. Font metrics, baseline anchoring, ownership, and knockout geometry retain encode notes |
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
We also check resistor pad count, local positions, and dimensions, including rotated and bottom placements, plus the plated-pad hole and copper dimensions. Fusion checks also retain expected plated-pad drill counts and diameters. This adapter makes no lossless claim.

## Schematics

`board_neutral::schematic::add_eagle_schematic` adds a Fusion Electronics `.sch` to a converted
document and links it to the board. [The schematic page](schematic.md#from-a-fusion-electronics-sch)
lists what it maps, links, and leaves out. To link pins, it needs the pad names that
`eagle_brd::read_with_pad_names` returns beside the board, since the reader board has no field for them.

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
