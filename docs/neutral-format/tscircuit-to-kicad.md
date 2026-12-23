# tscircuit (Circuit JSON) to KiCad: every PCB element and field

A `convert` reads the file with `CircuitJson::read_design` (R:163), turns the
board into the neutral document, and writes KiCad. The element and field names are those of
`third_party/circuit-json`. Each cell gives the file and line where the step happens. "-" means
that the step does not happen.

| Short name | File |
|---|---|
| R | `crates/tscircuit-json/src/lib.rs` |
| D | `crates/tscircuit-json/src/design.rs` |
| O | `crates/tscircuit-json/src/courtyard.rs` |
| KO | `crates/tscircuit-json/src/keepout.rs` |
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
| `outline`, or `center`, `width`, `height` | R:588 | N:860 | Edge.Cuts, K:1191 | - |
| `thickness` | R:604 | N:932 | `general` thickness, K:382 | No physical stack: the layers have no stated thickness (writer note) |
| `num_layers` | R:605 | N:889 | Layer table, K:252 | When absent: 4 if an element names an inner layer, else 2, with a note. KiCad needs an even count from 2 to 32 |
| `default_via_tented_on_top`, `_bottom` | R:1520 | N:227 | Via tenting, K:805 | - |
| `default_via_plugged` | R:759 | N:227 | - | The writer notes what it cannot hold |
| `solder_mask_color`, `silkscreen_color` | R:2572 | N:1313 | - | The appearance is noted where the document cannot hold it |
| `material` | R:701 | - | - | Info note |
| `default_nominal_trace_width`, `is_via_in_pad_allowed`, `allow_blind_and_buried_vias`, `position_mode` | - | - | - | counted, L:23 |
| `pcb_panel_id`, `carrier_pcb_board_id`, `subcircuit_id`, `is_subcircuit`, `is_mounted_to_carrier_board`, `anchor_position`, `anchor_alignment`, `display_offset_x`, `display_offset_y`, `shape` | R:233 | - | - | Used to choose the board, or layout data of the editor; the outline is already placed |

## pcb_component, source_component, cad_component

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `source_component_id` to `name` | R:717 | N:924 | `Reference`, A:478 | A part without a named source component is noted |
| `center`, `rotation`, `layer` | R:1054 | N:924 | Footprint `at` and layer, K:866 | - |
| `display_value`, `display_resistance`, `display_capacitance`, `display_inductance` | R:728 | N:924 | `Value`, A:490 | More than 256 bytes: omitted with a note |
| `footprinter_string`, else `metadata.kicad_footprint.footprintName` | R:741 | N:406 | Footprint name, K:866 | Other `kicad_footprint` metadata is counted, L:64 |
| `do_not_place` | R:1097 | N:555 | `dnp`, FI:150 | On other elements: counted |
| `ftype` | R:724 | N:555 | Attributes of the part, FI:150 | - |
| CAD model links, `position`, `rotation`, `model_*` | R:1207 | Models of the part | Model files, K:885 | Unsupported models are noted |
| `footprint_origin`, `pin1_location`, `supplier_pin1_location_map`, `cable_insertion_center`, `insertion_direction`, `is_allowed_to_be_off_board`, `obstructs_within_bounds`, `manufacturer_part_number`, `supplier_part_numbers` | - | - | - | counted, L:23 |
| `width`, `height` | - | - | - | The bounds of the other elements of the part; nothing is drawn from them |

## pcb_port, source_net, source_trace, source_port

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `pcb_port_id`, `source_port_id` | NE:203 | - | Net of the pad | A pad without one net name gets a note |
| `source_net.name` | NE:136 | N:1054 | `(net ...)`, K:561 | - |
| `connected_source_port_ids`, `connected_source_net_ids` | NE:149 | N:1054 | `(net ...)` | Traces that share a port or a net are one net. Two net names, or a net ID the file lacks: no net, with a note |
| `display_name`, `name`, `source_trace_id` | NE:178 | N:1054 | `(net ...)` | The name of a connection without a source net, in this order |
| every other field | - | - | - | Source data, counted by element type (L:7) |

## pcb_smtpad

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `shape` circle, rect, rotated_rect, polygon; `x`, `y`, `radius`, `width`, `height`, `points`, `ccw_rotation`, `rect_border_radius`, `corner_radius` | R:2346 | N:349 | P:254 | An unusable field omits the pad, with a count |
| `shape` pill, rotated_pill; `radius` | R:2397 | N:349 | `oval`, or `roundrect` when the radius is below half the short side | - |
| `layer` | R:1804 | N:349 | P:254 | - |
| `pcb_port_id`, `pcb_component_id` | NE:234 | N:349 | Net and footprint | - |
| `is_covered_with_solder_mask`, `soldermask_margin`, and per-side margins | R:2281 | N:349 | P:254 | Uneven margins are mask drawings |

## pcb_plated_hole

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `shape`, hole, and pad sizes, `x`, `y`, offsets, rotations, `pad_outline` | R:2088 | N:349 | P:254 | Oval shapes are pill contours, with a note |
| `layers` | R:882 | N:349 | Every copper layer | A list without an outer layer gets a note |
| `is_covered_with_solder_mask`, `soldermask_margin` | R:868 | N:349 | P:254 | - |

## pcb_hole

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `hole_shape` circle, oval, pill, rotated_pill; sizes, `x`, `y`, `ccw_rotation` | D:106 | N:349 | `np_thru_hole` pad | - |
| `hole_shape` square, rect | R:1471 | N:860 | Edge.Cuts cutout | A router makes it, so it is not a drill |
| mask fields | R:1502 | N:1228 | Mask opening | - |

## pcb_cutout

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `shape` rect, circle, and polygon with their sizes | R:1532 | N:860 | Edge.Cuts | - |
| `shape` path: `route`, `slot_width`, `slot_length`, `space_between_slots`, `slot_corner_radius` | - | - | - | Omitted with a note, R:864: see Unsourced |

## pcb_via

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `x`, `y`, `outer_diameter`, `hole_diameter` | R:2437 | N:227 | `via`, K:805 | Absent sizes are the defaults of the definitions, 0.6 and 0.25 mm |
| `topmost_drill_layer`, `bottommost_drill_layer`, `through_hole` | V:13 | N:227 | `layers`, `blind`, K:663 | A pair that names no span is noted |
| `layers`, `from_layer`, `to_layer` | - | - | - | The span comes from the drill layer pair above; our own through vias carry these too |
| `is_tented`, `tented_on_top`, `tented_on_bottom` | R:1520 | N:227 | Tenting | - |
| `source_net_id`, `source_trace_id`, `pcb_trace_id`, `pcb_port_ids` | NE:234 | N:1054 | `(net ...)` | - |
| `net_is_assignable`, `net_assigned`, `subcircuit_connectivity_map_key` | - | - | - | Autorouter data |

## pcb_trace

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `route` wire points: `x`, `y`, `width`, `layer` | R:2457 | N:1041 | `segment`, K:564 | A point on no layer of the board is noted |
| via points: sizes, `from_layer`, `to_layer`, tenting | R:2488 | N:227 | `via`, through | The route goes on on `to_layer` |
| through_pad points: `start`, `end`, `width`, `start_layer`, `end_layer` | R:2513 | N:1041 | `segment` | - |
| `start_width`, `end_width`, `width_interpolation_mode` | R:2534 | N:1041 | `segment` of one width | A taper is noted |
| `source_trace_id` | NE:217 | N:1054 | `(net ...)` | - |
| `copper_pour_id`, `is_inside_copper_pour`, `should_round_corners`, `route_thickness_mode`, `trace_length`, `highlight_color`, `is_antenna_trace`, `route_order_index` | - | - | - | Editor and router data |

## pcb_copper_pour

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `shape` rect, polygon, brep (with `bulge` and `inner_rings`), `rotation` | R:1999 | N:1145 | Filled polygon on copper, C:219 | An info note says it is fixed copper: there are no fill settings, and we make up none |
| `layer`, `source_net_id`, `source_trace_id` | R:955 | N:1145 | Layer and `(net ...)` | - |
| `covered_with_solder_mask` | R:955 | N:1228 | Mask opening of an uncovered pour | - |

## pcb_silkscreen_line, path, rect, circle

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| ends, `route`, center, sizes, `corner_radius`, `stroke_width`, `is_filled`, `has_stroke`, `is_stroke_dashed`, rotation, `layer` | R:1869 | N:935 | `F.SilkS` or `B.SilkS`, A:701 | Dashed strokes are solid, with a note |

## pcb_silkscreen_text

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `text`, `anchor_position`, `anchor_alignment`, `font_size`, `ccw_rotation`, `is_mirrored`, `layer` | R:1611 | N:935 | Pen strokes on silkscreen, A:701 | A character without a glyph is noted |
| `is_knockout`, `knockout_padding` | R:985 | - | - | A knockout text is noted and left out |

## pcb_courtyard_rect, circle, outline, polygon

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| sizes, `outline`, `points`, `ccw_rotation`, `layer`, `pcb_component_id` | O:40 | N:935 | `F.CrtYd` or `B.CrtYd`; open pieces on Fab, A:720 | Design read only. A plain read counts them as left out |
| `color` | - | - | - | Not read: KiCad has one color for each layer |

## pcb_fabrication_note_path, rect, text; pcb_note_line, path, rect, text

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| ends, `route`, center, sizes, `stroke_width`, `is_filled`, `has_stroke`, dashes | D:364 | N:935 | Fabrication notes on `F.Fab` and `B.Fab` | Notes go on a layer of their own that KiCad has no place for: the writer notes each |
| `text`, `anchor_position`, `anchor_alignment`, `font_size`, `ccw_rotation`, `is_mirrored_from_top_view` | D:335 | N:935 | Pen strokes | - |
| `color` | D:386 | - | - | Noted |
| `name`, and `text` of a note line, path, or rect | - | - | - | Labels of the editor |

## pcb_solder_paste

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| an opening on its `pcb_smtpad_id` with the pad's center, shape, and turn | D:207 | N:1038 | `solder_paste_margin`, P:2109 | Design read only |
| any other opening: circle, rect, rotated_rect, pill, rotated_pill, oval, polygon with `holes` | D:254 | N:935 | Filled polygon on `F.Paste` or `B.Paste` | Oval is a pill, with a note |
| a pad with no opening, in a file that has openings | D:96 | N:1038 | No paste layer on the pad | A file without any opening: the writer notes that paste is unknown |

## pcb_copper_text

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| the fields of silkscreen text, on a copper layer | D:315 | N:935 | Lines on the copper layer, without a net | Design read only. Knockout is noted and omitted |

## pcb_keepout

| Fields | Read | Neutral document | KiCad | Noted or not read |
|---|---|---|---|---|
| `shape` rect, circle; `center`, `width`, `height`, `radius`, `layers` | KO:19 | NK:15 | Rule area, C:889 | - |
| `warning_only`, `allow_traces`, `allow_placements` | KO:54 | NK:21 | Rules of the area, C:857 | - |
| `shape` outline; `outline`, `stroke_width` | - | - | - | Omitted with a note: see Unsourced |
| `excluded_pcb_component_ids` | KO:47 | - | - | Noted as omitted |

## Other elements

Every other `pcb_*` element is counted as omitted by its type (R:1142).
`schematic_*` and `source_*` elements are counted by type as data the board does not keep.

## Unsourced

- A `path` cutout: the definitions give the path and the slot sizes, not how ends and joints look.
- An `outline` keepout: the definitions do not say whether it is the area inside or the stroked line.
- A `pcb_courtyard_pill`: no definition is vendored, so it is counted as omitted.
- KiCad's paste margin ratio is used only when an opening scales both sides of its pad alike.
