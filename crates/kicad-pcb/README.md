# kicad-pcb

Reads KiCad `.kicad_pcb` boards (KiCad 4 through 10) into the neutral board model in `board-model`.
No Dutchman dependencies; the reader fills the neutral `board-model` types.

Supported `(version N)` headers range from `20211014` through `20260206`, inclusive (and, for KiCad
4 and 5, the values [below](#kicad-4-and-5)):
KiCad 6 (`20211014`), 7 (`20221018`), 8 (`20240108`), 9 (`20241229`), and
10 (`20260206`). The header, rather than the optional generator label, decides support.
Missing and duplicate headers return `ReadError::Invalid`. A non-numeric, earlier, or later
version returns an empty board with one Dropped note that names the version. Open and
save an unsupported board in a supported
KiCad release before converting it. Legacy `.brd` files are not supported.

### KiCad 4 and 5

The versions `4`, `20160815`, `20170123`, `20170920`, `20171114`, and `20171130` are read:
`kicad5.rs` rewrites their forms into the newer ones before the reader sees them. Each rewrite is
what KiCad 10.0.9 saved for the hand-written boards `k5-board`, `k5-names`, and `k5-text` (each
with its `-upgraded` copy); the [support page](../../docs/support/kicad.md#boards-of-kicad-4-and-5)
lists them.

KiCad 4 and 5 save no `drill` for a via that has its net class's drill. We give such a via the
`via_drill` of its net's class (a micro via the `uvia_drill`), and `Default` for a net that no
class lists. KiCad 11.0.0-rc1, run on a board of ours, drilled those sizes; the board is in the
test `a_via_without_a_drill_has_the_drill_of_its_net_class` (`tests/kicad5.rs`).

The original hand-written `older-k6-` through `older-k9-` probes cover graphic `width`
versus `stroke`, `fp_text` reference/value versus `property`, `tstamp` versus `uuid`,
old layer numbering with canonical names and display aliases, through-hole pads, board
text, and saved zone fills whose layer is inherited from the zone. The compatibility
test compares their complete board models against their KiCad 10 upgrades, allowing
only item ordering to differ. This covers these syntaxes, not every historical feature.
Compatibility notes by version: we hold test boards for six header values, `20211014`
(KiCad 6), `20221018` (KiCad 7), `20240108` (KiCad 8), `20241229` (KiCad 9), `20250826`
(a KiCad 10 development save), and `20260206` (KiCad 10); a test reads one board of each
and checks its outline size and pad count against the numbers in the board's README.txt.
Every other value inside the accepted range, such as the intermediate headers KiCad wrote
during its 6, 7, 8, and 9 development, is accepted but has no test board of its own; we
read it with the syntax of the nearest covered version and have not checked it.
KiCad 6 and 7 footprints carry `tedit`, `placed`, and `autoplace_cost` tokens that we skip
without a note, because they hold no geometry.

Previously pre-9 headers returned an empty board with a Dropped note, and future headers
were accepted without a limit.

## What it reads

| Board model | From the file |
|---|---|
| outline and cutouts | `gr_line`, `gr_arc`, `gr_circle`, `gr_rect`, `gr_poly` on `Edge.Cuts` (also inside footprints), joined end to end, the nearest end first, so a piece shorter than the 0.005 mm joining tolerance stays in its contour; the biggest closed contour is the outline, the rest are cutouts. When the drawings differ in line width, each segment keeps its own; the commonest is also kept for a writer that gives the outline one width. A `target` there is left out with a note, as KiCad cuts nothing along it ([probe](tests/boards/k10-targets.README.txt)) |
| thickness | the stack-up (`setup` > `stackup`): copper, dielectric, and solder mask layers added up; else `general` > `thickness`. Each sheet of a complete stack-up also keeps its thickness, material, `epsilon_r`, `loss_tangent`, and copper finish, and each dielectric whether it is a core or a prepreg |
| appearance | per-side mask and silk colors from `setup` > `stackup` > `layer`; `copper_finish` uses the existing package finish handling (observations and choices in [kicad-colors.md](../../docs/kicad-colors.md)); the color words themselves are kept too |
| solder mask opening | `setup` > `pad_to_mask_clearance` |
| a pad's closed faces | a face whose mask the pad does not name (`F.Mask`, `B.Mask`, or `*.Mask`) stays covered, also for an unplated hole with no layers ([probe](tests/boards/k10-mask-faces.README.txt)) |
| a via's own mask margin | KiCad saves none. A filled `gr_circle` without a stroke on `F.Mask` or `B.Mask`, about the middle of a via that is tented on that side, is that via's opening there, not a drawing |
| pads of no part | a footprint with a hidden `holds` field of `pads_of_no_part`, both `exclude_from_bom` and `exclude_from_pos_files`, and nothing but pads and hidden fields: no placement, and its pads have no owner |
| solder paste | the `F.Paste` and `B.Paste` a pad names (also with a hole, pin in paste), with the pad's or the footprint's `solder_paste_margin`, else `setup` > `pad_to_paste_clearance`, and the margin ratio from the same three places; with a ratio, each axis grows by the margin plus that share of the pad's size along it ([probe](tests/boards/k9-paste-ratio.README.txt)). A custom pad moves its whole outline by the margin plus the ratio of its anchor's width, on both axes; it keeps that distance in millimeters as its own margin, with a note ([probe](tests/boards/k9-custom-paste.README.txt)). A surface pad that names the paste of a side where it has no copper gets an area there with the same margins; a pad with its own outline (trapezoid, chamfered, custom) and a margin, or with a KiCad 10 pad stack, is noted ([probe](tests/boards/k10-far-paste.README.txt)) |
| paste drawings, and pads without copper | `gr_*` and `fp_*` shapes on `F.Paste` and `B.Paste`; a `pad` with no copper layer and no hole, as openings in the paste and mask layers it names, of its own size, without any margin or ratio ([probe](tests/boards/k10-bare-openings.README.txt)). A read for a package or a picture reads no paste unless a layer mapping names the layer |
| layers | the `layers` table, in stack order (top silkscreen, paste, mask, copper top to bottom, bottom mask, paste, silkscreen, then the rest), with kind and side; the user name of a copper layer, which KiCad's Gerber file names use |
| placements | `footprint`: reference, name, library (the ID `library:name` is split at its last colon, and the library is kept apart, also when empty), comment (the Value field), data fields (every other `property`), `at`, side from `layer`, first `model` (file, offset, rotate), not fitted when `attr` holds `dnp` (`k10-dnp`) |
| variants | KiCad 10's `(variants (variant (name ...)))` and each footprint's `(variant ...)` entry: `(dnp yes)` leaves the part out of that variant (`not_fitted`), `(dnp no)` on a part the board marks `dnp` fits it (`fitted`), a `Value` field changes its comment; a part is never in both lists (two entries that disagree keep the first, with a warning); other settings and fields of an entry get a note |
| component classes | each footprint's `(component_classes (class "name"))`: the parts of each class ([probe](tests/boards/component-classes.README.txt)). The rules of a project file that put parts into classes are not read, with a note |
| copper | `segment`, `arc`, `via`, `pad` (circle, rect, oval, roundrect as a rounded rectangle; trapezoid, chamfered, and custom pads as polygon pads; drills, plating, copper layers), `filled_polygon` of zones, split into an outer contour and its holes; shapes drawn on copper (`gr_line`, `gr_arc`, `gr_circle`, `gr_rect`, `gr_poly`, `gr_curve`), with the net their `net` token names (`k10-copper-nets`) |
| silkscreen | `gr_*` and `fp_*` lines, arcs, circles, rectangles, polygons; `gr_text`, `fp_text`, and the reference and value `property` texts. Texts on copper, mask, and paste layers are kept too (a read for a package or a picture takes paste only when mapped) |
| notes for people, for a design file only | with `read_for_design`, which `convert` uses: the same drawings, texts, text boxes, tables, dimensions, and targets on `F.Fab`, `B.Fab`, `F.CrtYd`, `B.CrtYd`, `Cmts.User`, `Dwgs.User`, `Eco1.User`, `Eco2.User`, `Margin`, `F.Adhes`, `B.Adhes`, and `User.N`, each on its own layer of kind `Other`, with the name the layer shows ([probe](tests/boards/fab-layers.README.txt)). A plain read and a read for a package leave them out |
| targets | `target` `plus` and `x` on silkscreen, paste, mask, and copper layers, as the circle and two lines KiCad plots ([probe](tests/boards/k10-targets.README.txt)). A read for a package leaves them out, as KiCad's STEP export does |

Rule areas are read as keepouts, except in a package read, which notes them. A filled zone on a mask or silkscreen layer is read as a filled area of that layer (a mask opening on a mask). A copper zone without copper is kept with its settings for a KiCad or neutral output, unfilled, and its note says whether KiCad never filled it (`fill`) or a fill left nothing (`fill yes`, `k10-zone-unfilled`), or that we could not read its saved fill. Everything else is a note: zones without a saved fill on other outputs, unsupported dimension styles, text boxes,
drawings on layers other than silkscreen, mask, paste, copper, and `Edge.Cuts`, extra model references, model
scales other than 1, and so on. Filled silkscreen shapes retain their fill. External 3D model
files are named in an `Info` note, like Altium's external models.

Texts keep their saved anchor and justification in the neutral model. KiCad
stroke text uses the CC0 newstroke glyph data from its author's distribution,
with placement derived from our test boards and KiCad exports. Embedded
TrueType text uses measured fixed-size hinting, advances, and synthetic oblique
rules. See [text metrics](../../docs/kicad-text-metrics.md),
[STEP outline rules](../../docs/kicad-step-outline.md), and
[font probes](../../docs/kicad-embedded-font-probes.md) for evidence and limits.

## What is not exact

- Cutouts are told from the outline by their bounding boxes (an arc counts as its whole
  circle), so a contour that sticks out of the biggest one's box is dropped with a note, and a
  cutout is not tested to lie inside the outline's shape.
- A full circle is one arc with equal start and end angles, as the model defines it.
- Outline pieces are joined within 5 micrometers (our choice: KiCad gives an arc by three
  rounded points, which leave its ends about a micrometer off). Only the first 5000 loose
  Edge.Cuts pieces are joined; the rest are dropped with a note.
- A gap of up to 0.1 mm can be closed, with a warning. Closed edges keep their ordinary
  output. When nothing closes by itself, we take whatever closes within that gap. When only a
  hole or slot closes, we also try the loose pieces: a new contour must be closed, cross no edge, and contain more pad centers than any overlapping closed contour.
  At most 10% of the local pad centers may already lie in one closed contour; ambiguous
  distributions keep the ordinary result, including a closed edge holding 90% or more.
  Copper pads and plated holes count once each, including vias; unplated drill-only pads do
  not count. Separate boards use their own pads. Without pads, the new contour must enclose
  every closed one. If any proposed contour fails, we keep the ordinary result and its notes
  for the open pieces. The repair checks share a cap of 20,000,000 pad, contour, and edge
  checks; reaching it keeps the ordinary result with a warning. Geometry uses lines and
  circular arcs, without replacing curves with chords. New repairs beside closed contours
  report the widest gap's width and position in KiCad coordinates.
- Numbers beyond 100 m for a position or 10 m for a size make the item holding them unreadable
  (dropped with a note). A file may hold at most 4 million nodes (about 100 bytes each once
  read).
- Text is not identical to KiCad STEP on every board. The remaining stroke-text
  union differences and measured boundary errors are recorded in
  [the residuals](../../docs/kicad-layer-residuals.md). The 105 embedded-font
  probes meet a 0.001 mm boundary limit; this is measured coverage, not a
  guarantee for arbitrary fonts or text.
- Oval drills retain their slot shape, offset, and rotation. A drill longer along
  the pad's Y axis is represented as a slot turned 90 degrees in the pad, with
  an Info note; see the [measured drill fixture](tests/boards/k10-oval-drills.README.txt).
- A zone's fill is one ring in the file, with a zero-width bridge out to each hole. The reader cuts
  the ring into simple loops wherever it passes a vertex twice (the bridges collapse to nothing),
  calls the loops that wind like the biggest one copper and the others holes, and puts each hole in
  the smallest piece that holds most of its corners. A fill with arcs, one that splits into more than
  4096 loops or has more than 400000 corners, or one whose holes cost too much to assign, is kept
  as the single contour KiCad wrote, with a warning; a hole inside none of the pieces is left out
  with a warning.
- Via tenting: the via's own `tenting`, else the board's `setup` > `tenting`. A board from KiCad 6
  to 8 has neither, and its plot setting `viasonmask` says whether the vias of both sides are open
  ([KiCad 6 probe](tests/boards/older-k6-via.README.txt),
  [KiCad 8 probe](tests/boards/older-k8-via.README.txt)). A KiCad 4 or 5 board without that setting has
  covered vias, as KiCad 10.0.9 saves it (`k5-names`), and so has a KiCad 10 board without the
  setting. A side of a via that says `none` follows the board. We measured both with KiCad 10.0.9's
  Gerber export of the mask layers, on the boards of `vias_without_a_word_follow_the_board` in
  `tests/hand_written.rs`.
- Vias: a `blind`, `buried`, or `micro` via joins only the layers it names; any other via runs through
  the whole board. KiCad 10.0.9 saves the word `buried`; see
  [the board with one via of each kind](tests/boards/k10-buried-via.README.txt). When the named layers
  are not two different copper layers, the via is read as a through via, with a warning.
- Custom pads: the anchor (rectangle of the pad's size, or circle of its width) plus every
  `gr_line`, `gr_arc`, `gr_circle`, `gr_rect` (with its corner `radius`), `gr_poly`, and `gr_curve`
  primitive, as KiCad 10.0.9 draws it ([the board with one of
  each](tests/boards/k10-pad-strokes.README.txt)). A width is drawn with round ends and round
  corners: a filled polygon, rectangle, or circle grows by half of it, and any other primitive is
  its stroke alone, 0.1 mm wide when the file says 0. Without a `fill` token a polygon is filled,
  and a rectangle or circle is filled when its width is 0. Arcs stay exact; a curve becomes chords,
  with copper at most 0.002 mm outside it (noted). A `gr_bbox` or `gr_vector` draws no copper and
  is named in a note. One pad's primitives become at most 4096 contours; what is past that is noted.
  A pad with a chamfer keeps the rounding of its other corners
  (`roundrect_rratio`), as KiCad's own Gerber export shows. Corners of trapezoid, chamfered, and custom
  pads are checked against that export (`tests/gerber`) for pads turned, in turned footprints, and on
  the bottom; the arcs of the `pad-arcs` board are checked against it too.
- Fonts: a text set in a named font (`face`) is drawn with that font's own outlines when the board
  embeds the font (`embedded_files` in KiCad 9 and later): the data is base64 of a zstd-packed font
  file, unpacked within a size cap and handed over as `ReadOutcome::fonts`. The font's family, style,
  and bold and italic marks come from the font file's own tables. A text whose font the board does
  not embed keeps the stroke font, with a warning naming the font. The checksum KiCad writes beside
  the data is not checked.

## Tokens we skip without a note

Everything in a board that holds geometry or electrical meaning is read or counted in a note.
The tokens below are editor bookkeeping, and the reader skips them without a note (a flag in
`locked` and the other counted settings do get one). Each line says why. We checked this list
against every head in our test boards at board, footprint, pad, zone, graphic, and via level.

- `version`, `generator`, `generator_version`: the file header; the version is checked, the rest names the program.
- `general`: the thickness is read; its other entry, `legacy_teardrops`, is an editor option.
- `paper`: the size of the drawing sheet, not of the board.
- `group`: names items that the editor selects together; it holds no geometry of its own. A read
  that keeps a design keeps it; any other counts it in a note.
- `uuid`, `tstamp`: the editor's identity for an item; nothing else refers to it in the model.
- `path`, `sheetname`, `sheetfile`: the link from a footprint back to its schematic symbol.
- `descr`, `tags`: the library's description and search words for a footprint.
- `embedded_fonts` (inside a footprint): whether the editor embeds fonts; the fonts themselves are read from `embedded_files`.
- `render_cache`: the editor's cached outlines of a text; we draw the text from its font.
- `net_name` (in a zone): repeats the zone's `net`, which is read.
- `filled_areas_thickness` (in a zone): `no` says the saved fill is the copper's outline. A zone of KiCad 4
  or 5 without it has its fill widened by half the minimum width.
- `island` (in a zone fill): marks a fill piece with no connection; the piece itself is read.
- `pcbplotparams`, `zone_defaults`: the plot dialog's settings and the defaults for zones drawn later.

We read the settings of a zone (`zones.rs`, `k10-zone-settings`). We also read the `clearance`
of a pad or footprint and its `zone_connect`, and a pad's `thermal_gap`,
`thermal_bridge_width`, and `thermal_bridge_angle`.

These get an Info note, counted, instead: `locked` (but on a copper zone it is read), net-tie
groups, `thermal_width`, the zone settings of one layer of a pad stack, `teardrops`,
`pinfunction`, `pintype`, `die_length`, the board's
via protection defaults in `setup`, a setup that allows solder mask bridges inside footprints,
and a footprint's `exclude_from_bom`, `exclude_from_pos_files`, `board_only`,
`allow_missing_courtyard`, and `allow_soldermask_bridges` marks. A read that keeps a design (a
conversion) keeps the footprint marks, the net-tie groups with the footprint's copper shapes,
the locks of footprints, tracks, vias, zones, keepouts, drawings, and texts, and the groups.

A drawing's line pattern (`dash`, `dot`, `dash_dot`, or `dash_dot_dot`, `boards/line-styles`) is
read with it, so a conversion to KiCad keeps it. The file does not hold the lengths of the dashes,
and we invent none. Copper, mask openings, the outline, Bezier curves, and a read for a package or
a picture are solid, with a Warning.

A footprint's `units`, `group`, `dimension`, and `image` items and the board's `image` and
`generated` items get a note that says what each is. The published format does not describe
`generated`: in openly licensed boards we measured, the `members` of a `tuning_pattern` are
segments and arcs that the board holds anyway, so its copper is kept. We check this in every file,
and the note says so only when every member is a track of the board. A filled
shape whose line width is below zero by no more than 0.00001 mm, as real boards have it, is its
area with no border.

The closed shape on `Edge.Cuts` with the biggest box is the outline, and the closed shapes inside
that box are its cutouts. A closed shape beside it, whose box touches no other board's box, is a
further board of the file (`Board::more_outlines`) with cutouts of its own, up to 64 boards. Any
other closed shape outside is left out with a note that gives its size and place. A line
of no length on `Edge.Cuts` cuts nothing and gets a note of its own.

## Frames

KiCad has Y pointing down; the model has Y up, so the reader negates every Y. A footprint's
parts are turned counter-clockwise on the board by the footprint's angle; a pad's angle in the
file already includes the footprint's. A bottom-side footprint is saved with its parts already in
board orientation. A model's offset is passed on as written (x right, y up, z out of the face the
part sits on); its rotation is negated, because KiCad turns a model the other way about each
axis. We measured both with KiCad's own export (`fixtures/kicad/model_axes`).

## Sources (LEGAL.md)

Derived only from KiCad's published file-format documentation and from real board files:

- https://dev-docs.kicad.org/en/file-formats/sexpr-intro/ (syntax, common tokens, footprints,
  pads, graphic items, zones)
- https://dev-docs.kicad.org/en/file-formats/sexpr-pcb/ (board file: header, layers, setup,
  stack-up, nets, segments, vias, arcs)
- https://dev-docs.kicad.org/en/file-formats/sexpr-footprint/ (footprint header)

and from the boards in `tests/boards`, which we made with KiCad 9.0.9 (the `kicad/kicad:9.0`
container image, a program binary) and our own scripts in `fixtures/kicad`. KiCad's source code
was not read. Where the documentation is silent (angles of pads and texts inside a rotated
footprint, the `model` token's `offset`, the order and sign of model rotations, the `*.Cu` pad
layer) the behavior comes from those boards and from KiCad's own exports of them.

## Tests

`tests/boards/*.kicad_pcb` are CC0 boards, one feature each, with every number in the board's
`README.txt`; the `k10-` boards are the same boards made with KiCad 10.0.8 and must read the
same. `model-placements` pins where a model lands on a top and a bottom part against KiCad's own
VRML export. `fixtures/kicad/run.sh` rebuilds them (needs podman). `pad-shapes`, `pad-arcs`, `embedded-font`, `zone-thermal`,
and `four-layer-stackup` cover the pad shapes, a pour with holes, and the stack-up table (KiCad
cannot be scripted to write one, so the table was pasted into a saved board and KiCad rewrote the
file; see that board's README.txt). `tests/hand_written.rs` covers what no KiCad-made board holds
yet from text written by hand from the documentation: stack-ups that disagree with the general
thickness, older and newer version numbers, net names written as strings, and fills that pinch.

`tests/open-hardware/<board>/` holds larger real-world boards made by others under an open
Creative Commons license (CC0, CC-BY 4.0 or CC-BY-SA 4.0), each with its license text and a
`README.txt` naming the source, commit, attribution, and the numbers KiCad itself gives for the
board; `tests/open_hardware.rs` checks the reader against those numbers. The rules are in
CONTRIBUTING.md.

The four CC0 stack-up material probes also have KiCad 10.0.8 re-saves
(`stackup-*-resaved.kicad_pcb`). Their measured STEP body heights are
0.640 mm for the 0.8 mm boards and 2.240 mm for the 2.4 mm boards.
These measurements confirm that the physical stack uses copper, mask, and
dielectric thicknesses; silk and paste do not enlarge the body. The body
itself contains dielectrics and inner copper. Each probe README records
every measured copper Z band, checked within 0.001 mm by the package
regression. Fabrication fields, including dielectric colors and electrical
properties, remain in grouped Info notes when geometry cannot use them.

### Via protection

We read per-via `(filling)`, `(capping)`, and front/back `(plugging)` and `(covering)`
settings from our original boards `k10-via-fill`, saved by KiCad 10.0.8, and
`k10-via-protection`, saved by KiCad 10.0.9. Unknown or absent settings remain
unknown, and an explicit `no` reads as no. Tenting remains separate.
We have not established inherited board defaults for these protection settings.

Filled vias produce solid cylinders in the Plating part over their drilled
spans, including blind vias. Caps and plugs are retained as metadata, with a
note that their geometry is not modeled. We use 0.025 mm plating for open
barrels; KiCad 10 uses a fixed 0.020 mm thickness that it never saves.

Dimensions of the board and of footprints are read as lines, arrowheads, and
saved texts, as KiCad plots them; the line from a leader or radius dimension to
its text, and a leader's frame, are left out with a note. A KiCad output writes
dimensions on silkscreen and note layers as dimensions again
([probe](tests/boards/k10-dimension-arrows.README.txt)). STEP display leaves
dimensions out with Info notes, matching the CC0 export measurements. See
[dimension coverage](../../docs/kicad-dimensions-tables.md#dimension-reference-drawings).
