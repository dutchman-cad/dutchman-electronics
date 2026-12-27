# LibrePCB reader plan

The crate `crates/librepcb` reads a LibrePCB project into the neutral board model. Every fact below is marked **observed** (a file of [sources.md](sources.md) shows it) or **to confirm** (no file does). The reader uses only observed facts. What is to confirm is left out or assumed, with a note.

## The project

- A project is a folder, or a ZIP archive named `.lppz` with the same files at its root (**observed**: `can2usb_v1.lppz`).
- `.librepcb-project` holds the file version as its one line: `0.1`, `1`, or `2`, also written `LIBREPCB-PROJECT2` in the newest project (**observed**). Any other version is refused.
- `boards/boards.lp` lists the boards: `(board "boards/default/board.lp")` (**observed**).
- `circuit/circuit.lp` holds the nets and the components; `library/dev/<id>/device.lp` and `library/pkg/<id>/package.lp` hold the devices and packages that the board uses (**observed**).
- `project/metadata.lp` holds the project's name, author, and version (**observed**).

Every `.lp` file is nested lists in parentheses. The first word of a list is its name. Values are bare words or quoted strings, in which `\n` is a line break, `\"` a quote, and `\\` a backslash (**observed**: the first two; the last follows from the second). Lengths are millimeters, turns are degrees, and Y is up (**observed**: `Gerber Test` against its Gerber files).

## Records

| Record | What it holds | Status | Read |
|---|---|---|---|
| `librepcb_board` / `name` | Board name | observed | yes |
| `layers (inner n)` | Number of inner copper layers: `top_cu`, `in1_cu` ... `bot_cu` | observed (0, 2, and 4) | yes |
| `thickness` | Board thickness; missing in 0.1 | observed | yes; 1.6 mm assumed in 0.1, with a note |
| Copper thickness, dielectrics | Not in the file | observed | assumed, with a note |
| `solder_resist`, `silkscreen` | Color words | observed (`green`, `white`) | yes, as words |
| `silkscreen_layers_top`, `_bot` | Which layers are printed | observed (`top_legend top_names`) | yes; in 0.1 the same two are assumed |
| `design_rules` | Mask, paste, and ring rules | observed | yes, where used below |
| `design_rule_check` | Limits of the design check | observed | noted |
| `grid`, `default_font`, `fabrication_output_settings`, `preferred_footprint_tags`, `default_trace_width` | Editor and export settings | observed | noted |
| `polygon` on `brd_outlines` | Board edge. In 0.1 also the cutouts | observed | yes |
| `polygon` on `brd_cutouts` | Cutouts, also from footprints | observed | yes |
| `polygon` on `brd_plated_cutouts` | Plated cutouts | observed | as plain cutouts, with a note |
| `polygon`, `circle` on other layers | Drawings | observed | copper, legend, mask, paste, and documentation |
| `vertex (position x y) (angle a)` | `a` is the arc from this vertex to the next one, counter-clockwise when positive | observed | yes |
| `device` | A placed part: `position`, `rotation`, `flip` (`mirror` in 0.1), 3D model, texts | observed | yes |
| `device` / `glue` | Glue the part | observed | noted |
| `netsegment` / `trace` | Straight track between two of `junction`, `via`, `pad`, and `device` + `pad` | observed | yes |
| `netsegment` / `via` | `position`, `size`, `drill`, `from`, `to`, `exposure`; `shape` in 0.1 | observed | yes; square and octagon as round, with a note |
| `netsegment` / `pad` | A pad on the board itself (version 2) | observed | yes |
| `plane` | Outline and settings of a pour; its filled copper is not in the file | observed | outline and settings, with a note |
| `zone` | Keepout: `no_copper`, `no_planes`, `no_exposure`, `no_devices` | names observed; their meaning is to confirm | read by their names, with a note; `no_exposure` noted. One in a footprint names its part |
| `plane` / `priority` | Of two overlapping planes on different nets, the one with the higher number keeps the shared area | observed (`Nested Planes` and its published fill, `BoardPlaneFragmentsBuilderTest/expected.lp`: every overlapping pair agrees) | yes |
| `hole` | Unplated hole: one vertex is round, more are a slot | observed | round and straight; bent slots noted |
| `stroke_text` | Text in a line font | observed | yes, with our own letters |
| `approved` | Accepted warnings | observed | no geometry, noted |

## Placement (observed)

A point `(x, y)` of a footprint goes to the board so: on a flipped part, `x` becomes `-x`; then the point is turned counter-clockwise by the part's `rotation`; then the part's `position` is added. In version 0.1 the stored turn of a mirrored part runs the other way: the same part has `(rotation -120.0) (mirror true)` in the `v0.1` project and `(rotation 120.0) (flip true)` in `v1`. Mirrored texts have the same change of sign.

Proof: the unplated hole at `(2.54, 2.54)` of the part at `(76, 60)`, turned 120 degrees and flipped, is drilled at `X75.070295 Y56.530295`. We also worked out the pad centers of the boards that publish Gerber files. On `brushless-controller` all 242 are flashed where we expect them, on `ESPmote_PCB` all 307, on `2.35_tft_display_breakout` all 62, and on `Gerber Test` all 30. `can2usb` and `desklift` agree except for a few whole parts, and the export of `My_first_project` is of another state of that board, so it proves nothing.

## Pads (observed)

- `side`: `top` or `bottom`, turned over with a flipped part. In 0.1 also `tht`: copper on every layer. From version 1 a pad with a `hole` has copper on every layer.
- `size w h`, then `shape`:
  - 0.1: `rect`, `round` (a circle, or an oval when the sides differ), `octagon`.
  - From 1: `roundrect` with `radius` from 0 to 1, a share of half the shorter side (`(size 2.0 1.0) (radius 0.5)` is drawn with corners of 0.25 mm); `octagon`; `custom` with an outline of its own.
  - An octagon's corners are cut by `s / 2 * (2 - sqrt(2))`, `s` being the shorter side: 2.0 by 1.0 has a corner at `(0.707107, 0.5)`. With a `radius`, its corners are rounded too: 2.5 by 1.3 with 0.5 has arcs of 0.325 mm.
- `hole`: a `diameter` and a path of vertices from the pad's center. A pad may have several.
- `stop_mask`: `auto` opens by the rule, a number opens by that much, `off` does not open. A pad with a hole opens on both sides.
- `solder_paste`: `auto` is by the rule, `off` is none. For a pad with a hole, `auto` puts the paste on the face opposite to `side`: on `Gerber Test` a pad with `side top` is in the bottom paste file on the part `D1`, and in the top one on the flipped `D2`. A setting in millimeters is **to confirm**, so it is left out, with a note.
- `pad_annular_ring (outer full) (inner full|auto)`: `full` is the pad's own shape. The shape that `auto` gives on inner layers is **to confirm**: no board with inner layers publishes its Gerber files. The reader keeps the full shape there, with a note.

## Rules (observed)

- `stopmask_clearance` and `solderpaste_clearance` are a `ratio`, a `min`, and a `max`. The value is the ratio of the shorter side, kept between the two. Paste shrinks by it: 2.0 by 1.0 with a ratio of 0.1 is a paste opening of 1.8 by 0.8. For the mask, all files but one have a ratio of 0.
- A via's `size auto` is the drill plus twice the `via_annular_ring` value, taken from the drill: a drill of 0.4 is 0.8 across, and one of 0.99 is 1.485.
- A via's `drill auto` is the net class's `default_via_drill_diameter`, and with `inherit` the board rule's.
- A via's `exposure auto` opens the mask by the rule, and a number by that much. `off`, and a via of 0.1, which has no such setting, depend on `stopmask_max_via_drill_diameter`. A drill no larger than it is covered. A larger drill is open: in 0.1 by the rule around the ring (`brushless-controller`), and with `off` by the rule around the drill (`Gerber Test`: size 2.0, drill 1.0, opening 1.2).

## Texts (observed)

- `position` is in board coordinates, also for the texts of a part. A part's record lists the texts it still has, so a text of the footprint that is not listed is not drawn.
- `height` is the height of a capital, from the middle of its lowest stroke to the middle of its highest. `align` with `bottom` stands the letters on the position.
- A mirrored text is mirrored first, then turned.
- With `auto_rotate true`, a text at 135, 180, or 270 degrees is drawn the other way up in the same box, and one at 0, 45, or 90 is not. For a mirrored text only 0, 30, and 180 are observed; 90 and 270 are **to confirm**, and turns between 270 and 360 are too.
- `{{NAME}}` and `{{VALUE}}` stand for the part's name and value, `{{PROJECT}}` and `{{VERSION}}` for the project's. A value may itself name a field of the part. Other fields are kept as written, with a note.
- `line_spacing` as a number, and the distance `auto` gives, are **to confirm**.

## Layers

| Name from 1 | Name in 0.1 | Read as |
|---|---|---|
| `top_cu`, `inN_cu`, `bot_cu` | the same | Copper |
| `top_legend`, `bot_legend` | `top_placement`, `bot_placement` | Silkscreen |
| `top_names`, `top_values`, `bot_names`, and `bot_values` | the same | Silkscreen when the board prints them, else a mechanical layer |
| `top_stop_mask`, `bot_stop_mask` | the same | Mask openings |
| `top_solder_paste`, `bot_solder_paste` | to confirm | Solder paste |
| `brd_outlines`, `brd_cutouts`, `brd_plated_cutouts` | `brd_outlines` | Outline and cutouts |
| `top_courtyard`, `top_documentation`, `top_package_outlines`, `top_glue`, and other `brd_`, `top_`, and `bot_` names | the same | Mechanical layers; hidden grab areas are left out, with a note |

A line without a width occurs only on outline, courtyard, package outline, and documentation layers. We draw it 0.05 mm wide on the documenting ones, with a note.

The names on the left and their use come from the files and the [Layers page](https://github.com/LibrePCB/librepcb-doc/blob/d27c48f3adc598ace322c131e608da028c15e99f/modules/user-manual/pages/layers.adoc) of the user manual ("a single, closed board outline polygon"; "Any non-plated board cut-outs"; "Inner layers are numbered from top to bottom").

## Run-through of a published board

We went through the board `Gerber Test` of `librepcb-test-data` on paper: we listed every record of the files that the reader opens and compared the list with the reader. It uses more of the format than any other published board. What the reader leaves out or changes, and the count that its notes should give (we have not run the reader on this board):

| Record | Count | Note |
|---|---|---|
| `design_rule_check` | 1 | group(s) of limits of the design check |
| `fabrication_output_settings` | 1 | group(s) of export settings |
| `grid`, `default_font`, `preferred_footprint_tags`, `design_rules` / `default_trace_width` | 4 | setting(s) of the editor |
| `device` / `glue true` | 2 | part(s) with a setting for glue |
| `device` / `lib_3d_model`, with the footprint's `3d_position` and `3d_rotation` | 2 | part(s) with a 3D model in the project |
| `hole` with a bent path, on the board and in the parts | 6 | bent slot(s) without plating |
| `pad` / `hole` with a bent path | 2 | bent slot(s) of pads |
| `pad` / `function` other than `standard` and `unspecified` | 4 | pad function(s); one for each pad of the board and of the library |
| `polygon` and `circle` / `grab_area true` | 10 | drawing(s) marked as a place to click on; one for each in both footprints of the package |
| `polygon` on `top_hidden_grab_areas` | 2 | hidden grab area(s) of the editor |
| `polygon` on `brd_plated_cutouts` | 2 | plated cutout(s) |
| `zone` / `no_exposure true` | 4 | keepout zone(s) that keep mask openings out |
| `plane` | 5 | plane(s): the file never holds their copper |
| `librepcb_package` / `min_copper_clearance` | 1 | copper clearance(s) of a package |
| `netclass` limits and `default_trace_width` | 4 | rule(s) of a net class |
| `bus` | 1 | bus(es) |
| `component` / `device` / `part` | 2 | order part(s) of a component |
| `metadata.lp` / `author`, `created` | 2 | fact(s) about the project |
| Description, keywords, author, category, and `part` of the device and its package | 2 | library item(s) with facts about themselves |

What it reads by an assumption has a warning of its own: the depth of the 2 copper layers, the 4 keepout zones, the courtyard lines without a width, and the field `{{DEMO}}`, which stays as written.

The run-through showed five of these without a note: the editor settings, the click marks, the project facts, the facts of library items, and a pad ring rule that no board uses. Each has one now.

No note is given for what the board does not lose: identifiers; `lib_component`, `lib_variant`, `auto` of a net, and `optional` of a device pad, which belong to the schematic; and the texts of a footprint, because each part lists the texts that it has.


## Unsourced

These stay unread or assumed, each with a note: copper shapes on inner layers with `inner auto`; copper thickness and dielectrics; the distance between text lines; the turn of mirrored texts at 90 and 270 degrees; the plating of a plated cutout; bent and curved slots; paste settings in millimeters; what a zone setting does beyond its name; the order in which the three turns of a 3D model are applied; a `pad_annular_ring` whose `outer` is not `full`; any file version but the three above.
