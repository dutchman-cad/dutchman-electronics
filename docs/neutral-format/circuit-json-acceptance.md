# Comparing our Circuit JSON with its source

A Circuit JSON file that tscircuit's parser accepts can still be the wrong board: a pad on the wrong
net, or a hole that is not there. So we compare every file we write with the board it came from.
[The KiCad check](kicad-acceptance.md) does the same for our KiCad boards.

The comparison is `scripts/circuit_json_acceptance.py`, in Python's standard library. It reads the
elements straight from the JSON, matches them by position, never by their IDs, and shares no code
with the writer. A mistake in the writer therefore cannot hide itself.

## Run it

The `test` job of `.github/workflows/ci.yml` runs the check after it converts the boards. It shows the
table in the job summary and keeps it in the `written-boards` artifact. By hand:

```sh
cargo build -p dutchman-electronics --example board_to_targets
mkdir -p output/altium
find crates/altium-pcbdoc/tests/boards -name '*.PcbDoc' \
  -exec target/debug/examples/board_to_targets {} output/altium \;
python3 scripts/circuit_json_acceptance.py output output/altium
```

| Boards | The source we compare with |
|---|---|
| Every Altium, KiCad, and Fusion test board | `NAME.source.json`: the board as our reader read it, before the neutral document |
| Four examples from `board-format/examples/valid` | The example itself, which is written by hand |

The source board is what our reader understood. A mistake in a reader is in both files, so this check
does not see it. The tests of each reader compare it with the numbers in the board's README.txt.

## The files are the command's

The example `board_to_targets` of `crates/dutchman-electronics` runs the `convert` command itself,
with `--notes`, so the files we check are those a user gets. The command tells the example what its
writer got: the neutral document (`NAME.neutral.json`, for an Altium board the one the KiCad writer
got) and the notes of the document and of the writer (`NAME.notes.json`). A framed text is expected
in the lines that its frame breaks it into, which `NAME.source.json` states beside the text.

## What each column compares

Where the writer gave nets new names, its note lists them, and we compare under those names, as
[the KiCad check](kicad-acceptance.md) does. A source board knows a net by its name, so only its
one net without a name takes the new name.

A note names a pad in its footprint, and the name of a footprint there too. We compare each part, so
the note counts for every part that uses the footprint. A note on the net of a pad names one part, and
counts for that part alone.

| Column | Compared |
|---|---|
| nets | For each pad and via: its net, its part, and its number. Pads and vias on one net in the source must be on one `source_net`, not on two of the same name |
| drills | For each hole: its place, its size, its turn, whether it is plated, and its first and last layer |
| pads | For each pad on each layer, and for the ring of each via: place, shape, size, corner radius, turn, and layers |
| areas | For each net on each layer: the area that only one of the two files covers, and every corner of the edge, which must lie on an edge of the other file. Text on copper is looked for by its place, and its size, turn, mirroring, knockout, and anchor are compared |
| outline | The edge of the board, its width, height, center, and thickness, the number of copper layers, and every cutout. With the neutral document also what [the board says of itself](#what-the-board-says-of-itself) |
| tracks | See [Tracks](#tracks) |
| silkscreen | See [Silkscreen](#silkscreen) |
| drawings | See [Other drawings](#other-drawings). Also each drawing or text on a layer for which Circuit JSON has no element |
| paste | See [Solder paste](#solder-paste) |
| parts | For each part, matched by place: its side, its name, its value, its manufacturer part number, its footprint name in `metadata.kicad_footprint.footprintName`, its turn, whether it is fitted, its kind, and the number of a resistor, capacitor, or inductor. A `footprinter_string` must be the same name. A footprint name that is missing or different is wrong; a note explains a missing one only when it is over 256 bytes. A `width` or `height` other than 0 is wrong, since no source states one |
| mask | For each pad and via, on each face of which the source says something: the solder mask opening. See [Solder mask](#solder-mask) |
| connections | For each net: how many connections its copper still needs, and the net of each port. See [Connections](#connections) |
| shorts | Copper of two nets that touches in the written file. See [Shorts](#shorts) |
| keepouts | For each keepout of the neutral document: the edge of each area, its layers, `allow_traces`, and `allow_placements`. A `pcb_keepout` that the document does not have, one with `warning_only` or excluded parts, and one with other rules are wrong. A keepout whose rules the fields cannot hold must be missing |

A line or track without a length counts as the dot it draws: a filled circle as wide as its pen.
A part that only holds 3D bodies of no part may be there when the source has such bodies.

The columns from mask to models compare with `NAME.neutral.json`, the neutral document, also for the
test boards, and mask, connections, and shorts reuse what [the KiCad check](kicad-acceptance.md) works
out from it. Without that file they have nothing to compare. A loss between the source board and the
document is found too: a drawing or text on a mask, outline, or paste layer, a mask opening, a
keepout, or a 3D model that the document does not have needs a note.

Lengths must agree within 0.001 mm. We draw arcs as chords at most 0.0001 mm off, and allow twice
that more where we compare drawn edges. An edge of a copper area may move by 0.001 mm, so two areas
may differ by the length of the edges times 0.001 mm. The area is not only a total: copper that moved
counts as missing in one place and as extra in the other.

The sum of the area alone is too weak for a large plane: its edges may be so long that a filled
clearance hole stays within the sum. So every corner of the edge of the copper of one net on one
layer must also lie within 0.0012 mm of an edge of the other file. A corner that lies in a gap of its
own area, inside another hole or, for a hole, outside the outline, is no corner of the copper: holes
may cross each other. This is not asked of an area that a note drops or approximates. Copper of an
approximated area may be missing only up to what its edge takes when it moves by the note's error
bound.

Copper that stands for a text that a note drops lies near the text and fills at most a square of
the text's height for each letter and two more, four times that for a knockout text.

Planes have thousands of clearance holes, filled silkscreen becomes thousands of rectangles, and a
large board has tens of thousands of tracks and pads. So the check files them all by place and looks
only at those near a point or inside a box. This changes how long it takes, not what it finds. The
columns connections and shorts use the sweeps of the KiCad check, which go through the copper from
left to right.

## What a cell says

- `right`: everything we compared agrees.
- `noted: ...`: the file is different, and a note says exactly that. It is a declared loss.
- `wrong: ...`: a difference without such a note.
- `nothing to compare`: neither file has anything for this column.

Each difference is one line that says what the object is, where it is in millimeters, on which layer,
what the file has, and what the source has. An example:

```text
track on top from (1, 2) to (4, 2), 0.5 mm wide, on net GND: on bottom, expected on top
```

An object that is at its place with another layer, width, net, or shape is one difference, not one
that is missing and one that is extra. When a net has more open connections than in the source, the
line says where up to three of its loose pieces are.

Of several objects at one place, each takes the one of the file that is most like it: two texts, two
parts on both sides of the board, two keepouts of one area, or equal lines of two parts. No element
stands for two objects. Two objects that a note tells apart, one written and one left out, are told
apart here too.

A note names the smallest thing that was lost, and a written object can have notes on its fields. So we
read a note narrowly:

| Difference | The note that explains it |
|---|---|
| An object other than a pad is missing | One at the path of the object |
| A pad, or one copper layer of it, is missing, and Circuit JSON cannot hold that copper: its holes have no element (a square plated hole, several plated holes, or a hole that does not go through), the layer is a plane, or it is an inner layer of a part on the bottom | One at the pad, or at that same layer of its padstack. For the inner layers of a part on the bottom it may be any layer of the padstack, since the source does not say which one it is |
| Any other pad, or copper layer of a pad, is missing | None. A note about a mask, paste, margin, number, or other field never excuses the copper |
| One layer of a plated pad has another shape or size: such a pad has one for all layers | One at that same layer of its padstack. It explains no other layer |
| A net is unknown in the source and absent in the file | One at the net of that pad, via, or area |
| A surface pad became several pads, one for each piece of its copper. Together they must be exactly that copper, each with the part, the number, and the net of the pad | One at its `padstack/layers` |
| A pad or via lists a layer where it has no ring, and its shape reaches past the same-net copper there | One at its `padstack/layers`. It never explains a layer that is left out |
| The part or the number of a pad | One at its `owner` or `number` |
| Text on copper became plain areas. Every corner of an area must then lie near the text | One at the text |
| A text stands another way: its turn, mirroring, knockout, anchor, or size | One at that field of the text |
| The mask is open where the source covers it, or covered where it is open | One at the pad, or at the mask layer, tenting, or copper layer. A note on the margins explains only another size |
| A silkscreen drawing or text, or one piece of a drawing, is missing | One at that drawing, text, or piece that says it is left out |
| A courtyard has no pen in the file | One at the `stroke` of the drawing |
| A line is solid in the file and dashed or dotted in the source | One at the `stroke/style` of the drawing |
| A drawing whose source states a width of zero has a width | A `geometry.approximated` note at the drawing, whose `error_bound` is that width |
| A drawing or text on a layer for which there is no element | One that names or counts it |
| The paste of a pad is missing | One at the `paste` of that pad, or at the pad |
| A drawing on a paste layer is missing | One that names or counts it |
| The name of a part is missing | One at its `designator`. It never explains another name |
| A 3D model is missing | One at that model, at the models of the part, or at the part |
| The thickness | One at `stackup/nominal_thickness` |
| A keepout, or one of its areas, is missing | One at the keepout that says it is left out |
| A keepout is not on all of its layers | One at its `layers`, and only for a layer that the file cannot name |
| Any other wrong net, size, place, or turn, and any wrong hole | None. It is always wrong |

Holes, or vias, at one place are paired by their layers too, so that stacked blind vias are each
compared with their own.

An unplated hole with copper around it is compared as a hole and one surface pad for each layer.
A pad with a hole, plated or not, has no ring on a plane unless the source draws copper there.

A source may give an unplated pad once for each face. Two such pads of one part, number, place, and
hole, one on each face, have one hole, so one element is right for both. A note on the net of the
first is for both.

A plated pad may have more copper on some layers than on others, and a `pcb_plated_hole` has one shape
for all of them. Where one of the shapes lies inside all the others, we write it as the plated hole and
put a `pcb_smtpad` with the larger shape over it on each layer that has more, with the same part,
number, port, and net. We compare the two as one pad: the surface pad must be the copper of the source
on its layer, and must hold the shape of the plated hole. Without it, that layer is wrong. Only
circles, rectangles, rounded rectangles, and ovals can be surface pads here. Where no shape lies inside
all the others, the file keeps one shape and a note names each layer that differs.

A layer without a ring in the source may be listed on a via or plated pad. It is right, without a
note, where one area of the same net on that layer holds the element's whole outer shape: the ring
adds no copper there. Where the shape reaches past that copper by more than 0.001 mm, a note must
explain it. Our writer measures this with chords within 0.0001 mm of each arc of the ring and of the
copper, so that a chord of a small ring does not stay inside copper that the ring reaches past.

A cutout that lies beside the board outline is not in the neutral document, and the note says so at
`boundary/0/holes/N`. It explains the cutout `N` of the source.

## Solder mask

The opening of each element comes from its fields. A `pcb_smtpad`, `pcb_plated_hole`, or `pcb_hole`
that is not covered opens at its edge. A covered one is closed, or, with a `soldermask_margin`, open
by that margin around it. An opening that ends inside a `pcb_hole` is the hole, since there is nothing
to cover there. A plated hole and a hole have one setting for both faces. A via is closed on
a face that it is tented on, by its own field or the default of the board, and else opens at its edge.

An unplated pad may have copper on one outer face only, with a margin for each face. The file opens
only the hole on the other face, and a note at `padstack/margins` says that the wider opening there
is omitted.

The bounds of the opening must agree within 0.001 mm. The definitions give a margin and do not say
whether it rounds a sharp corner, so the area may lie anywhere between the two. A difference needs a
note at the pad, or at the mask field, mask layer, or copper layer of its padstack that the opening
comes from. A margin for each side of a rectangle (`soldermask_margin_left` and so on) breaks the
check; our writer writes none.

A drawing or a text on a mask layer is an opening too, and Circuit JSON has no element that means one.
The notes must name or count each one, by layer and kind. The one exception is a filled area without a
stroke that has the outline and holes of a written pour on the same side, when that pour says
`covered_with_solder_mask: false` (`pcb/pcb_copper_pour.ts` line 16,
`covered_with_solder_mask: z.boolean().optional().default(true),`): it needs no note. Such a pour with no
drawn opening of its shape is wrong.

Pads may lie on top of each other. First each pad takes an element that opens the mask as it asks, and
only then the pads that have none take from what is left. So one wrong pad does not make another one
wrong.

| Fields | Vendored evidence |
|---|---|
| Pads | Documented: `pcb/pcb_smtpad.ts` lines 20 and 21, `is_covered_with_solder_mask: z.boolean().optional(),` and `soldermask_margin: z.number().optional(),`; `pcb/pcb_plated_hole.ts` line 14, `is_covered_with_solder_mask: z.boolean().optional(),`, and line 22, `soldermask_margin: z.number().optional(),`; `pcb/pcb_hole.ts` lines 16 and 17, the same two |
| Vias | Documented: `pcb/pcb_via.ts` lines 36 and 37, `tented_on_top: z.boolean().optional(),` and `tented_on_bottom: z.boolean().optional(),`; `pcb/pcb_board.ts` line 26, `default_via_tented_on_top: z.boolean().optional(),` |

The definitions name these fields and do not say what an opening looks like. We read them as
[the writer](tscircuit-writer.md) does, so this check cannot confirm that meaning.

## Connections

We put the copper of each net into groups that touch, within 0.001 mm on one layer: the wires of
`pcb_trace`, `pcb_via` with its hole on each layer of its span, `pcb_plated_hole` with its hole on
every layer, `pcb_smtpad`, and `pcb_copper_pour` with its holes. A net needs as many connections as
it has groups, less one. The number must be the one of the source: more means that the file lost a
join, and fewer that it made one. No note excuses that, except for two things that Circuit JSON
cannot hold, and only with a note at them:

- A pad in separate pieces, noted at its `padstack/layers`. An element of `pcb_smtpad.ts` has one
  outline, so the pieces are several elements. They count as one when they share a port.
- A pad with a square plated hole, several plated holes, or a hole that does not go through, noted
  at the pad. No element of `pcb_plated_hole.ts` has those, and `pcb_hole.ts` has no copper.

Each `pcb_port` must stand at a pad and have a `source_port` on exactly one net, which is the net of
that pad. A pad element of a pad on a net must have a port.

Copper text has no net and joins nothing here. An unknown net of the source is not counted.

## 3D models

Each 3D model of a part in the document needs a `cad_component` on the same part that puts the same
file in the same place. We take four points of the model, its origin and 10 mm along each of its axes,
through the transform of the document and through the fields of the element. All four must agree within
0.001 mm, so the place, the turn, and the scale do. The link in `model_step_url` must lead to a file
in the folder of the Circuit JSON file, and that file must have the digest that the document states.
[The writer](tscircuit-writer.md) says how the fields turn a model; the definitions do not, so this
check cannot confirm that meaning.

A body that tscircuit draws from a `footprinter_string` must stand at its part, with the turn of the
part, on the part's side. A `cad_component` with neither is wrong.

A model of the source board that did not get into the document needs a note at that model. For a body
that is only a shape and no file, the note may also stand at the part, or at the `opacity` of the model
when it is fully see-through. A note at the opacity of a file never says that the model is missing.

## References

This column looks at the file alone, so no note explains anything in it:

- Every ID that an element names is there, on an element of that kind. This holds for each field that
  ends in the name of an element and `_id` or `_ids`, also in the points of a route.
- No two elements of one kind have the same ID, and an element that others name has one.
- A port, its pad, and its `source_port` are on one part, and the port has the number and the layers of
  its pad.
- A `source_port` has one `pcb_port`, a part is placed once, and a trace is on one net and lists no port
  twice.

When something is wrong here, the other columns are still compared: a reference that leads nowhere
counts as none.

## Shorts

[Connections](#connections) looks at each net by itself, so it cannot see the copper of two nets
touch. This column does. It takes the wires of `pcb_trace`, `pcb_via`, `pcb_smtpad`,
`pcb_plated_hole` with its hole, and `pcb_copper_pour`. It takes pads and pours without a net
too. It finds all pairs of different nets that are at most 0.001 mm apart on a layer, and nets that copper
without a net joins. It judges them as [the KiCad check does](kicad-acceptance.md#shorts): `noted`
only where the source's own copper of both sides is, else `wrong`, and no note explains one.
It compares at most 200 million pairs of boxes on one board, and says so when a board has more.
`pcb_copper_text` is not looked at.

## Known differences

`scripts/circuit-json-known.json` lists the wrong cells we know and have not fixed yet. Each entry has
a `board`, a `column`, the `difference` as the table prints it, and a `reason`. The job fails when it
finds a difference that is not on the list, and also when one on the list is gone, so the list
stays true. It is empty now.

Exit codes: 0 when there is no new difference and no listed one is gone, 1 otherwise, and 2 when the
check itself broke, for example on a shape it does not know.

## The fields we read

All come from the definitions in [third_party/circuit-json](../../third_party/circuit-json/README.md), in
the files named here.

| What we read | Where it says so |
|---|---|
| The net of a pad | Documented: `pcb/pcb_port.ts` line 13, `source_port_id: z.string(),`; `source/source_trace.ts` line 21, `connected_source_port_ids: z.array(z.string()),`, and line 22, `connected_source_net_ids: z.array(z.string()),` |
| The net of a via | Documented: `pcb/pcb_via.ts` line 31, `source_net_id: z.string().min(1).optional(),`, and line 30, `source_trace_id: z.string().optional(),`. Both must name the same net |
| The net of an area | Documented: `pcb/pcb_copper_pour.ts` line 15, `source_net_id: z.string().optional(),` |
| The part of a pad | Documented: `pcb/pcb_component.ts` line 39, `source_component_id: z.string(),` |
| The number of a pad | Documented: `pcb/pcb_smtpad.ts` line 17, `port_hints: z.array(z.string()).optional(),`. We take the first |
| The span of a via | Documented: `pcb/pcb_via.ts` line 19, `topmost_drill_layer: layer_ref.optional(),` |
| Rings of an area | Documented: `pcb/properties/brep.ts` line 39, `The outer boundary of the shape. Vertices must be in clockwise order.`, and line 43, `Inner boundaries (holes). Vertices must be in counter-clockwise order.` We check the direction |
| A polygon is closed | Documented: `pcb/pcb_copper_pour.ts` line 80, `The polygon should be closed (the last point implicitly connects to the first).` |

The definitions name `bulge` and do not say what it means. We read it as [the writer](tscircuit-writer.md)
and our reader do, so this check cannot confirm that meaning.

## What this does not check

| Not compared | Why |
|---|---|
| The letters of text on copper that became areas | The areas are the letters of the board's own font, and the source board holds only the text. We check that they are near the place of their text and no larger than its letters can be |
| The font of a text, and the width, thickness, or bold and italic shape of its letters | Circuit JSON has one font: `pcb/pcb_silkscreen_text.ts` line 17, `font: z.literal("tscircuit2024").default("tscircuit2024"),`. No element holds another, so there is nothing to compare |
| What a rule for some nets, layers, or parts applies to | No element holds such a rule, so there is nothing to compare. The rule itself needs a note, see [below](#what-the-board-says-of-itself) |
| The name, the upper and lower face, and the attributes of a sheet of the stack | No element holds a sheet. We ask for a note on each of its measures, and these say nothing more about them |
| Which paste belongs to which pad | A `pcb_solder_paste` is compared by its place and shape. The source board states the paste of a pad, and a drawing on a paste layer belongs to no pad |
| A generated body that is missing | A `footprinter_string` is a body that tscircuit makes up from a name. The source has no such body, so none can be lost |
| Boards with more than ten copper layers | Circuit JSON names the two outer layers and eight inner ones. The writer leaves out the copper of the others, with notes that count it, and this check does not read those counts for copper yet. So such a board can come out wrong although its notes are right |
| Whether tscircuit draws the elements as we understand them | We compare numbers, not pictures. `scripts/circuit-json-check` runs tscircuit's own parser on the files |

## What the board says of itself

These differences stand in the column `outline`, and need the neutral document. The board element
has room for one value of each, so everything else that the document states needs a note at its own
path. A note on the board, or on all its rules, explains none of them. A value in the file that the
document does not state is wrong.

| Field of `pcb_board` | Must be | Otherwise |
|---|---|---|
| `solder_mask_color`, `silkscreen_color` | The color of each side, as `#rrggbb`, or `#rrggbbaa` when it is not opaque, or else the word of the source | A note at `appearance/solder_mask/SIDE` or `appearance/silkscreen/SIDE` |
| `material` | The material of each sheet of the substrate, when it is FR-4, FR-1, or flex | A note at `stackup/strata/N/material` |
| `default_via_plugged` | True only when every via is plugged | A note at `vias/ID/fill` for each via that is filled |
| `default_nominal_trace_width` | The preferred width of the only track width rule for all objects | A note at `rules/ID` |
| None | The surface finish, the color of the board edge, the thickness, weight, finish, and electrical values of each sheet, and the smallest and largest width of the rule above | A note at the field |
| None | Every other design rule | A note at `rules/ID` |
| None | Net classes and differential pairs | One note at `netclasses` or `differential_pairs`, which stands for the whole list |

The fields are those of `third_party/circuit-json/src/pcb/pcb_board.ts` (Measured: repository source):
line 28: `default_via_plugged: z.boolean().optional(),`; line 29: `default_nominal_trace_width: length`;
line 59: `material: z.enum(["fr4", "fr1", "flex"]).default("fr4"),`; line 60:
`solder_mask_color: z.string().optional(),`; line 61: `silkscreen_color: z.string().optional(),`. The
type does not say how a color is written. The form with `#` is the choice of our writer, and we compare
with that.

## Tracks

We compare the lines and circular arcs of the source copper with the wire pieces of `pcb_trace`, by
layer, net name, width, and position. Each written piece counts once, so two identical tracks need two
identical pieces. A via point in a route ends the piece on one layer and starts the next on another.

The ends and the midpoint of each written piece must be within 0.0011 mm of the source track: 0.001 mm,
and 0.0001 mm for the chords we compare arcs with. Tracks shorter than 0.001 mm are matched first,
because a longer track that starts at the same place could otherwise take their piece. Of pieces that are
equally long, such as the chords of two arcs that meet, a track takes the nearest one.

A drawing on a copper layer is a track or an area on no net. A dashed one is solid here, and needs a
note at its `stroke/style`.

A missing track needs a note at its exact path. No note excuses another layer, width, or position. Of
tracks that the same pieces draw, such as two shorter than the tolerance at one place, one that a
note says is left out takes a piece last. The
check refuses a route point of an unknown kind, a width that is not fixed, a trimmed curve, and any
other kind of curve.

| Fields | Vendored evidence (Measured: repository source) |
|---|---|
| Trace linkage and route | `third_party/circuit-json/src/pcb/pcb_trace.ts`, line 88: `source_trace_id: z.string().optional(),`; line 103: `route: z.array(pcb_trace_route_point).superRefine((route, ctx) => {` |
| Wire geometry | Same file, lines 11–14: `route_type: z.literal("wire"),`, `x: distance,`, `y: distance,`, `width: distance,`; line 22: `layer: layer_ref,` |
| Via transition | Same file, line 54: `route_type: z.literal("via"),`; lines 63–64: `from_layer: layer_ref,`, `to_layer: layer_ref,` |

The tests use two hand-written tracks of 3 mm, 0.5 mm wide, a quarter circle of radius 3 mm, and tracks
shorter than the tolerance. They change one thing at a time: a missing, extra, doubled, or moved track,
another layer, width, or net, and chords that are too coarse.

## Silkscreen

We compare every line, arc, circle, area, and text on the silkscreen of both sides. Each one counts once,
so two identical lines need two identical lines in the file, and one more is extra.

| Object | Compared |
|---|---|
| Lines and arcs | Side, place, and stroke width, with the same matching as for the tracks |
| Circles, also when the source draws one as arcs | Side, center, radius, and stroke width |
| Filled areas | Side, place, and shape |
| Texts | Side, content, place, height, turn, mirroring, knockout, and anchor |

The place of an Altium text that stands on a line is compared by that line: from the source's
point we take the anchor at which the letters of Circuit JSON's font stand on it
([Where a text stands in Circuit JSON](adapters.md#where-a-text-stands-in-circuit-json)). The
lowest point of each letter comes from the reader's alphabet. The height of an
Altium or KiCad text is the size of
[How large a text is in Circuit JSON](adapters.md#how-large-a-text-is-in-circuit-json), which the
check works out again from the measures of the source's letters in `NAME.source.json` (the
converter measures them; the rule is the check's own).

A TrueType text of a source board is not written as tall as the source states it, unless the source is
KiCad. We work out its size and place from the rule in [Fonts](adapters.md#fonts), with the font's
file when the board embeds it. In a document written by hand, the size of such a text is the font's
em, and we expect the size that KiCad states for it.

What counts is what an element draws, not its name: a filled rectangle with a stroke is one area and four
lines. A filled area that the file gives only as an edge is therefore missing, and the edge is extra.
When a `geometry.approximated` note at a silkscreen area states an `error_bound`, its filled shapes
may reach that far past the edge of the area, and may differ from it by at most that bound times the
length of the edge. Without the note, the shapes must draw the area itself.

A line or circle whose width is zero in the source needs a `geometry.approximated` note at that drawing.
It must then be exactly as wide as the note's `error_bound`, and the cell is noted. The same holds for
the [other drawings](#other-drawings).

Notes are checked in both directions. A missing drawing needs a note that says it is left out. A drawing
that is in the file must not have such a note, or the cell is wrong: a reader of the notes would look for
a loss that is not there. A note at one field, such as the owner of a drawing, explains only that field.

## Other drawings

We compare the courtyard, fabrication, and mechanical drawings and texts by the kind and side of their
layer, their shape, and their place, and lines outside courtyards also by their width. A filled drawing
whose element cannot be filled needs a note at its fill. A courtyard has no width in Circuit JSON, so a
note must name or count the pen of each one.

The `name` of a mechanical drawing or text (`pcb_note_line` and the like) must be the name of its layer.

Four elements can say that a line is dashed: `pcb_note_line` with `is_dashed`, and `pcb_note_rect`,
`pcb_fabrication_note_rect`, and `pcb_silkscreen_rect` with `is_stroke_dashed`. A dashed line of the
source must be one of these, or have a note at its style. Any other style needs that note, and an element that is dashed where the
source is solid is wrong. `NAME.source.json` does not hold the style, so we take it from the document.

A note that counts more objects than the paths it lists also excuses missing objects of the layer of
those paths: as many as its count is above the number of paths, and no more. It counts drawings or
texts, and one kind never excuses the other. The same holds for the silkscreen and for drawn paste.

A drawing or text on a layer of another kind, such as the outline layer, or a text on a paste layer, has
no element. The notes must name or count each one, by layer and kind.

## Solder paste

For each pad whose paste the source knows, we work out the paste from the copper of the pad and its
margin: side, place, shape, size, and turn. A pad that gets no paste must have none in the file.
When the source does not say whether a pad gets paste, there is nothing to compare, and paste for
such a pad is extra. Paste that a pad states as a ratio of its size is not written, so a note must
say so at that pad. A pad with a hole (pin in paste) is compared on each side that states paste,
also from a KiCad board.

Paste that is drawn on a paste layer is compared too: each filled shape, and each single straight
line, which is a pill. No shape of `pcb_solder_paste` holds any other paste drawing, such as an arc or a
bent line, or one on a paste layer without a side. A note must name or count each of those.

A pad whose copper lies in pieces may have paste in one element for each piece. We take elements
inside its shape as those pieces only when no element has the whole shape: paste drawn over a pad,
such as the outline around a filled shape, is paste of its own.

A margin moves every edge of the pad: a rounded corner's radius changes by the margin and does not go
below zero, and a sharp corner stays sharp. A pad drawn as one contour moves the same way when it is
convex, or when all of its edges stay and none cross. For any other drawn pad with a margin, we do not
work out a shape: such paste must be missing, with a note.

| Fields | Evidence |
|---|---|
| Line | Documented: `pcb/pcb_silkscreen_line.ts` line 19, `stroke_width: distance.default("0.1mm"),`, and lines 20 to 23, `x1: distance,` to `y2: distance,` |
| Path | Documented: `pcb/pcb_silkscreen_path.ts` line 18, `route: z.array(point),`, and line 19, `stroke_width: length,` |
| Circle | Documented: `pcb/pcb_silkscreen_circle.ts` line 22, `radius: length,`, and line 25, `is_filled: z.boolean().optional(),` |
| Rectangle | Documented: `pcb/pcb_silkscreen_rect.ts` line 20, `is_filled: z.boolean().default(true).optional(),`, line 21, `has_stroke: z.boolean().optional(),`, and line 23, `ccw_rotation: z.number().optional(),` |
| Text | Documented: `pcb/pcb_silkscreen_text.ts` line 18, `font_size: distance.default("0.2mm"),`, line 23, `text: z.string(),`, and line 42, `anchor_position: point.default({ x: 0, y: 0 }),` |
| Paste | Documented: `third_party/circuit-json/src/pcb/pcb_solder_paste.ts`, `corner_radius: z.number().optional(),` and `ccw_rotation: distance,`. Measured: the `pcb_solder_paste` elements of our compiled board `feature-sweep` |
