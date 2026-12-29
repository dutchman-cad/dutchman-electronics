# tscircuit (Circuit JSON) to KiCad: every PCB element and field

A `convert` reads the file with `CircuitJson::read_design` (R), turns the
board into the neutral document, and writes KiCad. The element and field names are those of
`third_party/circuit-json`. Each cell names the file where the step happens. "-" means
that the step does not happen.

Every `pcb_*` element that `third_party/circuit-json` defines is read. "Counted, L" is a field that a
note counts by its name, because the board model has no place for it. The hostile cases for every
element (a field left out, a field of a wrong kind, long lists, IDs that point at each other, and
numbers that are not finite) are in `crates/tscircuit-json/tests/hostile_elements.rs`.

| Short name | File |
|---|---|
| R | `crates/tscircuit-json/src/lib.rs` |
| D | `crates/tscircuit-json/src/design.rs` |
| O | `crates/tscircuit-json/src/courtyard.rs` |
| KO | `crates/tscircuit-json/src/keepout.rs` |
| LA | `crates/tscircuit-json/src/layered.rs` |
| NE | `crates/tscircuit-json/src/nets.rs` |
| L | `crates/tscircuit-json/src/loss.rs` |
| V | `crates/tscircuit-json/src/via_span.rs` |
| N | `crates/board-neutral/src/lib.rs` |
| NK | `crates/board-neutral/src/keepouts.rs` |
| K | `board-format/crates/dutchman-board-format-kicad/src/lib.rs` |
| A | `board-format/crates/dutchman-board-format-kicad/src/annotations.rs` |
| P | `board-format/crates/dutchman-board-format-kicad/src/pad_shapes.rs` |
| C | `board-format/crates/dutchman-board-format-kicad/src/copper_areas.rs` |
| FI | `board-format/crates/dutchman-board-format-kicad/src/fit.rs` |

## pcb_board

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `outline`, or `center`, `width`, `height` | R | N | Edge.Cuts, K | - |
| `thickness` | R | N | `general` thickness, K | No physical stack: the layers have no stated thickness (writer note) |
| `num_layers` | R | N | Layer table, K | When absent: 4 if an element names an inner layer, else 2, with a note. KiCad needs an even count from 2 to 32 |
| `default_via_tented_on_top`, `_bottom` | R | N | Via tenting, K | - |
| `default_via_plugged` | R | N | `plugging` of each via on both sides, K | - |
| `solder_mask_color`, `silkscreen_color` | R | N | - | The appearance is noted where the document cannot hold it |
| `material` | R | - | - | Noted: `fr4` is what a file without the field means; `fr1` and `flex` are lost |
| `default_nominal_trace_width` | R | A track width rule for all objects with only a preferred width, N | - | A note at `rules/ID/constraint/preferred`: the board settings we write for KiCad hold only the smallest width. Circuit JSON output keeps the field |
| `is_via_in_pad_allowed`, `allow_blind_and_buried_vias`, `position_mode` | - | - | - | counted, L. The board model has no field for them |
| the `min_*` limits | - | - | - | counted, L: see Unsourced |
| `pcb_panel_id`, `carrier_pcb_board_id`, `subcircuit_id`, `is_subcircuit`, `is_mounted_to_carrier_board`, `anchor_position`, `anchor_alignment`, `display_offset_x`, `display_offset_y`, `shape` | R | - | - | Used to choose the board, or layout data of the editor; the outline is already placed |

Tests: `crates/dutchman-electronics/tests/circuit_json_board.rs`.

## pcb_component, source_component, cad_component

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `source_component_id` to `name` | R | N | `Reference`, A | A part without a named source component is noted |
| `center`, `rotation`, `layer` | R | N | Footprint `at` and layer, K | - |
| `display_value`, `display_resistance`, `display_capacitance`, `display_inductance` | R | N | `Value`, A | More than 256 bytes: omitted with a note |
| `footprinter_string`, else `metadata.kicad_footprint.footprintName` | R | N | Footprint name, K | Other `kicad_footprint` metadata is counted, L |
| `do_not_place` | R | N | `dnp`, FI | On other elements: counted |
| `ftype` | R | N | Attributes of the part, FI | - |
| CAD model links, `position`, `rotation`, `model_*` | R | Models of the part | Model files, K | Unsupported models are noted |
| `footprint_origin`, `pin1_location`, `supplier_pin1_location_map`, `cable_insertion_center`, `insertion_direction`, `is_allowed_to_be_off_board`, `obstructs_within_bounds`, `manufacturer_part_number`, `supplier_part_numbers` | - | - | - | counted, L |
| `width`, `height` | - | - | - | The bounds of the other elements of the part; nothing is drawn from them |

Tests: `crates/dutchman-electronics/tests/circuit_json_parts.rs`.

## pcb_port, source_net, source_trace, source_port

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `pcb_port_id`, `source_port_id` | NE | - | Net of the pad | A pad without one net name gets a note |
| `source_net.name` | NE | N | `(net ...)`, K | - |
| `connected_source_port_ids`, `connected_source_net_ids` | NE | N | `(net ...)` | Traces that share a port or a net are one net. A trace that names two nets, or a net ID the file lacks, has no net and gets a note; the other traces of those nets keep their names |
| `display_name`, `name`, `source_trace_id` | NE | N | `(net ...)` | The name of a connection without a source net, in this order |
| `pcb_port`: `x`, `y`, `layers`, `is_board_pinout` | - | - | - | The place of the port; its pad has its own. No copper is drawn from a port |
| every other field | - | - | - | Source data, counted by element type (L) |

Tests: `crates/dutchman-electronics/tests/circuit_json_nets.rs`.

## pcb_smtpad

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `shape` circle, rect, rotated_rect, polygon; `x`, `y`, `radius`, `width`, `height`, `points`, `ccw_rotation`, `rect_border_radius`, `corner_radius` | R | N | P | An unusable field omits the pad, with a count |
| `shape` pill, rotated_pill; `radius` | R | N | `oval`, or `roundrect` when the radius is below half the short side | - |
| `layer` | R | N | P | - |
| `pcb_port_id`, `pcb_component_id` | NE | N | Net and footprint | - |
| `is_covered_with_solder_mask`, `soldermask_margin`, and per-side margins | R | N | P | Uneven margins are mask drawings |

Tests: `crates/dutchman-electronics/tests/circuit_json_surface_pads.rs`.

## pcb_plated_hole

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `shape`, hole, and pad sizes, `x`, `y`, offsets, rotations, `pad_outline` | R | N | P | Oval shapes are pill contours, with a note |
| `layers` | R | N | Every copper layer | A list without an outer layer gets a note |
| `is_covered_with_solder_mask`, `soldermask_margin` | R | N | P | - |
| `pcb_smtpad` elements over the hole, with its `pcb_port_id` and part, or its number and part when it has no port | LA | N | One pad with a shape for each layer, P | Design read only. Only where each surface pad holds all the copper of the hole's pad. A surface pad with paste, or whose mask covers what the hole leaves open, stays apart, with a note that names the pad |

Tests: `crates/dutchman-electronics/tests/circuit_json_plated_holes.rs`, `crates/dutchman-electronics/tests/circuit_json_layered_pads.rs`.

## pcb_hole

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `hole_shape` circle, oval, pill, rotated_pill; sizes, `x`, `y`, `ccw_rotation` | D | N | `np_thru_hole` pad | - |
| `hole_shape` square, rect | R | N | Edge.Cuts cutout | A router makes it, so it is not a drill |
| mask fields | R | N | Mask opening | - |
| `pcb_component_id` | D | N | Footprint of the part | A square or rectangular hole is an edge of the board, which belongs to no part |

Tests: `crates/dutchman-electronics/tests/circuit_json_holes.rs`.

## pcb_cutout

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `shape` rect, circle, and polygon with their sizes | R | N | Edge.Cuts | - |
| `shape` path: `route`, `slot_width`, `slot_length`, `space_between_slots`, `slot_corner_radius` | - | - | - | Omitted with a note, R: see Unsourced |
| `pcb_component_id` | - | - | - | Not read: an edge of the board belongs to no part |

Tests: `crates/dutchman-electronics/tests/circuit_json_holes.rs`.

## pcb_via

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `x`, `y`, `outer_diameter`, `hole_diameter` | R | N | `via`, K | Absent sizes are the defaults of the definitions, 0.6 and 0.25 mm |
| `topmost_drill_layer`, `bottommost_drill_layer`, `through_hole` | V | N | `layers`, `blind`, K | A pair that names no span is noted |
| `layers`, `from_layer`, `to_layer` | - | - | - | The span comes from the drill layer pair above; our own through vias carry these too |
| `is_tented`, `tented_on_top`, `tented_on_bottom` | R | N | Tenting | - |
| `source_net_id`, `source_trace_id`, `pcb_trace_id`, `pcb_port_ids` | NE | N | `(net ...)` | - |
| `net_is_assignable`, `net_assigned`, `subcircuit_connectivity_map_key` | - | - | - | Autorouter data |

Tests: `crates/dutchman-electronics/tests/circuit_json_traces.rs`.

## pcb_trace

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `route` wire points: `x`, `y`, `width`, `layer` | R | N | `segment`, K | A point on no layer of the board is noted |
| via points: sizes, `from_layer`, `to_layer`, tenting | R | N | `via`, through | The route goes on on `to_layer` |
| through_pad points: `start`, `end`, `width`, `start_layer`, `end_layer` | R | N | `segment` | - |
| `start_width`, `end_width`, `width_interpolation_mode` | R | N | `segment` of one width | A taper is noted |
| `source_trace_id` | NE | N | `(net ...)` | - |
| `copper_pour_id`, `is_inside_copper_pour`, `should_round_corners`, `route_thickness_mode`, `trace_length`, `highlight_color`, `is_antenna_trace`, `route_order_index` | - | - | - | Editor and router data |

Tests: `crates/dutchman-electronics/tests/circuit_json_traces.rs`.

## pcb_copper_pour

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `shape` rect, polygon, brep (with `bulge` and `inner_rings`), `rotation` | R | N | Filled polygon on copper, C | An info note says it is fixed copper: there are no fill settings, and we make up none |
| `layer`, `source_net_id`, `source_trace_id` | R | N | Layer and `(net ...)` | - |
| `covered_with_solder_mask` | R | N | Mask opening of an uncovered pour | - |

Tests: `crates/dutchman-electronics/tests/circuit_json_pours.rs`.

## pcb_silkscreen_line, path, rect, circle

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| ends, `route`, center, sizes, `corner_radius`, `stroke_width`, `is_filled`, `has_stroke`, `is_stroke_dashed`, rotation, `layer` | R | N | `F.SilkS` or `B.SilkS`, A | Dashed strokes are solid, with a note |

## pcb_silkscreen_text

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `text`, `anchor_position`, `anchor_alignment`, `font_size`, `ccw_rotation`, `is_mirrored`, `layer` | R | N | Pen strokes on silkscreen, A | A character without a glyph is noted |
| `is_knockout` | D | N | A text with `knockout`, A | Design read only. The text stays a text, so KiCad draws it in its own letters, with a note. Its height is that of its capitals, 0.677974 of `font_size`. The lines of a text of several lines stand as far apart as KiCad puts them, with a note. A plain read draws the letters as plain ink, with a note, R |
| `knockout_padding` | - | - | - | Noted as omitted: the board model has no padding for each side, and KiCad makes the box itself |

Tests, with the lines, paths, rectangles, and circles above:
`crates/dutchman-electronics/tests/circuit_json_silkscreen.rs`.

## pcb_courtyard_rect, circle, outline, polygon

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| sizes, `outline`, `points`, `ccw_rotation`, `layer`, `pcb_component_id` | O | N | `F.CrtYd` or `B.CrtYd`; open pieces on Fab, A | Design read only. A plain read counts them as left out |
| `color` | - | - | - | Not read: KiCad has one color for each layer |

Tests: `crates/dutchman-electronics/tests/circuit_json_courtyards.rs`.

## pcb_fabrication_note_path, rect, text; pcb_note_line, path, rect, text

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| ends, `route`, center, sizes, `stroke_width`, `is_filled`, `has_stroke`, dashes | D | N | Fabrication notes on `F.Fab` and `B.Fab` | Notes go on a layer of their own that KiCad has no place for: the writer notes each |
| `text`, `anchor_position`, `anchor_alignment`, `font_size`, `ccw_rotation`, `is_mirrored_from_top_view` | D | N | Pen strokes | - |
| `color` | D | - | - | Noted |
| `name`, and `text` of a note line, path, or rect | - | - | - | Labels of the editor |

Tests: `crates/dutchman-electronics/tests/circuit_json_notes.rs`.

## pcb_solder_paste

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| an opening on its `pcb_smtpad_id` with the pad's center, shape, and turn | D | N | `solder_paste_margin`, P | Design read only |
| any other opening: circle, rect, rotated_rect, pill, rotated_pill, oval, polygon with `holes` | D | N | Filled polygon on `F.Paste` or `B.Paste` | Oval is a pill, with a note |
| a pad with no opening, in a file that has openings | D | N | No paste layer on the pad | A file without any opening: the writer notes that paste is unknown |

Tests: `crates/dutchman-electronics/tests/circuit_json_paste.rs`.

## pcb_copper_text

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| the fields of silkscreen text, on a copper layer | D | N | Lines on the copper layer, without a net | Design read only. Knockout is noted and omitted |

Tests: `crates/dutchman-electronics/tests/circuit_json_copper_text.rs`.

## pcb_keepout

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `shape` rect, circle; `center`, `width`, `height`, `radius`, `layers` | KO | NK | Rule area, C | - |
| `warning_only`, `allow_traces`, `allow_placements` | KO | NK | Rules of the area, C | - |
| `shape` outline; `outline`, `stroke_width` | - | - | - | Omitted with a note: see Unsourced |
| `pcb_component_id` | KO | NK | Rule area inside the footprint of the part, C | An ID that names no part with a name is noted |
| `description` | KO | NK | `(name ...)` of the rule area, C | One that is not text is noted |
| `excluded_pcb_component_ids` | KO | - | - | Noted as omitted: the board model has no exceptions for parts |

Tests: `crates/dutchman-electronics/tests/circuit_json_keepouts.rs`.

## Other elements

Every other `pcb_*` element is counted as omitted by its type (R): `pcb_panel`, `pcb_group`,
`pcb_silkscreen_graphic`, `pcb_silkscreen_triangle`, and any newer one. `pcb_courtyard_pill` is
counted with the courtyards that cannot be used. No definition of these is vendored, so we do not
know their fields.
`pcb_group_id`, `subcircuit_id`, and `pcb_panel_id` of any element group the drawing in the editor
and are not read; `pcb_panel_id` and `pcb_board_id` only choose the board.
`schematic_*` and `source_*` elements are counted by type as data the board does not keep.

## Unsourced

- A `path` cutout: the definitions give the path and the slot sizes, not how ends and joints look.
- An `outline` keepout: the definitions do not say whether it is the area inside or the stroked line.
- A `pcb_courtyard_pill`: no definition is vendored, so it is counted as omitted.
- `pcb_silkscreen_oval` and `pcb_silkscreen_pill`: read as pills. No definition is vendored and no board
  of ours has one, so nothing more is read from them.
- The `min_*` limits of a board: `pcb_board.ts` takes them from `manufacturing_drc_properties`, which
  is not vendored, so we do not know what each one measures.
- The size of the box of a knockout text: `knockout_padding` is around the text, and the definitions
  do not say whether around its ink or its line box.
- KiCad's paste margin ratio is used only when an opening scales both sides of its pad alike.
