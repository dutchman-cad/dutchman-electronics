# tscircuit support

We read saved `.circuit.json`, or use a `.tsx` entry with the documented
[build or follow-build modes][linking]. Follow-build reads the saved output;
we do not rebuild it based on its age. See the [label definitions](README.md).

We pin connectivity counts for every CC0 Circuit JSON export and both panel boards in [the connectivity tests](../../crates/tscircuit-json/tests/connectivity.rs): zero shorts, two isolated GND areas in feature-sweep, and zero isolated areas elsewhere; only pours currently carry net names, so these checks cannot establish the absence of shorts between unnamed pad, trace, or via nets.

We have tscircuit STEP exports and its viewer GLB as references. They sometimes disagree.
Our comparisons with those references were withdrawn, because the tool that ran them depended on OpenCascade and Shapely, which this project no longer uses. We withdrew every pass count and measured difference. Independent checks will return later using SolidCraft's own tools.

| Feature | Status | What we read, and how close it is |
|---|---|---|
| Copper net names | Read exactly | Saved pours resolve source net links as described below; other copper items remain unspecified. |
| Rectangular and polygonal outlines | Read exactly | We retain the supplied outline and thickness. The [CC0 board dimensions][boards] and [reader tests][tests] cover the centered rectangle and L shape. Curved opening subtraction is covered below. |
| Holes, slots, and cutouts at an edge | Read exactly | We subtract supported openings with line and circular walls. The [exact-opening derivation][edges] calculates the multiport outline area as **318.327813177903 mm²** from the saved geometry; this is a derived value, not an independent measurement. This supersedes earlier statements that edge cuts were omitted. |
| Board appearance against the viewer | Approximated | Circular walls remain exact while the viewer uses polygonal walls. No measured bound now. |
| Unrepresentable edge openings | Noted and left out | A cut that splits the board into pieces, a nonmanifold point junction, or subtraction beyond the edge budget is omitted with a note. See [opening limits][edges]. |
| Traces, SMT pads, and plated holes | Read exactly | We retain the tested saved dimensions and layer assignments. The [reader tests][tests] check the trace width and via/pad dimensions within 0.001 mm against the [fixture numbers][boards]. This is not a rendered-layer maximum. |
| Copper pours and zones | Read exactly | We read rectangular, polygonal, and boundary-representation pours, including holes and circular bulges. We use the saved geometry; no new fill calculation is established. A pour’s `source_net_id`, or its `source_trace_id` through `connected_source_net_ids`, resolves to the source net’s name. Missing links leave the net unset; unresolved or ambiguous links receive a note. See [pour behavior][look] and the [pour regressions][tests]. |
| Vias and route drills | Read exactly | We retain explicit drills even when the STEP or viewer reference omits them. We keep all 17 explicit internal multiport drills; the [reader tests][tests] cover the 0.3 mm drill fixture. A via whose `topmost_drill_layer` and `bottommost_drill_layer` stop short of an outer layer is read as blind or buried. We checked this on elements we wrote ourselves from the published definition; no export among our test boards has such a via. A pair that names no span gets a note, and the via is read as through. |
| Curved copper overlays | Approximated | Sampled rings and recovered arcs follow the [package geometry contract](../../README.md#module-interface). No measured bound now. |
| Solder mask and tenting | Approximated | We follow the viewer's pad margins, per-side rectangular margins, covered holes, and via tenting. See [mask rules][look]. There is no published worst geometric difference across these mask cases; we do not infer it from board-body accuracy. |
| Silkscreen graphics and text | Approximated | We draw the viewer's stroke alphabet, anchor alignment, bottom mirroring, and pen width. See [fill and stroke](#silkscreen-fill-and-stroke) for the other elements. The [reader tests][tests] check fixture ink placement within 0.001 mm; no measured worst rendered difference is published. See [text rules][look]. |
| Characters outside the stroke alphabet | Noted and left out | We leave the character blank and count it in a note. We do not claim arbitrary named-font reproduction. See [alphabet behavior][look]. |
| Linked STEP and mesh models | Read exactly | We retain the supported model placement, origin, scale, and side transforms. [Mesh-only tests][mesh] cover OBJ/MTL and GLB fixtures. No measured bound now. |
| Mesh conversion and textures | Approximated | We convert triangles to faceted STEP; open pieces remain shells with a note. Textures become averaged face colors with a limited palette. No measured worst surface/color difference is published for arbitrary meshes or textures. See [model rules][modelrules] and [texture approximation][textures]. |
| Generic component bodies | Approximated | We use supported footprint-string bodies from the viewer. For four native body probes, tests require surfaces within 0.001 mm and volumes within 0.0001 mm³; these are test limits, not measured maxima. See the [pit derivation][pits] and [native fixture][native]. |
| Unsupported generic bodies and unavailable models | Noted and left out | We omit bodies that have neither a usable model nor a supported viewer body. Later [viewer findings][viewer] disable the older pad-inferred fallback described near the start of the linking guide. Notes name the omissions. |
| Layer mapping and stack | Approximated | We use top, inner, and bottom copper with assumed depths and thickness, reported in notes. No measured worst difference for a real manufacturing stack is established. See [stack tests][tests] and the [shared behavior description](../../README.md#tscircuit-boards). |
| Layer list (`layers`) | Read exactly | We list used copper in stack order, silkscreen, mask openings, and outline with counts. We map these names with `--layer` or `--layer-map` in `read`, `layers`, and `convert`, including with `--board`; the outline keeps its role. Courtyards are listed as left out. Models have no layer assignment, so bodies are zero; vias count on every copper layer they span. See the [layer list test][layerlist] and the [layer mapping tests][layermap]. |
| Part courtyards | Read exactly | A plain read leaves out `courtyard-top` and `courtyard-bottom` with a counted note; this follows how we treat KiCad courtyard layers. A mapping such as `--layer courtyard-top=silkscreen-top` or `--layer purpose:CourtyardTop=silkscreen-top` reads rectangles, circles, polygons, and point outlines with a 0.1 mm line, owned by their part. The [courtyard tests][courtyards] check them within 0.001 mm. Pill courtyards stay noted and left out. A conversion keeps all the others on the courtyard layers. |
| Copper weight extension | Noted and left out | We report `copper_weight` instead of interpreting units the public board type does not define. See the [format limits](../../README.md#tscircuit-boards). |
| Assembly variants | Not read | We make no claim of reading selectable assembly variants from Circuit JSON. The documented [input modes][linking] select one compiled board; the [fixture inventory][boards] establishes no variant measurement. Export the intended assembly as its own board for comparison. |
| Unsupported model features | Noted and left out | We report unsupported nodes, mesh features, opacity, and texture options as described in the [model limits][modelrules]. Some unsupported models use the documented body fallback instead. |

The [pour shape tests][pourshapes] check saved feature-sweep BREP vertices at
0.001 mm, including the exporter’s 0.2 mm clearance. Those CC0 exports contain
only BREP pours with empty hole lists. We test rectangles and polygons by
expressing the same saved bounds in those forms, and test a hole by adding an
explicit inner ring in memory. We preserve the saved contours and holes; we do
not calculate a fill, restore cleared copper, or create a pour when no saved
pour element exists.

[pourshapes]: ../../crates/tscircuit-json/tests/pour_shapes.rs

## Conversion to KiCad

`convert` reads more than a plain read: courtyards, fabrication notes, notes, solder paste,
copper text, and round or slotted holes without plating. See the [element and field table](../neutral-format/tscircuit-to-kicad.md).

## Between KiCad and Circuit JSON

- **Keepouts of a part** stay with their part: in KiCad they stand inside its footprint, and in Circuit
  JSON they name the part. A keepout also keeps its name. If a part is left out, a note says that its
  keepouts lost their owner. A LibrePCB keepout inside a footprint names its part too.
- **A pad with a different shape on some layers** is stored in Circuit JSON as a plated hole with
  surface pads over it. We use the smallest source shape that fits inside every layer. For crossing
  circles, rectangles, ovals, or evenly rounded rectangles, we can instead use a common circular
  ring that still surrounds the drill. Each larger layer keeps its complete copper, with the same
  net and port, so the union adds no copper beyond the source. An ordinary read and a conversion
  join these elements into one pad again when copper, mask, and paste permit it. Unsupported pad
  kinds keep the previous output, with one note per reusable pad kind naming its pad paths and
  differing sides. Solder mask and paste use the existing policy.
- **A knockout text** stays a text that can be edited. The other program draws it in its own letters and
  chooses the size of the box, and a note says so.
- The line spacing of a text with one line is not reported as lost.
- A hole, cutout, copper pour, or pad in a Circuit JSON file with a size of zero or less is left out and
  counted in a note.

## Element types on our test boards

These are all the `type` values in the Circuit JSON boards under
[`crates/tscircuit-json/tests/boards`][testboards]. “Read” keeps what the board
model uses, “Read in part” keeps some of the element, and “Noted as dropped”
keeps none of it in a plain read and says so in a note. The [element audit][audit] checks that the table and saved boards name exactly the
same types. Paths are in the
reader's [`lib.rs`][libsource] unless another file is named.

| Element type | Status | Reader code path |
|---|---|---|
| `pcb_board` | Read in part | `Reader::read` (outline, or center, width, and height; thickness; layer count) and `view_look` (colors). `default_nominal_trace_width` becomes the board's track width rule. The material and copper weight are only noted. |
| `pcb_hole` | Read | `hole_contour`, into the outline's cutouts. |
| `pcb_cutout` | Read in part | `cutout_contour` (rectangle, circle, and polygon), into the outline's cutouts. A `path` cutout is noted and left out. |
| `pcb_plated_hole` | Read | `plated_hole`, into pads and their holes. Ordinary reads and conversions join it with the surface pads over it into one pad whose layers differ, in [`layered.rs`][layeredsource]. |
| `pcb_smtpad` | Read | `smt_pad` and `pad_mask`, into pads and mask openings. |
| `pcb_trace` | Read | `traces`, into tracks and vias. |
| `pcb_via` | Read | The `pcb_via` arm of `Reader::read`, with `via_tenting` and `via_span::read`. |
| `pcb_copper_pour` | Read | `pour_contour`, with its net from [`nets.rs`][netsource]. |
| `pcb_silkscreen_circle`, `pcb_silkscreen_line`, `pcb_silkscreen_path`, `pcb_silkscreen_rect` | Read | `silk_graphics`. |
| `pcb_silkscreen_text` | Read | `silk_text`, as pen strokes. A conversion keeps a knockout text as a text, without its padding, which a note says. |
| `pcb_component` | Read in part | Placements in `Reader::read`. `do_not_place` leaves the part out. A part without a named source component is noted. |
| `pcb_port` | Read in part | Only links a pad to its part. |
| `pcb_courtyard_circle`, `pcb_courtyard_outline`, `pcb_courtyard_rect` | Read in part | [`courtyard.rs`][courtyardsource]: listed by `layers`, and read by a layer mapping or a conversion. A plain read notes them as dropped. |
| `pcb_fabrication_note_path`, `pcb_fabrication_note_rect`, `pcb_fabrication_note_text` | Noted as dropped | The `pcb_fabrication_note` arm of `Reader::read`. A conversion reads them, in [`design.rs`][designsource]. |
| `pcb_solder_paste` | Noted as dropped | The `pcb_solder_paste` arm of `Reader::read`. A conversion reads it, in [`design.rs`][designsource]. |
| `pcb_panel` | Noted as dropped | `board_elements`; a file with one board uses the note for unread `pcb_` elements. |
| `cad_component` | Read in part | Model links and the footprint string, in `Reader::read`. |
| `source_component` | Read in part | Designator, part kind, and the displayed value (`display_value`, or that of a resistor or capacitor; at most 256 bytes; a longer one is noted as omitted), and `manufacturer_part_number` as a data field of that name (at most 256 bytes), in `Reader::read`. |
| `source_net`, `source_trace` | Read in part | Pour net names, in [`nets.rs`][netsource]. Also counted as source data in [`loss.rs`][losssource]. |
| `source_group` | Read in part | Board membership on panels, in `board_elements`. Also counted in [`loss.rs`][losssource]. |
| `source_board`, `source_manually_placed_via`, `source_port`, `source_project_metadata` | Noted as dropped | [`loss.rs`][losssource]. |
| `source_component_pins_underspecified_warning`, `source_missing_manufacturer_part_number_warning`, `source_no_ground_pin_defined_warning`, `source_no_power_pin_defined_warning`, `source_pin_missing_trace_warning`, `source_unnamed_trace_warning` | Noted as dropped | [`loss.rs`][losssource]. |
| `schematic_component`, `schematic_group`, `schematic_missing_sheet_warning`, `schematic_port`, `schematic_text`, `schematic_trace` | Noted as dropped | [`loss.rs`][losssource]. |

Our saved boards have no `pcb_keepout`, `pcb_silkscreen_oval`, or
`pcb_silkscreen_pill` elements, so this table makes no claim from a board about
them. Our tests read keepouts we wrote ourselves from the published definition,
with the part each one belongs to: see the
[keepout tests](../../crates/dutchman-electronics/tests/circuit_json_keepouts.rs).

[strokes]: ../../crates/tscircuit-json/tests/silk_strokes.rs
[audit]: ../../crates/tscircuit-json/tests/token_audit.rs
[linking]: ../tscircuit.md
[testboards]: ../../crates/tscircuit-json/tests/boards
[libsource]: ../../crates/tscircuit-json/src/lib.rs
[netsource]: ../../crates/tscircuit-json/src/nets.rs
[layeredsource]: ../../crates/tscircuit-json/src/layered.rs
[designsource]: ../../crates/tscircuit-json/src/design.rs
[losssource]: ../../crates/tscircuit-json/src/loss.rs
[courtyardsource]: ../../crates/tscircuit-json/src/courtyard.rs
[courtyards]: ../../crates/tscircuit-json/tests/courtyards.rs
[boards]: ../../crates/tscircuit-json/tests/boards/README.txt
[tests]: ../../crates/tscircuit-json/src/tests.rs
[edges]: ../tscircuit.md#exact-edge-openings-and-the-multiport-area-discrepancy
[look]: ../tscircuit.md#look
[viewer]: ../tscircuit.md#comparing-the-viewer-scene-as-a-second-reference
[mesh]: ../../crates/dutchman-electronics/tests/tscircuit_mesh_only.rs
[layerlist]: ../../crates/dutchman-electronics/tests/layers_command.rs
[layermap]: ../../crates/tscircuit-json/tests/layer_mapping.rs
[modelrules]: ../tscircuit.md#models-linked-by-url
[textures]: ../tscircuit.md#texture-colors
[pits]: ../tscircuit.md#reference-geometry-and-remaining-differences
[native]: ../../crates/dutchman-electronics/tests/fixtures/tsc-pits/README.txt

## Silkscreen fill and stroke

The field names and defaults come from the definitions we keep in `third_party/circuit-json`
(`src/pcb/pcb_silkscreen_rect.ts`, `pcb_silkscreen_circle.ts`, `pcb_silkscreen_line.ts`, and
`pcb_silkscreen_path.ts`). A filled rectangle or circle is an area. Its stroke is lines and arcs on
the edge of that area, on the same layer and with the same owner, the part that `pcb_component_id`
names.

The definitions do not say whether a stroke lies centered on the edge or inside it, and our boards do
not show it. We center it, as we do for a shape that is not filled, and say so in a note.

| Source | What we draw | The note |
|---|---|---|
| Rectangle without `is_filled` | Filled: the definition gives true | None |
| Filled rectangle with `has_stroke` true | The area and its stroke | Where we put the stroke |
| Filled rectangle without `has_stroke` | The area. Our compiled board `feature-sweep` asks for no stroke and still has a `stroke_width` | The width is not drawn |
| Rectangle with `has_stroke` false | No stroke | None, unless nothing at all is drawn |
| Filled circle with a `stroke_width` above zero, or without one (1 mm) | The area and its stroke | Where we put the stroke |
| Rectangle or circle without `stroke_width` | A stroke 1 mm wide, where there is a stroke | None |
| Line without `stroke_width` | 0.1 mm | None |
| Path, pill, or oval without `stroke_width` | 0.1 mm | That there is no default we know of |
| Pill, oval, line, or path with `is_filled` true | Its stroke | The fill is not drawn |
| `is_stroke_dashed` true | A solid stroke | It is drawn solid |
| `stroke_width` below zero or not a length | The area of a filled shape; otherwise nothing | The stroke, or the element, is left out |

The definitions we keep have no pill or oval element. For a pill, our reader takes `center`,
`width`, `height`, and `stroke_width`; for an oval, `center`, `radius_x`, `radius_y`, and
`stroke_width`. No board of ours has either one.
`pcb_silkscreen_triangle` is not read and is counted. The [stroke tests][strokes] give exact numbers.

## Neutral-model coverage

We use the [coverage labels](coverage.md) for this compact inventory.
The descriptions above give the supported cases and limits.

| Neutral-model item | Coverage |
|---|---|
| Outline | read |
| Cutouts | read |
| Thickness | read |
| Stack | read |
| Track | read |
| TrackArc | noted |
| Via | read |
| Pad | read |
| PolygonPad | read |
| Region | read |
| Pours | read |
| Holes | read |
| Slots | read |
| Mask | read |
| Paste | noted |
| Silkscreen | read |
| Courtyards | noted |
| Components | read |
| Nets | read |
| Text | read |
| Dimensions | noted |
