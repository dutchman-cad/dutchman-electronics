# Reader board adapter

We convert reader output with `board_neutral::convert(&board, &notes)`. This repository
crate depends on both models; the standalone format crates remain independent.
We return a validated document or an error, never an invalid document. One object that is not
valid does not stop a board: see [Objects that are not valid](#objects-that-are-not-valid).
`board_neutral::convert_within(&board, &notes, &budget)` does the same under the caller's
limits; see [Large boards](#large-boards).
`board_neutral::convert_read(&read)` and `convert_read_within(&read, &budget)` take everything a
reader returns, with the fonts the board embeds. Only they can write [text on copper](#text-on-copper)
in a TrueType font.
The [`convert` command](../../README.md#convert-a-board-to-another-programs-file) runs this
adapter and a writer. It also puts the parameters of the board's Altium project, or the text
variables of its KiCad project, into the document as project attributes; the adapter itself does
not see them. This is a limited milestone 2 envelope.

| Reader field | Neutral mapping or encode loss |
|---|---|
| Name | Board name |
| Outline and cutouts | Boundary region with normalized winding and exact lines and circular arcs |
| Thickness | Nominal stackup thickness |
| Layers | Stable index IDs, names, kinds, and sides; planes become copper. Inner copper of the stack has the side `internal`; the layer that stands for all copper, and copper whose place in the stack is not known, have the side `none`. Pads on the first are written on each layer of the stack; copper on the second stays on its layer, with a note on the layer when pads or vias go through the board |
| Layer position | The depth and thickness of its sheet in the stack |
| Layer purpose | On a layer that is not part of the finished board: `courtyard` or `fabrication` as the kind of a courtyard or assembly layer with a side, and the role `assembly`, `dimensions`, or `adhesive`. Another purpose gets `target.feature_dropped` at the layer path |
| Layer pair | `paired_layer`, when each of the two layers names the other; else `target.feature_dropped` at the layer path |
| Counts of a layer's objects | Not kept, and no loss: they count what the source file holds and are no part of the design |
| Tracks and track arcs | Routes with fixed widths and explicit nets; for a missing net see [Copper on no net](#copper-on-no-net) |
| Vias | Position, circular copper on each signal layer of the span and none on [internal planes](planes.md#vias-and-plated-pads-on-a-plane), plated drill, and explicit span. The type (through, blind, or buried) follows from the span in stack order; the reader does not mark microvias, so one reads as blind, with a note at `/copper/<index>/layers` |
| Tenting and mask expansion of pads and vias | Tenting and margins on the mask layer of each side; see [Solder mask settings](#solder-mask-settings) |
| Via filling, capping, plugging, and covering | The `protection` of the via: each property as the reader gives it, plugging and covering by side. What the reader does not know stays unknown. A note of the KiCad reader names the [board defaults](kicad-writer.md#protection-of-vias) that turn one on |
| Filled copper regions, internal planes included | Plain copper regions with exact boundaries and holes; no invented zone intent. The saved fill of a [designed pour](#designed-pours) is a zone instead. Holes that touch or overlap become one, and copper they cut off becomes a region of its own; see [Internal planes](planes.md) |
| Pad and polygon-pad holes | Attached through drills preserving local position, rotation, profile, and plating |
| Pad copper and ownership | Component footprint pads with local positions, explicit nets, and per-layer padstacks: circles, rectangles, rounded rectangles, ovals, and exact custom unions. A plain pad carries its own turn, and its hole turns with it; a bottom-side footprint is described as if placed on top. Bottom and inner overrides survive. A pad with a hole, plated or not, has no copper on an internal plane unless the source draws some there. A pad keeps its number or pin name as the source writes it, and several pads of one part may share it; a pad whose source states that it has none keeps an empty number, and one whose number is unknown stays without one, with an encode note at `/copper/<index>/number` |
| Physical stack | The sheets of the board, when the reader lists them; else the copper from the top face down, whatever its order in the layer table, and one unresolved interior stratum. See [The sheets of the stack](#the-sheets-of-the-stack). The reader's body planes follow from the sheets; a solder mask thickness that no written sheet holds is an encode loss that names it |
| Graphics | Exact paths and filled regions on their original layers; the part that owns one becomes its `owner`. An owner that no part or more than one part is named after gets `target.feature_dropped` at `/graphics/<index>/owner` |
| Mask openings | Explicit filled regions on mask layers |
| Editable text | Literal string, layer, position, rotation, height, mirror, line spacing, wrap width, knockout flag, pen width, bold mark, italic mark, the name of its font (see [Fonts](#fonts)), and the part it belongs to as its `owner`. A note at `/texts/<index>` names what this text loses, and there is none when it loses nothing: a baseline anchor (the document has only the bottom edge; see [Fonts](#fonts) for TrueType), the file of a TrueType font, and the box of a knockout text. On copper other rules hold: see [Text on copper](#text-on-copper) |
| Components | Designator, nonempty value, footprint name, position, rotation, side, fitted state, and properties; see [Fitted state, properties, and variants](#fitted-state-properties-and-variants). 3D model files the board holds become [model instances](#3d-models); height gets an encode-loss note, and a body without a file gets [one we make](#part-bodies-without-a-model-file) for KiCad and Circuit JSON |
| Variants | Overrides of the fitted state and value by component ID; what names no part gets a note at its own path |
| Board mask expansion | Copied to the pads and vias without a value of their own, with `target.intent_flattened`; `target.feature_dropped` when none takes it |
| Free models | For KiCad and Circuit JSON, model instances on a [stand-in component](#bodies-of-no-part), with `target.intent_flattened`; for other targets `target.feature_dropped` |
| Appearance | Solder mask and silkscreen colors and copper finishes that the source states are kept (see [The sheets of the stack](#the-sheets-of-the-stack)); what else of the look is not kept gets `target.feature_dropped` |
| Design rules | A rule that is on, applies to every object, and has values we read becomes a neutral rule (`clearance`, `edge_clearance`, `track_width`, `hole_size`, or [a smallest size](#design-rules-that-state-a-smallest-size)), with its source kind and scope as attributes. A width that differs by layer is left out of the neutral rule. Every rule keeps its source record in the extension `board_neutral.source_rules`. Rules without a neutral form get counted `rule.opaque_retained` notes with their names, kinds, and scopes. A clearance or width rule for exactly one net or net class also becomes a neutral rule, with that selector, when the [priorities can be kept](../altium-design-rules.md#rules-for-one-net-or-net-class). When no clearance rule becomes a neutral rule and every one that is on states a least clearance, the rule `clearance-least` holds the smallest of them for every object, with a `target.intent_flattened` note ([how](../altium-design-rules.md#what-we-read)). Only the [Altium reader](../altium-design-rules.md) supplies rules |
| Net classes | Net classes with their names, and the class of each net. A net that has a class but no copper is added. A class gets a clearance and a track width only from a design rule for it that became a neutral rule; when a design rule that is on names it in its scope and did not, one `Degraded` `rule.opaque_retained` note at `/boards/board/netclasses` counts and names such classes. Only the [Altium reader](../altium-design-rules.md#net-and-component-classes) supplies classes |
| Differential pairs | Each pair with its name and its two nets, also those without copper. Pairs are never worked out from net names. Only the [Altium reader](../altium-design-rules.md#differential-pairs) supplies pairs; the KiCad writer notes those that KiCad will not find by their names |
| Component classes | A group of the class's parts with the class name and the attribute `kind` of `component_class` (see [the model](model.md)). The Altium and KiCad readers supply them |
| Reader notes | Decode notes: `source.unsupported_dropped` for dropped data; `legacy.unclassified` for other diagnostics |

We split major arcs and full turns into two exact arcs of at most 180 degrees.
Winding normalization reverses traversal without changing the curve carrier.
We keep coordinates in millimeters and degrees, Y up, without recentering.
IDs follow collection order; net IDs use the reader's explicit net names. We do
not infer connectivity from touching geometry. Differential pairs, the pour boundaries a reader does not give ([designed pours](#designed-pours)), pad
numbers the source does not give, and reusable padstack definitions remain unknown.

We test all committed Altium boards for conversion, validation, route counts,
and via counts. The one-track board supplies independent README.txt checks for
outline size, thickness, track endpoints, and width, plus repeatable canonical
JSON bytes. Fusion f03-smd and f04-tht add expected.json placement and unplated-hole checks.
We also check resistor pad count, local positions, and dimensions, including rotated and bottom placements, plus the plated-pad hole and copper dimensions. Fusion checks also retain expected plated-pad drill counts and diameters. This adapter makes no lossless claim.

## Design rules that state a smallest size

The neutral format has no constraint for the distance between holes or for the ring around a
hole. Its `opaque` constraint holds them without a change to the schema, with the `language`
`board-minimum` and an `expression` of a name, a space, and millimeters:

| `expression` | It states |
|---|---|
| `hole_to_hole 0.254` | The least distance between the edges of two holes |
| `annular_ring 0.15` | The narrowest copper ring around a plated hole, from the hole's edge to the copper's edge |

The model's `validate` gives no note for such a rule. Another expression in this language, or a
length that is not a finite number of zero or more, is an opaque rule like any other.

## 3D models

A model file that the source board holds becomes one embedded resource for each different file,
with its bytes unchanged, and each part that uses it gets a model instance. The instance's
transform is the scale, then the turns about X, Y, and Z, then the offset, all in the part's own
frame, so it holds for turned parts and parts on the bottom side. The part's body mode is then
`shown`.

A neutral file must be readable again within [the default limits](interfaces.md#work-and-size-limits).
One model file may have at most 12 MiB, and all of them together at most 32 MiB in base64. A
conversion to KiCad does not write the neutral file, and takes up to [what the KiCad board
holds](kicad-writer.md#3d-models). A model that is left out has a note at its part.

### Part bodies without a model file

A part's body may be only a flat outline with a height (a cylinder is one, with a circle as its
outline) or a ball. A conversion to KiCad or Circuit JSON makes a STEP file for it
(`convert_read_with_bodies`), and the file becomes a resource and a model instance like any
other. The outline is extruded from the body's standoff to its height, in the part's frame, and
the body's turns and offset apply. The
solid has the body's color when the board states one. A tilted cylinder keeps its turns.

Each shape is written at its own origin, and the instance moves it into place, so the same shape
at many places, also in different footprints, is one file. The board file is hostile input, so we
bound what we make: 2048 different shapes, 32 MiB for their files, 1024 pieces in one outline,
and 500000 outline points over all shapes (an arc counts 72). The limits of model files above
apply too.

A body over these bounds has a note at its part, and so has one that makes no solid (an outline
that crosses itself or does not close, or no height). The rest of the board converts. A body that
is fully see-through is left out with a note. For any other see-through body, the solid keeps the
opacity on its instance, as `(opacity 0.5)`: KiCad gets it, and Circuit JSON has a note instead.

A neutral file gets no such files: the body has a note at its part.

These are not carried: a linked model file the board does not hold, the part's height, and the
opacity of a model file the board holds. A KiCad board's [links](#links-of-a-kicad-board) are the exception,
and so are the [files beside a Circuit JSON file](../tscircuit.md#models-that-lie-beside-the-file).

### Links of a KiCad board

A KiCad board often links its models without holding them. For such a source and a KiCad or
neutral target (`convert_read_keeping_links`), each link becomes a resource with `storage`
`linked` and the link as its `uri`, once for each different link. We hold no bytes of it, so its
`byte_length` is 0 and its `sha256` that of no bytes. Each part that uses it gets a model
instance with the offset, turn, and scale; a hidden model has `visible` false, and an opacity is
the `source` of the instance's `appearance`, in KiCad's words: `(opacity 0.5)`. Other targets
and other sources leave links out with a note.

- A link through a variable, or a relative path, stays as the source has it.
- An absolute path, or one through a folder named `home` or `Users`, can name a person or a
  computer, which `privacy-check` counts as a personal trace. Only its file name stays, after
  `${KIPRJMOD}/`. When that would give two different links one name (two folders with a file of
  that name, or one such folder beside a link that the source has to that name in the project's
  folder; names compared without case), each link that would lose its folder is omitted with a
  note that names the file. No part gets the model of another.
- A link that is longer than 1024 bytes, holds control characters, or names no file is left out.
- One note names the files to copy along, and the variables of the designer's own. A link through
  KiCad's library variables (`${KICAD10_3DMODEL_DIR}`, older names, and `${KISYS3DMOD}`) needs
  nothing.

For a KiCad target, the `convert` command first looks at the place of each shown link that
starts with `${KIPRJMOD}`, is relative, or is absolute. A STEP file there (or a STEP file of the
same name beside a mesh) goes into the new board as a model the board holds. It searches no
folders, follows no `..`, and takes nothing of a KiCad library.

### Bodies of no part

A board may have 3D bodies that belong to no part, such as a case. A conversion to KiCad or
Circuit JSON puts them on
a stand-in component that has the attribute `holds` with the value `bodies_of_no_part`
(see [the model](model.md#components-pads-and-drilling)). The stand-in is on top, at the board's
origin, and not turned, so a model's offset is the body's place on the board, and its height and
turn are those of the source. One stand-in holds at most 64 models, so a board with more has more
stand-ins. A body below the board stays on the top stand-in, with its negative height. A note at
`/free_models` counts the bodies. A body that is left out has a note of its own, at
`/free_models/<index>`.

A body that the source shows fully see-through (opacity zero) is written too, but hidden. For a
part's body without a model file, and for one with an opacity between zero and one, the rules
above do not change. A neutral file leaves the bodies of no part out, with a note.

## Tolerance

The converted document sets its linear tolerance to 0.001 mm: the readers join outline pieces whose ends meet within that distance, so a finer tolerance would report their joins as gaps.

## Unknown reader fields

We keep an absent neutral pad number (unknown) distinct from an empty one (the source states that the pad has none) and from a pin name.
Only the Altium and KiCad readers list the sheets of the stack. For the other formats we retain
an unresolved interior stratum instead of inventing dielectric data.
Pads without a resolved owner use individual generated carrier footprints and components
with an encode note; these generated designators do not claim source identities.
Paste artwork already represented as graphics stays on its original layer; `convert` reads what is
drawn on the paste layers of an Altium board so. Only the Altium reader
says which [pads get paste](#solder-paste-of-pads). Custom contours remain exact curves;
we do not tessellate their arcs. Mask margins remain settings rather than invented openings.

## Copper on no net

The neutral document tells copper on no net (`unconnected`) from copper whose net we do not
know (`unknown`). Our readers give both as a missing net name, with one field for the whole
board: `Board::nets_stated` is true when the file says of every piece of copper which net it is
on. The adapter then writes `unconnected` for each missing name, on routes, vias, pads, and
regions alike, and neither writer has a loss to note. When the field is false, a missing name
stays `unknown`, and the writers note it. When a KiCad board becomes a KiCad board, the pads are
named in an Info note: the new file says of them what the source said. One piece of copper whose
net we cannot resolve makes the field false for the whole board. The field is not written to JSON.
A mapping that makes copper of another layer's drawings makes it false, because those have no net
of their own. The KiCad, Altium, and Eagle readers leave it false with any mapping.

These readers set it, each only as far as our own test boards show:

| Reader | What says "no net" | Source |
|---|---|---|
| Altium: tracks, arcs, vias, fills, and pads | The net index `ff ff` in bytes 3..5, and no polygon in bytes 5..7 | Measured: `one-track`, `one-arc`, `one-via`, `one-fill`, and `one-resistor`, which have no net by their README.txt |
| Altium: tracks of hatched and outline-only pours | The net index `ff ff`, and a polygon record without `NET` in bytes 5..7 | Measured: `pour-modes`, whose 62 pour tracks name their polygon's record there; that a record without `NET` is no net is measured on `one-pour` |
| Altium: regions, pours, and planes | The same, or a polygon record without `NET` | Measured: `one-region` and `one-pour` (no net by README.txt), and Layer 2 of `four-layer-planes`, right of x = 25 |
| KiCad, file version 20260206: pads | No `net` token | Measured: KiCad's ODB++ export of `k10-one-resistor` lists the two pads, which have no token, under `NET $NONE$` (`crates/odbpp/tests/boards/k10-one-resistor`) |
| KiCad, file version 20260206: zones | No `net` token | Measured: `k10-footprint-zone`, whose README.txt gives both zones no net |
| KiCad, file version 20260206: shapes drawn on the board on copper | No `net` token | Measured: `k10-copper-nets`, whose netless polygon KiCad saved without one |
| KiCad, file version 20260206: tracks and vias | `(net "")` | Measured: `k10-copper-nets`, whose netless track and via KiCad saved so |
| KiCad, file version 20260206: pads | `(net "")` | Measured: `k10-copper-nets`, whose README.txt records that KiCad saves such a pad without the token |
| ODB++ | A copper feature listed under `NET $NONE$` in `eda/data` | Measured: the two pads of `k10-one-resistor` in `crates/odbpp/tests/boards`, whose source board has no nets |

These boards keep the field false:

- **Altium** boards with an arc, via, pad, or fill that has the net index `ff ff` and names a
  polygon. None of our boards has one. A track that names a polygon takes that polygon's net;
  when the file does not have the polygon or its net, the field is false too, with a note.
- **KiCad** boards of any other file version, boards with shapes that a footprint draws on copper,
  and boards with a track or via without a `net` token. None of our boards shows what a missing net
  means there.
- **ODB++** jobs with a copper feature that `eda/data` does not list, or with a drill hit that has
  no pad: the hit names no net.
- **Eagle**, **IPC-2581**, **Circuit JSON**, and **Gerber** files. There a missing net is only a
  missing statement: a pad in no signal, a `Set` without `net`, an element without a link to a
  source net, or an object without the `.N` attribute. No board of ours shows that it means no
  net. The **EasyEDA** reader reads no copper.

## Fonts

A stroke font is named. A TrueType font is named too, with no resource: the adapter does not put
font files in the document. Validation says so with `resource.unresolved` at the font, and a
note at the font of the text names it. A TrueType font whose name is empty is not stated at all.

A text that is in the document has no note on the whole text. A `target.feature_dropped` note is
at the detail that changed, below `/boards/board/texts/text-<index>`:

| Path | What changed |
|---|---|
| `font` | The font has no name or is not included, or the text is on copper in KiCad's own stroke font |
| `position` | The source places the text by its baseline and the document by its bottom edge, or the first letter starts farther along the line |
| `knockout` | The size of the box behind cut-out letters is not stated |

The document's size of a TrueType text is the font's em (see [the model](model.md)):

| Source | Size in the document |
|---|---|
| KiCad | The KiCad size times 1.4 x 358 / 358.25, so a KiCad board gets its own size back |
| Another source, with the font's file | The height times units per em, divided by the Windows cell (`usWinAscent` plus `usWinDescent`) |
| Another source, without a usable file | The height times 0.819, with `geometry.approximated` at `/texts/<index>/size`: the letters can be up to 9 percent larger or smaller |

The KiCad factor holds for every family we tried in KiCad 10.0.9: DejaVu Sans Mono, DejaVu Sans,
DejaVu Serif, Adwaita Mono, Noto Sans, Open Sans, Nimbus Sans, and Nimbus Roman, with 1000 and 2048
units per em. An Altium height is the Windows cell: the box that Altium stores with a text agrees
with the ink so computed, within 0.2 percent, for DejaVu Sans Mono on our boards, and for Calibri
and MS Reference Sans Serif on openly licensed boards. One text each in Consolas and Gadugi agrees
within 0.2 percent too, once we take off the 0.102 mm by which both sides of its box are larger;
we do not know where that margin comes from. Calibri and Consolas have a Windows cell that differs
from their `hhea` ascender and descender, and only the cell fits. Across those families the em is
0.752 to 0.859 of the height; for Arial, taken from the box of `one-ttf-text` and the outlines of
Nimbus Sans, which has its advance widths, 0.886. The fixed
factor lies in the middle. A symbol font can be far outside this range.

A one-line text placed by its baseline keeps it: its place moves down by 0.17 KiCad sizes, to the
bottom anchor. KiCad 10.0.9 puts the baseline there in every family above, and our DejaVu boards
show that an Altium text's place is its baseline. (Circuit JSON has a rule of its own:
[Where a text stands in Circuit JSON](#where-a-text-stands-in-circuit-json).) Along the line, KiCad starts the first letter at
its side bearing and Altium starts the ink at the anchor, which the note at the `position` says.

### Where a text stands in Circuit JSON

Altium places a string by the left end of the line its letters stand on: for a stroke font the
pen line starts there (our `altium-all-features` Gerber export starts the pen lines of "Sans" at
(25, 27), the text's own place), and for a TrueType font the ink starts there and stands on it.
The neutral document cannot say that: its anchors are the nine of a box. So `convert --to
tscircuit` moves such a text itself, from the place in the source board.

The definitions we vendor give a text `anchor_position`, `anchor_alignment`, and `font_size`
without saying what they are measured from ([`pcb_silkscreen_text.ts`](../../third_party/circuit-json/src/pcb/pcb_silkscreen_text.ts)),
and the repository's [README](https://github.com/tscircuit/circuit-json/blob/main/README.md) says
no more: it declares `anchor_alignment: NinePointAnchor`. Our assumption is the one our reader
draws with: the outer edges of the drawn letters of `tscircuit2024` (the alphabet's pen strokes,
0.09 of the size wide) lie on the anchor. So for `bottom_left`:

| Source font | The anchor, from the source's place, in the text's own frame |
|---|---|
| Stroke | Half a pen left. Down by half a pen and by what the lowest letter reaches below the line of the capitals (0.94897 of the alphabet's unit box) |
| TrueType | Not sideways. Down by what the lowest letter reaches below that line, so that the lower edge of the ink of the other letters is on the baseline |

Turned and mirrored texts, also on the bottom, move in their own frame. A `geometry.approximated`
note gives the farthest move of the file: a program that reads the anchor in another way can
draw the letters that far from there. We do not move a text of several lines, one that starts
with a space, one with a character the alphabet does not have, a knockout text, a turned note
text, or a mirrored fabrication note text; the note on the baseline stays for those, also for a
TrueType text that the adapter put by its bottom. The letters
are still those of Circuit JSON's font.

A Circuit JSON made from a neutral document has no source board: there the texts stay where the
document has them.

### How large a text is in Circuit JSON

Neither the definitions nor the repository's README say what `font_size` measures. Our reader
draws capitals 0.677974 of it high (pen line to pen line, 0.270996 to 0.94897 of the alphabet's
unit box) with a pen 0.09 of it wide, each character 0.692052 of it after the last, and lines
1.152 of it apart. Written as the source's height, a text was drawn a third too low. So for a
text of an Altium or KiCad board, `convert --to tscircuit` picks the size itself:

1. The size at which the capitals are as high as the source's. A stroke font's height is
   measured from pen line to pen line: Altium's height and KiCad's size are that (our Gerber
   export and [KiCad's text metrics](../kicad-text-metrics.md)). A TrueType font's capitals are
   measured as ink, in the font file (its `H`): an Altium height is the Windows cell and a KiCad
   size about 1.4 to the em, so neither is the capitals' height.
2. The size at which the longest line is as long as the source's, plus 9.5 percent.
3. For several lines, the size at which the block is as high as the source's.

The smallest of these counts, but never less than the size we wrote before (the source's height,
or for TrueType the KiCad size). The 9.5 percent keep Altium's Default font at its height: on the
lines of our `stroke-fonts` and text boards, Circuit JSON's letters are 3 to 9.1 percent longer
at that height. Narrow characters make a short string differ more ("R1" by 24 percent). Sans Serif,
Serif, and most TrueType fonts are narrower than Circuit JSON's letters, so their texts get lower
capitals than the source's, and a `geometry.approximated` note says by how much.

Without the widths of a stroke text's letters we take the first size. Without the font file of a
TrueType text we keep the size we wrote before. A note says so in both cases. Widths of installed
fonts are not used, so the result does not depend on the computer.

Eagle's `size` keeps its own value: no board of ours shows what height it means. The neutral
document and a Circuit JSON made from it keep their sizes. Our reader turns Circuit JSON text into
strokes, so a file read back has the letters at the height drawn, and a file by others is drawn
as before. We write no `knockout_padding`, so a knockout text's box keeps Circuit JSON's default
of 0.2 mm.

## Text on copper

The ink of a text on a copper layer is copper. A program that opens the board draws editable text
in a font of its own choice, and wider letters can then run over a track. On an openly licensed
board, KiCad drew such text across tracks and vias that the letters in the source do not touch. So a text on copper keeps the shape it has in the source, or it is left out:

| Text on a copper layer | What we write |
|---|---|
| In a TrueType font that the board embeds | A copper region with the outline of each letter and its holes, and no text beside it. A `target.intent_flattened` note at `/texts/<index>` says that it is no longer editable. When the text was part of a footprint, another one at the region's `owner` says that the letters no longer move with the part |
| In KiCad's own stroke font | Text, with its pen width and its bold and italic marks. A KiCad board draws it in the same letters. The Circuit JSON writer names a font of its own, so check such text there; the note at its font says so |
| In KiCad's own stroke font, in a text box, with more than one word in a line | Nothing. The font's widths decide where the lines break, and the document does not hold them |
| In a TrueType font that is not in the board file, or whose file is not usable | Nothing |
| In a stroke font of another program, such as Altium's | Nothing. The letters we draw for these on the silkscreen are close, not exact |
| Cut out of a filled box (knockout or inverted), in a TrueType font | Nothing. We do not have the exact box |
| On a plane layer | Nothing. No board of ours shows whether such text is copper or is cut from it |
| With a character its font does not have, longer than 1000 characters, or over the limits below | Nothing. Part of a text would be wrong without looking wrong |

"Nothing" comes with a `target.feature_dropped` note at `/texts/<index>`, which gives the text, its
height, its place, and what is uncertain. We chose to leave these out because no other form is safe.
Letters in a similar font can touch other copper, and so can a box around them. Missing letters
cannot make a short. We do not look for the font among the installed ones: the result would then
depend on the computer.

We write the letters as copper regions and not as drawings, because both writers can write a
region. KiCad gets filled shapes and Circuit JSON gets copper pours, each with its holes. A drawing
on copper is left out of Circuit JSON, and it has no net. The region has no net either: it is
`unconnected` or `unknown` by the rule in [Copper on no net](#copper-on-no-net).

The outlines come from `crates/board-text`, which also draws text for the overlays. A letter's
curves become straight edges that stray at most 0.001 mm from them; for letters over 50 mm high, at
most 1/50,000 of the height. The note gives this distance. Text of a KiCad board has the points that
KiCad itself draws (see [the measurement](../kicad-embedded-font-probes.md)), and its note gives no
distance.

One board may have 20,000 letters on copper with 400,000 points together. They count against the
work of the [budget](#large-boards), and a font file is read as untrusted input.

`crates/board-neutral/tests/copper_text.rs` checks this. None of our boards has text on copper in an
embedded font, so the tests move a silkscreen text to copper. They compare it with README.txt, with the
Gerber file Altium wrote for `text-frames`, and with KiCad's STEP file of `embedded-font`.

## The sheets of the stack

The Altium and KiCad readers list the sheets of the stack; [KiCad stack-ups](#kicad-stack-ups)
says what the KiCad reader adds. The Altium reader lists every sheet of the board from the top face down: solder mask, copper, and
dielectric, each with its name and thickness, and a dielectric or mask also with its material and
dielectric constant when the file states them. Each becomes a stratum that touches the next. A copper sheet links to its copper
layer, a mask sheet to the mask layer of its side, and a dielectric to no layer.

- Overlays and paste have no thickness in the stack, so they are no sheets.
- A board with several stacks gives the sheets of the stack its thickness comes from. `rigid-flex`
  gives its rigid stack of 1.6 mm, and `flex` its only one of 0.19 mm.
- When one sheet has no thickness, the reader lists no sheets and says so in a note.
- When the sheets differ from the board thickness by more than 0.001 mm, we do not use them. A
  `target.feature_dropped` note at `/strata` gives both numbers.
- A second mask on one face, or a mask between copper layers, stays a stratum without a layer,
  with a note at `/strata/<index>/kind`.

Where no sheets are used, the stack has the copper at its known positions and one stratum of
unknown thickness for all the rest. Such a stack is not written to KiCad.

| What we read in `/Board6/Data` | Measured |
|---|---|
| `V9_STACK_LAYERn_COPTHICK` and `V9_STACK_LAYERn_DIELHEIGHT` are the thickness of copper and of the other sheets | `four-layer.PcbDoc`: the nine sheets of its README.txt, 1.812 mm in all |
| `V9_STACK_LAYERn_LAYERID` is the number of the layer. `0x01000001` is Top Layer. The inner signal layers start at `0x01000002` and the internal planes at `0x01010001`. `0x0100ffff` is Bottom Layer | `four-layer.PcbDoc` has `0x01000002` and `0x01000003` for Layer 1 and Layer 2, with a track on layer byte 2 and one on 3; `four-layer-planes.PcbDoc` has `0x01010001` and `0x01010002`, with the plane copper on `PLANE1` and `PLANE2` |
| `V9_STACK_LAYERn_DIELTYPE` is 3 on solder mask | Both masks of `four-layer.PcbDoc` and `rigid-flex.PcbDoc`; the dielectrics have 0, 1, or 2 |
| `V9_STACK_LAYERn_DIELMATERIAL` is the material | `one-track.PcbDoc`: `FR-4`, as in README.txt |
| `V9_STACK_LAYERn_DIELCONST` is the dielectric constant | `one-track.PcbDoc`: `4.800`, and README.txt has Dk 4.8 |

### KiCad stack-ups

The KiCad reader takes its sheets from `setup` > `stackup`. A dielectric of several sheets gives
one stratum for each, all with the name of that dielectric. Each sheet keeps its thickness,
material, dielectric constant, and loss tangent, and `F.Cu` and `B.Cu` keep the `copper_finish`
word. It lists no sheets when the stack-up does not run from `F.Cu` to `B.Cu` with every copper
layer and a thickness for each copper and dielectric sheet.

The document keeps the type of a dielectric (core or prepreg), its `color` as the stratum's
`color` attribute, and a locked thickness as the stratum's `locked`. The material of a silkscreen
is the `material` attribute of its layer. The stack itself keeps what it asks of the board maker:
`dielectric_constraints` as `impedance_controlled`, `edge_connector` as `edge_connector` and
`bevelled_edge_connector`, and `castellated_pads` and `edge_plating` under their own names.

The neutral document's `appearance` holds only colors that the source file states. A solder mask
or silkscreen color that a file gives by numbers is `rgba` alone (Altium's are those of its 3D
view, saved with the board). A color that a file gives by a word keeps the word as `source`; a
`#RRGGBB` word also gives `rgba` its own numbers, and a Gerber job file's or tscircuit board's
color name gives no `rgba`, because the file gives the name no value. The default colors of our
KiCad and tscircuit readers, which the file lacks, are left out. The name of a copper finish
(Altium, a Gerber job file, KiCad) is the `finish` of the outer copper sheet, and a color that
both finishes share is `appearance.surface_finish`; a finish thickness is not carried. Circuit
JSON has one solder mask color and one silkscreen color (the top's) and no copper finish.

A KiCad board without a stack-up states no thickness for any sheet. Its copper layers stand in the
stack in order with no thickness, and nothing about the stack is noted: the reader's default
planes serve drawing only.


| What we read | Measured |
|---|---|
| The bare word `addsublayer` starts the next sheet of a dielectric | `k10-sublayers.kicad_pcb`, which KiCad 10.0.9 saved: three sheets of 0.11, 0.13, and 0.17 mm |
| `material`, `epsilon_r`, and `loss_tangent` of a sheet | `k10-sublayers.kicad_pcb` and `stackup-4layer-0p8-resaved.kicad_pcb` |
| `copper_finish` | `k10-four-layer-stackup.kicad_pcb` (`None`) and `k10-all-features.kicad_pcb` (`ENIG`) |
| `color` on a dielectric sheet, also on a further one | `k10-fab-stackup.kicad_pcb`, which KiCad 10.0.9 saved |
| `(thickness N locked)` | `k10-fab-stackup.kicad_pcb` |
| `dielectric_constraints`, `edge_connector`, `castellated_pads`, `edge_plating` | The [published board format](https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/), "Stack Up Settings"; all but `castellated_pads` also in `k10-fab-stackup.kicad_pcb` and its job file |

A list `(addsublayer ...)` is not what KiCad saves: KiCad 10.0.9 drops it, so we leave it out with
a note.

## Large boards

The conversion looks up owners, layers, and nearby holes in indexes, so its work grows with the
number of objects and of contours that lie close together, not with the square of all of them.
It spends work units and counts notes under a budget, as [the library](interfaces.md#work-and-size-limits)
describes. `convert_within` refuses with `budget.max_work_units` or `budget.max_output_bytes`
when a limit is passed, and with `convert.invalid` when the outline, the layers, or the stack are
not valid; that message gives the number of findings and names the first eight. `convert` uses the default
budget, and its error text starts with the same `budget.` code. A plane whose contours have more
than 20,000,000 pairs of edges near each other keeps its holes as they were read, as before.
A drawn pad on all copper costs eight units for each line or arc on each copper layer, because
every layer gets a copy of the shape.

`crates/board-neutral/tests/large_boards.rs` builds boards of thousands of objects in code and
takes them through both writers. It checks counts, work, and refusals, never time.

To find unwritten top-level fields, we name the fields of the document and the board instead of
copying their geometry into JSON. The field lists are exhaustive, so a new model field needs an
explicit decision. Smaller object views keep metadata, locks, line styles, owners, and fill settings
while leaving out geometry that we already write. Picture files and known extensions keep their
existing notes, and each writer keeps its own rules for empty values.

## Objects that are not valid

A board file can hold an object that the neutral document does not allow. We keep the rest of the
board and say in a note what became of the object. A valid document passes this step unchanged.

- **Lines and arcs without a length** are left out of every contour. A line that ends where it
  starts, or an arc with a radius of zero, moves nothing, so its neighbors still meet and the
  shape stays the same. That needs no note.
- **A pad with a size of zero** has no copper on that layer, so we write `no_copper` there. The
  pad keeps its hole, number, net, and mask settings. A size of zero in one direction only has no
  copper either, and gets a `target.feature_dropped` note at `/copper/<index>/size`.
- **A pad or via on a layer that the board does not have** is left out with a note at
  `/copper/<index>`.
- **A line or arc with a width of zero** cannot be written: the document has no line without a
  width. On a silkscreen or mechanical layer (with courtyards and assembly drawings) we give it a
  width of 0.1 mm, with one `geometry.approximated` note for the whole board that names the width
  and the count. KiCad 10.0.9, run as a program, gives a zero-width line or arc that same width
  when it loads a board. Our own CC0 boards have no such line, so no Gerber of ours shows what
  Altium plots for one; openly licensed boards have them on mechanical layers and on the top
  overlay. On copper, solder mask, paste, and outline layers a stated width could change the
  product, so the line or track is left out, with a note that names the layer and the place. A
  filled area has no border of its own and stays.
- **A contour that crosses itself** is taken apart where it meets itself, as described below.
- **Every other object that validation refuses** is left out: a track, via, filled area, drawing,
  text, design rule, variant, pad, or part. Its `target.feature_dropped` note has the object's
  path, and its text gives the finding's code and path. A part goes with its pads and its entries
  in the variants; its drawings and texts stay on the board, with a note at their `owner`. A rule keeps its source record.

After each change we validate again, at most four times in all. We refuse with `convert.invalid`
when a finding is about the outline, the layers, or the stack, or when the document is still not
valid after that.

### Contours that cross themselves

What such a contour encloses depends on a fill rule, and our reader model has none. We cut the
contour wherever it meets itself, and count how often it goes around each part:

| The contour | What we write |
|---|---|
| Goes around no point more than once, like a figure eight | One area for each part. The even-odd rule and the nonzero rule agree here, so no rule is needed. The lines and arcs stay exact |
| Holds a part that encloses nothing, like a small step back at a corner | The same contour without that part. A part encloses nothing when it is no wider than 0.00001 mm on average |
| Goes around a sliver twice, a part no wider than 0.01 mm on average | The areas, with the sliver counted once. The rules differ only in the sliver, and the note gives its area |
| Goes around a larger part twice | Nothing: the two rules differ, and we do not choose. The object is left out with a note that gives the size of its contour |

A piece that still crosses itself after this step, as validation sees it, is left out alone, and
the other pieces stay. Its note gives its size: a `source.recovery_applied` note for slivers, and a
`target.feature_dropped` note for anything wider. This repair serves filled copper areas, pads,
drawings (mask and paste openings with them), pour outlines, and keepouts. The board outline has its
own rule, below.

A repaired contour gets a `source.recovery_applied` note with the place of the crossing in
millimeters. For a filled area, we join its holes after this step, and a hole goes to the part it
lies in. When a hole would cut several parts, we leave the area out.

A hole is taken apart the same way. When that is not certain, we keep its area without the hole,
and the note says that copper was added there.

The board outline must stay one contour. When it does not, or when a cutout is not certain, we
refuse the board, and the message says where the crossing is, in millimeters.

Before we refuse for the outline or a cutout, we try to take out its steps shorter than 0.01 mm:
a line or an arc that goes out and back, or runs a little way along the next one. We also do this
when cutting the contour leaves a sliver that still crosses. No part of the contour moves by more
than 0.01 mm, and a `target.setting_derived` note says where it crossed and how many steps we took
out. A crossing that is left after that refuses the board as before.

A cutout that lies wholly outside the outline cuts nothing. We leave it out, with a note. A part
that waits beside the board can bring such a cutout with it.

`crates/board-neutral/tests/bad_objects.rs` builds a small board in code for each of these cases.
None of our test boards from a design program has such an object.

## Solder mask settings

A pad or via may state for each side whether the mask covers it (tenting), and how far the mask
opens past its copper (the margin). The neutral padstack keeps both by mask layer. The Altium
reader lists no mask layer, so we add `mask-Top` and `mask-Bottom` when a setting or a [sheet of the
stack](#the-sheets-of-the-stack) needs them. Only a sheet gives them a thickness.

| Source | Neutral padstack |
|---|---|
| Tented or open, by side | `tenting` on the mask layer of that side. A side the source does not mention stays unknown |
| An expansion of the pad or via itself | `margins` on that side, with no `inherited_from`. It stays on a tented side too |
| The board's expansion | `margins` on each open side without a value of its own, with `inherited_from` set to `board_rule`. A via takes it only on the sides its ring reaches |
| A footprint's expansion | `margins` on each open side of its pads without a value of their own, with `inherited_from` set to `footprint` |

The document has no field for the board's expansion itself, so a `target.intent_flattened` note at
`/solder_mask_expansion` gives its value and counts the pads and vias that took it. When none
did, the note is `target.feature_dropped`.

A bottom footprint is described as if placed on top, so its two sides change places, and its inner
copper layers mirror through the stack ([frames and sides](model.md#frames-and-sides)). This holds for
every source, because every adapter goes through `board-neutral`.

The numbers come from the README.txt of our Altium boards: 0, 0.05, 0.15, and 0.2 mm on the
`mask-expansion` boards, eight different pads on `pad-mask-overrides`, and the tented sides on
`vias-tenting` and `vias-tented-rule`. What KiCad can hold of them is in
[Mask and paste](kicad-writer.md#mask-and-paste). No board has a bottom part with a mask
setting of its own, so that test changes one in memory.

## Solder paste of pads

The Altium reader says how much paste a pad gets when the pad has no hole and has copper on one face. We
write it on the paste layer of that face. When the board lists no paste layer, we add `paste-Top` and
`paste-Bottom`.

The KiCad reader says it for each paste layer a pad names, so also for a pad with a hole (pin in
paste), on either side or both. A surface pad that does not name the paste layer of its side gets no
paste. The expansion is the pad's `solder_paste_margin`, else its footprint's, else the setup's
`pad_to_paste_clearance`, which counts as the board's rule. KiCad 10.0.9, run as a program, plotted
paste layers in this order of precedence from copies of `k10-one-thru-hole-pads` with these tokens
added. A nonzero margin ratio, from the same three places, is kept beside the expansion as the
margin's `ratio`: each axis of the opening grows by the expansion plus that share of the pad's size
along it, as KiCad plots `k9-paste-ratio`. The KiCad writer writes both; the Circuit JSON writer
leaves such paste out, with a note.

A custom pad is different: KiCad moves its whole outline, with its anchor and shapes, by the
expansion plus the ratio times the anchor's width, on both axes, as it plots `k9-custom-paste`. The
neutral shape does not keep the anchor, so the reader writes that distance as the pad's own
`absolute` margin, without `ratio` or `inherited_from`, and a note counts these pads. The stencil
opening stays the same, but a later change of the board's or footprint's paste setting does not
reach such a pad.

With a layer mapping, a KiCad pad
that the mapping leaves as it is keeps its paste, and a note counts the pads whose paste is omitted.
A pad that moves to another copper layer also keeps how pours join it.

With a layer mapping, the paste of an Altium pad goes where its copper goes:

| The mapping puts the pad's layer on | Paste of the pad |
|---|---|
| Nothing new (the pad's layer stays) | Kept |
| The top or the bottom of the copper | Kept, with the same margin, on the paste layer of that face |
| An inner layer of the stack | None, and no note: an inner pad gets no stencil opening |
| Every copper layer (`copper-Multi-Layer`), or a layer with no known place | Omitted, with a note |
| A drawing, paste, or mask layer, or nothing | Omitted, with a note: the pad is no longer a pad |

A pad through the board has no paste setting in the Altium reader, so a mapping takes none from it.

| Source | Neutral padstack |
|---|---|
| The board's paste rule | `margins` on the paste layer, with `inherited_from` set to `board_rule` |
| An expansion of the pad itself | `margins` on the paste layer, with no `inherited_from` |
| A footprint's paste margin or ratio, for a pad that sets neither | `margins` on the paste layer, with `inherited_from` set to `footprint` |
| No paste | `no_copper` on the paste layer |
| Unknown | Nothing |

A `target.intent_flattened` note at `/pad_paste` gives the rule's value and counts the pads that took
it.

The numbers come from our Altium boards. On `paste`, the rule is -0.05, one pad has 0.1, and one has
no paste. On `all-features`, the paste files that Altium wrote have an opening for each of the 107
pads without a hole, the size of its copper, and none for the 17 pads with one. Three cases stay
unknown, because no board shows them: a paste rule for some objects only, a pad on all copper layers
without a hole, and an Altium pad with a hole and paste of its own, which a note counts. We list the
[boards they need](../altium-design-rules.md#test-boards-needed).

## Drawn pad copper

The readers give pad copper as contours, on inner layers even when the source names a circle or a
rectangle. When a contour is exactly a circle (arcs of one center and radius that make one full
turn), or a rectangle, an oval, or an evenly rounded rectangle along the pad's axes, we write that
shape by name, with its offset when its middle is not the pad center. We compare within
0.000001 mm, not to simplify a drawing. Every other contour stays drawn.

## Designed pours

A reader may give a pour as the designer drew it: the boundary, the layer, the net, and which of
the copper regions are its saved fill. Only the Altium reader does, for solid pours with straight
edges. Such a pour becomes a zone. The saved copper is the zone's fill and is not written a second
time as copper regions, so the document holds the same copper as it did without the zone. The fill
is `current`: it is the copper that the board file holds, and the copper that Altium shows and
plots from that file.

The zone gets the clearance of the first clearance rule, switched on, that is for the pour: one for
every object, for polygons, for its net, or for a net class with its net
([evidence](../altium-region-nets.md)). Rules for other nets and classes that come before it are
neutral rules with a higher priority. It gets a thermal relief from a connect rule that is switched
on, is for every object, and comes before every other connect rule. A rule that we cannot place and
that comes first may hold for the pour, so the value is then left out.
Its minimum width is the pour's neck width, unless the pour keeps narrow necks, and its island
removal is the pour's own ([evidence](../altium-region-nets.md#what-becomes-of-each-pour-setting)).
A target that fills the zone again uses its own values for what is left out.

### Pour order

Two pours of one net (or both of no net) whose outlines on one layer touch or overlap, or lie one
inside the other, need different priorities: KiCad reports "zones intersect" for equal ones, and
fills the same area whichever of the two is higher (measured in
[the KiCad writer's zone priorities](kicad-writer.md#copper-regions-zones-and-keepouts)). The pour
with the smaller outline goes above, and of two equal outlines the later pour, unless the order
against other nets already puts one of the two higher. Outlines within 0.001 mm of each other count
as touching. A `target.setting_derived` note names these pours.

For pours of different nets, a target that fills zones again needs to know which of two overlapping pours is filled first, or
it can leave one of them empty. We do not read an order from the board. We derive it from the saved
copper: where the outlines of two pours on one layer overlap, farther than the clearance (0.25 mm
when the board states none) from both outlines, and the saved copper of exactly one of them lies
there, that pour ranks above the other. When both have copper there, we pass over the copper at
pads, vias, and tracks of each pour's own net, which is there in either order. Each pour gets the
lowest priority that is above every pour it ranks above, and a `target.setting_derived` note says
that the priority is derived. A pour that no other pour settles gets no priority. A pair with
copper of both or of neither, and pairs that form a cycle, get no order, with one counted note.

The overlap is sampled, so copper in it that is narrower than the edge zone can be missed. The work
is limited: a board with too many overlapping pours keeps the order found up to the limit, with a
note.

Every other pour stays as copper only, with a note that says why: a hatched or outline-only pour,
a pour with an arc or another curved edge we could not read, a pour without saved copper, and a pour with anything we could not read.
A zone that validation refuses becomes plain copper regions again, with a note. These notes are
made only here; the notes of the read, which package manifests hold, do not change.

KiCad gets a zone with its saved fill when the clearance, the minimum width, and the pad connection
are known and the KiCad files have the clearance rules that the zone follows, and else the saved
fill as [filled shapes](kicad-writer.md#saved-fills-and-a-refill).
Circuit JSON has no zones, so it gets the fill as pours, one for each filled region.

## Repeated designators

A neutral document names one component by a designator. When several parts of a board have the
same one, as all 15 do on `k10-text-upright`, the first keeps it. Each later part keeps
everything else and gets an empty designator, with a `target.feature_dropped` note at its own
path, such as `/components/3/designator`. A variant that names this designator changes the first
part. A reader gives a pad's part by designator too, so the pads of all these parts go to the
first one, each with a note at the pad's `owner`. They stay in their place on the board.

## Texts without letters

The KiCad reader keeps a knockout barcode with a hidden caption as an empty text. The neutral
text has no field for the symbol, so we leave the text out with a note at its path, such as
`/texts/0`.

## Pad numbers

A pad number is text: `1`, `A7`, or a name such as `GND`. Each reader takes it from here:

| Source | Pad number |
|---|---|
| Altium | The pad's name in its `Pads6` record, for plain, octagonal, chamfered, and custom pads. A name of length zero states that the pad has no number. A name that is not readable text is left out with a reader note |
| KiCad | The pad's first string; an empty one states that the pad has no number |
| Eagle and Fusion | The package pad's `name`, the one a `contactref` uses |
| Circuit JSON | The `pin_number` of the pad's source port; else no number when the only port hint is `""`; else the first all-digit port hint, or the first hint; else the port's name |
| IPC-2581 | The `pin` of the pad's `PinRef` |
| ODB++ | The pin name of the part's `TOP` record that `eda/data` links to the pad |
| Gerber | The second field of `.P`, on pads that a component layer gives to a part |

The `NPTH0` that our IPC-2581 and ODB++ exports hold for a pad without a number is not a name
of the board, so we leave such a pad without one. Bare holes have no number.

## Fitted state, properties, and variants

| Reader field | Neutral field |
|---|---|
| `Placement::fitted` | `Component.fitted`, always known. The reader model does not separate a part marked as fitted from a part without a mark, so both become `true` |
| `Placement::source_kind` | The component property `source_kind`, when it is not empty. Only the Circuit JSON reader supplies it |
| `Variant::name` | The variant's name; an empty one is left out. IDs follow the order of the list |
| `Variant::not_fitted` and `Variant::fitted` | `fitted` of the override of that component |
| `Variant::values` | `value` of the override of that component |

A variant names its parts by designator, and the neutral document by component ID. We match
the designators exactly. These get a `target.feature_dropped` note at their own path, such as
`/variants/0/values/1`:

- a designator that the board does not have;
- a part listed as fitted and as not fitted, where not fitted wins;
- a second value for the same part, where the last one wins.

An Altium board file has no variants of its own. They are in the project file, so a caller
reads that too and sets them on the board before converting it, as our tests do with
`variants-project`: Lite does not fit R2, and Alt gives R1 the value 22k.

## Altium end to end

We read every committed Altium test board, convert it, write it with both writers, and read
the results back with our KiCad and Circuit JSON readers
(`crates/dutchman-electronics/tests/altium_neutral_round_trip.rs`). Each object must come
back within 0.001 mm, or a loss note must name that object. An object inside the envelope
below must come back, and nothing may come back that the source does not have. Numbers from
the boards' README.txt are also checked directly on the final read.

| Altium content | In KiCad | In Circuit JSON |
|---|---|---|
| Outline and cutouts | Lines and arcs | Lines; arcs become chords within 0.0001 mm, with a `geometry.approximated` note. Round cutouts stay exact |
| Thickness | Kept | Kept |
| Sheets of the stack | Order and thickness of copper, dielectric, and solder mask. Names, materials, and dielectric constants are left out | Left out, with a note at each field of a sheet under `/boards/board/stackup/strata`. A substrate of one material that Circuit JSON names, such as FR-4, is written as the board's `material` |
| Tracks and track arcs | Kept on outer copper, and on inner copper of a stack with an even number of copper layers up to 32, with or without a net | Kept on outer copper, and on up to eight inner layers, with or without a net; arcs become chords |
| Vias | Through, blind, and buried vias, with or without a net, on a stack with an even number of copper layers up to 32. No ring on internal planes | Through, blind, and buried vias, with or without a net. A plane is listed where it joins the hole |
| Surface pads | Every shape on our boards: round, oval, rectangular, and rounded rectangular; octagonal, chamfered, and custom ones as custom pads with the same outline | The same shapes. What is not round, oval, rectangular, or rounded rectangular becomes [polygons](tscircuit-writer.md#surface-pads-that-no-plain-shape-holds) |
| Through-hole pads | The same shapes, with a round hole or a slot at any turn, plated or not. A plain pad may have a back shape of its own. A pad with a square hole is left out | Every plated pad with a round hole or a slot. Arcs of a drawn pad become chords. Layer differences use a common plated ring with each larger layer as copper sharing its port; any other difference is written as the shape that is right on the most layers, with one note for all pads that lose the same copper. Copper with gaps is noted: see [the writer](tscircuit-writer.md#plated-pads-that-no-element-holds). An unplated hole is a hole of its own, with a surface pad for the copper left on each layer. A pad with a square hole is left out |
| Pad numbers | Kept | Kept as the pad's port hint, and as the name of its port when it has a net |
| Solder mask settings | Pads: the tented side, and one margin for both sides. Vias: tenting on both sides, without a margin | Surface pads: tenting or a margin. Plated pads: one margin for both sides. Vias: tenting on both sides, without a margin. [The rest gets notes](tscircuit-writer.md#solder-mask-of-pads-and-vias) |
| Net names | Kept, including the nets of pads | Kept, including the nets of pads |
| Components | Designator, place, turn, side, value, footprint name, and fitted state | Designator, place, turn, side, and fitted state |
| Assembly variants of the project | Name, fitted parts, and values | A note for each variant |
| Filled copper regions | Filled shapes with their net, on outer copper and on inner copper of a stack with an even number of copper layers up to 32. Holes join the edge through zero-width bridges, with a `target.intent_flattened` note | Kept with their net, exact holes, and exact arcs, on outer copper and on up to eight inner layers |

| Silkscreen of a part, and the text of its designator | In the footprint of the part, on both sides. The designator is the footprint's own field | Drawings and texts of the board, with a note at the `owner` |
| Mechanical layers | Drawings and texts that `convert` reads. Courtyards and assembly drawings go on the courtyard and Fab layers of their side, and every other layer on a user layer with its name | A note for each |

Everything else in these rows is left out with a `target.feature_dropped` note at the
object's path, such as `/boards/board/routes/copper-3`. In Circuit JSON, that covers plated
square holes. In KiCad, graphics, mask openings, and
texts are written on the layer of the same kind and side, and text on copper follows
[its own rules](#text-on-copper); one without such a layer gets a note. In Circuit JSON each mask
opening, text, and graphic carries a note, except a
[drawing on copper](tscircuit-writer.md#drawings-on-copper) and a silkscreen graphic that is
[written whole](tscircuit-writer.md#what-a-note-names).

In KiCad, a square hole is the only thing that keeps a pad of our Altium boards out. KiCad 10.0.9,
run as a program, has only round and oblong drills, and it refused files with other drill shapes.
The note at the pad's path says so. Two pads have such a hole: pad 4 of `pad-hole-shapes` and
`SQH` of `all-features`. Every other pad must come back with its number, net, outline, place,
hole, plating, and layers. For the octagonal, chamfered, and custom pads, the pads with a back
shape, and the slots turned 45 degrees, the tests also compare the numbers in README.txt.

A middle shape of a pad's own is lost before that: our Altium reader draws the inner layers with
the top shape, and its note counts such pads. `pad-stack-tmb` and `all-features` have one each.
No test board has an octagonal or custom pad with a different back.

A number is absent, empty, or text. Empty means that the source states that the pad has no
number: KiCad gets `(pad ""` and Circuit JSON gets `port_hints: [""]`, with no note. Such a Circuit
JSON pad on a net still needs a port, which gets a generated name. Absent means unknown. Our
Gerber, Eagle, IPC-2581, and ODB++ readers leave an empty or generated name absent, because
our test files do not show that it states anything.

We do not make up a pad number that a source does not give. Such a KiCad pad gets an empty
name and keeps its net. Such a Circuit JSON pad on a net gets a port with a generated name, such
as `unnumbered-pad-3`, that keeps the net. The conversion notes it at the pad's `number`. Every
pad on our Altium test boards has one. A pad without a component is held by a generated
component named `loose-pad-` and a number, which the document marks as
[holding only pads of no part](model.md#components-pads-and-drilling), with a note at the pad's
`owner`. The numbers go by the places of the pads on the board, from left to right, so they stay the
same when the source lists its objects in another order, and they skip a name that a real part has.
Circuit JSON gets the pad without a part, and KiCad a footprint that is out of the bill of materials
and the position files.

## KiCad end to end

We do the same with every KiCad 10 test board of our own, the ones whose names start with
`k10-` (`crates/dutchman-electronics/tests/kicad_neutral_round_trip.rs`), under the same rules.
For KiCad we also compare each silkscreen drawing, mask opening, and text one by one.

| KiCad content | In KiCad | In Circuit JSON |
|---|---|---|
| Outline and cutouts | Lines and arcs | Lines; arcs become chords within 0.0001 mm, with a `geometry.approximated` note. Round cutouts stay exact |
| Thickness | Kept | Kept |
| Tracks and track arcs | Kept with their net, on outer and inner copper | Kept with their net, on outer copper and on up to eight inner layers; arcs become chords |
| Vias | Through, blind, and buried vias with their net. A microvia comes back as the blind via of the same layers | The same |
| Surface pads | Every shape of our boards. A trapezoid, a chamfered rectangle, and a custom shape come back as the same outline | Every shape of our boards. What is not round, oval, rectangular, or rounded rectangular becomes [polygons](tscircuit-writer.md#surface-pads-that-no-plain-shape-holds): arcs become chords, and copper in several pieces becomes several pads on one port |
| Pads with a hole | Round holes and slots, with or without plating. The copper may be set off from the hole | Every plated pad with a round hole or a slot. Arcs of a drawn pad become chords. Layer differences use a common plated ring with each larger layer as copper sharing its port; any other difference is written as the shape that is right on the most layers, with one note for all pads that lose the same copper. Copper with gaps is noted: see [the writer](tscircuit-writer.md#plated-pads-that-no-element-holds). An unplated hole is a hole of its own, with a surface pad for the copper left on each layer |
| Pads whose shape differs between layers | Kept when the front, the inner layers, and the back each have a named shape. A pad with a trapezoid on one layer only gets a note | A common plated ring and each larger layer as surface copper on the same port. Any other pad gets the shape that is right on the most layers, with a note that names the pads and the differing layers |
| Pad numbers | Kept, empty ones too; an unknown one becomes empty, with a note | Kept, empty ones too; a pad with an empty or unknown one on a net gets a generated port name |
| Net names | Kept on tracks, vias, pads, and filled copper. Our KiCad reader does not read the net of a filled shape back | Kept |
| Components | Designator, place, turn, side, value, footprint name, the library in front of it, and fitted state | Designator, place, turn, side, and fitted state |
| Assembly variants | Name, fitted parts, and values | A note for each variant |
| Zones | A zone with its outline, settings, and saved fill, when the clearance, the minimum width, and the pad connection are known. Else the saved fill, as filled shapes with the zone's net. Holes join the edge through zero-width bridges | The saved fill, with its net and exact holes |
| Shapes drawn on copper | Kept, without a net. A curve is kept as its short lines | Kept, without a net: lines and arcs as traces, filled shapes as pours. A curve is kept as its short lines |
| Silkscreen drawings | Kept. A whole circle that is only stroked comes back as two half circles | Lines, whole circles, and filled rectangles at any turn are kept, and arcs as chords. The owner of a drawing gets a note. Other filled shapes are left out, each with a note |
| Solder mask openings | Kept as filled shapes | A note for each |
| Texts | Text, place, height, turn, side, anchor, and knockout, on silkscreen, copper, and solder mask. The font, if it is not KiCad's own, and the width of a text box get notes. The pen width is kept. On copper, some texts become outlines or are left out: see [Text on copper](#text-on-copper) | On silkscreen and copper, in the target's own font, with a note. A text on the solder mask gets a note |
| QR barcodes | Each dark square is kept as a filled shape, and a shown caption as a text. The symbol of a knockout barcode is left out, with a note at its text | The squares on copper. The others get notes |
| Bodies of parts | A note | A note |

Drawings on fabrication, courtyard, and user layers do not reach the neutral document: our
KiCad reader leaves them out with a note of its own.

## Circuit JSON end to end

We do the same with every Circuit JSON test board of ours, and with both boards of the panel
(`crates/dutchman-electronics/tests/tscircuit_neutral_round_trip.rs`). The checks are those of the
Altium boards, with one more: every silkscreen stroke and filled area must come back within
0.001 mm, whatever the notes say, and no other ink may appear.

| Circuit JSON content | In KiCad | In Circuit JSON |
|---|---|---|
| Outline and thickness | Kept | Kept |
| Cutouts | Kept, as lines and arcs | Kept. Round ones stay exact; other arcs become chords within 0.0001 mm, with a `geometry.approximated` note |
| Unplated holes | The opening is kept, as a cutout in the board edge. That it was drilled is not | The same: a cutout, no longer a `pcb_hole` |
| Traces | Kept, with layer, width, and net | Kept, with layer, width, and net. A trace that changes sides becomes one trace for each straight piece |
| Vias | Kept | Kept |
| Surface pads | Rectangles, turned rectangles, pills, turned pills, and polygons | The same |
| Plated holes | Round, pill, and rectangular pads at any angle, with round holes or slots. Also a polygon pad with a hole off its middle. An `oval` is read as a pill | The same. An `oval` is written as a pill |
| Pad numbers | Kept. A pad with an unknown one gets an empty name, with a note | Kept. A pad with an unknown one stays without one, with a note |
| Net names | Kept. A connection without a named net uses the name the file shows for it, such as `.R1 > .pin2 to .R2 > .pin1` | The same |
| Components | Designator, place, turn, side, footprint name, and fitted state. The kind of part, such as `simple_resistor`, becomes a hidden field | Designator, place, turn, side, and fitted state. Every part is written as `simple_chip`, with a note for its own kind |
| Pads without a component | Each comes back without one. In KiCad, a footprint marked as no part holds it | Each comes back without one, and no part is written |
| Copper pours | Filled shapes with their net, inner layers included. Our KiCad reader does not read that net back | Kept with their net |
| Silkscreen lines, rectangles, and circles | Kept | Kept. Rounded corners become chords within 0.0001 mm, with a note |
| Silkscreen text | Kept as the pen strokes we draw for it, no longer editable | The same |
| 3D models | Left out, with a note | Left out, with a note |

Our reader leaves out solder paste, fabrication notes, and courtyards, and counts them in its own
notes, which stay on the converted document. The board that holds the panel is left out as well: each
board of a panel is converted on its own and keeps its place.

A stroke or a trace that ends where it starts has no length. It is a dot as wide as its pen or
trace, so it is written as a filled circle of that size, with a note. One without a width draws
nothing and is left out with a note. tscircuit's glyphs for `<` and `>` hold such strokes.

A trace, a pad, or a filled area that the source ties to no net gets a note at its `net`: Circuit
JSON does not say whether such copper is on no net.

Gerber sets have their own page: [Gerber sets end to end](gerber-end-to-end.md).

ODB++ jobs have their own page: [ODB++ jobs end to end](odbpp-end-to-end.md).

IPC-2581 files have their own page: [IPC-2581 files end to end](ipc2581-end-to-end.md).

Fusion Electronics boards have their own page: [Fusion boards end to end](fusion-end-to-end.md).
