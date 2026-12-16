# Altium support

We read `.PcbDoc` boards and `.PrjPcb` projects. Project selection and text
parameters follow the [main README](../../README.md#try-it).
See the [label definitions](README.md).

Our [STEP comparison][comparison] uses Altium Designer 26.12.2 exports of 20
original CC0 boards. As last measured, **all 20 board solids and all 39
component bodies pass** (see the [square pad hole correction][sqh]). Via drills
and the one square pad hole that the reference export omits are checked
separately and kept in our package. The exports contain **no copper, mask, silk, or plating**;
passing this comparison says nothing about those layers.

| Feature | Status | What we read, and how close it is |
|---|---|---|
| Copper net names | Read | Tracks, arcs, pads, polygon pads, and vias keep already resolved net names. Unknown indices remain unspecified and receive a note. |
| Board outline, arcs, thickness, and cutouts | Read exactly | We retain saved lines and arcs. [Outline tests][outline] check the known dimensions within 0.001 mm. In the [20-board STEP comparison][comparison], the largest worst measure on `all-features` is **0.000994 mm** (an opening's XY size); the largest in the baseline table is 0.000729 mm, on `outline-with-arcs`. This is not a maximum for arbitrary boards. |
| Drilled holes, slots, and square pad holes | Read exactly | We retain each hole's shape, rotation, and plating flag. [Hole tests][holes] check the known values within 0.001 mm. The [STEP comparison][comparison] retains SQH on `all-features` despite its absence from Altium's export; we do not erase an input hole to match that export. |
| Tracks, arcs, pads, fills, and copper regions | Read exactly | We read the saved geometry checked in the [copper tests][copper]. This describes the neutral board values, not exact overlay rendering. There is no copper comparison in the Altium STEP exports; see [comparison scope][comparison]. |
| Copper overlay curves | Approximated | Overlay rings use sampled geometry, with circular annotations when recovered. The [package description](../../README.md#module-interface) gives the matching and snapping limits, including 0.02 mm endpoint snapping. These are algorithm limits, not a measured worst difference against Altium layers. No such maximum is documented. |
| Polygon pours | Read exactly | We read the saved pour geometry covered by [copper tests][copper]. Copper regions, fills, and polygon pours retain their net names ([format evidence](../altium-region-nets.md)). We do not establish a new fill or electrical-rule solution from that test. |
| Internal planes and thermal reliefs | Approximated | We build clearances, reliefs, and cutout pull-back from the supported rules. [Plane tests][planes] check fixture dimensions within 0.001 mm; a measured worst rendered difference is not documented. The [package description](../../README.md#module-interface) lists supported scopes and notes for other scopes. |
| Vias, spans, and tenting | Read exactly | We read the saved dimensions and tenting flags in the [via tests][vias]. Keep the distinction between these input values and plating appearance, which the [STEP comparison][comparison] does not measure. |
| Plated hole lining | Approximated | We draw thin copper tubes as described in the [package contract](../../README.md#module-interface). No measured worst difference from Altium lining is established; lining is outside the [export scope][comparison]. |
| Solder mask | Approximated | We read expansion rules and pad overrides, then draw conformal or flat mask. [Expansion tests][mask] check saved numbers within 0.001 mm; [pad-mask tests][padmask] cover overrides. A measured worst layer difference is unavailable because Altium's reference exports omit mask. |
| Silkscreen lines and arcs | Read exactly | We retain coordinates, widths, side, and component ownership in the [silkscreen tests][silk], within their 0.001 mm test tolerance. This does not measure rendered ink equality. |
| Text and fonts | Approximated | We retain text, size, position, rotation, mirroring, and font selection in [text tests][texts]. Embedded TrueType and stroke rendering use the [documented font path](../../README.md#license). Altium keeps unhinted TrueType outlines, unlike the later KiCad path; see [font scope](../kicad-step-outline.md#truetype-glyph-outlines). As last measured, the worst boundary difference between our silkscreen ink and Altium's own Top Overlay Gerber is 0.0712 mm, on stroke text at height 1.5 (the Hershey E is narrower than Altium's; 0.0474 mm at height 1) and 0.0015 mm on embedded TrueType; the [ink tests][ink] cover the three text-frames boards (stroke and TrueType, left, center, and right, top, center, and bottom frames, 0.15 and 0.25 mm pens). The Gerber exports have no mirrored or rotated text, so those are not measured against ink. |
| Project parameters and special strings | Read exactly | We substitute the documented project, component, and layer values; unresolved names stay as written. See [project tests][project] and [parameter rules](../../README.md#try-it). |
| Components and 3D models | Read exactly | We retain placements and the tested embedded or linked models; see [model tests][models] and [turned-body tests][turned]. As last measured, all 39 reference bodies pass the [placed-solid comparison][comparison]. Different local frames are accepted only with a solid-difference check, not just matching bounding boxes. |
| Standard replacement bodies | Approximated | By default we may replace a recognized extruded package with a nominal standard body. We do not have a measured worst difference from your actual part. Choose `--bodies file` for the board's usable bodies; see [standard bodies](../../README.md#standard-bodies) and the [command tests][cli]. |
| Assembly variants | Read exactly | We read not-fitted entries and changed comments in [variant tests][variants]. `--variant` selects one; unknown names are errors. See [selection behavior](../../README.md#module-interface). |
| Layer mapping and stack | Read exactly | We retain the tested layer names, kinds, sides, and stack information in [outline tests][outline] and [plane tests][planes]. This is scoped to those fixtures, not every mechanical-layer purpose. |
| Layer list (`layers`) | Read exactly | `dutchman-electronics layers` lists the stack layers, Multi-Layer, the mechanical layers that are switched on or typed, and any other layer something lies on, with each one's name for `--layer`, its default drawing, its mechanical kind and pair, and its counts of lines, arcs, areas, texts, pads, bodies, and vias (extruded and STEP-model bodies count on their stored layer; a via counts on every copper layer of its span, and on Multi-Layer when stored there). The [layer list tests][layerlist] check the counts and kinds against the fixtures' README numbers and that every listed name maps. |
| Layer purposes and pairs in the board model | Read exactly | Every listed layer is also in `Board.layers`, with its counts, its `purpose` from the mechanical layer type (3D body, courtyard, assembly, component outline, and designator are on the test boards; the other types Altium offers map by name, and a type with no purpose of its own, such as die or wire bonding, becomes `Other` in words) and its `pair`. Layers that are not drawn come after the drawn ones, so no board item changes its layer. The [layer list tests][layerlist] check purposes, pairs, and counts on `mech-layer-kinds`, `mechanical-layers` and `mechanical-pair-resistor`. |
| Layer mapping by purpose (`--layer "purpose:CourtyardTop=..."`) | Read exactly | A `purpose:` entry maps every mechanical layer whose type has that purpose (and side), whatever its number; a name entry wins over it. It follows the purposes above, so it is as exact as they are. The [layer list tests][layerlist] draw `mech-layer-kinds`' courtyards by purpose, with and without a side, and with a name entry that wins. |
| Flex and rigid-flex boards | Approximated | We read the board as one flat rigid board with nothing folded. Its thickness comes from one layer stack: that of the region locked in 3D, else the first stack, counting only that stack's own layers (`rigid-flex` reads 1.6 mm, `flex` 0.19 mm). A Degraded note names each region with its stack, thickness, and bend lines (angle, radius). The [flex tests][flex] check both boards. The file does not say whether a bend is shown folded. |
| Mechanical-layer drawing objects | Noted and left out | We count and name omitted objects on the tested mechanical layers. The [mechanical tests][mechanical] also document the paired component-outline cases we do retain. |
| Keepout objects | Noted and left out | We report these as placement/routing rules, not copper. [Keepout tests][holes] verify both the Keep-Out layer and object flags. |
| Dimensions | Noted and left out | We report a populated dimensions stream as unread. The [reader's unread-stream inventory][reader] records this limit; no dimensional annotation rendering is claimed. |

[comparison]: ../altium-step-comparison.md
[sqh]: ../altium-step-comparison.md#square-pad-hole-correction
[cli]: ../../crates/dutchman-electronics/tests/cli.rs
[outline]: ../../crates/altium-pcbdoc/tests/outline_and_thickness.rs
[layerlist]: ../../crates/altium-pcbdoc/tests/layer_list.rs
[holes]: ../../crates/altium-pcbdoc/tests/gap_features.rs
[copper]: ../../crates/altium-pcbdoc/tests/copper.rs
[planes]: ../../crates/altium-pcbdoc/tests/planes.rs
[vias]: ../../crates/altium-pcbdoc/tests/vias.rs
[mask]: ../../crates/altium-pcbdoc/tests/mask_expansion.rs
[padmask]: ../../crates/altium-pcbdoc/tests/pad_masks.rs
[silk]: ../../crates/altium-pcbdoc/tests/silkscreen.rs
[texts]: ../../crates/altium-pcbdoc/tests/texts.rs
[ink]: ../../crates/dutchman-electronics/src/overlay/frame_tests.rs
[project]: ../../crates/altium-pcbdoc/tests/project.rs
[models]: ../../crates/altium-pcbdoc/tests/models.rs
[turned]: ../../crates/altium-pcbdoc/tests/turned_and_flipped.rs
[variants]: ../../crates/altium-pcbdoc/tests/variants.rs
[mechanical]: ../../crates/altium-pcbdoc/tests/mechanical.rs
[flex]: ../../crates/altium-pcbdoc/tests/flex_boards.rs
[reader]: ../../crates/altium-pcbdoc/src/lib.rs

We count each via on every copper layer of its resolved span, including through,
blind, and buried vias. We also count a via on Multi-Layer when stored there.
