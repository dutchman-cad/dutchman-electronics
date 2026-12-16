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
| Copper net names | Read | Tracks, arcs, pads, polygon pads, vias, and saved zone fills keep their explicit net names. Missing net links remain unspecified. |
| Board outline and cutouts | Read exactly | We retain line and circular geometry. The [edge-opening derivation][edges] covers exact subtraction at the board edge, including slots. This does not establish a worst difference for every outline. |
| Round holes and oval drills | Read exactly | We retain centers, widths, lengths, rotation, and plating flags. The [drill tests][drills] check the known board values within 0.001 mm; this is a test tolerance. |
| Tracks, arcs, and ordinary pads | Approximated | Saved shapes become copper solids. Curves use a 0.0005 mm chord limit, which is an algorithm limit rather than a measured maximum. See [layer measurements][layers]. Custom-pad exceptions are below. |
| Custom pads and copper text | Approximated | As last measured, the largest of the five residual boundary differences is **1.100482 mm**, on `pad-arcs` top copper; top copper text differs by **0.016886 mm**. We retain the file primitives instead of inventing the export's fitted circles. See [residual measurements][residuals]. |
| Zones and thermal reliefs | Read exactly | We read saved filled copper with the zone's net name, including hatch holes and bridges; we do not claim to recalculate fills. See the [feature inventory][gaps]. Per-layer inner pad shapes reach **0.000373 mm** boundary difference as last measured on `k10-padstack`, not a maximum across all zones; see [pad stacks][pads]. |
| Footprint-owned zones in the STEP package | Noted and left out | We omit these to match KiCad STEP. The ordinary reader retains them. The [zone ownership probe][pads] measures the 100 mm² test fill in both paths. |
| Vias and plated lining | Approximated | We retain layer spans; lining is clipped to the board body. Its endpoints are our geometry choice, with no measured worst difference from KiCad barrels. See [stack measurements][stack]. |
| Solder mask | Approximated | We use planar faces at the measured export heights. All six layer heights agree in the [feature sweep][gaps]; its mask boundary differences are below **0.000002 mm**, for that board only. Three circular-edge mismatches remain as last measured in [residuals][residuals]. |
| Silkscreen graphics and stroke text | Approximated | We draw the saved graphics and newstroke text. As last measured, the worst of the three remaining silk boundary failures is **0.012039 mm**, on `k10-text-vars` bottom. See [residuals][residuals] and [text placement measurements][text]. |
| Embedded TrueType fonts | Approximated | Later font work supersedes older font failures: the 105 measured glyph cases have a maximum boundary difference of **0.000611437 mm**. The full original embedded-font row differs by **0.004013722 mm**. These are different scopes; see the [font follow-up][fonts]. |
| Named fonts not embedded | Approximated | We look for the family and style locally, then fall back to stroke text. No measured worst difference is documented for that fallback. See [font lookup](../../README.md#license). |
| Text variables | Read exactly | We resolve the documented title, board, footprint, cross-reference, and project variables. Undefined names stay as typed with a warning. The [text-variable fixture][vars] lists the cases; this does not establish arbitrary expression support. |
| Components and linked 3D models | Read exactly | We retain placement and model transforms for the [placement fixtures][placement]. We look for usable STEP files through the [documented model search][models], and we read models a board or footprint embeds (`kicad-embed://` links). Placed bodies match KiCad's own export to 0.0001 mm on every board in [Component bodies](#component-bodies). This is no guarantee that a missing model has the right envelope. |
| Mesh-only model links and missing bodies | Approximated | We seek a same-name STEP file for WRL, WRZ, and STL links. Otherwise we use a recognized standard body or leave the part out with a report. No measured worst envelope difference is documented; see [model lookup][models] and [standard bodies](../../README.md#standard-bodies). |
| Do-not-populate and variants | Read exactly | We read the DNP flag and the tested LITE variant, including fitted overrides and changed values. Other BOM/position exclusion flags do not imply DNP. See [variant tests][variants] and [package selection](../../README.md#module-interface). |
| Layer mapping and stack | Approximated | We map named copper layers and saved stack dimensions. With no stack, we assume evenly spaced copper and report it. The [stack observations][stack] cover 15 boards; their older descriptions of module 0.1.3 are historical. Current mask behavior is in [layer measurements][layers]. No general worst difference is established for an assumed stack. |
| Layer list (`layers`) | Read exactly | `dutchman-electronics layers` lists every layer of the board's layer table in stack order, with its name for `--layer`, its default drawing, its type, and user name from the table, and its counts of lines, arcs, areas, texts, pads, bodies, and vias (a via counts on every copper layer of its span; bodies are zero: models belong to footprints on a side and have no layer field; a wildcard such as `*.Cu` counts on each layer it names; dimensions, images, tables, and barcodes are not counted). See the [layer list tests][layerlist]. |
| Layer purposes and pairs in the board model | Approximated | Every layer of the table is in `Board.layers` with the counts `layers` gives. The `purpose` comes from the standard layer name, not from the file: `F.CrtYd`/`B.CrtYd` courtyard, `F.Fab`/`B.Fab` assembly, `F.Adhes`/`B.Adhes` glue points; `Dwgs.User`, `Cmts.User`, `Eco1.User`, `Eco2.User` and `Margin` are `Other` in words; `User.N` layers have none, whatever their user name. These three front layers are paired with their back layers. The [layer list tests][layerlist] check them on `k10-one-resistor`. |
| Layer mapping by purpose (`--layer "purpose:AssemblyTop=..."`) | Approximated | A `purpose:` entry maps every layer with that purpose (and side) as above, so only the courtyard, fabrication, and adhesive layers; a name entry wins over it. A `User.N` layer used as an assembly drawing is mapped by name. The [layer list tests][layerlist] check on `k10-one-resistor` that `purpose:AssemblyTop` draws exactly what `F.Fab` does. |
| Keepouts, fabrication/courtyard graphics, paste-only pads | Noted and left out | These do not become physical copper or bodies. Counted omission cases are in the [feature inventory][gaps]. |
| Net-tie groups and lock metadata | Noted and left out | Their physical shapes remain. We count net-tie groups and locked objects in Info notes; the neutral model keeps no connectivity or lock semantics. The [feature inventory][gaps] checks one net-tie group and four locked objects. |

## Component bodies

We compared the bodies we place against the bodies in KiCad 10.0.8's own STEP export of the same boards, with KiCad's stock 3D model library available to both. For each component we took the bounding box of every placed solid (in the board's frame, millimeters, Y up) and paired each of our solids with the nearest solid in the export. Both boards were compared as written, with no manual alignment: the board bodies agree to 0.0001 mm in center and extent on every row below. A difference is ours minus KiCad's.

| Board | Components compared | Largest center difference | Largest extent difference | Notes |
|---|---|---|---|---|
| `k10-model-placements` | 4 (two top, two bottom; offsets and rotations about X, Y, and Z) | 0.0001 mm | 0.0001 mm | Test box model `box.step`, 4 x 1 x 0.5 mm, not centered on its origin. |
| `k10-one-resistor` | 1 | 0.0001 mm | 0.0001 mm | Offset (0.5, 0.25, 0.1) mm. |
| `k10-one-bottom-resistor` | 1 (bottom) | 0.0001 mm | 0.0001 mm | |
| `k10-dnp` | 4 of 5 | 0.0001 mm | 0.0001 mm | KiCad also draws the do-not-populate part; we leave it out, as documented. |
| `k10-all-features` | 2 (one top, one bottom) | 0.0001 mm | 0.0001 mm | The other four footprints carry no model link; we list them in `missing_models` with an empty link. |
| `k10-windows-stock` | 3 stock models (`R_0603_1608Metric`, `C_0603_1608Metric`, `JST_XH_B2B-XH-A_1x02_P2.50mm_Vertical`) | 0.0001 mm | 0.0001 mm | Resolved through `${KICAD10_3DMODEL_DIR}`; also found with the variable unset, through the installed library. |
| `k10-windows-stock`, edited | 3 | 0.0001 mm | 0.0001 mm | Footprint turned 33 degrees with model rotation (10, 20, 30) and offset; a part flipped to the bottom with model rotation 45 degrees about Z; a part turned 90 degrees with uniform model scale 1.5. |
| `k10-windows-stock`, links edited | 3 | 0.0001 mm | 0.0001 mm | A `${KICAD9_3DMODEL_DIR}` link, `${KIPRJMOD}/models/box.step`, `models/box.step` and a bare `box.step` all resolve to the same body KiCad places. |

Known differences from the same measurement:

- **Non-uniform model scale.** We apply it, in the model's own frame before the model rotation and offset, by rewriting the STEP geometry: points and directions scale per axis, tilted planes get a recomputed normal, aligned circles become ellipses, and aligned cylinders become linear extrusions of ellipses. Against KiCad 10.0.8's export, a (1, 2, 1) scale on the JST connector gives a body 11.5 mm long in Y with the center and all three extents within 0.0001 mm of KiCad's (it was 5.75 mm, centers 0.525 mm apart, when we left the scale out). A (2, 1, 3) scale on the 0603 resistor and a (1, 3, 0.5) scale on the 0603 capacitor also match within 0.0001 mm, and so does the connector at (1, 2, 1) with a 90 degree model rotation and an offset. We keep the original body and a Degraded note when the model has cones, spheres, tori, offset surfaces, parameter-space curves, assembly transforms, circles, or cylinders whose axes are tilted, or any entity we do not know.
- **WRL links.** KiCad's STEP export draws no body for a link to `R_0603_1608Metric.wrl`. We use the same-name STEP file beside it, which gives the body the other rows show.
- **Do-not-populate parts.** We omit them unless a variant fits them; KiCad's export includes them.
- **Embedded models.** We read `kicad-embed://` links from the board's and the footprint's `embedded_files` lists, following the file-format documentation. We have no board KiCad saved with an embedded model, so this is checked against hand-made boards only, not against KiCad's export.

How we measured: each board was exported with KiCad's own STEP export with models included, and read with `dutchman-electronics read` with the stock model folder reachable. Solids of every package model were moved by the package's placement matrix and boxed tightly. Boards edited for the lower rows were saved by KiCad's board scripting from `k10-windows-stock` and are not kept in the repository. The test boards' `box.step` model is generated by `fixtures/kicad/model_axes/mkbox.py`.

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
blind, and buried vias. Micro vias follow the same span rule.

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
