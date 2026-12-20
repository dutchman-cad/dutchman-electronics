# EasyEDA Standard reader: plan

Everything below is observed in the three boards of [sources.md](sources.md), and nothing else.
The first step reads the board outline and cutouts. The rest is listed as what we can see in the
files and have not read yet.

## The file

- One JSON object. Top-level keys on all three boards: `head`, `canvas`, `shape`, `layers`,
  `objects`, `BBox`, `preference`, `DRCRULE`, `netColors`. Two boards add `routerRule`, and one
  adds `panelize`.
- `head.docType` is the text `"3"` on all three. `head.editorVersion` is `6.4.25`, `6.4.29`, or
  `6.5.51`.
- `head.x` and `head.y` are the origin. They are a JSON string on two boards and a JSON number
  on the third, so the reader accepts both.
- `shape` is a list of text records. Each record is fields joined by `~`; the first field names
  the kind. Kinds seen: `TRACK`, `ARC`, `CIRCLE`, `VIA`, `HOLE`, `PAD`, `RECT`, `TEXT`,
  `COPPERAREA`, `LIB`, `SVGNODE`, `DIMENSION`. A `LIB` (a placed footprint) holds more records
  inside itself, joined by `#@$`.

## Units, origin, and Y direction

- **Unit.** One file unit is 0.254 mm (10 mil). The Bourns board's outline is 38 by 102 units,
  and its Gerber export gives 9.652 by 25.908 mm: 38 x 0.254 = 9.652 and 102 x 0.254 = 25.908.
  The Cheapbox arcs have a radius of 29.5275 units, which is 7.5 mm. The SCSI board's outline
  is 301.62 units long and its Gerber export gives 76.61148 mm: 301.62 x 0.254 = 76.61148.
- **Origin.** The millimeter coordinate is measured from `head.x`, `head.y`. On the Bourns
  board the outline's left edge is at file x 555.75 and `head.x` is 559.779, so
  (555.75 - 559.779) x 0.254 = -1.02336 mm, which is the Gerber export's smallest X. On the SCSI
  board `head.x`, `head.y` is the outline's bottom left corner and the Gerber export starts at
  0, 0.
- **Y direction.** The file's Y runs downward. On the Bourns board the outline spans file y 333
  to 435 and `head.y` is 339.049. The Gerber export's Y runs from -24.37155 to 1.53644. Only
  y_mm = (head.y - y) x 0.254 gives both: (339.049 - 435) x 0.254 = -24.37155 and
  (339.049 - 333) x 0.254 = 1.53644. The SCSI board agrees: its origin is the bottom left
  corner, and its outline lies at file y below the origin value (3545.29 to 3599.5, origin
  3599.5), where the Gerber export has Y from 0 up to 13.76934.
- **Arc direction.** An arc's flag of 1 is clockwise as drawn with Y down, so it is clockwise in
  the model after the flip. We checked this on the SCSI board: its corner arc from
  (4020, 3595.5) to (4024, 3599.5) has a flag of 0, and the board's corner is at (4020, 3599.5),
  so the center is at (4024, 3595.5), which only a counter-clockwise arc gives.

## The outline (read in step 1)

- It is drawn on layer 10. The layer table names it `BoardOutline` (Bourns) or `BoardOutLine`
  (the other two).
- A line is `TRACK~width~layer~net~points~id~locked`, with `points` as space-separated
  `x y` pairs. The Bourns board draws the whole outline as one closed 5-point line; the other
  two draw four lines of two points each.
- An arc is `ARC~width~layer~net~path~helper~id~locked`, with `path` as
  `M x y A rx ry rotation large sweep x y`. All arcs seen have equal `rx` and `ry`, a rotation
  of 0, and quarter-circle corners.
- The pieces are not in drawing order, and their ends do not always meet: on the SCSI board they
  miss by up to 0.03 mm. The reader chains pieces by their ends within 0.1 mm and joins them.
  A set that does not close is refused.
- No board has a cutout, so we cannot show how one is drawn. The reader treats a second closed
  loop inside the first as a cutout and says so in a warning note; we have not checked this
  against a file. Circles on layer 10 are counted in a note, not read.
- No board states a thickness. The reader leaves it out and says so in a note.

## What the rest of the file looks like (not read yet)

- `layers`: a list of text records `id~name~color~...`. On all three boards, 1 is `TopLayer`, 2 is `BottomLayer`. Layers 3 and 4 are the silkscreen layers, and 10 is the outline.
  Layers 11 to 14 are `Multi-Layer`, `Document`, and the two assembly layers. Next step: a layer list.
- `TRACK` on copper layers (layer 1 or 2) has a width and a net name; `VIA` and `PAD` records
  hold position, hole size, and net; `HOLE` records give a position and a diameter
  (7.874 units = 2 mm on the Cheapbox board). Next steps: copper, then drills.
- `COPPERAREA` holds a pour: an outline path, a net, and a second list of the filled shapes.
- `LIB` records are placed footprints with their own pads and silkscreen records after `#@$`,
  and carry package names and a link to a 3D model in some boards. Next step: placements.
- `TEXT` records carry the text and the stroke path they were drawn with.
- `DRCRULE` and `routerRule` hold design rules; they are not geometry.
