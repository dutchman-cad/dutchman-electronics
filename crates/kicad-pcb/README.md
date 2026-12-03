# kicad-pcb

Reads KiCad `.kicad_pcb` boards (KiCad 6 through 10) into the neutral board model in `board-model`.
No Dutchman dependencies; the only dependency is `board-model`.

Supported `(version N)` headers range from `20211014` through `20260206`, inclusive:
KiCad 6 (`20211014`), 7 (`20221018`), 8 (`20240108`), 9 (`20241229`), and
10 (`20260206`). The header, rather than the optional generator label, decides support.
Missing, malformed, duplicate, earlier and later headers return `ReadError::Invalid`;
unsupported headers name the version. Open and save an unsupported board in a supported
KiCad release before converting it. Legacy `.brd` and pre-6 syntax are not supported.

The original hand-written `older-k6-` through `older-k9-` probes cover graphic `width`
versus `stroke`, `fp_text` reference/value versus `property`, `tstamp` versus `uuid`,
old layer numbering with canonical names and display aliases, through-hole pads, board
text, and saved zone fills whose layer is inherited from the zone. The compatibility
test compares their complete board models against their KiCad 10 upgrades, allowing
only item ordering to differ. This covers these syntaxes, not every historical feature.
Previously pre-9 headers returned an empty board with a Dropped note, and future headers
were accepted without a limit.

## What it reads

| Board model | From the file |
|---|---|
| outline and cutouts | `gr_line`, `gr_arc`, `gr_circle`, `gr_rect`, `gr_poly` on `Edge.Cuts` (also inside footprints), joined end to end; the biggest closed contour is the outline, the rest are cutouts |
| thickness | the stack-up (`setup` > `stackup`): copper, dielectric and solder mask layers added up; else `general` > `thickness` |
| appearance | per-side mask and silk colors from `setup` > `stackup` > `layer`; `copper_finish` uses the existing package finish handling (observations and choices in [kicad-colors.md](../../docs/kicad-colors.md)) |
| solder mask opening | `setup` > `pad_to_mask_clearance` |
| layers | the `layers` table, in stack order (top silkscreen, paste, mask, copper top to bottom, bottom mask, paste, silkscreen, then the rest), with kind and side |
| placements | `footprint`: reference, library name, comment (the Value field), `at`, side from `layer`, first `model` (file, offset, rotate), not fitted when `attr` holds `dnp` (`k10-dnp`) |
| variants | KiCad 10's `(variants (variant (name ...)))` and each footprint's `(variant ...)` entry: `(dnp yes)` leaves the part out of that variant (`not_fitted`), `(dnp no)` on a part the board marks `dnp` fits it (`fitted`), a `Value` field changes its comment; a part is never in both lists (two entries that disagree keep the first, with a warning); other settings and fields of an entry get a note |
| copper | `segment`, `arc`, `via`, `pad` (circle, rect, oval, roundrect as a rounded rectangle; trapezoid, chamfered and custom pads as polygon pads; drills, plating, copper layers), `filled_polygon` of zones, split into an outer contour and its holes |
| silkscreen | `gr_*` and `fp_*` lines, arcs, circles, rectangles, polygons; `gr_text`, `fp_text` and the reference and value `property` texts |

Everything else is a note: keep-out zones, zones without a saved fill, dimensions, text boxes,
drawings on layers other than silkscreen, copper and `Edge.Cuts`, extra model references, model
scales other than 1, filled silkscreen shapes (drawn as outlines), and so on. External 3D model
files are named in an `Info` note, like Altium's external models.

Texts: KiCad places a text by its justification (centered unless `left`/`right`, `top`/`bottom`
say otherwise; each line is justified on its own). The reader does not move the text: it keeps the
anchor point and carries the justification in `Text.anchor`, in the text's own frame (so on the
bottom side, `left` is the end the mirrored letters start from). The overlay resolves it from the
glyphs it draws: horizontally by each line's advance width, vertically by KiCad's text box (see
`board_model::TextAnchor`; the box, the line pitch of 1.61 heights and the side gap were fitted
to KiCad's own Gerber export of the `text-justify` board, `tests/gerber/text-justify-*`, against
the Roman Simplex shapes we draw, so they also absorb the difference between those shapes and
KiCad's on the letters used, "HIH"). KiCad's
stroke font is drawn in the Roman Simplex shapes at their own advances (`StrokeFont::KiCad`), and a
pen wider than a quarter of the text's height is cut to that, as the export shows.

## What is not exact

- Cutouts are told from the outline by their bounding boxes (an arc counts as its whole
  circle), so a contour that sticks out of the biggest one's box is dropped with a note, and a
  cutout is not tested to lie inside the outline's shape.
- A full circle is one arc with equal start and end angles, as the model defines it.
- Outline pieces are joined within 5 micrometers (our choice: KiCad gives an arc by three
  rounded points, which leave its ends about a micrometer off). Only the first 5000 loose
  Edge.Cuts pieces are joined; the rest are dropped with a note.
- Numbers beyond 100 m for a position or 10 m for a size make the item holding them unreadable
  (dropped with a note). A file may hold at most 4 million nodes (about 100 bytes each once
  read).
- Text placement (the box constants above) is fitted to KiCad's export of "HIH" in sizes 1 to 3 mm
  and pens 0.15 to 0.5 mm: the justified edges agree within 0.02 mm (largest 0.015 mm), turned and
  mirrored texts included. Other letters differ in shape and width (we draw Roman Simplex, KiCad
  its own font), so a text of other letters is only as close as those widths are: on the
  `text-strings` board ("R1", "GND", "0.1uF", "J3" at 1 to 2.5 mm, centered and right-justified)
  the vertical edges agree within 0.01 mm, the right edge of a right-justified string within 0.29
  heights (worst for "R1", whose "1" is wider in KiCad's font; "GND" and "J3" end exactly with
  KiCad's) and the middle of a centered one within 0.15 heights. A text in an
  embedded TrueType font is anchored by the font's own box (ascender line to descender line, the
  advance widths of its letters, without the side gap; a left anchor puts the ink's left edge at
  the point): KiCad's
  placement of those was not measured. The pen width of a text that sets none (0.12 of its height,
  from KiCad's 0.15 mm pen on a 1.27 mm text) is our own estimate.
- A slotted hole is read as a round hole as wide as the slot's narrow side; a hole set off-center
  in its pad is drawn centered (a warning).
- A zone's fill is one ring in the file, with a zero-width bridge out to each hole. The reader cuts
  the ring into simple loops wherever it passes a vertex twice (the bridges collapse to nothing),
  calls the loops that wind like the biggest one copper and the others holes, and puts each hole in
  the smallest piece that holds most of its corners. A fill with arcs, one that splits into more than
  4096 loops or has more than 400000 corners, or one whose holes cost too much to assign, is kept
  as the single contour KiCad wrote, with a warning; a hole inside none of the pieces is left out
  with a warning.
- Custom pads: the anchor (rectangle of the pad's size, or circle of its width) plus filled
  `gr_poly`, `gr_rect` and `gr_circle` primitives, and `gr_line`, `gr_arc` and unfilled polygons,
  rectangles and circles drawn with their width as round-ended strokes (an unfilled circle is a ring
  of that width). An arc inside a `gr_poly`'s points and a `gr_arc` stroke are kept as exact arcs in
  the pad's contour, so the outline tessellates them as it does every other arc. Curves (`gr_curve`,
  `bezier`) and strokes without width are left out with a note; a stroke width on a filled primitive
  is not added to it (a warning). A pad with a chamfer keeps the rounding of its other corners
  (`roundrect_rratio`), as KiCad's own Gerber export shows. Corners of trapezoid, chamfered and custom
  pads are checked against that export (`tests/gerber`) for pads turned, in turned footprints and on
  the bottom; the arcs of the `pad-arcs` board are checked against it too.
- Fonts: a text set in a named font (`face`) is drawn with that font's own outlines when the board
  embeds the font (`embedded_files`, KiCad 9 and later): the data is base64 of a zstd-packed font
  file, unpacked within a size cap and handed over as `ReadOutcome::fonts`. The font's family, style
  and bold and italic marks come from the font file's own tables. A text whose font the board does
  not embed keeps the stroke font, with a warning naming the font. The checksum KiCad writes beside
  the data is not checked.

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
VRML export. `fixtures/kicad/run.sh` rebuilds them (needs podman). `pad-shapes`, `pad-arcs`, `embedded-font`, `zone-thermal`
and `four-layer-stackup` cover the pad shapes, a pour with holes and the stack-up table (KiCad
cannot be scripted to write one, so the table was pasted into a saved board and KiCad rewrote the
file; see that board's README.txt). `tests/hand_written.rs` covers what no KiCad-made board holds
yet from text written by hand from the documentation: stack-ups that disagree with the general
thickness, older and newer version numbers, net names written as strings and fills that pinch.

`tests/open-hardware/<board>/` holds larger real-world boards made by others under an open
Creative Commons license (CC0, CC-BY 4.0 or CC-BY-SA 4.0), each with its license text and a
`README.txt` naming the source, commit, attribution and the numbers KiCad itself gives for the
board; `tests/open_hardware.rs` checks the reader against those numbers. The rules are in
CONTRIBUTING.md.
