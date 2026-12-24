# Eagle / Fusion to Circuit JSON: every element and field

We read the board (E), turn it into the neutral document (N), and write Circuit JSON (W).
The reader's limits are in [Eagle support](../support/eagle.md), and the writer's in
[the writer notes](tscircuit-writer.md). The other direction from tscircuit is
[here](tscircuit-to-kicad.md).

| Short name | File |
|---|---|
| L | `crates/eagle-brd/src/lib.rs` |
| C | `crates/eagle-brd/src/copper.rs` |
| P | `crates/eagle-brd/src/pour.rs` |
| R | `crates/eagle-brd/src/rules.rs` |
| D | `crates/eagle-brd/src/dimensions.rs` |
| M | `crates/eagle-brd/src/mask.rs` |
| S | `crates/eagle-brd/src/silk.rs` |
| LA | `crates/eagle-brd/src/layers.rs` |
| N | `crates/board-neutral/src/lib.rs` |
| NC, NM, NP, NPA, NS | `crates/board-neutral/src/` `classes.rs`, `mask.rs`, `pours.rs`, `paste.rs`, `stackup.rs` |
| W | `board-format/crates/dutchman-board-format-tscircuit/src/lib.rs` |
| WA, WB, WD, WE, WM, WPA, WPL, WS, WSI, WSP, WSU | `board-format/crates/dutchman-board-format-tscircuit/src/` `areas.rs`, `beyond.rs`, `drawings.rs`, `envelope.rs`, `mask.rs`, `parts.rs`, `plated.rs`, `shapes.rs`, `silk.rs`, `spans.rs`, `surface.rs` |

"No note" marks what is left out without one.

## Copper and nets

| Element and fields | Read | Neutral document | Circuit JSON | Left out, and the note |
|---|---|---|---|---|
| `signal` `name` | C | Net | `source_net`, `source_trace`, W | A signal with no copper and no connected pad gets no net. No note |
| `signal` `class` | L, R | Net class, NC | - | Class note of the writer |
| `signal` `airwireshidden` | - | - | - | Editor setting. No note |
| `wire` `x1`, `y1`, `x2`, `y2`, `width`, `layer` | C | Route | `pcb_trace` wire points, W | Unstacked layer: reader note. Zero length: written as a filled circle of the width, with a note |
| `wire` `curve` | C | Route arc | Chords within 0.0001 mm, W | `geometry.approximated` |
| `wire` `cap` | - | - | - | Ends are round; Circuit JSON has no field. No note |
| `contactref` `element`, `pad` | C | Pad net | `source_port`, `pcb_port`, W | A pad in two signals has no net: reader warning |
| `via` `x`, `y`, `drill`, `diameter` | C | Via | `pcb_via`, W | Ring rules and sizes that differ on inner layers: reader notes |
| `via` `extent` | C | Via span | `topmost_drill_layer`, `bottommost_drill_layer`, WS | Span outside the stack: reader note |
| `via` `shape` | C | Round | Round | Reader warning |
| `via` `alwaysstop` | - | - | - | Not read; `mlViaStopLimit` alone decides the mask. No note. The CAM files of our board f13 show no opening for such vias |
| `smd` `x`, `y`, `dx`, `dy`, `roundness`, `rot`, `layer`, `name` | C | Pad | `pcb_smtpad` `rotated_rect` with `corner_radius`, WSU | Unstacked layer: reader note |
| `pad` `x`, `y`, `drill`, `diameter`, `name`, `rot`, `shape` `round`, `square`, `long` | C | Plated pad on all copper | `pcb_plated_hole`, WPL | A missing diameter is approximated: reader note |
| `pad` `shape="octagon"` | C | Polygon pad | `hole_with_polygon_pad`, WPL | - |
| `pad` `shape="offset"` | C | - | - | "unsupported pad shape" |
| `pad` `first`, and `thermals` of `pad` and `smd` | - | - | - | No note; pour connections are solid and noted at the pour |
| `smd` `stop`, `pad` `stop` | C | Tenting | `is_covered_with_solder_mask`, WSU | A tented plated hole has no field: writer note |
| `smd` `cream` | C | No paste | No `pcb_solder_paste` | - |

## Copper areas, outline, and holes

| Element and fields | Read | Neutral document | Circuit JSON | Left out, and the note |
|---|---|---|---|---|
| `polygon` in a signal, `vertex` `x`, `y`, `curve`, `layer`, `width` | P | Zone with computed fill, NP | `pcb_copper_pour`, WA | The zone's boundary and rules: `target.intent_flattened` |
| `polygon` `isolate`, `rank`, `orphans` | P | Applied to the fill; rules of the zone | The fill only | Reader notes and the same writer note |
| `polygon` `thermals`, `spacing`, `pour="hatch"` | P | Solid fill | Solid fill | Reader warnings |
| `polygon` `pour="cutout"` | P | - | - | Reader note |
| `wire`, `rectangle`, `polygon`, `circle` on copper, outside a signal or in a package | C, S | Drawing on a copper layer, on no net; in a package it moves, turns, and is mirrored with its part | A line or arc: `pcb_trace` without a source trace. A filled shape: `pcb_copper_pour` without a net. A `polygon` with a width is both, W, WA | A filled shape belongs to no part in Circuit JSON: writer note. Unstacked layer: reader note |
| `polygon` `pour="cutout"` on copper, outside a signal or in a package | C, S | - | - | Reader note: it cuts out a pour and is no copper |
| `wire` on layer 20 | L | Outline and cutouts | `pcb_board` `outline`, `pcb_cutout`, W | Arcs as chords: `geometry.approximated`. Open chains and extra panel contours: reader notes |
| `circle` on layer 20 | L | Cutout | `pcb_cutout` `circle`, W | Outside the outline: reader note |
| `hole` `x`, `y`, `drill` | C | Unplated pad | `pcb_hole`, WA | Invalid: reader note |

## Parts

| Element and fields | Read | Neutral document | Circuit JSON | Left out, and the note |
|---|---|---|---|---|
| `element` `name` | C | Designator | `source_component` `name`, W | Repeated names: reader and converter notes |
| `element` `value` | C | Value | `display_value`, WPA | No kind of part is guessed |
| `element` `x`, `y`, `rot` | C | Placement and side | `pcb_component` `center`, `rotation`, `layer`, W | - |
| `element` `package`; `package` `name` | C | Footprint name | `metadata.kicad_footprint.footprintName`, WPA | Over 256 bytes: writer note |
| `element` `library`, `library_urn`; `library` `name` | C | - | - | Used to find the package. No note |
| `element` `locked` | C | The part's lock | - | Writer note. A value other than `yes` and `no`: "attributes not interpreted" |
| Other `element` fields | C | - | - | "attributes not interpreted" |
| `attribute` `NAME`, `VALUE` of a part | C, S | Text | `pcb_silkscreen_text`, W | - |
| Other `attribute` `name` and `value` of a part | C, S | A data field of the part (`properties`), and text where shown | `manufacturer_part_number` from `MANUFACTURER_PART_NUMBER` or `MPN`; the text where shown | Writer note for every other field |
| `description` | - | - | - | Counted as omitted |
| `package3d`, `packageinstance`, `package3d_urn` | C | - | - | Cloud or missing 3D package notes |
| `variantdefs` | L | - | - | The empty container has no design data |

## Texts, drawings, and dimensions

| Element and fields | Read | Neutral document | Circuit JSON | Left out, and the note |
|---|---|---|---|---|
| `text` `x`, `y`, `size`, `rot`, `align`, content, on silkscreen or copper | S | Text | `pcb_silkscreen_text`, `pcb_copper_text`, W | Inner copper has no side: writer note |
| `text` `ratio`, `font` | S | Stroke font and width | Circuit JSON's own font | Reader substitution note and writer field notes. `fixed` font: reader note |
| `text` `distance` | - | - | - | Line spacing. No note |
| `wire`, `rectangle`, `polygon`, `circle` on 21, 22, 25 to 28 | S | Silkscreen drawing | `pcb_silkscreen_*`, WSI | A turned rectangle: reader note |
| Drawings and texts on 51, 52 | S, LA | Assembly drawing | `pcb_fabrication_note_*`, WD | What no element holds: counted writer notes |
| Shapes on 29, 30 | S | Mask opening | Only a pour's `covered_with_solder_mask` | Other openings: writer note |
| Shapes on 31, 32 | S | Paste drawing | - | Writer note |
| Drawings and texts on 47 to 49 and above 52 | S, LA | Mechanical layer of the same name | `pcb_note_*` with the layer's name, top or bottom | A layer without a side: writer note |
| Keepout and restrict layers (39 to 43), Milling, and other layers | S | - | - | Reader notes |
| `dimension` without `dtype` on level or upright ends | D | Lines and text on its layer, and the record that KiCad's writer reads | `pcb_note_*` or `pcb_silkscreen_*`, as other drawings of the layer | Reader notes: no longer follows the board; arrows and decimals are ours |
| Other `dimension` | D | - | - | Reader note with the reference points and the reason; no line, arrow, or label is kept |

## Layers, stack, and rules

| Element and fields | Read | Neutral document | Circuit JSON | Left out, and the note |
|---|---|---|---|---|
| `layer` `number`, `name`, `active` | L, LA | Layers | `top`, `inner1`, up to `bottom`; `num_layers` | Layer names: writer notes. More than eight inner layers: WB |
| `layer` `color`, `fill`, `visible` | LA | - | - | Editor settings. No note |
| `layerSetup`, `mtCopper`, `mtIsolate` | L | Stack and thickness, NS | `pcb_board` `thickness` | Each sheet's fields: writer notes, WE. Missing thickness: 1.6 mm with a reader note |
| `md*` clearances, `mdCopperDimension` | R | Design rules | - | Writer notes |
| `rvViaOuter`, `rlMinViaOuter`, and `rlMaxViaOuter`, and the three inner ones | C | Via size | `outer_diameter` | - |
| `psElongationLong` | C | Long pad length | Pad width | - |
| `mvStopFrame`, `mlMinStopFrame`, `mlMaxStopFrame` | M | Mask expansion, NM | `soldermask_margin` | Unequal or missing bounds: reader note. A via has no margin field: writer note |
| `mlViaStopLimit` | M | Via tenting | `tented_on_top`, `tented_on_bottom` | Missing: reader note |
| `mvCreamFrame`, `mlMinCreamFrame`, `mlMaxCreamFrame` | M | Paste margin when both bounds are 0, NPA | `pcb_solder_paste` | Otherwise a drawing and a reader note |
| Other design rules | L | - | - | "Design rules not represented" |
| `class` `name`, `width`, `drill`, `clearance` | L, R | Net classes, NC | - | Reader note for values, writer note for classes |
| `grid`, `settings`, `compatibility` (before `board`) | - | - | - | No design data. No note |
| `autorouter` `pass` | L | - | - | Counted as omitted |

## Checked

[The test](../../crates/dutchman-electronics/tests/eagle_tscircuit.rs) writes six of our CC0
Fusion boards and reads them back. It compares pads, tracks, vias, holes, nets, pour extents,
parts, and silkscreen text anchors in both directions, within 0.001 mm.
The same file has a test for copper outside signals, on one of those boards with shapes added.
