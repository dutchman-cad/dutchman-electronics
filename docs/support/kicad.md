# KiCad support

We read `.kicad_pcb` files saved by KiCad 6 through 10, as listed in
[our format table](../../README.md#formats). See the [label definitions](README.md).
We compare against KiCad 10.0.8 exports of our test boards. Those exports are a
reference for appearance, not a guarantee for an untested board.

As last measured, the full layer comparison covers **348 rows: 337 pass and 11
fail**. Five of the failures are in the 342-row suite listed in [the residual
report][residuals]; six are dimensions-and-tables rows added later. Circular-edge
counts are a separate check. The last total, **45 mismatches**, predates the
[projected copper-edge counting][rims], which leaves **5 of 116 copper rim rows**
with a count mismatch; we have no new total for the other layers. Later ink
annotation work has no new measured count. Older totals in the
[layer comparison][layers] describe earlier work.

| Feature | Status | What we read, and how close it is |
|---|---|---|
| Board outline and cutouts | Read exactly | We retain line and circular geometry. The [edge-opening derivation][edges] covers exact subtraction at the board edge, including slots. This does not establish a worst difference for every outline. |
| Round holes and oval drills | Read exactly | We retain centers, widths, lengths, rotation, and plating flags. The [drill tests][drills] check the known board values within 0.001 mm; this is a test tolerance. |
| Tracks, arcs, and ordinary pads | Approximated | Saved shapes become copper solids. Curves use a 0.0005 mm chord limit, which is an algorithm limit rather than a measured maximum. See [layer measurements][layers]. Custom-pad exceptions are below. |
| Custom pads and copper text | Approximated | As last measured, the largest of the five residual boundary differences is **1.100482 mm**, on `pad-arcs` top copper; top copper text differs by **0.016886 mm**. We retain the file primitives instead of inventing the export's fitted circles. See [residual measurements][residuals]. |
| Zones and thermal reliefs | Read exactly | We read saved filled copper, including hatch holes and bridges; we do not claim to recalculate fills. See the [feature inventory][gaps]. Per-layer inner pad shapes reach **0.000373 mm** boundary difference as last measured on `k10-padstack`, not a maximum across all zones; see [pad stacks][pads]. |
| Footprint-owned zones in the STEP package | Noted and left out | We omit these to match KiCad STEP. The ordinary reader retains them. The [zone ownership probe][pads] measures the 100 mm² test fill in both paths. |
| Vias and plated lining | Approximated | We retain layer spans; lining is clipped to the board body. Its endpoints are our geometry choice, with no measured worst difference from KiCad barrels. See [stack measurements][stack]. |
| Solder mask | Approximated | We use planar faces at the measured export heights. All six layer heights agree in the [feature sweep][gaps]; its mask boundary differences are below **0.000002 mm**, for that board only. Three circular-edge mismatches remain as last measured in [residuals][residuals]. |
| Silkscreen graphics and stroke text | Approximated | We draw the saved graphics and newstroke text. As last measured, the worst of the three remaining silk boundary failures is **0.012039 mm**, on `k10-text-vars` bottom. See [residuals][residuals] and [text placement measurements][text]. |
| Embedded TrueType fonts | Approximated | Later font work supersedes older font failures: the 105 measured glyph cases have a maximum boundary difference of **0.000611437 mm**. The full original embedded-font row differs by **0.004013722 mm**. These are different scopes; see the [font follow-up][fonts]. |
| Named fonts not embedded | Approximated | We look for the family and style locally, then fall back to stroke text. No measured worst difference is documented for that fallback. See [font lookup](../../README.md#license). |
| Text variables | Read exactly | We resolve the documented title, board, footprint, cross-reference, and project variables. Undefined names stay as typed with a warning. The [text-variable fixture][vars] lists the cases; this does not establish arbitrary expression support. |
| Components and linked 3D models | Read exactly | We retain placement and model transforms for the [placement fixtures][placement]. We look for usable STEP files through the [documented model search][models]. This is no guarantee that a missing model has the right envelope. |
| Mesh-only model links and missing bodies | Approximated | We seek a same-name STEP file for WRL, WRZ, and STL links. Otherwise we use a recognized standard body or leave the part out with a report. No measured worst envelope difference is documented; see [model lookup][models] and [standard bodies](../../README.md#standard-bodies). |
| Do-not-populate and variants | Read exactly | We read the DNP flag and the tested LITE variant, including fitted overrides and changed values. Other BOM/position exclusion flags do not imply DNP. See [variant tests][variants] and [package selection](../../README.md#module-interface). |
| Layer mapping and stack | Approximated | We map named copper layers and saved stack dimensions. With no stack, we assume evenly spaced copper and report it. The [stack observations][stack] cover 15 boards; their older descriptions of module 0.1.3 are historical. Current mask behavior is in [layer measurements][layers]. No general worst difference is established for an assumed stack. |
| Layer list (`layers`) | Read exactly | `dutchman-electronics layers` lists every layer of the board's layer table in stack order, with its name for `--layer`, its default drawing, its type and user name from the table, and its counts of lines, arcs, areas, texts, pads, bodies and vias (a via counts on every copper layer of its span; bodies are zero: models belong to footprints on a side and have no layer field; a wildcard such as `*.Cu` counts on each layer it names; dimensions, images, tables and barcodes are not counted). See the [layer list tests][layerlist]. |
| Layer purposes and pairs in the board model | Approximated | Every layer of the table is in `Board.layers` with the counts `layers` gives. The `purpose` comes from the standard layer name, not from the file: `F.CrtYd`/`B.CrtYd` courtyard, `F.Fab`/`B.Fab` assembly, `F.Adhes`/`B.Adhes` glue points; `Dwgs.User`, `Cmts.User`, `Eco1.User`, `Eco2.User` and `Margin` are `Other` in words; `User.N` layers have none, whatever their user name. These three front layers are paired with their back layers. The [layer list tests][layerlist] check them on `k10-one-resistor`. |
| Layer mapping by purpose (`--layer "purpose:AssemblyTop=..."`) | Approximated | A `purpose:` entry maps every layer with that purpose (and side) as above, so only the courtyard, fabrication and adhesive layers; a name entry wins over it. A `User.N` layer used as an assembly drawing is mapped by name. The [layer list tests][layerlist] check on `k10-one-resistor` that `purpose:AssemblyTop` draws exactly what `F.Fab` does. |
| Keepouts, fabrication/courtyard graphics, paste-only pads | Noted and left out | These do not become physical copper or bodies. Counted omission cases are in the [feature inventory][gaps]. |
| Net-tie groups and lock metadata | Noted and left out | Their physical shapes remain. We count net-tie groups and locked objects in Info notes; the neutral model keeps no connectivity or lock semantics. The [feature inventory][gaps] checks one net-tie group and four locked objects. |

[residuals]: ../kicad-layer-residuals.md
[rims]: ../kicad-copper-rims.md#copper-comparison-results
[layerlist]: ../../crates/kicad-pcb/tests/layer_list.rs
[layers]: ../kicad-layer-comparison.md
[edges]: ../tscircuit.md#exact-edge-openings-and-the-multiport-area-discrepancy
[drills]: ../../crates/kicad-pcb/tests/drills.rs
[gaps]: ../kicad-feature-gaps.md
[pads]: ../kicad-padstack-zone.md
[stack]: ../kicad-stackup.md
[text]: ../kicad-text-metrics.md
[fonts]: ../kicad-embedded-font-probes.md#counter-bridge-seam-follow-up
[vars]: ../../crates/kicad-pcb/tests/boards/k10-text-vars.README.txt
[placement]: ../../crates/kicad-pcb/tests/model_placements.rs
[models]: ../kicad-models.md
[variants]: ../../crates/kicad-pcb/tests/variants.rs

We count each via on every copper layer of its resolved span, including through,
blind and buried vias. Micro vias follow the same span rule.

We preserve exact circular rims for stroked circles and round holes on copper,
silkscreen, and solder mask overlays. Both rims of a stroked circle use the file's
center and radius plus or minus half the stroke width. Clipped rims retain only
the surviving circular runs. Plated pad and via bores retain the documented
plating insets; their circular rims remain exact.

We subtract board cutouts from top, bottom, and inner copper overlays before
splitting finish, mask over copper, and silkscreen over copper. Circular cutouts
retain exact arcs: the exact-ring fixture covers a filled circle with a 2 mm
hole and a stroked circle with a 2.8 mm hole, both with a 3.5 mm outer rim.
Copper outside the outer board outline retains its existing behavior; comparison
with a reference STEP export for that case remains pending.
