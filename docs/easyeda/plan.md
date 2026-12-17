# EasyEDA reader plan

We add `easyeda` beside the other reader crates. It depends only on `board-model`, reads a
file's bytes (never a filesystem or a network), and returns a `ReadOutcome` with a `Note` for
everything it skips. Step 1 (outline) and the copper step below (tracks, pads, and vias) are
written; this page is the plan for the rest.

Every claim below comes from the three openly licensed boards in
`crates/easyeda/tests/boards` and the Gerber files their makers published with them, as
[sources](sources.md) explains. EasyEDA's own format pages are not used: their terms restrict
use.

## What the files hold

EasyEDA has two editors with two file families.

**Standard Edition (`.json`).** One JSON object per document. All three boards have the same
top-level keys: `head`, `canvas`, `shape`, `layers`, `objects`, `BBox`, `preference`,
`DRCRULE`, `routerRule`, `panelize`, and `netColors` (the Bourns board, which an import from
KiCad wrote, also has a `head.importedFrom`). Editor versions seen: 6.4.25, 6.4.29, 6.5.51.

- `head.docType` is `"3"` on all three boards. `head.x` and `head.y` are the origin, as
  numbers on one board and as strings on the others, so the reader accepts both.
- `layers` is a list of strings `id~name~color~visible~active~...`. The same twelve ids appear
  on all three boards: id 1 is top copper, 2 is bottom copper, 3 is top silkscreen, 4 is bottom
  silkscreen, 5 is top paste, 6 is bottom paste, 7 is top mask, 8 is bottom mask, 9 is
  ratlines, 10 is the board outline, 11 is multi-layer (through pads), and 12 is the document
  layer. One board spells the outline layer `BoardOutLine`, the others `BoardOutline`; the reader finds it
  by name and falls back to id 10. Boards with more copper layers are still to be measured
  (step 2).
- `shape` is a list of strings; the first `~`-separated field is the kind. Counts per board:

  | Kind | bourns | scsi | hitbox |
  |---|---|---|---|
  | `TRACK` | 34 | 59 | 186 |
  | `ARC` | 0 | 4 | 4 |
  | `CIRCLE` | 0 | 0 | 65 |
  | `VIA` | 36 | 0 | 20 |
  | `PAD` | 0 | 24 | 0 |
  | `HOLE` | 0 | 2 | 17 |
  | `RECT` | 0 | 2 | 0 |
  | `LIB` (a part) | 25 | 1 | 18 |
  | `COPPERAREA` | 2 | 0 | 0 |
  | `TEXT`, `SVGNODE`, `DIMENSION` | 2, 1, 1 | 8, 0, 0 | 0, 1, 0 |

  A `LIB` holds a whole part: its own header, then its pads, tracks, and text, separated by
  `#@$`. Layouts are measured one kind at a time in the steps below; step 1 reads three:
  `TRACK~width~layer~net~x y x y …~id~locked` (layer 1 is top copper and 2 is bottom copper), `ARC~width~layer~net~M x y A r r 0 large sweep
  x y~helper~id~locked`, and `CIRCLE~cx~cy~r~width~layer~id~locked`.
- **Copper.** `VIA~x~y~diameter~net~holeRadius~id~locked`; `PAD~shape~x~y~width~height~layer~net~
  number~holeRadius~points~rotation~id~holeLength~holePoints~plated~…`, with `shape` `RECT`,
  `ELLIPSE`, or `OVAL`, `layer` 1, 2, or 11 (through, copper on both), and `plated` `Y` or `yes`.
  Width and height are taken before the rotation turns the pad (a `RECT` of 2.227 x 2.126 units
  turned 90 degrees is a 0.540 x 0.566 mm region in the Bourns Gerber). The hole of a pad and
  a via is a radius. A `LIB` part lists its own pads and tracks after `#@$`, already in board
  coordinates. Every size above is in units of 0.254 mm.
- **Units.** One file unit is 0.254 mm (10 mil). Measured: the Bourns outline is 38 x 102
  units, and its own Gerber outline is 9.65199 x 25.90799 mm; the SCSI outline is 301.62 units
  long and its Gerber outline 76.61148 mm; the hitbox corner arcs have radius 29.5275 units,
  which is 7.5 mm.
- **Origin and Y.** A Gerber coordinate is `(x - head.x) * 0.254` and `-(y - head.y) * 0.254`:
  Y points down in the file. Checked on two boards at their outline corners to the Gerber files' five decimals.
- **Arcs.** An arc has a start point, a radius, a large-arc flag, a sweep flag, and an end
  point, in the file's Y-down frame. With Y flipped, sweep 1 is clockwise. The scsi board
  (sweep 0) and the hitbox board (sweep 1) draw convex rounded corners with opposite flags.
- **Thickness.** None of the boards states one; it is chosen when ordering. The reader leaves
  `thickness` unset and says so.
- **Stack.** There is no stack-up table; a board is two copper layers unless a board shows
  more (to measure).
- **Panels.** The Bourns board has a `panelize` object (a 3 x 8 panel is ordered from the
  one-board file, and the Gerber export is that panel); the board file itself holds one
  board. The reader reads what is drawn.

**Professional Edition (`.epro`, `.eprj`, `.eprj2`).** An `.epro` is a ZIP: `project.json`,
`PCB/<id>.epcb`, `FOOTPRINT/<id>.efoo`, `SYMBOL/<id>.esym`, `SHEET/<id>/n.esch`, and `BLOB/`.
Each of those is one JSON array per line, kind first (`["LINE", …]`, `["VIA", …]`,
`["POLY", …]`, `["LAYER", 11, "OUTLINE", …]`). Observed on one board: a board outline layer
with id 11, outline `POLY` and `LINE` objects, `LAYER_PHYS` rows (a physical stack), and
components with `PAD_NET`. The `.eprj` and `.eprj2` project files are a different container
that we have not opened yet. Units and the stack are not measured.

## Which version first

Standard JSON first: it is plain JSON, the boards we may use are mostly Standard, three
exist with a license we accept, and each has a manufacturer's Gerber export beside it to
measure against. Professional `.epro` is next, as a second reader mode in the same crate
(same `InputFormat`, chosen by the ZIP signature), because the files are line-oriented JSON
and carry a physical stack. `.eprj` and `.eprj2` come last, and only if we can identify the
container from the boards alone.

## Boundary and limits

The crate `easyeda` implements `board_model::InputFormat` (`easyeda_std`, extension `json`).
Detection never claims a file by its name: the head must say `"docType": "3"`. Input limits are
`board_model::input_limits::check_json` and a cap on outline pieces; every file value is
checked as finite, and an arc, track, or circle that cannot be read is counted in a note. No
`unwrap`, no indexing, no unchecked arithmetic on file values.

## Roadmap

Each step is one pull request with its own test against numbers from the files and the
makers' Gerber exports (0.001 mm), and each says in a note what it still drops.

1. **Outline and thickness (done).** Lines, arcs, and circles on the outline layer, chained into
   closed contours; the biggest is the outer one, the rest are cutouts. Gaps up to 0.05 mm
   between pieces (the scsi board has some) are closed with a line and noted. No thickness.
2. **Layers and stack (two outer layers done).** The board gets two copper layers, named as the
   file names them (`TopLayer`, `BottomLayer`, ids 1 and 2). Still to do: the other layer ids as
   model layers, and a board with inner layers (the layer lists of all three boards name Inner1 to
   Inner32, hidden, and none of the boards uses one).
3. **Plated and unplated holes (pad and via holes done).** The hole of a `PAD` and of a `VIA` is
   read, measured against each Gerber drill file: a hole field is a radius (0.591 units is the
   0.301 mm tool; 1.575 units is the 0.801 mm tool). `HOLE` (a mounting hole) is still counted in
   a note, and so is a pad hole drawn as a slot. Evidence needed: a board with an unplated pad
   hole and one with a slot.
4. **Tracks and vias as copper (done).** `TRACK` on layers 1 and 2 and `VIA`, with width and net,
   against the Gerber copper layers: all 239 track pieces of the SCSI board and all 97 of the
   Bourns board are draws in their Gerber files, and every via is a flash and a drill hole.
   A via is read as a through via on both layers; the boards show no blind or buried one.
5. **Parts and pads (pads done).** `PAD` is read, at the top level and inside a `LIB` part, as
   `RECT`, `OVAL`, or a round `ELLIPSE`, with size, hole, plating, and net. The pad's file size is
   taken before its rotation; the SCSI and Bourns pads match their Gerber flashes and regions at
   0.001 mm. Still to do: the part itself (designator, header, bottom-side placement against the
   Bourns pick-and-place CSV), `POLYGON` pads, an `ELLIPSE` that is not round, and a pad at an
   angle that is not a multiple of 90 degrees (the direction of the turn is not measured, so such
   a pad is counted in a note and not read).
6. **Copper areas and solid regions.** `COPPERAREA` and its fill paths, `SOLIDREGION`.
7. **Silkscreen and text.** `TEXT`, the stroke paths a `TEXT` carries, and `SVGNODE`.
8. **Mask and paste.** Openings and expansion, from the `PAD` fields and the preference
   objects, against the Gerber mask layers.
9. **Professional `.epro`.** Outline, then the same ladder, measured on the Pro boards listed
   in [sources](sources.md); units, the physical stack, and thickness (`LAYER_PHYS`).
10. **Models.** Only what a board file itself names; no downloads.

## Evidence still needed

Boards under an accepted license with a slot or square hole, an unplated pad hole, a
bottom-side part with a Gerber export (the one board with bottom pads, `hitbox-controller`,
has none published), inner copper layers, a cutout drawn on the outline layer, and a part or
pad turned by an angle that is not a multiple of 90 degrees. Each is to be added with its
attribution before the step that needs it.
