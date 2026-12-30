# KiCad board writer

We target KiCad 10, file version `20260206`. This first, deliberately small
editable envelope contains board boundaries and cutouts made of lines, circular
arcs, and circles. Trimmed circular carriers remain circular; sweeps above 180
degrees become two exact arcs, and so does the edge of a round board
([why](#distances-to-holes-and-to-the-board-edge)). We reflect Y into KiCad coordinates. We omit an
entire material region if any of its contours has unsupported geometry or a fill
rule, rather than publishing an open outline. Multiple material islands are
written, although the existing reader selects only the largest as its outline.

We also write nominal thickness and the layer table of stacks with any even number
of copper layers from 2 to 32, whose copper sides follow top, internal, and bottom
order. Names and order come from the strata, top to bottom: `F.Cu`, `In1.Cu`, `In2.Cu`,
and so on, then `B.Cu`. Tracks, vias, zones, copper regions, keepouts, and the stackup
all use these names. A note at the `name` of each renamed layer says which name of the source
stands behind each of them, so a name is not lost when two layers share it. An odd count, more than 32 layers,
another side order, or a layer that is in the stack twice stays outside the envelope: we then
write outer copper only,
and note each inner track, each via, each inner area, and the stackup. The physical
stackup is added only when every stratum has a known thickness and the strata are in the
order [our boards show](#order-of-the-physical-stack). We preserve dielectric and outer solder
mask thicknesses, and the [material values](#what-each-sheet-says) of those sheets.
Copper table entries use canonical names and signal declarations; a plane, a mixed layer, or a
negative one gets a note. A copper layer's `shown_name` attribute, which our KiCad reader sets
from the user name of the layer table, follows `signal`, so KiCad names its Gerber file as
before (`k10-bare-openings`). The outline is written with the line width of the outline layer's
`outline_width` attribute, which the same reader sets, and 0.1 mm without one. When the source
draws its outline with several widths, the `outline_widths` attribute lists one for each piece:
the outer path's, then each hole's, joined by `;`, with `,` between pieces. A piece that has no
width in the list, such as one of a cut-out joined to the outline, gets the one width, with a note.
An outline whose attribute says a width of 0 gets the one width too, or 0.1 mm without one, and a
note says so. KiCad 10.0.9 draws a line of width 0 that is not filled 0.1 mm wide
(`k10-zero-strokes-everywhere`), and takes a width below half a nanometer for 0. So no line is
written thinner than 0.000001 mm, which KiCad keeps. A dielectric says whether it is a core or a prepreg when the document
does (see [the words of the stack](#the-words-of-the-stack)). Independent application
acceptance of this incomplete fabrication description remains to verify.

We write fixed-width copper routes made of lines, arcs, and circles, with their
nets. A net is named only on the objects that carry it: KiCad 10.0.9 refuses a file
with a list of nets. We split full circles and sweeps above 180 degrees into two exact arcs.
Route layers follow the order of the copper strata, with or without their
thicknesses; outer copper layers also work without a stack. A track or via without a net is
written with an empty net name, as KiCad 10.0.9 saves one; when the document does not know the
net, a note says so at the object's `net`, and for a pad at its part's `pad_nets`. One counted note names all such pads, tracks, vias, and
copper areas. Variable widths and unsupported curves omit the entire route with an encode note. Route metadata,
cap, and join fields receive separate loss notes. So do the aliases, classes, ties, and other
data of a net. The pads say which pins are on it.

KiCad knows a net by its name only: copper on a net with an empty name is on no net, and two nets
of one name are one. So before we write, a net without a name that has copper, pads, or zones
gets `Net-1`, `Net-2`, and so on, in document order, past any name a net already has. Of two
nets with one name the first keeps it, and each later one gets `_2`, or the next free number,
such as `GND_2`. That goes for nets with copper, pads, zones, or a class; a net with none of
these is not written and keeps its name. The board and the project file use the same new names.
One `target.intent_flattened` note lists each old and new name as JSON strings, with a path for
each net in the same order.

We write circular through vias and partial-span vias on every stack we write.
Their order is enough; no thickness is needed.
Blind vias use `blind`, buried vias use `buried`, and microvias of any span use `micro`.
We preserve position, diameter, round plated drill, layer span, and net.
The rings must have one diameter, and the drill span must agree. A layer may have
[no ring](#rings-on-some-layers-only).
Absent written layers, unknown spans, unequal shapes, and depth
drills receive encode loss notes. Each other field of a via or its hole
that says something, such as its fill or plating thickness, has a note of its own.

We write footprint occurrences with reference, value, position, rotation, and side,
under the footprint's name, or its neutral ID when it has no name. A footprint with the
[`library` attribute](model.md#components-pads-and-drilling) is written as `library:name`: KiCad's
[syntax page](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/), "Library Identifier",
defines the ID as `"LIBRARY_NICKNAME:ENTRY_NAME"`. The drawings and texts that a
part owns are in [its footprint](#what-a-part-owns), so they move with it.
An empty pad number, which states that the pad has none, is written as `""`. An absent
(unknown) one is written as `""` too, with an encode loss note. Pad shapes, holes,
mask, and paste have [their own section](#pads-mask-and-holes). Each other field of a part,
footprint, or pad that says something has a note of its own. We reflect local
coordinates for bottom placement and explicit mirrors; pad angles are absolute.
The project file has [its own section](#project-file). Unknown values receive no invented
electrical or mechanical defaults. KiCad may apply its own application defaults
when opening a file whose settings are absent; those are not authored values.
Without a supported stack, the two copper layer table entries are structural declarations only.

## 3D models

A part's STEP model goes into a file of its own, in the folder `3dmodels` beside the board, and
the part's footprint links it from the project's folder:

```
(model "${KIPRJMOD}/3dmodels/box-0123456789ab.step"
  (offset (xyz 4 0 1)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 -90)))
```

Each different file is written once, with its bytes unchanged. Its name is the source's file
name, without folders and with only characters that every file system takes, and the start of the
file's SHA-256, so two different files do not take the same name. `offset` is the model's move.
`rotate` is the negated turns about X, Y, and Z, as KiCad turns a model the other way. Both hold
for turned parts and parts on the bottom side.

The `convert` command writes the files. It leaves a file that is there with the same bytes, and
replaces any other only with `--force`. In the library, `encode_with_models` gives the files with
the board; `encode` gives the board alone, without `model` lines, and one note counts the models.

A part body without a model file (an outline with a height, or a ball) comes as a STEP file that
the [conversion makes](adapters.md#part-bodies-without-a-model-file): `body`, `cylinder`, or
`ball`, and the start of its digest. The `offset` of its `model` line includes where the shape's
origin stands. A body with an opacity between zero and one gets `(opacity N)` on its line.

A model that the document only links to (a resource with `storage` `linked`, see
[the adapter](adapters.md#links-of-a-kicad-board)) keeps its link: the `model` line has the
`uri` itself, also when the caller takes no files. It may be hidden, `(hide yes)`, and an
appearance whose `source` is `(opacity N)` gives `(opacity N)`. KiCad 10.0.9, run as a program,
saved such lines again in the order `hide`, `opacity`, `offset`, `scale`, `rotate`. A file whose
name already ends with the start of its digest keeps that name, so a board that is converted
again links the same file.

One model file may have at most 32 MiB, all of them together at most 128 MiB, and a part at most
64 models. A model that is left out has a note at its part: one over these limits, one that is not
STEP, a hidden one, one of a mirrored part, one with a unit scale other than 1, and one whose
transform is more than a scale, turns, and a move.

We checked the form with KiCad 10.0.9 as a program, on `k10-model-placements` with a STEP box of
our own at turned, tilted, and bottom-side parts: with our `model` lines and file names, and no
project file, its STEP export has each part where the export with the box beside the board has it.

## Loss accounting

A note names what the document says and the board file does not, at the field that says it. A
value that is written, an empty value, and a value that KiCad takes without a word get no note,
so a board with nothing to lose has none. We use `target.feature_dropped`, stage `encode`, for
what is left out.

A pad, a drawing, or a text of a footprint is in the footprint, so its notes are at
`/boards/b/footprints/f/pads/p`, listed once, however many parts use the footprint. The net of a pad is in
the part, at `/boards/b/components/c/pad_nets/p`. A `~` or a `/` in an ID is `~0` or `~1` in a path.

A note that counts objects, such as the copper on a layer that the stack does not have, or the 3D
models of a board written alone, [lists each of them](tscircuit-writer.md#notes-that-count-objects).

| What the document says | Board file | Note |
|---|---|---|
| The board's name | `(title_block (title "..."))`, before the layer table, as on `k10-all-features` | None |
| The rest of the title block, and pictures, tables, and barcodes of a KiCad source | See [What a KiCad source keeps](#what-a-kicad-source-keeps) | A record that we cannot use: `/extensions/NAME/value/LIST/INDEX` |
| The project's name or an attribute | Not there; a project file holds attributes | `/project/name`, `/project/attributes/NAME` |
| Any other extension | Not there | `/extensions/NAME` |
| An origin other than (0, 0), or a source transform other than the identity | Not there | `frame/origin`, `frame/source_transform` |
| A design rule | Not there; a project file holds some, and the [custom rules file](#rules-for-one-net-or-net-class) others | `rules/ID` |
| A layer name that differs from KiCad's | KiCad's name | `layers/ID/name`, one note for the copper layers and one for the others, each listing the names |
| A layer that the layer table does not get | Not there | `layers/ID`, one note that lists those that an object of the board names; a layer that holds nothing is no loss |
| A second layer of one kind on one side | One KiCad layer | `layers/ID` |
| A net that no written object is on | KiCad 10 keeps names only on objects | `nets/ID/net_name` |
| A NUL character in a name or a text | U+FFFD: KiCad 10.0.9 ends a net name at a NUL (measured; it keeps U+0001 and U+000B). Of two nets whose names would then be one, the later one gets a new name, as above | Each name and text that has one, counted, `target.intent_flattened` |
| Spaces around the name of a layer | The name without them | `layers/ID/name` |
| A footprint that no written part places | Not there | `footprints/ID` |
| A colon in the name of a footprint that has no `library` | The whole name. KiCad's syntax page defines the ID as `LIBRARY_NICKNAME:ENTRY_NAME`, so what is before a colon is read as the name of a library. Our reader takes what is before the last colon as the library | `footprints/ID/name`, `target.intent_flattened`, once for each footprint |
| Any other field of a layer, net, footprint, pad, part, via, or hole | Not there | The field |
| Barcodes, bodies, dimensions, frames, and tables | Not there | The collection and each object |
| Appearance, net classes, differential pairs, resources, and source fidelity | Not there | The collection |

A note of the document that the purpose of a layer is lost stays out of the report of a KiCad board
when nothing is: the layer holds nothing; it is KiCad's own `Dwgs.User`, `Cmts.User`, `Eco1.User`,
`Eco2.User`, or `Margin`, which stays that layer; or it marks the centers of parts, which KiCad
takes from the position of each footprint. A layer of names or of values that holds drawings or
texts keeps its note, since KiCad puts them on a silkscreen layer with everything else there.
One note can count several layers; it then names and counts only those that lose their purpose.

Paths without a leading slash are below `/boards/ID/`. The ID of the project, like every other
ID, is an identity and not a loss.
How a reader learned the kind of a layer (`mapping_origin`) says nothing of the board and has no
note. Unsupported boundary regions receive a separate path, and each graphic, text, copper
region, zone, and keepout that is left out does too. Strict mode refuses these losses and
inherited losses before returning bytes. No sidecar is implied.
We validate first, and we check the output and the notes against the budget while they grow and
before we return the artifact. [The limits](interfaces.md#work-and-size-limits) are the same for
both writers, and so are [sums of angles](interfaces.md#angles).

## Token evidence

We use only the existing reader notes and original CC0 saves. The documented
pages already cited in `crates/kicad-pcb/README.md` are:

| Written tokens | Documented page |
|---|---|
| Parentheses, quoted strings, and decimal numbers | https://dev-docs.kicad.org/en/file-formats/sexpr-intro/ |
| `kicad_pcb`, `version`, `generator`, and `layers` | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ |
| `footprint`, `property`, `Reference`, `Value`, `pad`, `smd`, `thru_hole`, `np_thru_hole`, `rect`, `roundrect`, `roundrect_rratio`, `circle`, `oval`, `at`, `size`, `layers`, and `drill` | https://dev-docs.kicad.org/en/file-formats/sexpr-intro/ |
| `custom`, `trapezoid`, `rect_delta`, `chamfer`, `chamfer_ratio`, `options`, `anchor`, `primitives`, `padstack`, and drill `offset` | The CC0 boards named under [Pads, mask, and holes](#pads-mask-and-holes) |
| `solder_mask_margin`, `solder_paste_margin`, `fp_poly`, and `fp_circle` | https://dev-docs.kicad.org/en/file-formats/sexpr-intro/ |
| `via`, `blind`, `micro`, `at`, `size`, `drill`, `layers`, and via `net` | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ |
| `buried` | The CC0 board `k10-buried-via` |
| `remove_unused_layers`, `keep_end_layers`, and `zone_layer_connections` | The CC0 board `k10-unused-layers` |
| `zone_connect 0` on a pad | [Measured below](#pads-that-a-zone-fill-stays-away-from) |
| `net`, `segment`, `arc`, `start`, `mid`, `end`, `width`, and `layer` | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ |
| `unlocked` | The openly licensed board `savitar-v2` in `crates/kicad-pcb/tests/open-hardware`, on fields and footprint texts |
| `general`, `thickness`, `setup`, `stackup`, and stack `layer` | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ |
| `gr_line`, `gr_arc`, `gr_circle`, `start`, `mid`, `end`, `center`, `stroke`, `width`, `type`, and `layer` | https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ |
| `title_block` and `title` | The CC0 board `k10-all-features` |
| `material`, `epsilon_r`, `loss_tangent`, and `copper_finish` | The CC0 board `stackup-4layer-0p8-resaved`; see [what each sheet says](#what-each-sheet-says) |

We follow the forms in `k10-outline-shapes.kicad_pcb` and its README, plus the
reader's published-document-based token handling. The edge line's width is not
a substrate dimension; it is the width of the source's outline drawings when known, else 0.1. Footprint forms follow the CC0 `k10-one-resistor`, `k10-one-bottom-resistor`,
`k10-pad-shapes`, and `k10-oval-drills` boards and their recorded dimensions.
Tests use the CC0 neutral examples, parse the output as S-expressions, compare
known line coordinates and arc radii, and require identical bytes across runs.
Stack tests also use the exact dimensions in `k10-four-layer-stackup.README.txt`
and `four-layer-stackup.README.txt`, comparing copper thickness and depth from the
laminate datum within 0.001 mm. The two-layer neutral example supplies its own
known dimensions. Unknown stratum thickness leaves the physical stackup unwritten,
with one note at `stackup`; the layer table stays. [KiCad itself opens every converted Altium
board](kicad-acceptance.md) in CI.

**Track ends.** KiCad 10.0.9 joins two tracks only where their ends are the same point. A source
can give two arcs whose ends are less than a micrometer apart, and then KiCad's design check
reports the net as open. We write such an end at the other end of the same net and layer, with a
`geometry.approximated` note. A piece of track not longer than 0.002 mm stays as it is. We saw this
on an openly licensed board: the report was gone once the ends were one point.
[`track_ends.rs`](../../board-format/crates/dutchman-board-format-kicad/tests/track_ends.rs) checks
the rule.

We follow named-net route forms in `k10-one-track-arc-via.kicad_pcb`.
Round-trip tests use its recorded line coordinates, layer names, arc center,
radius, widths, and net names within 0.001 mm. The existing neutral examples
also exercise deterministic source-less output. Major arcs have a separate exact
splitting test. We have not verified application opening and saving for these
electrical objects; independent application acceptance remains pending.

Through-via evidence is `k10-one-track-arc-via.kicad_pcb` and its README:
page position (140, 120), diameter 0.8 mm, drill 0.4 mm, F.Cu to B.Cu,
and GND. We test neutral output by reading it back and comparing those numbers
within 0.001 mm, plus layer names and net names. Negative tests require omission
and encode notes for missing span, drill, or copper shape. Footprint readback tests compare both sides, rotated local placement, pad sizes,
round drills, slot drills, and named nets within 0.001 mm.

Partial-span evidence comes from the CC0 `k10-via-tenting-spans` and
`k10-via-fill` boards. The script of the first one typed both of its partial spans as blind,
so its inner span is saved as `blind` too.
The CC0 `k10-buried-via` board has one via of each kind on six copper layers. It supplies
`buried` at (124, 117), diameter 0.7 mm, drill 0.35 mm, In1.Cu to In4.Cu, on BURIED.
The CC0 `k10-all-features` board supplies `micro` at (130, 150),
diameter 0.5 mm, drill 0.2 mm, F.Cu to In1.Cu, on SIG.
The neutral `four-layer-vias.json` example records these dimensions and the
blind and buried dimensions from `via-tenting-spans.README.txt`.
Readback tests compare positions, diameters, drills, layer names, and nets
within 0.001 mm.

## Order of the physical stack

We write the stack in one order only. It starts with `F.Mask` and `F.Cu`, ends with `B.Cu` and
`B.Mask`, and has one dielectric between each two copper layers. Either mask may be missing.

- Dielectrics that touch are one KiCad dielectric with a sublayer each, top first. The first
  one's values follow the layer's name. Each further one follows the word `addsublayer`, with its
  own `thickness`, `material`, `epsilon_r`, and `loss_tangent`.
- With a stratum in any other place we leave the physical stack out, with a note at that stratum.
  The layer table and the nominal thickness stay.
- The dielectrics are named `dielectric 1`, `dielectric 2`, and so on from the top. A stratum
  with another name gets a note at its `name`.
- Each mask, paste, and silkscreen layer of the layer table has a line in the stack: silkscreen,
  paste, and mask above `F.Cu`, and the same in reverse below `B.Cu`. Paste and silkscreen have no
  thickness. A mask layer without a sheet in the document has a line without a thickness, and a
  note; KiCad then fills in 0.01 mm. We measured why with KiCad 10.0.9: when the stack does not
  list exactly these layers of the table, the job file it exports has no thickness for any sheet.

| Written form | Measured |
|---|---|
| Mask, copper, and dielectric in this order, each with `thickness` | `k10-four-layer-stackup.kicad_pcb` |
| Silkscreen and paste, each with its `type` and no `thickness` | `k10-four-layer-stackup.kicad_pcb` |
| `addsublayer` between the sheets of one dielectric | `k10-sublayers.kicad_pcb`, which KiCad 10.0.9 saved with every value unchanged; its job file lists each sheet with its thickness and material |

### What each sheet says

A dielectric sheet's `color` attribute is written as its `color`, in front of its `thickness`,
and a locked stratum as `(thickness N locked)`. The `material` attribute of a silkscreen layer
is written on that layer's line. After `copper_finish` come `dielectric_constraints`,
`edge_connector` (`yes` or `bevelled`), `castellated_pads`, and `edge_plating`, as the stack
states them. KiCad 10.0.9 leaves `castellated_pads` out when it saves a board
(`k10-fab-stackup`); we write it because the published format has it. When the sheets cannot be
written, one note names what the stack says of them. A stack whose copper layers KiCad can list,
and which says nothing more, gets no note.

A dielectric or mask sheet gets `material`, `epsilon_r`, and `loss_tangent` after its thickness,
each when the document states it. A sublayer after the first one gets `epsilon_r` and
`loss_tangent` only with a `material`: without one KiCad 10.0.9 drops them, so each has a note
instead. When both outer copper strata state one finish, the stack ends with
`copper_finish`. Everything else that a stratum says has a note at its own path, including a
height that the thicknesses do not give. Heights may count from the top of the stack, from the
top of `F.Cu`, or from the face of the laminate under it, where our KiCad reader counts from.

| Written form | Measured |
|---|---|
| `material`, `epsilon_r`, and `loss_tangent` on a mask and on a dielectric | `stackup-4layer-0p8-resaved.kicad_pcb` |
| `copper_finish` after the last sheet | `stackup-4layer-0p8-resaved.kicad_pcb` |
| The `type` of copper and mask lines | `k10-four-layer-stackup.kicad_pcb` |
| `color` of each dielectric sheet, `locked`, the silkscreen `material`, and the lines after the finish | `k10-fab-stackup.kicad_pcb`; its job file lists the same colors, materials, finish, impedance control, edge plating, and beveled edge connector |
| Each value on a sheet without a `type` | KiCad 10.0.9, run as a program, saved them again with the same values |
| No constants on a further sublayer without a material | `k10-sublayer-defaults.kicad_pcb` |

KiCad gives a sheet that states no value one of its own: for a dielectric `FR4`, 4.5, and 0.02,
and for a mask 3.3 and 0. A further sublayer that states a material and no constants gets 1 and 0
(`k10-sublayer-defaults.kicad_pcb`). Those are not values of the board's designer.

### The words of the stack

A stratum's `dielectric_type` of `core` or `prepreg` is written as the `type` of its dielectric.
The sublayers of one dielectric share one type, that of the first; any other type has a note.

The solder mask and silkscreen colors of `appearance` are written as `color` on `F.Mask`,
`B.Mask`, `F.SilkS`, and `B.SilkS`. The color's `source` is the word when KiCad reads it as the
color that the document states (colors as in [KiCad colors](../kicad-colors.md)), or when the
document states no `rgba`; a KiCad color name is then spelled as KiCad spells it. Every other
color is written by its numbers, as `#RRGGBBAA`, and a `source` that this replaces has a note.
KiCad's published format page says only that the `color` is a string. KiCad 10.0.9, run as a
program, loaded and saved `#RRGGBB` and `#RRGGBBAA` words unchanged, and the Gerber job file that
it exported gave each as its own red, green, and blue numbers. Its STEP export draws such a color
lighter than its numbers. The colors of the surface finish and the board edge have a note, as
does a color whose layer has no line in the stack. A silkscreen that has a color and nothing drawn on it is listed in the layer table, so
that its line can be in the stack.

A silkscreen has no sheet in the document, so its `material`, `epsilon_r`, `loss_tangent`, and
`thickness` are not carried: our KiCad reader notes them when it reads the board. The same holds
for a mask without a thickness, which has no sheet either.

| Written form | Measured |
|---|---|
| `type`, then `color` on a mask, `thickness`, and `material` | `stackup-4layer-0p8-resaved.kicad_pcb` |
| `color` on a silkscreen, after its `type` | `k10-stack-words.kicad_pcb`, which KiCad 10.0.9 saved |
| A `#RRGGBBAA` word, and a word KiCad has no color for | `k10-stack-words.kicad_pcb` |
| `color` on a mask without a `type` | KiCad 10.0.9, run as a program, saved the colors again unchanged |

## Layer numbers

Our CC0 boards `k10-four-layer`, `stackup-6layer-0p8-resaved`, and
`stackup-6layer-2p4-resaved` show the numbers of the layer table: `F.Cu` is 0, `B.Cu` is 2,
and `In1.Cu`, `In2.Cu`, and so on are 4, 6, and so on. Even numbers belong to copper and odd
ones to the other layers, so they never meet. Inner copper stands between `F.Cu` and `B.Cu`.

We checked the longer tables with KiCad 10.0.9, run as a program:

- We made boards with 6, 8, and 32 copper layers in its scripting and saved them. The
  tables go on in the same steps, up to `In30.Cu` with number 62.
- We loaded files in this writer's form with 6, 8, and 32 copper layers. Each had a track on
  every copper layer; through, blind, buried, and micro vias; a zone on two inner layers;
  and a full stackup. KiCad kept every layer, via span, and zone layer. The job files it
  exported name 6, 8, and 32 copper layers.
- It saved vias that scripting typed as buried with the word `buried`, as on our board
  `k10-buried-via`, and read that word back. We read and write the same word.
- It kept microvias from an outer layer to the first or second inner layer, and between the first two
  inner layers.
- It refused tables with 3, 5, 31, and 33 copper layers. It accepted one with 34, but we
  stop at 32, the most we support.

The neutral `six-layer-board.json` example has two inner tracks, a plane, and four vias.
Readback tests compare all its numbers within 0.001 mm, and check that each via is written with the
word for its kind. Our reader keeps the span and not the word, so a microvia that goes on to a
neutral document becomes a blind via there. Another test checks the layer
table for every even count from 2 to 32.

## Copper regions, zones, and keepouts

We write each area only in a form that our CC0 KiCad 10 boards show. Corners keep
their coordinates, with Y reflected. An arc that starts within 0.000001 mm of the
end of a line shares that corner.

| Neutral object | Written form | Board that shows it |
|---|---|---|
| Copper region | `gr_poly` or `gr_circle` with `fill yes` and stroke width 0 | `k10-copper-shapes`; the `arc` inside `pts` is in pad 8 of `k10-all-features` |
| Zone net, layer, clearance, and minimum width | `net`, `layer`, `connect_pads` with `clearance`, and `min_thickness` | `k10-one-zone`; no `net` token means no net, as in `k10-footprint-zone` |
| Thermal relief | `thermal_gap` and `thermal_bridge_width` in `fill` | `k10-zone-thermal` |
| Hatched fill | `mode hatch`, `hatch_thickness`, `hatch_gap`, and `hatch_orientation` in `fill` | `k10-feature-sweep` |
| Saved fill | `filled_polygon` | `k10-one-zone` and `k10-zone-cutout` |
| Keepout | A `zone` with `keepout`: `tracks`, `vias`, `pads`, `copperpour`, and `footprints`. A keepout with an `owner` stands in the footprint of that part, still in board coordinates. Its name is `(name "area")` | `k10-footprint-zone`, `k10-feature-sweep`, and `k10-zone-layers` for the name |

Two things of a zone that came from KiCad decide what a refill there gives:

- Its ID (`kicad.uuid`, written as `uuid`). Where two zones of one priority overlap, KiCad gives the shared area by their IDs: on `k10-zone-ids`, exchanging the two IDs exchanged the winner. Where one zone of the document becomes several KiCad zones, the last two digits of the ID number them.
- A teardrop mark is not written. With it, a refill in KiCad 10.0.9 removed the zone when its pad or via carried no teardrop settings, and we do not keep those. The zone is written as an ordinary zone, with a `target.intent_flattened` note.

A copper region stays a graphic and never becomes a zone. It may hold lines and
circular arcs; an arc of more than 180 degrees becomes two exact arcs. Its net is a
`net` token after the layer: KiCad 10.0.9 saves a filled polygon and circle that way when
its scripting gives them a net, and saves no token without one. A region with another
curve is omitted with a note.

KiCad saves a fill with holes as one ring, with a zero-width bridge to each hole
(`k10-zone-cutout`). We write holes that way in copper regions, saved fills, zone
boundaries of zones from another source, and keepouts. A bridge runs straight left from the leftmost point of the
hole to the nearest contour, and it covers no area. None of our boards shows a hole in a zone
*boundary* from another source than KiCad, so there the separate hole contour is reported as
`target.intent_flattened`, and refilling such a zone in KiCad remains to verify. A KiCad zone
states each hole as a further `polygon` (`k10-zone-settings`), and we write it that way.

Contours may have circular arcs and circles, with or without holes:

- In copper regions they stay exact. Pad 8 of `k10-all-features` mixes `xy` and `arc` in one
  point list, and so does a bridged ring. A round hole becomes two half circles. A bridge that
  meets an arc splits it there into two shorter arcs of the same circle. No board of ours
  shows such a bridge between arcs, so opening one in KiCad remains to verify.
- A contour that goes once round one circle becomes a `gr_circle`, also when it comes in
  several arcs. Every other point list has at least three entries, because our reader takes a
  shorter one for unreadable. A half disc is only a line and an arc, so we divide its arc
  into two exact ones.
- In zone boundaries, saved fills, and keepouts our boards show only `xy`, so we write chords.
  Their corners lie on the arc, and no chord is farther than 0.0002 mm from it. A
  `target.intent_flattened` note on the region, or on the filled layer, states the largest
  distance. For a round clearance of radius 1 mm the area changes by less than 0.001 mm2.
  The change grows with the radius.

A board outline is written contour by contour on `Edge.Cuts`. Where a cut-out crosses the
outline or another cut-out, reaches more than 0.001 mm past the outline, or lies wholly on it,
the outline and cut-outs are joined in the same way: the lines around the board that is left are
written, corners closer than 0.001 mm become one (KiCad 10.0.9 calls an outline with a shorter
segment malformed), contours that meet no other one keep their arcs, and the notes are
`target.intent_flattened` and, with arcs, `geometry.approximated`.

The objects of a kind are written in the order of the numbers that end their IDs, so `graphic-2`
comes before `graphic-10`. Our KiCad reader numbers objects in the order of the file, and it keeps the
cut-outs in the order in which the file starts each one, whether a cut-out is a circle, a
rectangle, or lines. So a board that is written, read, and written again gives the same file.

A straight outline segment shorter than 0.001 mm with a longer straight segment beside it is left
out, and that neighbor is moved onto its other end, with a `target.intent_flattened` note. KiCad
10.0.9 reported an outline segment a few nanometers long as malformed. A short segment with no
longer straight neighbor stays.

Contours that are apart are written one by one, as above. Contours that touch, overlap, or lie
in one another are joined first, so that the copper on the layer is that of the document:

- Holes that overlap or touch become one hole. A hole on or across the outer contour becomes part
  of the edge, and the part of it outside takes away nothing. A hole inside a hole takes away
  nothing more. With a fill rule, the rule decides, and a hole inside a hole can leave an island.
- Holes that leave no copper leave the region out, with a note.
- Where holes cut the copper into pieces, each piece is written by itself: one `gr_poly`, one
  zone, or one rule area for each.
- Only the contours that meet are redrawn, and the others keep their arcs. Arcs of redrawn
  contours are chords, at most 0.0002 mm from the curve and closer for long contours, so that
  the chords of one contour change its area by less than 0.001 mm2. A `geometry.approximated`
  note at the region states the largest distance. Where an arc and its neighbor cannot be kept
  apart this way, all arcs of the region are chords.

We cut every edge where another one crosses or touches it, take each part once, and keep the parts
with copper on one side only. A part that two contours share is one part with two owners, so edges
that lie on one another need no special case. Corners within 0.000001 mm are one corner. Where
several kept parts meet in a point, we walk around one piece of copper, so holes that touch in a
point become one hole and pieces that touch in a point stay apart. Two arcs that touch between the
corners of their chords can stay up to 0.0004 mm apart. One region is joined with a bounded amount
of work and at most 1,000,000 chords. A region that needs more is left out with a note.

### Large copper areas

KiCad 10.0.9 takes long to open a board with a filled `gr_poly` of many points when other items lie
in its box. With a generated plane of about 57,000 points and 8,000 vias, opening took 4.8 seconds
for one polygon, 0.6 seconds for 64 pieces of at most 916 points, and 0.3 seconds for 256 pieces.
A `filled_polygon` of a zone does not have this cost, but a zone is not fixed copper, because a
refill changes it.

So a copper region, or a zone's saved copper written as filled shapes, whose ring has more than
1,000 points is written as several `gr_poly` of at most 1,000 points, with the same net and layer:

- The ring is cut along a straight line parallel to an axis, near its middle corner, and the parts
  are cut again until each is small. A cut runs between two corners more than 0.00001 mm apart,
  so that no corner lies on it. Bridges to holes are cut like any other edge.
- Neighbors share their edge along the cut, so the union of the pieces is the ring, with no gap and
  no overlap. KiCad 10.0.9 DRC takes two filled polygons of one net that share an edge, a part of
  an edge, or a corner as connected, and two that are 0.000001 mm apart as unconnected. On the
  generated plane, DRC listed the same number of unconnected items for the whole and the pieces.
- Arcs of a ring that is cut become chords, at most 0.0002 mm from the curve, with the usual note.
  To decide whether a ring is large, an arc counts as the chords at most 0.005 mm from it. A
  region that is one circle stays one `gr_circle`.
- A ring that we cannot cut, such as one that crosses itself, is written whole.
- A `target.intent_flattened` note on the region says in how many pieces the area is written.

A part whose own copper drawing is large is not cut.

A hole may start level with an edge that is not quite level, because the source rounds its
coordinates. The way to the left then passes a corner by less than 0.000001 mm, and the bridge goes to
that corner, the first one it passes, even when an edge or the outline lies farther left. A bridge
that ran on past it would lie along the bridge or the edge that leaves the corner, the ring could
cross itself, and a large area cut into pieces then filled gaps in the copper. KiCad 10.0.9 opened a hand-made board with two such holes: the shape kept its area
of 1088 mm2, and filling a zone around it made no short.

A small arc that curves around a gap in filled copper, such as a clearance circle around a via,
is written as chords at most 0.0002 mm from the curve, with a `geometry.approximated` note. This
covers arcs with a radius below 1 mm in a region with holes or joined contours. KiCad 10.0.9
checks an arc as chords of its own: with a clearance circle written as arcs at exactly the rule's
distance, its design check measured 0.0006 mm less than the rule and reported it, and with our
chords it reported nothing. Larger arcs, arcs that bulge out of the copper, and the arcs of a
region without holes stay arcs.

Copper on an inner layer that the stack of the board does not have is left out, because KiCad has no
place for it. One `target.feature_dropped` note at the layer gives its name and the number of objects
with copper on it. Such a layer does not keep a via or a drilled pad out of the file: we compare
their padstacks with the layers of the stack only.

Copper on a layer whose side is `none` is never written on another layer. Routes, areas,
drawings, and vias with copper there are left out, and so is a pad with a shape there, each with
a note at its own path.

A zone on several layers stays one zone, with `(layers "F.Cu" "B.Cu")` in place of `(layer "F.Cu")`
and a `filled_polygon` for each layer that has saved copper, as `k10-zone-settings` and
`k10-zone-layers` have them. A rule area on several layers is written the same way, so there is one
for each separate area. The layers are listed from the front to the back. The
[board format page](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/) describes `zone` with
`layer` and gives each `filled_polygon` its own layer; the `layers` list is what KiCad 10.0.9 saved
for our boards. The zone of the document has one outline, net, priority, and set of settings for all
its layers, so no layer needs a zone of its own. Zones stay separate only where the document holds
them apart, or where the outline has several pieces.

We refilled with KiCad 10.0.9 `k10-zone-layers` (two nets, a zone on two layers under one of a higher
priority and over one of a lower) written with one zone for each layer and with one zone for both:
each net had the same filled polygons on each layer, also with a custom rule for zones on one layer
alone. On larger real boards, the merged zones gave the same polygons as one of two refills
of the separate ones; where two nets have the same priority, two refills of one file can differ. The hatch
gap is the neutral pitch less the line width: our hatched board has 0.5 mm lines and
1 mm gaps, and its saved fill repeats every 1.5 mm.

A zone whose boundary has several regions becomes one KiCad zone for each separate piece of
them, on all its layers, with the net, the clearance, the minimum width, and the pad
connections of the zone of the document. Regions that overlap or share an edge are joined first,
as contours are, so that no two of these zones cover the same area. Regions that are apart, that
lie in a hole of one another, or that touch in a point stay apart. A `target.intent_flattened`
note at `boundary` gives the number of regions and of zones. A saved fill goes into the zone that
holds most of its corners, inside it or within 0.001 mm of its outline; a fill with no corner
there is left out with a note. Fills of regions that were joined are written as they were saved,
also where they overlap. When the fill of a layer does not go into a zone, because a piece of it
or the boundary is outside the forms above, its current pieces are written as plain copper
instead, so that no saved copper is lost. Our [Altium reader](adapters.md#designed-pours) makes
zones. We gave KiCad 10.0.9, run as a program, a hand-made board with three such zones of one net,
one of them in the hole of another: it filled each within its outline, and its design check found
no zones that intersect.

#### Pad connections and island removal

Measured with KiCad 10.0.9 run as a program, on a file written by hand: a GND zone with
clearance 0.25, minimum width 0.2, thermal gap 0.25, and spoke width 0.3; a through-hole pad, a
surface pad, and a via on GND; and two tracks of another net that cut the zone into three pieces,
of which only the first holds GND pads or the via. Each case was loaded, filled, and saved, and
the saved zone kept the tokens.

| Written | What the refill did |
|---|---|
| `(connect_pads (clearance 0.25))` | Spokes to both pads; the via is covered |
| `(connect_pads yes (clearance 0.25))` | Both pads are covered |
| `(connect_pads no (clearance 0.25))` | No copper reaches either pad; the via is still covered |
| No island mode | The two pieces without a pad or via are removed, and the file is saved with `(island_removal_mode 0)` |
| `(island_removal_mode 0)` | The same |
| `(island_removal_mode 1)` | All three pieces stay |
| `(island_removal_mode 2) (island_area_min 200)` | The piece of about 140 mm2 is removed; the piece of about 270 mm2 stays |
| `(island_removal_mode 2) (island_area_min 0.5)` | All three pieces stay |

With `connect_pads no` and no island mode written, all three pieces stayed, although the saved
file says `(island_removal_mode 0)`.

So a document whose zone removes no islands is written with mode 1, one that removes every island
with mode 0, and one with a smallest area with mode 2 and that area in square millimeters. An
area on a zone that removes no islands has no meaning and gets a note. KiCad joins the vias of a
zone's net whatever the pad connection says.

#### Saved fills and a refill

A refill in KiCad replaces the saved fill of a zone with one that follows the zone's settings. Where
the document does not state one, KiCad uses its own (clearance 0.5 mm, minimum width 0.25 mm, and a
thermal gap and spoke width of 0.5 mm), and on converted, openly licensed boards, filling again then
opened connections that the saved copper made. So a zone with a current saved fill is written as a
zone only when the document states its clearance, its minimum width, and its pad connection (solid,
none, or thermal relief with a gap and a spoke width). Otherwise its saved fill is written as filled
shapes on its net, which a refill does not change, and a `target.intent_flattened` note at the zone
says so. What the user loses there is the zone: KiCad has no outline or settings to fill again or
reshape, and the copper does not move away from a track or via that the user adds later. The design
rule check reports such a place.

A solid pad connection is written as `(connect_pads yes ...)`, as the CC0 board
`copper-rule-zone-solid-d0` has it.

#### What a refill still leaves out

The saved fill of an Eagle board is our own computation; the source file holds no fill. We
refilled converted real boards with KiCad 10.0.9 and changed one value at a time in copies. Most
of the copper that the refill left out came back with a minimum width of 0.001 mm: it is in necks,
tips, and slivers narrower than the zone's width. Of the rest, the largest part came back with
smaller clearances, much of it within 0.006 mm of them, and with the project's `max_error` at
0.001 mm; a little came back with smaller distances from the edge and from unplated holes.
Keeping small islands is not a cause: the zones already say which to keep
(see [above](#pad-connections-and-island-removal)), and removing them lost far more.

We write no `max_error`, which no source states, and the source's minimum width, with one
exception: an [Eagle pour whose fill has a narrower neck](../eagle/format-notes.md#pour-zones)
takes a smaller one, so that the refill keeps the wide copper behind the neck. [The acceptance check](kicad-acceptance.md) takes a difference as `noted` for this reason
only: a note of the reader names every filled zone of that net on that layer, the net loses no
connection, the refill leaves out only narrow copper and adds none, and a second refill with the
minimum width and `max_error` at 0.001 mm has the saved area within the same 0.1 percent. Lost
connections are a column of their own too, and stay `wrong` there.

Narrow is what no disc as wide as the zone's minimum width covers within the saved fill. The check
lays both fills on a grid of points 0.005 mm apart and lets an edge lie 0.01 mm off, since KiCad
draws round clearances as chords. All that such discs cover must still be there: a wide area that
KiCad removes because it cut off a narrow neck to it is `wrong`. So is copper where none was
saved, even when the refill has less copper in all.

Some differences stay `wrong`, because neither setting explains them. Among them:

- Two polygons of one rank and different nets that lie closer than their clearance: our reader
  fills each without keeping from the other, and KiCad keeps their fills apart.
- A via that lies on a pad of another net: KiCad gives the via the pad's net when it saves the
  board, and the zones of the via's old net keep away from it.

### Zones of a KiCad board

The reader of KiCad boards keeps each copper zone with everything a refill follows, and `--to
kicad` writes it as a zone again, with its saved fill. `k10-zone-settings` shows each token.

| Kept | Written form |
|---|---|
| Outline and holes | One `polygon` for the outline and one for each hole |
| Layers, net, name, lock, priority | One zone for each layer; `net`, `name`, `locked`, `priority` |
| Clearance, minimum width, pad connection | `connect_pads` (no word, `yes`, or `no`) with `clearance`, and `min_thickness` |
| Thermal gap and spoke width, also of a zone joined solid or not at all | `thermal_gap`, `thermal_bridge_width` |
| Islands | `island_removal_mode` 0, 1, or 2 with `island_area_min` |
| Corner smoothing | `smoothing` `fillet` or `chamfer`, and `radius` |
| Hatched fill at 0 or 45 degrees | `mode hatch` and the `hatch_` tokens (`k10-feature-sweep`) |
| Teardrop areas | `attr` with `teardrop` of type `padvia` |
| Never filled | `fill` without `yes`, and no `filled_polygon` |
| A pad's or its footprint's own settings | `clearance`, `zone_connect` (0, 1, 2, or 3), `thermal_gap`, `thermal_bridge_width`, `thermal_bridge_angle` on the pad |
| A zone's spoke angle on eligible round pads | `thermal_bridge_angle` on each pad; the neutral zone retains `thermal.spoke_angle` |

The pad tokens of this table are written for a pad's clearance and connection from any source.
A pad that states a different connection on each layer gets none, and a number of spokes is not
written; both get a note.

We write a zone's spoke angle on round copper pads of its net inside its outline, on its copper
layer, when every relief zone sharing a copper layer and containing the pad's center states the
same angle. Pads keep their own relief settings and spoke angles. The written pad turn, including
the footprint and copper shape turns, must be a whole quarter turn within 0.000001 degrees;
we have no measurement for other turns. Rectangular and other pad shapes get no derived angle.
The angle is a pad setting because KiCad has no zone token for it. We remove the zone's loss note
only when every round pad of its net inside it received that angle, or there is no such pad.
We meter the outline and pad comparisons. Zones with no spoke angle produce the same output
as before.

A zone stays fixed copper, with a note that says why, when it has any other setting or value: a
connection that relieves only pads with a hole (`thru_hole_only`), a hatch at another angle, a
teardrop of another type, polygons that do not lie in the first one, or a token we do not know.
So do all zones when a layer mapping is given. The other outputs use the saved copper as before.

The net classes and board minimums that a refill also follows come from the
[project file](#reading-a-kicad-project). Custom rules are not converted; the note says to copy
them.

A zone priority above 0 is written as `(priority N)`; no token means 0. We gave KiCad 10.0.9,
run as a program, hand-made boards with saved fills and had it fill the zones again:

| Board | Priorities | Filled again |
|---|---|---|
| A small zone inside a large one of another net | 0, 0 | the small zone is empty |
| The same | 0 (large), 1 (small) | each within 0.2 mm2 of its saved fill |
| Three nested zones | 0, 1, 2 | each within 0.5 mm2 of its saved fill |
| Two zones side by side | none | each within 0.02 mm2 of its saved fill |
| A small zone inside a large one of the same net | 0 (large), 1 (small) | the large one meets the small one with no gap, and no connection is missing |
| The same, both filled whole | 0, 0 | both filled whole; the design check says the zones intersect |

For two zones of one net, or of no net, we filled further hand-made boards again with KiCad 10.0.9:

| Board | Priorities | Filled again |
|---|---|---|
| Two zones that overlap in part, or one inside the other | 0, 0 | the design check says the zones intersect |
| The same | 0 and 1, either way round | the lower zone is cut where the higher one lies, with no gap: the joined area and the number of pieces are those of equal priorities |
| Two zones that only share an edge or a corner | 0, 0 | the design check says the zones intersect |
| Two zones 0.01 mm apart | 0, 0 | no finding |
| Different clearances and minimum widths | 0 and 1, either way round | the joined area of equal priorities |
| The lower zone sticks out 0.15 mm, less than its minimum width of 0.25 mm | 0 and 1 | the strip stays filled |

A zone with no stated priority is written without a token. That is a loss only where its outline
shares an area with another zone on its layer: one counted `target.feature_dropped` note for each
such layer names these zones.

These stay outside the envelope, each with a note:

- A negative zone priority and tie behavior.
- An inherited pad connection, the spoke count, and a zone spoke angle that cannot be kept on
  every round pad inside it. KiCad may then apply its own relief to the zone.
- Zones and keepouts with ellipses, Béziers, or splines, or with too much to join.
  A zone with such a region, or with a region that has no copper left, is left out whole, but
  its current fill stays as plain copper.
- Outline fills, and hatches at angles other than 0 or 45 degrees. A square grid looks
  the same from both sides only at those angles, and our board shows only 45.
- Saved fills that are stale or of unknown validity. The zone is written unfilled.
- Keepouts that allow instead of prohibit, rule overrides, and layers other than copper.

An unknown value is left out with a note. `hatch edge 0.5` is how KiCad draws the
boundary on the screen; it is our display choice, as all our boards have it, and not a
design value. The tests read `copper-areas.json` back and compare the net, layer, and
area of each fill and copper region within 0.001 mm (0.001 mm2 for areas). Tests with
round holes and rounded edges change that example and compare areas worked out by hand. Our
reader gives rule areas as keepouts, so a KiCad keepout comes back with its layers, corners,
settings, and name.

A keepout from a board file goes in the neutral document only when the file states at least one
layer and at least one thing it keeps out. An Altium keepout states neither what it keeps out nor,
on the Keep-Out layer, its copper layers, as far as our boards show, so it is a note.

## Pads, mask, and holes

A KiCad pad has its hole at the pad position. The drill offset moves the copper off the hole, and
every layer turns with the pad. We choose that frame for each pad, so the geometry stays exact.

| Neutral pad | Written form | Board that shows it |
|---|---|---|
| Offset copper, or a hole off the pad center | `offset` in `drill`; the pad sits at its hole | `k10-oval-drills` |
| A slot turned from its copper | The pad takes the angle of the slot; copper that is not round is drawn as a custom shape | `k10-oval-drills` and `k10-pad-shapes-turned` |
| Chamfered corners | `roundrect` with `chamfer_ratio` and `chamfer`, and a rounding of 0 | `k10-pad-shapes` and `k10-pad-shapes-turned` |
| Trapezoid | `trapezoid` with `rect_delta` | `k10-pad-shapes` and `k10-pad-shapes-turned` |
| Polygon, custom outline, or a rectangle with only some corners rounded | `custom` with filled `gr_poly` primitives, lines, and arcs | `k10-pad-shapes`; the arc is in pad 8 of `k10-all-features` |
| A back or inner shape of its own | `padstack` in the mode `front_inner_back`. A layer's shape can be chamfered or custom | `k10-padstack`; chamfered and custom layers are measured below |
| A layer's shape about another point than the front copper | `custom`, with its anchor at the middle of the front copper | Measured below |
| Plated hole without copper | `thru_hole` with the size of the hole, `(remove_unused_layers yes) (keep_end_layers no) (zone_layer_connections)` | Measured below |
| Unplated hole without copper | `np_thru_hole` with the size of the hole | `k10-oval-drills` and `k10-all-features` |
| Standalone unplated hole | The same pad in a footprint of its own | `k10-footprint-zone` shows a footprint with an unplated hole |
| Unplated hole with copper on the outer layers only | `np_thru_hole` on `F&B.Cu` | `k10-npth-outer-rings` |
| The same, on a board whose inner layers have copper | `np_thru_hole` on `F.Cu` and an `smd` pad on `B.Cu` | Measured below |
| Unplated hole with copper on any other set of layers | `np_thru_hole` that names each copper layer | Measured below |

KiCad 10.0.9 plots the unplated pad of `k10-npth-outer-rings` on the two outer copper layers and
on neither inner one. It takes no `remove_unused_layers` on an unplated pad, so `F&B.Cu` is the
form. When KiCad saves the board again, it writes `*.Cu` for the pad, and the ring then shows on the
inner layers too.

So where an inner layer has a track, a zone, or a filled area, such as an internal plane, we write
the back ring as a pad of its own without a hole: `F&B.Cu`, and also a pad that names `F.Cu` and
`B.Cu`, came back as `*.Cu` after a save, and the rule check then found the pad shorted to the
planes. The two pads stayed on their layers through two saves, with no rule check entry, and the
Gerber export flashed them on the two outer layers only. Each of the two pads opens the mask, and
has the paste, of its own face. KiCad lists an open connection between them; the hole does not join
them, and a `target.intent_flattened` note at `padstack/layers` says so. Where no ring reaches past
the hole, the copper is drilled away and the pad stays one pad on `F&B.Cu`.

A pad with a hole whose source names the two outer layers has the attribute `kicad.pad_layers` with
the value `F&B.Cu`, and we write that name again. For a plated pad the name changes nothing: KiCad
10.0.9 plots such a pad of `k10-pad-layers` on all four copper layers, and saves it as `*.Cu`.

For an unplated pad that lacks copper on other layers, we asked KiCad 10.0.9 with a board written by
hand. A pad that named `F.Cu`, `In1.Cu`, and `B.Cu`, two inner layers, one outer layer, or one outer
and one inner layer of four kept those names when saved, was plotted on those layers only, and had
its hole in the drill file. It joins copper on the first of its layers from the front only, so a
pad with two or more has a `target.intent_flattened` note at `padstack/layers`. We do not write one
pad for each layer instead: the drill file then has the hole once for each, and the rule check
reports holes in one place. A layer that says nothing about its copper still leaves such a pad out.
A board read from another format states no copper for the other layers of a drilled unplated pad,
so its ring on one face stays in the file.

No board of ours shows a custom or chamfered shape inside a `padstack`, or a plated pad without
copper, so we asked KiCad 10.0.9 with a board written by hand, on four copper layers. It loaded
custom and chamfered shapes on the inner and back layers, saved them, and gave each layer the area
we had drawn. For a `thru_hole` pad of the size of its hole with the three tokens above, it flashed
no layer, and its drill file had the hole among the plated ones. Without the tokens it flashed the
pad on every layer. Its rule check reports a ring width of zero for both.

KiCad has one shape for all inner layers of a pad. When theirs differ, or a shape has a hole or
another part we cannot write, we write the largest circle about the hole (along a slot, the largest
oval) that lies within all of them, with a `geometry.approximated` note at each layer that loses
copper. No copper is added. A pad is left out only when no such shape leaves a ring around the
hole: its copper does not surround the hole on some layer, or a custom shape takes a difference, a
fill rule, or a curve that is not a line or an arc.

### Copper that KiCad joins

A converted board must need the same connections in KiCad as in its source
([the check](kicad-acceptance.md#connections)). We asked KiCad 10.0.9 what it joins, with a board
written by hand. Filled shapes join pads, vias, tracks, and each other, as zone fills do, so an
internal plane needs no zone. Two pads whose edges meet are joined. Two pads 1 nm apart are not,
and neither are a track and a pad, or two tracks side by side, whose edges only touch.

A document can hold two pads that miss each other by about a nanometer, where half of a size does
not fall on KiCad's grid. For two rectangular pads without a hole, of one part, net, and layer,
that are at most 0.001 mm apart and share a length of their sides, we write the smaller one larger
in width and height, so that each side reaches 4 nm into its neighbor. A
`target.intent_flattened` note at `padstack/layers` says so. Other copper that close is written as
it is, and the check calls the net `wrong`.

A custom pad needs an anchor, which is copper too. Ours is a round one inside the shape, so it
adds nothing: at the hole or pad center when the copper is wide enough there, else at a wider
place. A custom pad without a hole then sits at that place. A pad without a hole whose shape is
a plain one off the pad center keeps its position, with `(drill (offset x y))` and no hole, as on
`k10-bare-openings`: its netlist has the pad at that position. Whenever the
KiCad pad position is not the neutral pad center, a `target.intent_flattened` note at
`position` says so. The copper and the hole do not move.

KiCad has no number on an unplated pad. We write the number, and KiCad 10.0.9 saves the pad without
it, so a `target.feature_dropped` note at `number` says so. We saw this on every unplated pad with a
number, such as pad 1 of our Altium board `outline-with-hole`. We also numbered the unplated pad of
`k10-feature-sweep` and had KiCad 10.0.9 save the board: it dropped the number with copper around the
hole (round and rectangular, on both faces and on the front only) and without. An empty number needs
no note.

A standalone hole is never a cut-out of the board. KiCad drills only pads and vias, so the hole
gets a footprint. Its name `neutral:board_drill` is ours, its reference stays empty, and a
`target.intent_flattened` note calls both synthetic.

### Copper that touches no pad, via, or track

A pour can hold saved copper that no pad, via, or track of its net reaches. Written as a filled
shape, each such piece is one more open connection, which KiCad's design rule check lists. We keep
the copper on its net, and add one `target.intent_flattened` note for each net: the number of pieces,
and the paths of their pours. Pieces that touch each other are one, as KiCad counts them. A net with
nothing but such copper needs one connection less than it has pieces. Saved copper inside a KiCad
zone needs no connection and gets no note. Where the board has too much copper to compare within the
work limit, one note says that this is unknown.

### Pads that a zone fill stays away from

A source can keep a pour away from a pad by a rule that the document does not hold, as the pad `N`
of our Altium board `plane-polygon-connect` has. The saved fill shows it, but where the pour is
written as a zone, KiCad fills it again and joins the pad. We write `(zone_connect 0)` on a pad when
all of this holds: it lies inside the boundary of a zone of its net that has a current fill and is
[written as a zone](#saved-fills-and-a-refill), no saved fill or copper region of that net comes
within the pad's reach on any layer, and no track or via of that net does. A
`target.intent_flattened` note at `zone_connection` of the pad says so. When we cannot tell, such as
for a polygon or custom shape, we write nothing.

We measured the token on `plane-polygon-connect` with its pour written as a zone: KiCad 10.0.9
counted one open connection in GND both as written and after filling the zones again, as in the
source. Without the token it counted none after filling them again. Our reader states no minimum
width or pad connection for an Altium pour, so that board is now written without a zone and without
the token; a test states both settings.

### Rings on some layers only

A via or plated pad may have no ring on some layers, as on an [internal plane](planes.md). A pad
needs copper on both faces. We write the form that KiCad 10.0.9 saves in `k10-unused-layers`:

| Rings | Written form |
|---|---|
| On every layer | No token, as before |
| On both ends of the span only | `(remove_unused_layers yes) (keep_end_layers yes) (zone_layer_connections)` |
| Also on some inner layers | The same, with those layers named in `zone_layer_connections` |
| Not on both ends | `keep_end_layers no`, with every layer that has a ring named |
| On no layer of a via | `keep_end_layers no` and no named layer. KiCad needs a size, so we write that of the hole, with a note. Its rule check then reports the via's diameter and ring width |

The document says by layer which rings exist. KiCad decides by connection: it removes a ring where
nothing joins the hole, and `zone_layer_connections` holds the others by name only until zones are
filled. We ran KiCad 10.0.9 to see what its connection check then counts, with a via of 0.6 mm and
a hole of 0.3 mm on a net of its own for each case:

| Copper of the net on an inner layer | Ring removed | Ring kept |
|---|---|---|
| Filled shape over the whole ring | Joined | Joined |
| Filled shape with a round hole of 0.15 mm radius, the edge of the drill | Joined | Joined |
| Filled shape with a round hole of 0.16 or 0.22 mm radius | Not joined | Joined |
| Filled shape with a round hole of 0.35 mm radius, outside the ring | Not joined | Not joined |
| Track of 0.1 mm that ends 0.19 mm from the center | Joined | Joined |
| Track of 0.1 mm that ends 0.21 or 0.3 mm from the center | Not joined | Joined |

A removed ring therefore joins only copper that reaches the hole. A track that does brings the ring
back; a filled shape does not.

So when the whole board is written, we look at the copper of the net around each hole with named
rings, on each layer that names one:

- **Copper touches only the ring,** and no track or zone reaches the hole on that layer. KiCad
  would not join it, so we write every ring as a `padstack` in `custom` mode in place of the three
  tokens. A layer with a ring keeps its size. A layer without one gets copper as large as the hole,
  which the drill removes. Its connections are those of the source, and nothing is noted. KiCad's
  rule check reports `annular_width` with an actual width of 0 for such a via, and `padstack` for
  such a pad. When the copper on a layer is smaller than KiCad's own minimum via diameter, the
  project file states that size.
- **No track or zone reaches the hole, and no filled shape covers the whole ring.** KiCad removes
  the ring when it fills zones, and a `target.intent_flattened` note at `padstack/layers` says so.
  No copper of the net touches only that ring.
- **Otherwise** the ring stays or its copper is there anyway, and nothing is noted.

We can keep the rings of a pad with a round drill in its middle and circular, oval, rectangular, or
rounded copper. Another pad that needs them gets a `target.feature_dropped` note.

KiCad also draws a ring on a layer that has none in the document where a track or zone of the same
net joins the hole. A `target.intent_flattened` note reports that. A line or filled shape of a
footprint brings no ring back: on a board of our own, KiCad 10.0.9 drew the inner ring of a via for
a track that reached its hole, and for no footprint line or filled rectangle that did.

We measured the forms on boards made by hand with KiCad 10.0.9. It saved a via's `padstack` with an
entry for every copper layer but `F.Cu`, for through, blind, and buried vias, and joined copper on
each layer as far as that layer's size reaches. A pad with `remove_unused_layers no` and a
`padstack` did the same.

Tests write the vias and pads of `k10-unused-layers` from its README numbers and compare these
tokens with the saved file.

### Mask and paste

| Neutral value | Written form |
|---|---|
| Tented side, or no opening | The pad does not name that mask layer |
| Not tented, or a margin | The pad names `F.Mask`, `B.Mask`, or `*.Mask`, with `solder_mask_margin` when the margin is known and the pad does not take it from a [shared setting](#margins-that-pads-share) |
| Drawn mask opening | A filled `fp_poly` or `fp_circle` on the mask layer in the footprint, with a `target.intent_flattened` note |
| Paste equal to the copper, or a paste margin | The pad names `F.Paste` or `B.Paste`, with `solder_paste_margin` when the margin is known and not [shared](#margins-that-pads-share) |
| Paste on a pad with a hole | The same, for each side that states it (pin in paste). The pad has one margin, so a side with another one is left out, with a note |
| Unknown | No layer is named, and notes at `padstack/margins` say so, one for the mask of the front, one for that of the back, and one for the paste. KiCad then shows the pad covered, or without paste |

`k10-mask-shapes` shows the filled polygon in a flipped footprint, and every pad of our boards
shows the layer names, and `k10-via-mask` sets a mask margin on a pad. The paste margin token
and `fp_circle` come from the documented page
https://dev-docs.kicad.org/en/file-formats/sexpr-intro/, as our reader uses them. The mask layers
and paste layers of the board stand in the layer table with the numbers our boards have.

**Pads without a hole.** KiCad lets a part hold a pad on the face it is not on, so we write a pad on
the layers of the face where its copper is. None of our KiCad boards has such a pad, so we asked KiCad
10.0.9: we wrote one part on each side of a board, turned by 30 degrees, with a trapezoid, a
chamfered rectangle, and a custom shape on both faces. Its design check found nothing wrong. It
plotted the same copper, mask, and paste on both faces, so a pad on the far face has the same
place, turn, shape, and margins, and only its layer names change.

A pad without a hole that has one shape on every copper layer, the same mask margin (or none) on
both faces, and nothing about paste is one KiCad pad on `*.Cu`. We measured this form with KiCad
10.0.9, on a four-layer board of our own with such a pad. It saved the pad as `smd` on `"*.Cu"`
and `"*.Mask"`, and listed it once in the IPC-D-356 netlist, on side `A00`. Its design check gave
one warning, `Padstack is questionable (SMD pad has copper on both sides of the board)`.

Any other pad with copper on both faces and no hole becomes two KiCad pads with the same number and
net, each with the mask and paste of its face, and a `target.intent_flattened` note at
`padstack/layers`.

When a margin makes the paste larger than a rectangular pad, KiCad rounds the corners of the opening by
that margin. A margin that leaves nothing of the pad gives no paste.

These stay outside the envelope, each with a note:

- Custom shapes with holes, differences, a fill rule, or curves other than lines and arcs, on a
  pad without a hole.
- On a pad with a hole, the exact copper of inner layers that differ from each other, and of a
  shape as above: they get the circle or oval about the hole.
- Pads with a hole and with an unknown shape on some copper layer, or with no copper on a face or,
  when unplated, on some layers only.
- Pads with several holes, partial spans, or back-drills, and holes whose plating is unknown.
- Square holes and holes with an outline of their own, with the copper around them. In KiCad 10.0.9,
  run as a program, a pad's drill is a circle or an oblong. It refused hand-made files whose `drill`
  said `rect` or `square`.
- Plated standalone holes. None of our boards has one, so they are left out. A plated pad without
  copper is written.
- Copper of a pad without a hole on an inner layer. The copper on its outer layers is written.
- Mask and paste of a pad without a hole on a face where it has no copper.
- Different mask margins on the two sides of one pad: KiCad has one value, so we write none, and
  the pad gets 0 mm.
- Mask margin ratios, paste margin ratios on custom pads (a KiCad source states none: its reader
  [keeps millimeters](adapters.md)), and paste shapes other than the copper.
  On a pad with a hole, also paste where the pad is written with a simpler shape than its copper.

The tests read each shape back on the top and the bottom, turned by 0, 90, and 30 degrees, and
compare edge points, area, hole, and mask opening within 0.001 mm (0.001 mm2 for areas). Others
write the pads of `k10-padstack`, `k10-oval-drills`, and part of `k10-pad-shapes-turned` from
their README numbers and compare them with the files KiCad saved. The mask drawings on the
board itself are written with the [text and graphics](#text-and-graphics).

### Margins that pads share

A margin that the document marks `board_rule` or `footprint` is written once, where it was set,
so a later change there reaches every pad that took it.

| Neutral value | Written form |
|---|---|
| Mask and paste margins from the board's rule | `pad_to_mask_clearance`, `pad_to_paste_clearance`, and `pad_to_paste_clearance_ratio` in `setup` |
| Mask and paste margins from the footprint | `solder_mask_margin`, `solder_paste_margin`, and `solder_paste_margin_ratio` in the `footprint` |
| A pad that takes one of these | No margin on the pad |
| A pad with its own margin, or none where a shared one would reach it | Its own margin, which may be 0, and for paste a ratio where the shared one has one |

When the margins that the document marks as the board's, or as one footprint's, are not all the
same, we cannot tell what the setting was. Each pad then states its margin, and one counted
`target.intent_flattened` note for each side and kind names those that inherited it. The
document's notes that a board rule was applied to each pad are left out of the report of a KiCad
board that holds the rule.

KiCad's published pages define the board's settings
(https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/) and those of a footprint and of a pad
(https://dev-docs.kicad.org/en/file-formats/sexpr-intro/). For a footprint the page names the
ratio `solder_paste_ratio`; KiCad 10.0.9 reads that and `solder_paste_margin_ratio`, which we
write: with a board ratio of -0.2, a 2 x 1 mm pad was plotted 1.2 x 0.6 mm, and 2 x 1 mm in a
footprint with either token at 0. We added shared settings by hand to one of our boards and to
copies of openly licensed boards and plotted `F.Mask`, `B.Mask`, `F.Paste`, and `B.Paste`: every
flash, draw, and area was the same as with the margin written on each pad.

### Mask settings of vias

| Neutral value | Written form | Board that shows it |
|---|---|---|
| Tented or open on both sides | `tenting` with `front` and `back`, each `yes` or `no`, after `layers`, on every kind of via | `k10-via-tenting-spans`, `k10-via-fill`, and `k10-via-mask` |
| Known on one side only | The other side is `none`, which is KiCad's board default: covered in the files we write | `k10-via-mask` |
| A margin without a word on tenting | The side is `no`, as for a pad | |
| A mask margin | `pad_to_mask_clearance` in `setup`: the board rule's value when the document has one | `k10-via-mask` |

KiCad 10.0.9 has no mask margin of its own for a via in a board file. It refused a hand-made file
with `solder_mask_margin` on a via. Its Python scripting can set such a margin, but the board it
then saved did not have it. An open via gets the board's margin, `pad_to_mask_clearance`, around
its size on each side.

Where no pad or via takes a margin from a board rule, we choose the margin that is right for the
most open via faces. When two are right for as many faces, we take the smaller one.

A via face with another margin is tented, and its opening is drawn as a filled circle without a
stroke on the mask layer of that side, about the via's middle. The radius is half the via's ring
plus the face's own margin, so the opening is the source's. An opening of nothing is the tented
side alone. One counted `target.intent_flattened` note names those faces. Our KiCad reader reads
such a circle over a tented via face as that via's own margin, so the via comes back as it was. A
circle over a side that is already open, or about another point, stays a mask opening of its own.
A face without a ring, or with a margin by ratio, keeps the board's margin, and a counted
`target.feature_dropped` note names it and says the largest difference.

We measured this with `kicad-cli pcb export gerbers` on a hand-written board: over a via of 0.6 mm
that is tented on both sides, a circle of radius 0.45 mm on `F.Mask` opened a disc of that radius
and one of radius 0.2 mm on `B.Mask` a disc of that radius, and nothing else opened there.

### Protection of vias

We write what the document knows, after `tenting`, in the order in which KiCad saves it:

| Neutral value | Written form | Board that shows it |
|---|---|---|
| `capped` | `(capping yes)` or `(capping no)` | `k10-via-protection`, `k10-via-fill` |
| `covered` | `(covering (front yes) (back no))` | The same |
| `plugged` | `(plugging (front yes) (back no))` | The same |
| `filled` | `(filling yes)` or `(filling no)` | The same |
| Known on one side only | The other side is `none` | Probe |
| Unknown | Nothing | `k10-via-protection`, whose vias each have one setting or none |

For the probe we wrote vias by hand and had KiCad 10.0.9 load and save them with
`kicad-cli pcb upgrade --force`:

- `(covering (front yes))` came back as `(covering (front yes) (back none))`, and the same held for
  `plugging` and for the other side.
- `(filling none)`, `(capping none)`, and a `covering` or `plugging` with `none` on both sides came
  back as nothing.
- Settings in another order came back in the order of the table. Through, blind, buried, and micro
  vias all kept theirs.

A via without a setting follows the board's own, in `setup`. We write none of the four there. The
probe had none either, once without a `setup` and once with one that holds a stack and
`pad_to_mask_clearance`, and KiCad saved both with `no` for all four. So a via whose filling is
unknown opens in KiCad as one that is not filled, and never as one that is. Our reader still reads
it as unknown.

The older `fill` of the document is written as `(filling yes)` or `(capping yes)`. The word
`plugged` names no side, which KiCad asks for, so it gets a `target.feature_dropped` note unless
`protection` names one. Tests:
[`via_protection.rs`](../../board-format/crates/dutchman-board-format-kicad/tests/via_protection.rs),
and [`kicad_via_protection.rs`](../../crates/board-neutral/tests/kicad_via_protection.rs), which
sends both boards through the document and back.

### What KiCad 10.0.9 opens

We plotted the mask and paste layers of boards written by hand with `kicad-cli pcb export gerbers`.

| Object | Opening |
|---|---|
| A via or pad with a margin | Every point within the margin of its copper, so the corners of a rectangle get round |
| A pad with a negative margin | The copper less the margin on each side. A margin that leaves nothing opens nothing |
| A via without `tenting` | Nothing, unless the board's `setup` says that vias are not tented |
| A via with `front no` or `back no` | Only on a face of the board that its span reaches. A buried via opens nothing |
| A via with no ring on any layer | Its size |
| An unplated pad as large as its hole | The hole, without the margin of the board, and with the margin of the pad |

### Mask on the side without copper

A surface pad has a mask opening on its own side only. If the pad itself says something
different about the other side, a note names that setting. An equal value, or one that comes from
the board, is not a loss.

## Pads of no part

KiCad holds a pad only in a footprint. A component that the document marks as
[holding only pads of no part](model.md#components-pads-and-drilling) gets a footprint with
`board_only exclude_from_pos_files exclude_from_bom` among its `attr` words, so it is in neither the bill of materials nor
the position files, and a hidden field named `holds` with the value `pads_of_no_part`. Its
reference is hidden, so it is not on the silkscreen, and it has an empty, hidden value. Our
KiCad reader takes a footprint with that field and both marks, and nothing but its pads and
fields that show nothing, as no part: its pads
come back without one.

The margin of the board would reach a pad that states none, so such a pad gets
`solder_mask_margin 0` and opens as before. A pad with a margin of its own keeps it, also when
that margin is 0. A margin under a covered side opens nothing, so it needs no note.

We wrote such a footprint and a part by hand and ran KiCad 10.0.9 on the board: `pcb export pos`
listed the part alone, the silkscreen plot held neither reference, the IPC-2581 export marked the
footprint `populate="false"` with the category `DOCUMENT`, a saved copy kept the field, and the
design rule check reported nothing.

## Bodies of no part

A component that the document marks as holding only [3D models of no
part](model.md#components-pads-and-drilling) gets a footprint like the one for pads of no part:
the same `attr` words without a mounting kind, the hidden fields, and `holds` with the value
`bodies_of_no_part`. It has no pad, only `model` lines. A hidden model of this footprint is
written with `(hide yes)`, which our KiCad reader takes as hidden; on any other part a hidden
model is left out. We have not yet checked such a footprint in KiCad itself.

Our KiCad reader takes such a footprint as no part when it is where we put it (on `F.Cu`, at
(0, 0), not turned) and has nothing but its models and fields that show nothing. Its models come
back as bodies of no part; it omits a hidden one, as it does on any footprint. A footprint that
was moved is read as a part.

## Fitted state, properties, and variants

| Neutral value | Written form | Board that shows it |
|---|---|---|
| A part with a pad without a hole | `(attr smd)` | Our `all-features` board with these words, saved by KiCad 10.0.9, run as a program |
| A part with a plated hole | `(attr through_hole)` | The same run |
| A part that is not fitted | `(attr smd dnp)` | R2 of `k10-dnp`, and R3 of `k10-all-features` |
| The same, with a plated hole | `(attr through_hole dnp)` | A part marked and saved by KiCad 10.0.9, run as a program |
| The same, without pads | `(attr dnp)` | The same run: a part without a mounting kind |
| A pad or hole that belongs to no part | `board_only exclude_from_pos_files exclude_from_bom` among the `attr` words | The run on `all-features` |
| A property | A `property` of that name with `hide yes` | The field `SECRET` of `k10-text-vars`, on both sides |
| The variants of the board | `(variants (variant (name "LITE")))` after `setup` | `k10-dnp` and `k10-all-features` |
| A variant that does not fit a part, or fits one that the board leaves out | `dnp yes` or `dnp no` in the footprint's `variant` | R1 and R2 of `k10-dnp` |
| A value in a variant | `field` with the `name` `Value` and a `value` | R1 of `k10-dnp` |

KiCad asks each footprint for its mounting kind: its position export can list surface-mount
parts alone, and without a kind that list is empty. A part is through-hole when a pad of it has a
plated hole, and surface mount when it has a pad without a hole and is not through-hole. A plated
pad with the number of a surface pad of the same part, such as a via in a thermal pad, does not
make the part through-hole. That rule is ours.

A KiCad pad needs a footprint, so a pad that belongs to no part is written in a footprint of its
own, and so is a hole without a pad. Those are not parts. Without the three words, KiCad 10.0.9
listed each of them in the position file, as one more part to place. On our `all-features` board
that was 48 rows for 34 parts; with the words it lists the 34, and its surface-mount list, which
was empty, has 32 of them.

A footprint's `variant` entry holds only what differs from the part itself, as on `k10-dnp`. An
override that repeats the part's own state or value therefore writes nothing and needs no note.
A variant without a name takes its neutral ID as its name.

A property cannot take the name of the designator's field (`Reference`), of the value's field
(`Value`), or `Footprint`. Such a property is written with a number after its name (`Value_2`)
and gets a note. KiCad 10.0.9 tells names apart by case: saving a board of ours with such fields
put in, it kept `MPN` and `mpn`, `VALUE` beside `Value`, and `datasheet` beside `Datasheet`; it
dropped a field named `Footprint`, and of two fields of one name it kept one. So names that differ
in case are written as they are. A property whose name is `Datasheet` in another case, such as `DATASHEET`,
is written as KiCad's own field `Datasheet`, unless its part has that property too. The same holds
for `Description`.

The place, layer, and text size of a property field are ours, taken from the hidden fields of
our boards: at the footprint's origin, on the Fab layer of its side, and 1.27 mm high.

These stay outside the envelope, each with a note at its own path:

- Properties without a name.
- A second variant of the same name, or one named `< Default >`, which is what KiCad calls the
  board without a variant.
- Replacement footprints and models, and the attributes, source reference, and lock of a variant.

A property whose text holds `${` is written as it is, with a note: KiCad reads it as a variable.

The tests write `variants-project`, an Altium project, and `k10-dnp`, read them back with our KiCad
reader, and compare designators, places within 0.001 mm, fitted states, values, and variants
with their README.txt.

What else a KiCad source says of a variant is in the extension `board_neutral.variants`: see the
next section.

## What a KiCad source keeps

Some things of a KiCad board are no shape of a board, and the document's typed objects have no place
for all of their settings. The document holds them in five extensions, whose records
[document.md](document.md#extensions-of-our-own) lists, and this writer turns each record into
KiCad's own form. An older document has none of them and is written as before.

| Kept | Written form |
|---|---|
| Date, revision, company, and comments | `(date "...")`, `(rev "...")`, `(company "...")`, and `(comment N "...")` after the title in `title_block`; an empty word is left out |
| A variant's description | `(description "...")` after its name in the board's list |
| What a variant sets for a part | `(exclude_from_bom yes)`, `(exclude_from_pos_files no)`, and `(field (name "MPN") (value "..."))` after `dnp` in the footprint's `variant`; the fields stand by name |
| A picture | `(image (at X Y) (layer "...") (scale S) (locked yes) (data "..."))`, on the board or in its footprint; a scale of 1 is left out; the data stands in lines of 76 characters |
| A table | `table` with `column_count`, `border`, `separators`, `column_widths`, `row_heights`, and a `table_cell` for each cell; a cell under a merged one has `(span 0 0)` |
| A barcode that our reader does not draw | `barcode` with its place, size, text, type, and settings; `ecc_level` for the two QR kinds only |

Our evidence is the CC0 board `k10-keeps`, which KiCad 10.0.9 saved, and that KiCad, run as a program
on changed copies of it:

- The published [format](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/) says of a comment
  that "N is a number from 1 to 9", and KiCad 10.0.9 refused a board with the comment 10.
- The same page says that "The data token attribute defines the image data in the portable network
  graphics format (PNG) encoded with MIME type base64" and "The optional scale token attribute
  defines the SCALE_FACTOR of the image". KiCad 10.0.9 also kept the bytes of a JPEG, a BMP, and a
  GIF file. It refused a whole board because the base64 of one picture was broken. So we look at the
  first bytes of a file and write PNG and JPEG only, and we never decode a picture.
- KiCad 10.0.9 kept a picture on `Edge.Cuts`, so a picture stays on that layer.
- For the font of a cell it names the words it knows: "face, size, line_spacing, thickness, bold, or
  italic". It kept a cell's `angle`, and the `color` of a table's stroke.
- It opened a board with all of these forms as this writer gives them, without IDs, and saved each
  of them.

A table is also drawn in the document, by lines and texts, for outputs without tables. We write the
table in their place when each of them is still what the record says: the same place, width, words,
and lock. When one was changed or removed, we write the lines and texts, and a note says so.

The reader notes the loss of each of these for outputs without a place for them. Such a note stays
out of the report of a KiCad board when all that it counts is written.

We bound pictures to 8 MiB each and 24 MiB together, with at most 10,000 placements. The reader
keeps at most 1,000 tables and 20,000 cells together, with at most 16,384 bytes per cell and
8 MiB of cell text together. Variant fields share an 8 MiB budget, with 4,096 bytes per name or
value. Barcodes are limited to 10,000. Malformed records and limits retain omission notes.
The writer bounds record lists before reading their entries. The core schema already allows
optional, versioned extensions, so these records do not change that schema.

A square QR code is drawn as areas and a text, and stays so: it is no barcode in the new board. The
embedded font of a cell is named and not embedded, with a note, as for any text. A group that held a
picture or a barcode loses that member, with the reader's note.

## Marks, net ties, locks, and groups

Each form is on our CC0 board `k10-marks`, which KiCad 10.0.9 saved. The published
[format](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/) lists `board_only`,
`exclude_from_pos_files`, `exclude_from_bom`, `net_tie_pad_groups`, and `group`; it does not
list the other two `attr` words.

| Neutral value | Written form |
|---|---|
| `exclude_from_bom`, `exclude_from_position_files`, `board_only` | `exclude_from_bom`, `exclude_from_pos_files`, `board_only` among the `attr` words |
| `allow_missing_courtyard`, `allow_solder_mask_bridges` | `allow_missing_courtyard`, `allow_soldermask_bridges` among the `attr` words |
| A footprint's `net_tie_pad_groups` | `(net_tie_pad_groups "1,2")`, one string for each entry |
| A copper region that a part owns | Filled `fp_poly` or `fp_circle` inside its footprint: see [Copper that a part owns](#copper-that-a-part-owns) |
| `locked` on a part, track, via, drawing, text, copper shape, zone, or keepout, also on a pad, drawing, text, or copper shape inside a footprint | `(locked yes)` in its form |
| A group | `(group "NAME" (uuid ...) (locked yes) (members ...))` |

A copper shape of a net tie has to be in the footprint: as a drawing of the board, KiCad 10.0.9
reports it shorting the two nets (`k10-marks`). Only the objects that a group names get a `uuid`, and
the group lists it; the IDs are numbers of ours, so the same document gives the same file. A KiCad
zone keeps its own ID (`kicad.uuid`): it gets no second one, and its group lists that ID. KiCad keeps one group for each
item. The locks inside a footprint are on our board `k10-keeps`. KiCad 10.0.9 opens a file with a
locked pad, but drops that lock when it saves the file; a note says so. A dimension is locked when
all its lines are.

## Copper that a part owns

A route or a copper region whose `owner` is a component is written in the footprint of that
component too: a route as `fp_line` and `fp_arc` of its width, a region as `fp_poly` or
`fp_circle`, each with `(net "NAME")` when it has a net. A solder mask opening that a footprint
draws is a graphic with an owner: see
[What a part owns](#what-a-part-owns). Without this, moving the part in the new file leaves
its copper behind.

What KiCad 10.0.9 does with such a shape, measured on small boards of our own:

- It keeps the net that a footprint's shape states: `GetNetname` gives it, and a saved copy
  states it again, also for a shape that touches no pad and for a net that the pad it touches is
  not on.
- Its design rule check and its count of open connections do not use that net. A footprint's
  shape joins nothing, and one that touches a pad is reported as copper without a net
  (`shorting_items` or `clearance`). As a drawing of the board, the same shape is on its net.

So a shape of a footprint in a KiCad source is checked in the new file as it was in the source.
The shapes of `k10-part-copper` come back in their footprints, on a turned part on the front and
one on the back. A locked shape is locked in its footprint.

## Component classes

A [component class](model.md) is written in each of its parts' footprints, the names sorted and each
once: `(component_classes (class "power"))`. The project file needs no entry: KiCad 10.0.9's design
rule check matched `A.hasComponentClass('variants')` in a `.kicad_dru` against classes that only the
footprints state.

The published [board format](https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/) does not list
these words. We learned them from KiCad 10.0.9, run as a program on a board of our own:

- A footprint with a made-up word was refused with a list of the words a footprint can have, which
  ends in `component_classes`. A made-up word inside that was refused with `Expecting 'class'`.
- KiCad loaded `(component_classes (class "a") (class "b"))`, saved it sorted and without repeats, and
  kept quotes, backslashes, and line breaks in a name. An empty `(component_classes)` was dropped.
- The board `component-classes` of our reader's tests is what it saved.

The [user manual](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html) says of the classes a board
file holds that they come from the schematic, "persist in the board file", and "do not change unless
the schematic is modified and the PCB is updated from the schematic". So an update from a schematic
that does not name the classes may take them off again. Classes can also come from rules in the board
setup: "PCB-defined classes are not stored per-footprint; they are computed on demand." KiCad 10.0.9
saves a project with `component_class_settings`, which has `assignments` and
`sheet_component_classes`. We do not read them: a project with such a rule gets a note.

## Text and graphics

We write the board's own text and graphics, and those of each footprint occurrence.
They go on the KiCad layer of the same kind and side: copper, silkscreen, fabrication,
courtyard, solder mask, or paste. The layer table lists each layer that a written
object names, with the number and user name that all our KiCad 10 boards give it.

A mechanical layer with the name of one of KiCad's own layers of notes (`Dwgs.User`,
`Cmts.User`, `Eco1.User`, `Eco2.User`, `Margin`, or `User.1` to `User.45`) is that layer, with
the name in its `shown_name` attribute. Their numbers are 17, 19, 21, 23, 27, and 39, 41, and so
on, as the layer tables of our KiCad 10 boards give them. A fabrication or courtyard layer also
keeps its `shown_name`. The first mechanical layer with the role `adhesive` on a side
is `F.Adhes` (9) or `B.Adhes` (11), as our boards list them. Any other mechanical layer becomes a
free user layer, in the order of the layer IDs that hold a drawing. KiCad 10.0.9 opened and saved a board of ours with all 45. The
layer table gives such a user layer the name of its mechanical layer, unless the name is empty,
is taken, or is one that KiCad uses itself. Our reader brings these layers back as the same kind
when it reads for a design file. An unclassified layer
would come back as mechanical, so its drawings are omitted with a note, as are drawings on
outline layers, on layers without a side, and on a 46th mechanical layer.

KiCad 10.0.9 reports a footprint courtyard as malformed when it is not a closed shape, such as
a square with a cross that marks the middle of the part. So a footprint's courtyard line or arc
that is no part of a closed figure goes to the fabrication layer of its side, with a
`target.intent_flattened` note on its `layer`. We take away each line with an end that no
other one meets within 0.001 mm, and repeat until none is left; a line drawn twice counts once. Board drawings that no part
owns stay where they are, and so does the courtyard of a footprint with more than 2,000 lines
and arcs. A drawing on a layer named `F.CrtYd` or `B.CrtYd` comes from a KiCad board and stays on
the courtyard.

| Neutral object | Written form | Board that shows it |
|---|---|---|
| Line, arc, and circle | `gr_line`, `gr_arc`, and `gr_circle` with `stroke` and `fill no` on a circle | `k10-silkscreen` and `k10-mask-shapes` |
| Line pattern | The stroke's `type`: `dash`, `dot`, `dash_dot`, `dash_dot_dot`, or `default` for a solid line. KiCad draws the dashes by its own lengths | The [common syntax page](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/), "Stroke Definition" |
| Filled area | `gr_poly` or `gr_circle` with `fill yes`; stroke width 0 without a stroke | `k10-silk-filled` and `k10-mask-shapes` |
| Footprint graphics | `fp_line`, `fp_arc`, `fp_circle`, and `fp_poly` | `k10-silk-filled` and `k10-mask-shapes` for the circle, the polygon, and the bottom side; the common syntax page for the line and the arc |
| Text | `gr_text` with `at`, `layer`, `size`, and `thickness` | `k10-silkscreen` and `k10-text-upright` |
| Text narrower or wider than high | `(size HEIGHT WIDTH)` | `k10-text-width` |
| Footprint text | `fp_text user` | `k10-text-upright` and `k10-text-vars` |
| Alignment and mirror | `justify` with `left`, `right`, `top`, `bottom`, and `mirror` | `k10-text-vars` and `text-justify` |
| Bold, italic, and a locked board text | `bold yes`, `italic yes`, and `locked yes` | `k10-feature-sweep` |
| Knockout | `knockout` after the layer name | `text-knockout`, whose form we measured in [text metrics](../kicad-text-metrics.md) |
| Named TrueType font | `face` before `size` in `font`, then `bold yes` and `italic yes` as for any text | `embedded-font` |
| Line spacing of a text in a named TrueType font | `line_spacing` in `font`, a multiple of 1.61 sizes | A KiCad 10.0.9 silkscreen plot ([measurements](../altium-text-frames.md#in-kicad-and-circuit-json)); it has no effect on the stroke font, so there it gets a note instead |

A filled drawing without holes takes the forms of a copper region, so a filled circle stays a circle.
A path becomes one KiCad object for each curve, and an arc of more than 180 degrees
becomes two exact arcs. An area that is not filled is its stroke alone. A filled area with holes is
written as one ring with zero-width bridges, as for copper regions, and its stroke follows
as separate lines, so that no ink lies along a bridge.

Footprint drawings take the reflection that pads take, and a drawing on the top layer
of a bottom footprint goes to the bottom layer. The stored angle of a footprint text
includes the footprint's own angle. KiCad draws footprint text upright: it turns an angle above 90
and up to 270 degrees by a half turn. Such a text gets `(unlocked yes)` after its place: KiCad
10.0.9 then draws it at the angle it stores, which we measured at 180 and 200 degrees. So a text
that is upside down in the source stays that way. Board text always keeps its angle.

### What a part owns

A graphic or a text of the board whose `owner` is a component is written in the footprint of that
component, as `fp_line`, `fp_text`, and so on. It keeps its place on the board, its layer, and the
angle it is drawn at. KiCad 10.0.9 only turns the footprint of a bottom part, and does not mirror
it: a line from (0, 0) to (2, 0) in a bottom footprint at 90 degrees runs straight up on the
board, as in a top one. So we take the place of the part from each point and turn the rest back by
the angle of the part, on both sides alike. An owner that is not a component we write keeps its
loss note, and its object stays on the board itself.

A footprint has a field for its designator and one for its value. KiCad 10.0.9 shows a field that
has no place, at the origin of the footprint and on a front layer. So each field has one:

- If a text of the part is exactly the designator or the value, the field takes its place, layer,
  size, and alignment, and that text is not written again. A text on the silkscreen comes before one
  on another layer.
- Without such a text, the field is hidden, like the fields of
  [properties](#fitted-state-properties-and-variants): the board does not show it. The designator
  is then on the silkscreen layer of the part's side, and the value on its Fab layer, as on
  `k10-one-resistor` and `k10-one-bottom-resistor`.

A text that holds a KiCad variable, such as `${REVISION}`, is written as authored and stays
a variable. Another expression is written as its known value, with a
`target.intent_flattened` note.

These stay outside the envelope, each with a note:

- Ellipses, Béziers, and splines, and drawings with an unknown stroke width.
  An area that may or may not be filled is written as its stroke.
- A filled area with too much to join.
- Hidden text. `k10-feature-sweep` shows that KiCad saves no hidden flag for board text, and
  our boards show one only on footprint fields.
- Wrap width: the text is written with its own line breaks. (`dutchman-electronics convert`
  breaks the lines of a text frame before this writer, where it knows the letters' widths.)
- Line spacing other than KiCad's own 1.61 text heights on a stroke text, the name of a stroke
  font other than `KiCad Font`, and the data of an embedded font. An unknown pen width is left
  out. A text in a named TrueType font always gets a `thickness`, an eighth of its size and a fifth
  for bold when none is known: its letters have no pen, so there is no note, but KiCad 10.0.9
  crashes when it saves a bar (`~{CS}`) without one (`k10-font-overbar`).
- The document's size of a TrueType text is its em. We write it divided by 1.4 x 358 / 358.25,
  rounded to the nanometer, which is the size KiCad states.
- A TrueType font is named, not embedded, so its letters look right only where it is installed.
  Its note says so. An empty name is not written.
- Names, attributes, source references, and owners other than a component we write.

The tests read strings, positions, sizes, and stroke widths back within 0.001 mm, on both
sides and at 0, 90, and 30 degrees. Our reader draws no fabrication, courtyard, paste, or user
layer by itself, so that test maps those layers to silkscreen while reading. We opened
hand-made samples of the text, shape, and pad forms in KiCad 10.0.9: it read the positions, layers,
holes, and copper areas we wrote. CI checks that it opens the converted boards.

## Project file

We write a `.kicad_pro` beside the board on request: `encode_project` returns its bytes
and notes apart from the board's, and `dutchman-board write-kicad` takes
`--project FILE`. KiCad takes a board's project from the file with the same stem.
Budget and strict mode work as they do for the board. The command writes both files or neither.

`dutchman-electronics convert --to kicad` writes the project file without being asked, when it
holds a net class, a board minimum, or a text variable. Otherwise the board stays one file. The
project file of the board being converted is never written.

Our evidence is three CC0 files, each with a README. `fixtures/kicad/add_text_vars.py` wrote
`k10-all-features.kicad_pro` and `k10-text-vars.kicad_pro`, and KiCad 10.0.8 showed the variables
of the second one. KiCad 10.0.9 itself saved `k10-net-rules.kicad_pro`, with a different known
number in every net class value and board minimum. We write these keys and no others:

| Written key | From |
|---|---|
| `meta.filename` | The name of the project file |
| `meta.version` | Always 3, as in all three files |
| `text_variables` | The project's attributes, by name; left out when there are none |
| `net_settings.classes` | One entry for each net class: `name`, and `clearance`, `track_width`, `via_diameter`, `via_drill`, `diff_pair_width`, and `diff_pair_gap`, each only when the class states it; a `Default` class always gets a `clearance`. Also a `Default` class when the clearance rule needs one; see [Net classes](#net-classes) |
| `net_settings.netclass_assignments` | The class names of each net, by the net's exact name |
| `board.design_settings.rules` | `min_clearance`, only when a rule for the whole board states it. `min_track_width`, `min_via_diameter`, `min_through_hole_diameter`, `min_via_annular_width`, and `min_hole_to_hole`, from such a rule or from the board's smallest object. `min_hole_clearance` from the board's smallest distance, and `min_copper_edge_clearance` from a rule for the whole board or from that distance. See [Board minimums](#board-minimums) |

All of these keys are in `k10-net-rules.kicad_pro`. A class that came from a KiCad project also
gets its `priority`, and the board minimums of such a source go in as they are; see
[Reading a KiCad project](#reading-a-kicad-project).

KiCad resolves a `${NAME}` inside a value, so we keep it as it is. An attribute whose
name is empty or holds `$`, `{`, `}`, `:`, or a control character gets a note,
because no text could name it.

### Net classes

KiCad knows a class by its name, so the name takes the place of our ID. A class without a name
goes by its ID. A class with an empty name is left out with a note, and so is the membership of
its nets. Of two classes with one name the first keeps it, and each later one gets `_2`, or the
next free number; one note in the project's notes lists the new names.

KiCad gives every net the class `Default`. When the board has no class of that name we write
none, and a note gives the values KiCad 10.0.9 then fills in: clearance 0.2, track width 0.2, via
diameter 0.6, via drill 0.3, pair width 0.2, and pair gap 0.25 mm. When the board has a `Default`
class that leaves a value out, KiCad leaves that value unset.

A `Default` class without a clearance would turn the clearance check off. In a board made by hand,
KiCad 10.0.9 then reported nothing for copper of two nets 0.05 mm apart, and with 0.2 mm in the class
it did. So we add the clearance: 0.2 mm, or the clearance of the board's own rule when that is
smaller, with a `target.setting_derived` note. Every Altium class named `Default` is such a class.
KiCad also puts every other net of the board into it, which gets a `target.intent_flattened` note
when the class only groups nets.

A class may have a name and no values, as every class of an Altium board does. KiCad 10.0.9 then listed
the class for each of its nets, and its design rule check reported the same errors as without the
classes.

There is one exception. KiCad checks two nets against the clearance of their classes, and a smaller
`min_clearance` does not lower that. So when the board's own rule asks for less than 0.2 mm, we
write a `Default` class with its name and that clearance only, and a `target.setting_derived` note.

We never write `netclass_patterns`. A pattern is a wildcard: `A?` would also catch the net `AB`.

A net's classes are a set in the neutral document, without an order. We write a net in two
classes with both names, sorted, and with a note, because KiCad chooses which class wins: with
`Fast` and `USB` it took each value `Fast` states, whichever we wrote first. We leave `Default` out
beside another class. KiCad adds it to every net anyway, but when we named it there, its values
won over the other class. Every net with a class has a name of its own by then, so no net gets
the classes of another.

### Board minimums

A rule is a board minimum only when its scope is the whole board. A rule with another scope, an
expression of another program, a length, or a differential pair keeps its note. So do the
preferred and largest track width, a rule's priority, and rules that state different values for
one minimum.

A clearance or track width rule whose scope is one net or one net class goes to the custom rules
file instead; see the next section.

A via rule states a size, not a smallest size. As a KiCad minimum it would report smaller vias
the source allows, so we leave it out with a note. A hole size rule gives
`min_through_hole_diameter`; its largest size gets a note. A rule for the distance from copper
to the board's edge gives `min_copper_edge_clearance`. We measure that distance only up to KiCad's
own 0.5 mm, so a rule above it is written as stated. A [smallest size](adapters.md#design-rules-that-state-a-smallest-size)
for the distance between holes gives `min_hole_to_hole`, and one for the ring gives
`min_via_annular_width`. These go in the project file only, never in the custom rules file, where a
rule would replace the board's minimum.

KiCad's PCB editor documentation says of these board settings: "Any minimum value set here is an
absolute minimum and cannot be overridden with a more specific design rule"
([constraints](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#board-setup-constraints)).

Where the project file states no minimum, KiCad 10.0.9 uses its own. A correct board with smaller
objects then gets an error for each of them. So for seven minimums we compare the objects we wrote
with KiCad's value, and write the smallest size or distance when it is below that:

| Key | KiCad's own, in mm | What we compare |
|---|---|---|
| `min_track_width` | 0.2 | The width of every track |
| `min_via_diameter` | 0.5 | The diameter of every via except microvias |
| `min_through_hole_diameter` | 0.3 | The hole of every via except microvias, of every pad, and of the board itself; a slot counts by its width |
| `min_via_annular_width` | 0.1 | Half of what the hole leaves of the copper, for every via and for plated pads with round, oval, rectangular, or rounded copper and the hole in the middle |
| `min_hole_to_hole` | 0.25 | The distance between the edges of two round holes that share a copper layer, except two microvias |
| `min_hole_clearance` | 0.25 | The distance from the edge of a hole or slot to copper it is not joined with |
| `min_copper_edge_clearance` | 0.5 | The distance from copper to the middle of the edge line, and to the edge of an unplated slot |

- A measured size is not a rule of the board's designer. The neutral document does not get it, and
  a `target.setting_derived` note at `/boards/ID/rules` gives KiCad's value and ours.
- A measured size only ever makes a minimum smaller. A board with nothing below KiCad's values gets
  nothing, and no project file when there is nothing else to put in it.
- When a rule asks for more than the smallest object has, the source may allow that object by a rule
  we do not read. KiCad has no exceptions here, so the minimum is the measured size, with a
  `target.intent_flattened` note at the rule. A rule that every object keeps is written as stated.
- Copper without a ring, and holes that touch, set no minimum. KiCad reports them, or not, whatever
  the minimum is.
- The two distances to copper are measured in the finished board file, on true curves. See
  [Distances to holes and to the board edge](#distances-to-holes-and-to-the-board-edge).
- We measure no clearance between copper objects. Without a clearance rule we can read, KiCad uses
  0.2 mm for the `Default` class, and we write no smaller number of our own.

The neutral format has no rule for the other minimums in the saved file, and we do not measure them.

KiCad 10.0.9 kept a minimum of 25 mm and replaced 25.1 mm with its own default. It kept a class
value of 2000 mm and turned 3000 mm into a negative one. Larger values than 25 and 2000 mm are
therefore left out with a note.

### How KiCad applies the minimums

We made small boards by hand, with and without a project file, and ran the design rule check of
the published KiCad 10.0.9 container on them:

- KiCad rounds each length to a millionth of a millimeter first: with a minimum of 0.3 it reports
  0.2999994 and not 0.2999996. An object as large as the minimum is not reported.
- The hole minimum covers vias, pads of either plating, and the width of slots. Microvias have
  minimums of their own for diameter and drill, and `min_via_annular_width` covers them too. It also
  covers plated pads.
- `min_hole_to_hole` covers two round holes of the same net or part too. It does not cover slots,
  two microvias, or two vias that share no layer.
- A `Default` class with only a name and a clearance of 0.1 let copper 0.1 mm apart pass.
  `min_clearance` of 0.1 without that class did not.

### Distances to holes and to the board edge

We measured these with small boards made by hand and the design rule check of KiCad 10.0.9. Each
had pairs of objects at known distances, and we ran them with several values of the two keys.

- The keys are `min_hole_clearance` and `min_copper_edge_clearance`, both saved in
  `k10-net-rules.kicad_pro` with numbers of their own (0.26 and 0.52).
- KiCad reports a distance only when it is more than 0.0005 mm below the minimum: with 0.25 it
  reports 0.24949 and not 0.24951. So we write nothing for a distance of 0.2495 mm or more from a
  hole, or of 0.4995 mm or more from the edge.
- Copper that touches or covers a hole or the edge is at distance 0. KiCad reports it with every
  minimum above 0.0005 mm. It sets no minimum here, and neither does a distance of up to 0.0005 mm.

| Objects | Compared for hole clearance |
|---|---|
| A plated or unplated hole or slot, and a track, via, pad, copper drawing, or zone fill of another net | Yes, on every layer the hole goes through, also where the via or pad has no ring |
| The same with one net | No |
| Two objects without a net | Pads and zone fills with every hole, and copper drawings with the hole of a pad. Not tracks or vias, and not a drawing with the hole of a via |
| Pads of one part | Yes, unless they have the same number. Two pads without a number are compared |
| Two unplated holes without copper | No |

| Objects | Compared for the edge clearance |
|---|---|
| A line, arc, or circle on `Edge.Cuts`, and all copper of any net or none, on every copper layer | Yes, from the middle of the line, whatever its width |
| An unplated slot and all copper except its own | Yes, as an edge |
| A round unplated hole, or a plated slot, as an edge | No |
| A hole without copper and the board edge | No |

KiCad does not tell copper outside the board from copper inside: a track 0.3 mm outside the edge
is reported like one 0.3 mm inside. A smaller minimum would hide it. So when copper outside the
board is as far from the edge as the closest copper inside, or farther, but still within 0.5 mm, we
write no `min_copper_edge_clearance`, and KiCad goes on reporting all of it.

Copper inside a circle on `Edge.Cuts` that is closer to it than the minimum is reported at distance
0, not at its true distance. Inside a cut-out that is a fault anyway. On a round board it is not, and
no minimum would help, so we write the edge of a round board as two half circles. With them, KiCad
reported the true 0.2936 mm for a track at that distance.

We compared our numbers with KiCad's on turned pads of every shape, slots, copper drawings, and
curved tracks, on both sides. They agree within 0.0001 mm, with two exceptions, and there KiCad's
number is the larger one. It cuts long arcs of a cut-out into straight pieces, and it does not see the
arcs in the outline of a custom pad where they are. Our minimum is then a little smaller than KiCad needs.

Text on a copper layer is not measured, because only KiCad has the shapes of its letters. Text that
is closer to a hole or to the edge than everything else is still reported.

### Rules for one net or net class

A net class in the project file holds a clearance and a preferred track width. KiCad's PCB editor
documentation says of the widths: "They are not minimum or maximum values." So a neutral rule with
the one selector `net_class` or `net` and a `clearance` or `track_width` constraint goes into
`<board>.kicad_dru`, in the form that [documentation](https://docs.kicad.org/10.0/en/pcbnew/pcbnew.html#custom-design-rules)
shows:

```
(rule "Width_POWER"
 (condition "A.hasNetclass('POWER')")
 (constraint track_width (min 0.2mm) (opt 0.3mm) (max 0.4mm)))
```

A net has the condition `A.NetName == 'name'`, and a clearance rule the constraint
`(constraint clearance (min 0.4mm))`. The same page says: "Rules are evaluated in reverse order,
meaning the last rule in the file is checked first." So we write the rules from the lowest
priority to the highest.

Seen in `kicad-cli pcb drc` of KiCad 10.0.9:

- A custom rule's clearance takes the place of a net class's, also when it is smaller.
- A custom rule with a `min` takes the place of the board's minimum track width or clearance,
  also when it is smaller. The documentation says that no rule may override those minimums. A rule
  with only `max` or `opt` left the minimum track width in force.
- `A.NetName` matches a net name without regard to case. `hasNetclass` does not.
- Brackets, a comma, a space, a slash, and a letter outside ASCII in a name match only that name.

So these rules are left out, each with a note at its path:

- One that asks for less than the rule for the whole board, which it would replace.
- One that a rule for the whole board ranks as high as or above, or whose priority is unknown.
- One for a class named `Default`, which KiCad gives every net; for a name with a quote, a
  backslash, `*`, `?` (wildcards), or `${` (a text variable); and for a net whose name another net
  has in other letters' case.
- One ranked below a rule that is left out, for some of the same nets.

A zone follows these rules when KiCad fills it again. So when a clearance rule that holds in the
source is left out, each zone with saved copper and with another clearance than that rule is written
as its saved copper, in fixed shapes, with a note. A zone that KiCad filled itself stays a zone.

The board's minimums in the project file do not change.

### Zones that are filled again

A zone has settings of its own for the clearance to copper, but none for the distance from the
board's edge or from an unplated hole. KiCad 10.0.9 fills it again with the board's minimums for
those two, which our project file may have lowered to the closest copper on the board, and with
0.25 mm from a hole when no file states another number. So a refill can put copper where the saved
fill keeps away: we saw a saved fill stay its zone's clearance from an unplated hole, and KiCad's
refill of that zone come to 0.25 mm of it.

When that would happen, we also write `<board>.kicad_dru`, with rules for zones alone, per copper
layer:

```
(rule "zones keep from unplated holes on F.Cu"
 (layer "F.Cu")
 (condition "A.Type == 'Zone' && B.Pad_Type == 'NPTH, mechanical'")
 (constraint hole_clearance (min 0.6mm)))
```

The edge has the same form with `edge_clearance` and the condition `A.Type == 'Zone'`. Both held in
`kicad-cli pcb drc --refill-zones` of KiCad 10.0.9.

- Each distance is measured on the saved fill, rounded down to 0.0001 mm, so a refill by the rule
  takes no saved copper away.
- It is never more than the board's own rule for the distance to the edge (0.5 mm without one), or
  than the largest clearance of the zones of the layer for a hole.
- A layer with a zone that has no saved fill gets no rule.
- A KiCad board that we convert gets no file: its own project and custom rules say how to fill it.

A zone's minimum width is another matter: a refill leaves out copper narrower than it, and pieces
that are narrower throughout. A fill that another program saved may hold such copper.

### Ring width and solder mask

- Some boards have plated pads or vias whose copper is exactly as large as the hole. They have no
  ring, so KiCad reports `annular_width` with an actual width of 0. That is what the source says, and
  no minimum is written for it. The unplated holes of the same boards are read as unplated.
- KiCad reports `solder_mask_bridge` when one opening uncovers copper of another net, and when the
  openings of two pads of different nets overlap: with 0.2 mm between two pads, it reports a margin of
  0.1005 mm on each and not one of 0.1 mm. On the openly licensed boards we checked, the margins are
  those of the source's own mask rule or pads, and the drawn openings are the source's own. We
  change nothing there.

### What is left out

Each of these gets a `target.feature_dropped` note at its own path:

- Every differential pair. The project file has no place for one: KiCad pairs nets by their names.
- The attributes, source reference, and lock of a net class, and of a rule we write, and the name
  of a board-wide rule. A board-wide rule that is named after the KiCad setting that holds it,
  as one read from a KiCad project is, loses no name.
- The project's name. Its ID, and those of classes and rules, are the document's own handles and
  are no loss.

These notes replace the board's general notes on the project, net classes, rules, and
differential pairs when both files are written.

### What KiCad reports

We made a pair of files by hand in the exact form we write, with the numbers of
`project-rules.json` and one track of 0.14 mm for each net, and opened it in the published KiCad
10.0.9 container. Lengths are in millimeters.

| Net | Classes in the file | Classes KiCad reports | Clearance |
|---|---|---|---|
| `GND` | `Default` | `Default` | 0.2 |
| `USB_P` and `USB_N` | `USB` | `USB`, then `Default` | 0.15 |
| `/A*`, `D[0]`, and `A?` | `USB` | `USB`, then `Default` | 0.15 |
| `SPARE`, `/AB`, `D0`, and `AB` | None | `Default` | 0.2 |
| `BOTH` | `Fast` (clearance 0.31) and `USB` | `Fast`, `USB`, then `Default` | 0.31 |

KiCad's design rule check reported every track against our minimum width of 0.15 mm.
This was a check by hand. In CI, tests compare our keys and values with the saved file within
0.001 mm, read the variables back with our reader, and require a note for each value left out.

## Reading a KiCad project

A board of KiCad 4 or 5 holds its net classes and minimums itself. `convert` reads them when no
`.kicad_pro` lies beside the board, and writes them as KiCad 10 does when it saves such a board.

A KiCad board file holds no net class and no minimum. `dutchman-electronics convert` takes them
from the `.kicad_pro` of the board's name beside it, or from `--project FILE`. Without the file
beside it, or with one that is broken or too large, we convert the board and say what is missing. A
file named with `--project` that is missing, broken, or too large stops the command.

| From the project | In the neutral document | In a KiCad board we write |
|---|---|---|
| `net_settings.classes`: `name` and the six values of the table above | Net classes, each value only when stated | The same |
| The order of the classes (`priority`) | The class attribute `kicad_priority` | `priority` |
| `netclass_assignments`, `netclass_patterns`, and `nets` of a class | The classes of each net | `netclass_assignments`, by exact net name |
| `board.design_settings.rules`: `min_clearance`, `min_track_width`, and `min_through_hole_diameter` | A rule for the whole board each, when above zero | The key, as saved |
| All `min_*` keys and `solder_mask_to_copper_clearance` | The extension `kicad.design_rules` | The keys of `k10-net-rules.kicad_pro`, as saved |
| `board.design_settings.rule_severities` | The extension `kicad.design_rules` | The same |
| `board.design_settings.zones_allow_external_fillets` | The extension `kicad.design_rules` | `k10-external-fillets`, as KiCad fills it: without the setting a zone with fillets has less copper |
| `drc_exclusions` | A note | Not written |
| Custom rules, in the `.kicad_dru` of the board's name | A note | Not written |

KiCad 10.0.9 applied a `.kicad_dru` with a rule to the board of the same name, with and without a
project file, so a copy under the new board's name keeps the rules. It did not apply one of another
name, one with only the version line, or a rule in lines that start with `#`.

With the source's minimums we measure none of our own: for a key the source does not state, KiCad
used its own number there, and does so again. A value above 25 mm or below zero gets a note.

### What KiCad does with classes and patterns

Seen in KiCad 10.0.9, on project files of our own. `k10-project-rules` is one that KiCad saved;
the other cases we tried by hand.

- A pattern matches a whole net name, with case. It counts both as a wildcard (`*` and `?`) and
  as a regular expression: `A+` gave its class to the net `A+` and to `AAA`, and `D[0]` to `D[0]`
  and `D0`. We evaluate characters, `.`, `[...]`, `\d`, escaped marks, `*`, `+`, `?`, `^`, and `$`.
  A pattern with `|` or another form we leave out of this gets a note and counts as a wildcard only.
  `A{3}` did not match `AAA`, and we do not read braces.
- A net has the classes of its assignments and of every pattern that matches.
- A class lists its nets in `nets` only in net settings of version 2; with version 3, 4, or none,
  KiCad did not use the list.
- Each value of a net comes from its first class that states it. From version 4 of the net
  settings, or without a version, the lowest `priority` comes first, a class without one counts
  as -1, and equal numbers go by name. In versions 2 and 3 the order in the file counts and
  `priority` does not. `Default` always comes last.

### Checked with KiCad

The design rule check of `k10-project-rules` reports nothing with its project file and five errors
without it. A project written by hand in the form we write, beside the same board, gave every net
the same clearance and track width, and no error. CI converts that board and compares the classes,
nets, and minimums within 0.001 mm.
