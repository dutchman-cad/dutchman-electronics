# EasyEDA reader plan

We add `easyeda` beside the other reader crates. It depends only on `board-model`, reads a
file's bytes (never a filesystem or a network), and returns a `ReadOutcome` with a `Note` for
everything it skips. Step 1 is written; this page is the plan for the rest.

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
  `TRACK~width~layer~net~x y x y …~id~locked`, `ARC~width~layer~net~M x y A r r 0 large sweep
  x y~helper~id~locked`, and `CIRCLE~cx~cy~r~width~layer~id~locked`.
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
2. **Layers and stack.** The 12 layer ids as the model's layers; two copper layers; check
   the layer list of a board with inner layers. Evidence: layer rows of each board and each
   Gerber export's file set.
3. **Plated and unplated holes.** `HOLE` and the holes of `PAD` and `VIA`, measured against
   each Gerber drill file (the Bourns via hole field is a radius: 0.591 units against a
   0.301 mm drill tool).
4. **Tracks and vias as copper.** `TRACK` on copper layers, `VIA`, and the width and net
   fields, against the Gerber copper layers.
5. **Parts and pads.** `LIB` (header, pads, local shapes), `PAD` shapes, rotation, and
   bottom-side placement, against each project's pick-and-place CSV where it published one
   (the Bourns export has one).
6. **Copper areas and solid regions.** `COPPERAREA` and its fill paths, `SOLIDREGION`.
7. **Silkscreen and text.** `TEXT`, the stroke paths a `TEXT` carries, and `SVGNODE`.
8. **Mask and paste.** Openings and expansion, from the `PAD` fields and the preference
   objects, against the Gerber mask layers.
9. **Professional `.epro`.** Outline, then the same ladder, measured on the Pro boards listed
   in [sources](sources.md); units, the physical stack, and thickness (`LAYER_PHYS`).
10. **Models.** Only what a board file itself names; no downloads.

## Evidence still needed

Boards under an accepted license with a slot or square hole, a bottom-side part, inner
copper layers, a cutout drawn on the outline layer, and a rotated part. Each is to be added
with its attribution before the step that needs it.
