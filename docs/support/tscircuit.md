# tscircuit support

We read saved `.circuit.json`, or use a `.tsx` entry with the documented
[build or follow-build modes][linking]. Follow-build reads the saved output;
we do not rebuild it based on its age. See the [label definitions](README.md).

We compare with both tscircuit STEP and its viewer GLB. They sometimes disagree.
As last measured, the latest [19-board comparison][verification] has **127
part/board rows, 29 applicable layer rows, and 225 viewer-look rows passing**,
with zero failures. Another 162 layer rows are not applicable, and one
viewer-look row is informational. These totals use the documented reference
choices and explicit-input drill exceptions. They do not mean every exported
layer or every Circuit JSON element has been checked.

| Feature | Status | What we read, and how close it is |
|---|---|---|
| Copper net names | Read | Copper items have an optional net name; this reader leaves it unspecified because it does not resolve item net links. |
| Rectangular and polygonal outlines | Read exactly | We retain the supplied outline and thickness. The [CC0 board dimensions][boards] and [reader tests][tests] cover the centered rectangle and L shape. Curved opening subtraction is covered below. |
| Holes, slots, and cutouts at an edge | Read exactly | We subtract supported openings with line and circular walls. The [exact-opening derivation][edges] gives the multiport outline area as **318.327813177903 mm²**. This supersedes earlier statements that edge cuts were omitted. |
| Board appearance against the viewer | Approximated | Circular walls remain exact while the viewer uses polygonal walls. As last measured on multiport, sampled outline symmetric difference is **0.037098863%**, volume difference **−0.206207944%**, and bounds difference zero. These are that board's results, not a global maximum; see [verification][verification]. |
| Unrepresentable edge openings | Noted and left out | A cut that splits the board into pieces, a nonmanifold point junction, or subtraction beyond the edge budget is omitted with a note. See [opening limits][edges]. |
| Traces, SMT pads, and plated holes | Read exactly | We retain the tested saved dimensions and layer assignments. The [reader tests][tests] check the trace width and via/pad dimensions within 0.001 mm against the [fixture numbers][boards]. This is not a rendered-layer maximum. |
| Copper pours and zones | Read exactly | We read rectangular, polygonal, and boundary-representation pours, including holes and circular bulges. We use the saved geometry; no new fill calculation is established. A pour’s `source_net_id`, or its `source_trace_id` through `connected_source_net_ids`, resolves to the source net’s name. Missing links leave the net unset; unresolved or ambiguous links receive a note. See [pour behavior][look] and the [pour regressions][tests]. |
| Vias and route drills | Read exactly | We retain explicit drills even when the STEP or viewer reference omits them. The [comparison][verification] validates all 17 explicit internal multiport drills separately; the [reader tests][tests] cover the 0.3 mm drill fixture. |
| Curved copper overlays | Approximated | Sampled rings and recovered arcs follow the [package geometry contract](../../README.md#module-interface). No measured worst boundary difference across tscircuit copper layers is documented. The passing applicable rows in [verification][verification] do not establish one. |
| Solder mask and tenting | Approximated | We follow the viewer's pad margins, per-side rectangular margins, covered holes, and via tenting. See [mask rules][look]. There is no published worst geometric difference across these mask cases; we do not infer it from board-body accuracy. |
| Silkscreen graphics and text | Approximated | We draw the viewer's stroke alphabet, anchor alignment, bottom mirroring, and pen width. The [reader tests][tests] check fixture ink placement within 0.001 mm; no measured worst rendered difference is published. See [text rules][look]. |
| Characters outside the stroke alphabet | Noted and left out | We leave the character blank and count it in a note. We do not claim arbitrary named-font reproduction. See [alphabet behavior][look]. |
| Linked STEP and mesh models | Read exactly | We retain the supported model placement, origin, scale, and side transforms. [Mesh-only tests][mesh] cover OBJ/MTL and GLB fixtures. Among the listed former STEP failures, the largest viewer center and extent differences are **0.0000004 mm** and **0.0000005 mm**, respectively, as last measured in the [viewer comparison][viewer]. These are not maxima for all models. |
| Mesh conversion and textures | Approximated | We convert triangles to faceted STEP; open pieces remain shells with a note. Textures become averaged face colors with a limited palette. No measured worst surface/color difference is published for arbitrary meshes or textures. See [model rules][modelrules] and [texture approximation][textures]. |
| Generic component bodies | Approximated | We use supported footprint-string bodies from the viewer. For four native body probes, tests require surfaces within 0.001 mm and volumes within 0.0001 mm³; these are test limits, not measured maxima. See the [pit derivation][pits] and [native fixture][native]. |
| Unsupported generic bodies and unavailable models | Noted and left out | We omit bodies that have neither a usable model nor a supported viewer body. Later [viewer findings][viewer] disable the older pad-inferred fallback described near the start of the linking guide. Notes name the omissions. |
| Layer mapping and stack | Approximated | We use top, inner, and bottom copper with assumed depths and thickness, reported in notes. No measured worst difference for a real manufacturing stack is established. See [stack tests][tests] and the [shared behavior description](../../README.md#tscircuit-boards). |
| Layer list (`layers`) | Read exactly | We list used copper in stack order, silkscreen, mask openings, and outline with counts. We map these names with `read --layer` or `--layer-map`, including with `--board`; the outline keeps its role. Models have no layer assignment, so bodies are zero; vias count on every copper layer they span. See the [layer list test][layerlist] and the [layer mapping tests][layermap]. |
| Copper weight extension | Noted and left out | We report `copper_weight` instead of interpreting units the public board type does not define. See the [format limits](../../README.md#tscircuit-boards). |
| Assembly variants | Not read | We make no claim of reading selectable assembly variants from Circuit JSON. The documented [input modes][linking] select one compiled board; the [fixture inventory][boards] establishes no variant measurement. Export the intended assembly as its own board for comparison. |
| Unsupported model features | Noted and left out | We report unsupported nodes, mesh features, opacity, and texture options as described in the [model limits][modelrules]. Some unsupported models use the documented body fallback instead. |

[linking]: ../tscircuit.md
[verification]: ../tscircuit.md#verification-of-the-exact-notch-subtraction
[boards]: ../../crates/tscircuit-json/tests/boards/README.txt
[tests]: ../../crates/tscircuit-json/src/tests.rs
[edges]: ../tscircuit.md#exact-edge-openings-and-the-multiport-area-discrepancy
[look]: ../tscircuit.md#look
[mesh]: ../../crates/dutchman-electronics/tests/tscircuit_mesh_only.rs
[layerlist]: ../../crates/dutchman-electronics/tests/layers_command.rs
[layermap]: ../../crates/tscircuit-json/tests/layer_mapping.rs
[viewer]: ../tscircuit.md#comparing-the-viewer-scene-as-a-second-reference
[modelrules]: ../tscircuit.md#models-linked-by-url
[textures]: ../tscircuit.md#texture-colors
[pits]: ../tscircuit.md#reference-geometry-and-remaining-differences
[native]: ../../crates/dutchman-electronics/tests/fixtures/tsc-pits/README.txt
