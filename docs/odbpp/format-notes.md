# ODB++ format notes

Everything here was observed in our own exports in `crates/odbpp/tests/boards/` (see
[sources](sources.md) and [fixtures](fixtures.md)); each line names the export it was read in.
Nothing comes from a specification. All eleven exports agree on every point below unless a
line says otherwise. Notes for later steps are added when those steps measure them.

## The tree

- A job is a folder tree, not one file. The top level of every export holds `matrix/`, `misc/`
  and `steps/` (`k10-one-track-arc-via/`). We write "job folder" for that top level.
- `matrix/matrix` and `misc/info` exist in all eleven exports. We recognize a job by both being
  regular files. The folder we are given may be the job folder or hold it as its only
  subfolder (our choice for archives and wrapper folders; no export is wrapped).
- Step data is under `steps/<step>/`; the one step is `steps/pcb/` (`k10-one-track-arc-via/steps/pcb/`),
  with `profile`, `stephdr`, `eda/data` and `layers/<layer>/features` and `attrlist` beneath it.
  These are not read at this step.
- Layer folder names are the matrix layer names in lower case: matrix `F.CU` is
  `steps/pcb/layers/f.cu/` (`k10-four-layer-stackup/`).
- `fonts/standard` is left out of our committed exports (each README says so); a reader must not
  need it, and step 1 does not.
- A `.tgz` form is not read.

## `misc/info`

- Plain text, one `KEY=VALUE` per line, split at the first `=` (`k10-one-track-arc-via/misc/info`).
- Keys, each once, in this order: `JOB_NAME`, `UNITS`, `ODB_VERSION_MAJOR`, `ODB_VERSION_MINOR`,
  `ODB_SOURCE`, `CREATION_DATE`, `SAVE_DATE`, `SAVE_APP` (all eleven exports).
- Values: `JOB_NAME=job`, `UNITS=MM`, `ODB_VERSION_MAJOR=8`, `ODB_VERSION_MINOR=1`,
  `ODB_SOURCE=KiCad EDA`, `SAVE_APP=KiCad EDA 10.0.8` (`k10-one-track-arc-via/misc/info`).
  The job name is `job` in every export, so it says nothing about the board; we name the board
  after the matrix step.
- `UNITS=MM` in all eleven, written by a command that asked for `--units mm`
  (`README.txt`), and `UNITS=INCH` with `--units in` (`tests/inches/`). Any other value is refused as
  not yet supported, since we have not measured one. See [Units](#units).
- `CREATION_DATE` and `SAVE_DATE` read like `20261208.071427`; we do not use them.

## `matrix/matrix`

- Plain text of blocks. A block is a line `NAME {`, then `KEY=VALUE` lines, then a line `}`;
  blank lines separate blocks (`k10-four-layer-stackup/matrix/matrix`).
- One `STEP` block first, with `COL=1` and `NAME=PCB` (all eleven). The step's folder is the
  lower-case name, `steps/pcb`.
- Then one `LAYER` block per layer, with `ROW` (1 upward, no gaps, in file order), `CONTEXT`,
  `TYPE`, `NAME`, `OLD_NAME` (always empty), `POLARITY` and `COLOR` (always `0`).
- `CONTEXT` is `BOARD` (129 layer blocks over all exports) or `MISC` (176); `POLARITY` is
  `POSITIVE` in all 305.
- `TYPE` values seen: `COMPONENT`, `SILK_SCREEN`, `SOLDER_PASTE`, `SOLDER_MASK`, `SIGNAL`,
  `DIELECTRIC`, `DRILL` (context `BOARD`) and `DOCUMENT` (context `MISC`).
- Names may hold `+`, `.`, `_` and `-` (`COMP_+_TOP`, `DRILL_PLATED_F.CU-B.CU`), so a line is
  split at its first `=` only.
- A `DIELECTRIC` block adds `DIELECTRIC_TYPE=CORE` or `PREPREG`
  (`k10-four-layer-stackup/matrix/matrix`: `DIELECTRIC_1` `PREPREG`, `DIELECTRIC_2` `CORE`,
  `DIELECTRIC_3` `PREPREG`).
- A `DRILL` block adds `START_NAME` and `END_NAME`, the copper layers it spans
  (`k10-one-track-arc-via/matrix/matrix`: `DRILL_PLATED_F.CU-B.CU` from `F.CU` to `B.CU`; one
  export spans `IN1.CU` to `IN2.CU`). A job with no vias or holes has no drill layer
  (`k10-four-layer-stackup/`).

### Row order (what `layers` lists)

`k10-one-track-arc-via/` has 27 layers, in rows 1 to 27: `COMP_+_TOP`, `F.SILKSCREEN`, `F.PASTE`,
`F.MASK`, `F.CU`, `DIELECTRIC_1`, `B.CU`, `B.MASK`, `B.PASTE`, `B.SILKSCREEN`, `F.ADHESIVE`,
`B.ADHESIVE`, `USER.DRAWINGS`, `USER.COMMENTS`, `USER.ECO1`, `USER.ECO2`, `EDGE.CUTS`, `MARGIN`,
`B.COURTYARD`, `F.COURTYARD`, `B.FAB`, `F.FAB`, `USER.1` to `USER.4`, then
`DRILL_PLATED_F.CU-B.CU`. Two are `SIGNAL`.

`k10-four-layer-stackup/` has 30 layers: the same without the drill, with `IN1.CU` and `IN2.CU`
between `F.CU` and `B.CU` and three dielectrics between the four coppers. Four are `SIGNAL`.

So the `BOARD` rows run top to bottom in physical order (component, silkscreen, paste, mask,
copper with dielectrics, mask, paste, silkscreen), and the `MISC` documentation layers follow.
The matrix gives no side field: a layer's side is only in its name here, and we do not guess it.

## The frame

- Coordinates are in the exports' own frame, in mm. Measured against the source boards' README
  numbers: the KiCad source point (X, Y) is written as (100 + X, -(100 + Y)). The rectangle
  (0,0)-(50,30) of `k10-empty-outline` is (100,-100)-(150,-130) in `steps/pcb/profile` and in
  `steps/pcb/layers/edge.cuts/features`; the corner arc about (46,4) of `k10-outline-shapes`
  is about (146,-104) (`steps/pcb/layers/edge.cuts/features`, record `A`). `stephdr` gives
  `X_ORIGIN=0`, `Y_ORIGIN=0` and every export has the same offset, so there is no origin to
  subtract. Y is up (the flip against KiCad's Y-down is already in the numbers).
- The neutral model takes the numbers as written, no shift: the IPC-2581 reader's tests use
  the same corners (100,-100), (150,-100), (150,-130), (100,-130) for the same board, so both
  readers give the same board.
- Each `features` and `profile` file starts with `UNITS=MM`, then `#` comment lines.

## Units

We exported our CC0 boards twice with KiCad 10.0.9, once in millimeters (`--units mm`) and once
in inches (`--units in`), and compared the jobs number by number. Lengths scale with the unit;
angles and other values stay the same. The paired fixtures are documented in
`crates/odbpp/tests/inches/README.txt`.

| Number | In a job in inches |
|---|---|
| Coordinates in `profile`, `features`, `components`, and `eda/data` | inches |
| Package pitch and box, pin places (`PKG`, `PIN`) | inches |
| `.layer_dielectric`, `FINISH_SIZE`, `DRILL_SIZE` | inches |
| Sizes and positions in the cadnet netlist | inches |
| Every size in a symbol's name (`r`, `rect`, `oval`, `donut_r`, and the `xr` and `xc` parts) | thousandths of an inch, as micrometers are thousandths of a millimeter |
| `.copper_weight` | another measure: `35.0` in millimeters (the thickness in micrometers) is `1.0` in inches |
| Angles, orientation words, attribute numbers, counts, feature positions | the same |
| `.geometry` texts (`VIA_ROUNDD800000`), `.dielectric_constant`, `.loss_tangent` | the same |

- `misc/info` and each `features`, `profile`, `components`, `tools`, `stephdr`, and `eda/data` file state the
  unit on a `UNITS=` line. `attrlist` and netlist files state none and follow the job. We take a file's
  own unit first, then the job's. In our exports the two always agree; a file whose unit differs from
  its job's is only tested by hand-changed files.
- We scale each number once, where it is read (`info::Units`), and check the limits after that, in
  millimeters.
- Six decimals of an inch are 0.000025 mm. A drill tool has the file's decimals and its hits three more
  digits (`0.015748` and `r15.748031` for 0.4 mm), so a hit takes the tool whose size is nearest, within
  half the last digit the tool shows and never more than 0.005 mm.
- Six decimals write two points less than 0.00003 mm apart as one, so a pour in inches can lack some
  corners that lie on top of each other.

## The outline (`steps/pcb/profile`, `steps/pcb/layers/edge.cuts/features`)

- `profile` holds one surface: `S P 0`, then contours, then `SE`. A contour starts with
  `OB <x> <y> I` (island: the board) or `OB <x> <y> H` (hole: a cutout), has one `OS <x> <y>` per
  vertex, and ends with `OE`. The first vertex is written twice (after `OB`, and as the first
  `OS`) and the last `OS` repeats it, so every contour is closed. `F 1` names one feature, the
  surface. Our exports have exactly one `I` contour (`k10-outline-shapes/steps/pcb/profile`
  has one `I` and three `H`, `k10-empty-outline/steps/pcb/profile` one `I`).
- The profile has no arc record: the corner arc of `k10-outline-shapes` is 17 straight `OS`
  segments from (146,-100) to (150,-104), and the circular cutout (radius 1.5) is a polygon of 38 vertices
  whose vertices lie within 0.003 mm of radius 1.5 about (110,-115). So the profile alone is
  not exact.
- The exact outline is the layer named `EDGE.CUTS` (matrix context `MISC`, type `DOCUMENT`; row 17 in
  `k10-outline-shapes/matrix/matrix`, row 21 in `k10-via-tenting-spans/matrix/matrix`), in `steps/pcb/layers/edge.cuts/features`. Its records:
  - `L <x1> <y1> <x2> <y2> <sym> P 0`: a line. The symbol `$0 r100.0` is the line width.
  - `A <xs> <ys> <xe> <ye> <xc> <yc> <sym> P 0 Y`: an arc from start to end about the center.
    The distances from the center to start and end are equal (4.0 for
    `A 146.0 -100.0 150.0 -104.0 146.0 -104.0 ... Y`). The last word is `Y` in all three arcs of
    our exports, and in each of them the arc runs clockwise: from straight above the center
    (90 degrees) to straight right of it (0 degrees) in this Y-up frame (the other two are in
    `k10-one-track-arc-via/steps/pcb/layers/f.cu/features` and
    `k10-silkscreen/steps/pcb/layers/f.silkscreen/features`). We read `Y` as clockwise. `N` is in none of our exports,
    so an arc that ends in anything but `Y` is not read (counted, and the profile polygon stays).
  - `P <x> <y> <sym> P 0 8 0.0`: a pad. In `edge.cuts` of `k10-outline-shapes` it is the circular
    cutout, at (110,-115) with the symbol `$1 donut_r3100.0x2900.0`. A donut's two numbers are an
    outer and an inner diameter in micrometers (3100 and 2900), so the circle is the middle
    of the ring: radius (3100 + 2900) / 4 / 1000 = 1.5 mm, the source's 1.5 mm and the profile
    polygon's radius. The micrometer unit is read from that agreement (and the line width
    `r100.0` is 0.1 mm, KiCad's default edge width). The trailing `8 0.0` is not needed and not
    read. Only a `donut_r<outer>x<inner>` pad is understood as a circle.
  - Lines and arcs carry the line width, so they trace the edge's center line; the outline is
    that center line.
- The edges are in no useful order (`k10-outline-shapes/.../edge.cuts/features` lists the
  triangle first, then the left edge, the circle, the rectangle). We chain lines and arcs end to
  end (a record may have to be turned around: end-to-start) into closed loops, and match each
  loop to the profile contour that has one of its vertices at the loop's start. A circle matches the
  profile hole whose vertices all lie within 0.01 mm of its radius. A matched contour is
  replaced by the exact one; an unmatched record is counted in a note and the profile polygon stays.
  This keeps which contour is the board and which are cutouts from the profile (`I` and `H`),
  and the exact arcs from `EDGE.CUTS`.
- Measured outline numbers (neutral model, this frame): `k10-empty-outline` is the four
  corners above, area 1500 mm2; `k10-outline-shapes` outer area 1496.566 mm2 (a 50 x 30
  rectangle less the 4 mm corner: 1500 - 16 + 4 * pi), cutouts: circle radius 1.5 at (110,-115),
  rectangle (120,-110)-(128,-114) of area 32, triangle (135,-120), (142,-120), (138.5,-126) of
  area 21.

## The stack (`matrix/matrix`, `steps/pcb/layers/<layer>/attrlist`)

- The `BOARD`-context layers of types `SOLDER_MASK`, `SIGNAL`, and `DIELECTRIC` are the stack,
  top to bottom in row order: mask, copper, dielectric, copper, ..., copper, mask
  (`k10-four-layer-stackup/matrix/matrix` rows 4 to 12).
- Each of them has an `attrlist` of `.key=value` lines whose `.layer_dielectric` is the
  thickness in mm, for copper and mask as well as for dielectrics (the name is KiCad's):
  - `k10-four-layer-stackup/`: `F.MASK` 0.010, `F.CU` 0.0350, `DIELECTRIC_1` 0.20,
    `IN1.CU` 0.01750, `DIELECTRIC_2` 1.0750, `IN2.CU` 0.01750, `DIELECTRIC_3` 0.20, `B.CU`
    0.0350, `B.MASK` 0.010: the F10 numbers, adding to 1.6.
  - the other nine two-layer exports: masks 0.010, coppers 0.0350, `DIELECTRIC_1` 1.510 (adds
    to 1.6); `k10-via-tenting-spans/`: coppers 0.0350, three dielectrics of 0.480, masks 0.010
    (adds to 1.6).
- Other attributes: `.dielectric_constant`, `.loss_tangent` and `.material` on dielectrics and
  mask, `.copper_weight` on copper (35.0 for 0.0350, 17.50 for 0.01750). Silkscreen layers
  have `.material=not_specified` only; paste, component, and outline layers have empty
  attrlists.
- These give the board's sheets, top to bottom: name, thickness, kind (`DIELECTRIC_TYPE` of the
  matrix row: core or prepreg), material, dielectric constant, and loss tangent. All agree with the source of
  `k10-four-layer-stackup` (4.5, 0.02, prepreg, core, prepreg); its `FR4` is written `fr4`, and `not_specified` is no
  material. The copper weight is the thickness once more: micrometers in a job in millimeters, and 1.0 for 0.035 mm in a job
  in inches. One that is more than 0.005 mm off, any other attribute, and the attributes of a stack that has a gap are
  counted in a note.
- Board thickness is the sum of the stack layers. There is no other thickness field in the
  exports (`stephdr` has none).
- The model's stack follows the IPC-2581 reader: the body is what lies between the two outer
  coppers (dielectrics and inner coppers: 1.51 in F10 and in the two-layer boards), the outer
  coppers and masks are the coats on its faces, and a copper layer's depth is the distance of its upper face
  below the body's top (top copper -0.035, then 0.2 and 1.2925 for the inner two, bottom
  1.51). The first signal layer is the top copper and the last the bottom; a mask before the
  first or after the last copper is that side's mask.
- A stack with fewer than two signal layers, a missing `attrlist` or `.layer_dielectric`, or a
  thickness that is not a number from 0 to 100 gets the default stack-up (1.6 mm, copper 0.035,
  mask 0.01, inner copper spread evenly) and a warning that says why, as in the IPC-2581 reader.

## Copper (`steps/pcb/layers/<layer>/features` of each `SIGNAL` layer, `steps/pcb/eda/data`)

Every statement names the export it was read in. Units of every number are the file's (mm here),
except in symbol names (below).

### The file

- `UNITS=MM`, then `#` comments, then `F <n>` (the number of feature records; `k10-one-track-arc-via/`
  `f.cu` has `F 3` and three records), a symbol table `$<n> <name>` (numbered from 0), an attribute
  name table `@<n> <name>`, an attribute text table `&<n> <text>`, then the records. A layer
  with no copper has `F 0` and no tables (`k10-one-resistor/steps/pcb/layers/b.cu/features`).
- A record may end with an attribute list after a `;`: `;0=1,1=0` is attribute 0 with value 1 and
  attribute 1 (a text, `&0`) with value 0; `;0=0,1` is attribute 0 with value 0 and attribute 1
  alone, a flag (`k10-one-resistor/` `f.cu`: `@0 .pad_usage`, `@1 .smd`).
- A feature is identified by its position among the records, counted from 0, a surface (from `S`
  to `SE`) as one. `eda/data` names it so (below): `k10-one-track-arc-via/` `f.cu` is the pad (0),
  the track (1), the arc (2).
- Every record we saw has polarity `P`. A record whose polarity word is not `P` (or `N` on a
  surface) is counted and not read: no export has one, so what it means is not established.

### Symbols (width and pad shape)

Names seen on copper layers, and what each one measures, in micrometers (in thousandths of an inch
in a job in inches):

- `r<d>`: a round symbol of diameter d. `r500.0` is the 0.5 mm top track, `r300.0` the 0.3 mm arc,
  `r400.0` the 0.4 mm bottom track, `r800.0` the 0.8 mm via pad (`k10-one-track-arc-via/` `f.cu`
  and `b.cu`, against `kicad-pcb/tests/boards/one-track-arc-via.README.txt`), `r1800.0` the 1.8 mm round
  through pad (`k10-one-thru-hole-pads/`). A line or arc is drawn with an `r` symbol: its width.
- `rect<w>x<h>`: a rectangle w wide and h high before any turn. `rect900.0x950.0` is the 0.9 x 0.95
  pad (`k10-one-resistor/`, and turned 90 degrees in `k10-one-bottom-resistor/`);
  `rect1000.0x1000.0` and `rect1500.0x800.0` are 1 x 1 and 1.5 x 0.8 (`k10-model-placements/`).
- `oval<w>x<h>`: an oval, w along its own x. `oval2000.0x1400.0` is the 2.0 x 1.4 through pad
  (`k10-one-thru-hole-pads/`), the IPC-2581 reader's size_x and size_y.
- `rect<w>x<h>xc<cut>x<corners>`: a rectangle with corners cut at 45 degrees, each cut taking `cut`
  of both sides. Each digit of the last part names a corner, in the shape's own frame before any turn:
  1 top right, 2 top left, 3 bottom left, 4 bottom right (`tests/cases/k10-pad-corners`, where one pad
  each has one corner cut, against KiCad's own Gerber files; `x123` is three corners). `rect3000.0x2000.0xc500.0x24`
  with `8 330.0` in `tests/cases/k10-pad-shapes-turned` agrees, and so do the twenty pads of
  `tests/cases/k10-cut-corners`, in front and behind, turned and not. The pads of
  `k10-pad-shapes-turned` and `k10-pad-kinds` also have their other corners rounded in the source,
  which the symbol does not say. We draw those corners sharp, and a note counts the pads.
- `donut_r<outer>x<inner>` appears on copper in no export (only in `EDGE.CUTS`, above). Any other
  symbol is left out and counted, with its name in the note.

### Records

- `L <x1> <y1> <x2> <y2> <sym> P 0`: a track from start to end with the width of an `r` symbol
  (`k10-one-track-arc-via/` `f.cu`: `L 110.0 -110.0 120.0 -110.0 1 P 0` with `$1 r500.0`; `b.cu`:
  `L 110.0 -120.0 130.0 -120.0 0 P 0` with `r400.0`). The coordinates are the frame above.
- `A <xs> <ys> <xe> <ye> <xc> <yc> <sym> P 0 Y`: an arc, as in `EDGE.CUTS`: `Y` is clockwise.
  `f.cu`: `A 130.0 -110.0 135.0 -115.0 130.0 -115.0 2 P 0 Y` runs from straight above its center
  (90 degrees) to straight right of it (0 degrees), radius 5, width 0.3 (`r300.0`): the source's
  quarter arc about (30,15) from (30,10) to (35,15). Our model's arcs run counter-clockwise, so
  start is the record's end angle (0) and end its start angle (90). An arc whose last word is not `Y`,
  whose two ends are not the same distance from the center, or whose ends are the same point is
  left out and counted (none is in an export).
- `P <x> <y> <sym> P 0 <o> <angle>`: a pad at that point with the symbol's shape and size.
  `<o>` is `8` in every pad of a top part and `9` in every pad of a bottom part
  (`k10-model-placements/` `f.cu` against `b.cu`; `k10-one-bottom-resistor/` `b.cu`); we read no
  other word. Rotation, measured against the same source boards and the IPC-2581 reader's numbers
  (the pad turns in `k10-model-placements.xml`):
  - with `9`, the angle is our counter-clockwise rotation: `90.0` in `k10-one-bottom-resistor/`
    and for U1 of `k10-model-placements/`, `270.0` for U2, as IPC-2581 gives (90, 90, 270, 270);
  - with `8`, our rotation is 360 less the angle: U4 (turned 90 in the source) has `270.0`
    where IPC-2581 has 90; U3 and the top resistor have `0.0`.
  A rectangle or oval turned by 90 or 270 is the same shape in either direction;
  `tests/cases/k10-fab-cases` settles the direction, as pads turned 30 degrees counter-clockwise are
  written `8 330.0`. Bottom pads turned 30 degrees counter-clockwise, as seen from the top, are written
  `9 30.0` (`tests/cases/k10-pad-corners`), so any angle is read with both words. A round
  pad has no turn. The `9` does not mirror the shape: on both sides of that board, a pad with its top
  left corner cut, as seen from the top, has the same symbol. A rounded rectangle is `rect<w>x<h>xr<radius>`, all in micrometers (same
  board: ratio 0.25 of 1.6 x 1.0 is `xr250.0`).
- `S P 0`, then contours, then `SE`: a surface (a filled area). A contour is `OB <x> <y> I` (island) or
  `H` (hole), a repeat of its first point as the first `OS`, one `OS <x> <y>` per vertex, the last
  one the start again, `OE`. This is the profile's layout (above). All the surfaces we have are
  in `k10-one-zone/steps/pcb/layers/f.cu/features`, with one island and no hole. A hole is
  read as in the profile: it belongs to the island that holds its first vertex (geometry, not a
  convention). An arc record (`OC`) inside a surface is in no export: the surface is left out and
  counted.
- A pad that is none of these shapes (custom, trapezoid) is a surface with `.pad_usage` 0, where a
  pour has no attribute. It is linked to its pin in `eda/data` like any pad, so a surface with a link becomes a pad
  of the part, with its number; all twelve pads of `tests/cases/k10-pad-shapes-turned` have the corners of KiCad's
  Gerber files. Several islands are one pad. A pad with a hole in its copper stays an area, with a note: no
  export of ours has one.
- The `TOP` record of a pin gives the pad's own place, and the pad's record the middle of its copper.
  The two differ for the pads with a drill offset in `tests/cases/k10-oval-drills` (pin (134,-110), copper
  (134.4,-110)), whose drill hit is at the pin. Such a pad becomes an outline around its hole.
- Via pads: a pad whose attribute `.pad_usage` is 1 is a via's copper (`@0 .pad_usage`, `;0=1,1=0`
  with `&0 VIA_ROUNDD800000` as `.geometry`; the via of `k10-one-track-arc-via/`, `k10-one-zone/`
  and the seven of `k10-via-tenting-spans/`, one pad on every layer of the via's span); the pads
  of parts have 0 (`k10-one-resistor/`, `k10-one-thru-hole-pads/`). A via is its drill and span as much as its
  pad, which are in the drill layers; we count its pads (`k10-via-tenting-spans/`: 6, 7, 6, and 5 on the four layers, the IPC-2581
  counts) and draw none. A through pad is on every copper layer
  (`k10-one-thru-hole-pads/` `f.cu` and `b.cu`, the same two pads), as in the IPC-2581 reader, which gives one pad per layer.
- An unplated hole as large as its pad has no copper pad: `k10-one-thru-hole-pads/`'s third pad
  (unplated, 2.0 round with a 2.0 drill) is in no copper layer, only in the unplated drill layer.
- `.smd` is a flag on the pads of surface-mount parts (`k10-one-resistor/`,
  `k10-model-placements/`); the through pads of `k10-one-thru-hole-pads/` lack it. We say in a
  note how many pads lack it, because their holes come with the drill layers.

### The saved fill (`k10-one-zone/`, F8)

`f.cu` is one surface and the via's pad. The surface is a single island of 82 `OS` vertices:
the zone's rectangle (105,-105)-(145,-125), 0.124 mm rounded corners, and the gap around the via at
(125,-115): a ring of vertices 0.9 mm from the center (0.9005 on the axes: KiCad's own 0.0005
allowance), joined to the left edge at x = 105 by a bridge written as a path out along y = -114.911 and
back along the same line, so the island has no hole and no width at the bridge. This matches the IPC-2581 reader's
polygon. The surface gives the fill of the pour; the pour's net (`GND`) is in `eda/data`, and the
model's region has no net, so none is kept.

### Net names (`steps/pcb/eda/data`)

- `LYR <names>` lists layers by their folder names (`LYR b.cu drill_plated_f.cu-b.cu f.cu`), in the
  order used by `FID` lines below, counted from 0 (`k10-one-zone/`).
- `NET <name>` starts a net (`#NET 1`, `NET GND`); `NET $NONE$` is the group of items with no
  net (`k10-one-resistor/`). Each `SNT` line (`TRC` track, `VIA`, `PLN S` plane, `TOP T <part> <pin>`
  component) is followed by `FID C <layer> <feature>` lines naming copper features by the layer's
  position in `LYR` and the feature's position in its file (above), and `FID H` for a drill.
- Checked against the source README: `k10-one-track-arc-via/`: `GND` has `b.cu` feature 0 (the
  0.4 mm bottom track), `SIG` has `f.cu` features 1 and 2 (the top track and the arc). `k10-one-zone/`: `GND`
  has `f.cu` feature 0 (the surface), `SIG` the via.
- Tracks and arcs take the net of the `FID C` that names them; the pads, regions, and vias of the model have no net field
  (for pads the part and pin of `SNT TOP` come with step 5).

### The separate netlist (`steps/pcb/netlists/cadnet/netlist`)

- `H optimize n staggered n`, then a `$<n> <name>` line for each net (`$0 $NONE$`), then a line for each pad and
  via: `1 0.40 140.0 -120.0 B e c staggered 0 0 0 v` (`k10-one-track-arc-via`) is net 1, the drill, the place, and the
  side; `0 0 114.20 -158.0 T 0.90 0.950 e s` a pad without a hole, 0 for the drill, and its size. The side is `T` for a pad
  on the front, `D` on the back, and `B` for a hole. The place is the pin's, as in the `TOP` record. The file states no unit and follows the job.
- In all our exports each point's net is the net `eda/data` gives the pad or via there
  (`crates/odbpp/tests/net_names.rs`), so the list adds nothing. The reader compares them. A point that names another net,
  one at no pad or via, and a line it cannot read are counted in notes. Where `eda/data` says nothing of the net of a pad or
  a via, the net comes from here, with a note.
- The words after the side and the size are not read: they are not needed for the net.

## What steps 1 to 4 read and leave out

We read the units and version, the program names, the step name, every layer's row, context,
type, name, and polarity (with dielectric type and drill span), the profile, the `EDGE.CUTS`
layer, the thickness of each stack layer, every copper layer's features (tracks, arcs, pads of
round, rectangle, and oval symbols, surfaces) the net names of tracks and arcs, and the tools and hits of the drill layers, and the parts (see below). We list every matrix layer, with copper
layers (numbered from the top, outer ones given their side, with the counts of their records) and
`EDGE.CUTS` as drawn, and the rest as left out. Everything else is a counted note: the declared
feature records per kind of other layer (documentation; solder paste is read, see the last
section; silkscreen is read from step 6 on, below; the solder
mask is read from step 7 on, see the last section), stack attributes that are not understood, and the
unused keys and blocks of `misc/info` and `matrix/matrix`, and the copper records not read: via pads that no drill hit matches, unknown symbols, negative polarity, arcs not `Y`, surfaces with an arc or open contour. A matrix with a layer of non-positive polarity gets a warning.

## Drills (step 4)

- Compared with `k10-empty-outline/matrix/matrix` (no drill row),
  `k10-one-track-arc-via/matrix/matrix` adds a `TYPE=DRILL` row with
  `START_NAME=F.CU`, `END_NAME=B.CU`. Its `steps/pcb/layers/drill_plated_f.cu-b.cu/features`
  has `$0 r400.0` and a positive pad at (140,-120), matching the source's 0.4 mm drill.
- That layer's `tools` has a `TOOLS` block with `NUM=1`, `TYPE=VIA`, `TYPE2=STANDARD`,
  zero tolerances, empty BIT, and equal `FINISH_SIZE=0.40`, `DRILL_SIZE=0.40`.
  We match round symbol diameter (in thousandths of the unit) to the nearest finished tool size;
  we do not infer a symbol-to-tool index relationship. We use finished sizes, which equal
  the hole diameters our IPC-2581 reader reads for these boards; unequal sizes are
  unmeasured. Such a hole gets the size the file calls finished, and a note says so.
- `k10-via-tenting-spans/matrix/matrix` and `steps/pcb/layers/drill_plated_*/features`
  separate five through hits (x=105 through 125, y=-115), one F.CU–IN1.CU hit at x=130,
  and one IN1.CU–IN2.CU hit at x=135. All three `tools` files use VIA and 0.40 mm.
- `k10-one-thru-hole-pads/steps/pcb/layers/drill_plated_f.cu-b.cu/{features,tools}`
  pairs round symbols 1000 and 800 with PLATED tools of 1.0 and 0.80 mm, at (120,-115)
  and (125,-115). The neighboring `drill_non-plated_f.cu-b.cu/{features,tools}` uses
  NON_PLATED, 2.0 mm, at (130,-115). Their matrix rows both span F.CU–B.CU.
- In those features, `@0 .drill` and hit suffixes `;0=0`, `;0=1`, `;0=2` correlate with
  plated, nonplated, and via tools respectively. We use tool types for classification.
  Via files also carry `.geometry` strings; we do not infer copper pad dimensions from them.
  Drill layer `attrlist` files are empty. No slots were observed in these fixtures. The number
  after `.drill` says the kind of each hit (0 plated, 1 not plated, 2 via; openly licensed
  boards agree), and settles a size that two tools share (`tests/cases/k10-fab-cases`: a pad and
  a via both drilled 0.6).
- A slot is a pad record on the drill layer with a symbol `oval<w>x<h>` and no tool
  (`tests/cases/k10-fab-cases`): width and height in micrometers, the angle clockwise (30 degrees
  counter-clockwise in KiCad is `330.0`, 90 is `270.0`, 45 is `315.0`). A flipped part's slot has the
  orientation `9` and its angle counter-clockwise, as its pad has (`tests/cases/k10-oval-drills`: `9 150.0`, where
  KiCad's own slot ends agree). Round hits in turned pads
  carry angles too.
- In the neutral model a hit becomes a hole in the copper pads at its position (within 0.001 mm,
  on every copper layer that has such a pad), as our IPC-2581 reader gives it: in
  `k10-one-thru-hole-pads`, the signal layers `f.cu` and `b.cu` each hold the round 1.8 mm pad at
  (120,-115) and the oval 2.0 x 1.4 mm pad at (125,-115), and the 1.0 and 0.80 mm plated hits sit
  at those centers. The 2.0 mm non-plated hit at (130,-115) has no pad on any signal layer; it
  is a round pad of its own size on the first copper layer. A via hit takes its ring from the
  round `.pad_usage` 1 pad at the same position (`r800.0` in `k10-one-track-arc-via`, at
  (140,-120), on `f.cu` and `b.cu`), from the topmost layer the drill reaches that has one. A
  layer with a pad of another size keeps that size, the widest where it has several. A layer
  without a pad is not listed, so it has the via's size. Unsupported drill feature records,
  via pads with no hit and hits with no pad receive counted notes.

## Parts (step 5)

- `k10-one-resistor/steps/pcb/layers/comp_+_top/components` contains one `CMP`,
  absent in `k10-empty-outline` (which has no components file). The fields after CMP
  are package index, board X, board Y, angle, mirror marker, reference, and footprint
  name, followed by attributes. R1 reads `0 125 -115 0 N R1 test_R_0603`.
  We keep the component footprint spelling; `eda/data` calls package 0 `R_0603`.
- `PRP Value '10k'` supplies the value; empty quoted values occur in
  `k10-model-placements/steps/pcb/layers/comp_+_top/components`. Every other property is
  a data field of the part ([part fields](#part-fields)). A side without
  parts has no `components` file. No height field has been established.
- The attribute `.no_pop` on a `CMP` record marks a part that is not to be placed: it is on the five parts of
  `tests/cases/k10-part-marks` that KiCad marks `dnp`, on both sides, and on no other. `.comp_mount_type` is 1 for
  `smd`, 2 for `through_hole`, and 0 for a footprint without either; our model has no place for it, so a note counts it. KiCad's
  marks "exclude from bill of materials", "exclude from position files", and "not in schematic" are not in the job.
- `k10-one-bottom-resistor/steps/pcb/layers/comp_+_bot/components` writes R1 at
  (125,-115), angle 270, marker M. Top uses N. Negating the angle and normalizing
  to [-180,180) gives the IPC-2581 placements. In `k10-model-placements`, bottom
  U1/U2 write 270/90; top U3/U4 write 0/270. The resulting rotations are
  90/-90/0/90 degrees. Bottom placements use the neutral model's Bottom side;
  their pin coordinates are already in the board frame and are not mirrored again.
- `TOP` fields are pin index, board X/Y, angle, mirror marker, net index, subnet
  index, and pin name (`k10-one-resistor/.../components`: two pins, indices 0/1).
  The pin name is the pad number. `k10-one-thru-hole-pads` writes `NPTH0` for the pad its
  board leaves unnumbered, so `NPTH` and a count is read as no number.
  Component indices are zero-based CMP order separately on each side: in
  `k10-model-placements/.../comp_+_top/components`, U4 is 0 and U3 is 1;
  bottom U1 is 0 and U2 is 1.
- `k10-model-placements/steps/pcb/eda/data` links `SNT TOP T 0 0` to the following
  `FID C 3 2`: top component 0 (U4), pin 0, layer 3 (`f.cu` in LYR order),
  feature 2. `SNT TOP B` selects bottom component order. These match the TOP
  coordinates and the copper feature coordinates in the same export. F5 and F6
  likewise link both resistor pads. We use these explicit links, never proximity.
- `PKG`, `PIN`, and CT/OB/OS/OE/CE records in the same three exports describe
  package and pin planar contours. We count these as unread geometry; no 3D body
  or body height has been established. Pads without established links remain
  unowned and are counted in a note.

## Solder mask and via tenting (step 7)

- Mask layers are the matrix rows of `TYPE=SOLDER_MASK` (`F.MASK`, `B.MASK`; all eleven exports have
  both). The matrix has no side field, so the side is by position: before the first copper row is
  the top, after the last is the bottom (`k10-via-tenting-spans/matrix/matrix`: `F.MASK` row 4
  before `F.CU`, `B.MASK` after `B.CU`). A mask layer between copper rows, or with no file, is
  not read and is counted.
- A mask layer is a `features` file like a copper layer's (`UNITS=MM`, `F <n>`, symbol and
  attribute tables), whose records are positive pads, `P <x> <y> <sym> P 0 <o> <angle>`, with the
  symbols and orientation words of copper (`k10-one-resistor/steps/pcb/layers/f.mask/features`:
  `rect900.0x950.0` at (124.20,-115.0) and (125.80,-115.0), orientation `8`; `k10-one-thru-hole-pads/`
  `f.mask`: `r2000.0`, `r1800.0`, `oval2000.0x1400.0`). A pad there is an opening of the mask: it
  is the place where the mask is absent. A line, arc, ring, or surface on a mask layer is drawn
  as an opening with the records copper uses. The records copper does not read (negative polarity,
  unknown symbols) are counted. A via whose center
  lies in the box of a drawn opening may be open there, so that side is not said to be tented.
- A via's pad on the mask (`@0 .pad_usage`, `;0=1`, `&0 VIA_ROUNDD800000`) is an opening
  like any other pad (`k10-via-tenting-spans/steps/pcb/layers/f.mask/features`: `r800.0` at
  (115,-115) and (125,-115)). Mask layers have no other attribute we use.
- Compared with `k10-one-track-arc-via/` (both mask layers `F 0`, the via is covered on both sides
  in its README), `k10-via-tenting-spans/` has openings: top at x = 115 and 125, bottom at 115
  and 120 (all y = -115, round 0.8). Those are the vias at KiCad X = 15 and 25 (top), 15 and 20
  (bottom). The seven vias (x = 105 to 135 in this frame) are therefore tented on [both, both,
  neither, top, bottom, both, both], the README's list and the IPC-2581 reader's. A via with no
  opening on a side whose mask layer exists is tented there, including the blind (x = 130) and
  buried (x = 135) vias, whose README says the board default (both) applies.
- `TENTING_FRONT` and `TENTING_BACK` are `DOCUMENT` layers with a round pad at each via that has a setting of
  its own to be covered on that side: in that export x = 110 and 120 on the front, 110 and 125 on the back, as in the README; not
  the vias that take the board's default. The mask says the same and more, so it decides: a mark where the mask is
  open is counted in a note. For a side with no mask layer the marks are all there is, and any other via's tenting
  there is unknown (`None`).
- Opening against copper (the expansion): in `k10-one-resistor/` the two mask rectangles
  are 0.9 x 0.95 like the copper pads (and like the paste records, which are the same two pads);
  in `k10-one-thru-hole-pads/` the six openings are 1.8, 2.0 x 1.4 and 2.0 like the pads and the
  unplated hole's pad; in `k10-via-tenting-spans/` the four are 0.8 like the via rings. So the mask
  is as large as the copper: expansion 0.000 mm in all three, within 0.001 mm. We keep
  the openings as drawn (the pads' and vias' own `tented` and `mask_expansion` stay `None`, as in
  the IPC-2581 reader), and, when every opening that sits on copper is larger by the same amount,
  set the board's expansion to it (0.0 here; without it the command would grow each pad's opening
  by its 0.1 default on top of the drawn one: measured in the manifest overlays of
  `k10-one-resistor/`). A note gives the measured difference for each export.
- Solder paste layers (`F.PASTE`, `B.PASTE`) hold, in the exports with SMD parts, the same pad
  records as the mask on the same side (`k10-one-resistor/` `f.paste` and `f.mask`;
  `k10-one-bottom-resistor/` `b.paste` and `b.mask`; four each side in `k10-model-placements/`)
  and nothing in the other exports. See "Solder paste" below for how they are read.

## Silkscreen and text (step 6)

Compared with `k10-empty-outline/` (two silkscreen layers, each `F 0`),
`k10-silkscreen/steps/pcb/layers/f.silkscreen/features` has `F 33` and nothing else differs in the
matrix or the other layers. Every statement names the export it was read in.

- A silkscreen layer is a matrix row with `TYPE=SILK_SCREEN` and `CONTEXT=BOARD`
  (`k10-silkscreen/matrix/matrix`: `F.SILKSCREEN` row 2, above the first copper; `B.SILKSCREEN`
  row 10, below the last). The matrix has no side field; as for the solder mask, a silkscreen row
  above the first copper layer is the top side and one below the last is the bottom. A part's
  reference text is on the layer of its part's side (`k10-one-bottom-resistor/` has its
  `.string` strokes in `b.silkscreen`, `k10-one-resistor/` in `f.silkscreen`).
- The file is the copper layer's file (above): `UNITS=MM`, `F <n>`, symbol, attribute-name, and
  attribute-text tables, then records. The symbols are `r<d>` for a line or arc width
  (`$0 r150.0`, `$1 r200.0` of `k10-silkscreen/`, 0.15 and 0.2 mm, the source's line and text
  stroke widths) and, for a circle, `donut_r<outer>x<inner>`.
- F9's numbers, in our frame (source (X, Y) is (100 + X, -(100 + Y))), against the source README:
  - `L 105.0 -105.0 115.0 -105.0 0 P 0`: the line (5,5)-(15,5), width 0.15.
  - `A 120.0 -105.0 123.0 -108.0 120.0 -108.0 1 P 0 Y`: the arc of radius 3 about (20,8), width
    0.2 (`$1 r200.0`), clockwise from straight above its center to straight right of it, as in
    copper.
  - `P 135.0 -108.0 2 P 0 8 0.0` with `$2 donut_r4150.0x3850.0`: the circle of radius 2 about
    (35,8), width 0.15. A circle is a ring: its middle line has radius (outer + inner) / 4 =
    2.0 mm and its width is (outer - inner) / 2 = 0.15 mm, the source's 2 mm radius and 0.15 mm
    width. The same symbol is the circular cutout of `EDGE.CUTS` (above).
  - The polygon, the triangle (5,20), (12,20), (8.5,26), is not a surface: it is three `L`
    records of width 0.15 (`L 108.50 -126.0 105.0 -120.0 0 P 0`, `L 105.0 -120.0 112.0 -120.0 0 P 0`,
    `L 112.0 -120.0 108.50 -126.0 0 P 0`), the source's polygon, which is not filled (`(fill no)` in `k10-silkscreen.kicad_pcb`).
  - The `.string` text HELLO is 27 `L` records of width 0.2 (`$1`).
- Text is not stored as a text record: no `T` record, font, size, rotation, or mirror appears in
  any export (`k10-silkscreen/` and the five exports with part references hold only `L`, `A` and
  `P` records, 140 `L`, one `A`, one `P`; no `T`, `B`, or `S`). The letters are already strokes,
  each `L` followed by `;0=<n>`: attribute 0 (`@0 .string`) with the number of an attribute text
  (`&0 HELLO`). The strokes of U3 and U4 share one layer and one table (`k10-model-placements/`
  `f.silkscreen`: `&0 U3`, `&1 U4`, strokes `;0=0` then `;0=1`). So a text is known by its string
  and its strokes, not by an anchor, height, or font: the strokes of HELLO span 126.892856 to
  133.178572 in x and -122.683528 to -121.183528 in y, 1.5 mm tall, the source's text height; the
  stroke font table `fonts/standard` is not needed and not read.
- The four strokes of `k10-silkscreen/` that are not text (the line and the triangle) have no
  attribute list; every text stroke has one.
- In the neutral model each record is one graphic on a silkscreen layer, as in the IPC-2581 reader
  (`ipc2581/tests/reader.rs`: `silk_strokes_and_mask_openings`, `silk_dictionary_and_text_extent`,
  `measured_mask_centers_and_silk_triangle`): a line is `Graphic::Line`, an arc `Graphic::Arc`
  counter-clockwise (start is the record's end angle), a ring pad a `Graphic::Path` of four quarter
  arcs of the mean radius and the ring's width, a rectangle, oval, or round pad a filled
  `Graphic::Area`, a surface a `Graphic::Area` with its holes. Text strokes are lines like the
  rest (the IPC-2581 reader also keeps text as strokes, and counts that "font and anchor
  [are] unavailable"); the IPC-2581 reader joins a polyline's pieces into one path, we keep each
  record, which draws the same ink.
- The silkscreen records carry no part name; only the `.string` text does. A text stroke whose
  string is the designator of a part placed on the same side (`k10-one-resistor/`: `&0 R1` and
  the part `R1` on top; `k10-one-bottom-resistor/` on the bottom) is given that part as its
  owner, as the IPC-2581 reader's text of R1 is. Any other record has no owner.
- What is counted and not read (as a note): the strings of text strokes (their number and the
  first five strings), a record with another polarity, an unknown symbol, an arc that is not `Y`,
  numbers that cannot be read, a record kind that is not understood, and a silkscreen layer
  that lies between copper layers (or in a job with fewer than two coppers), which has no side.

## Layers listing (step 8)

- `layers` lists the matrix rows in matrix order (`k10-one-resistor/matrix/matrix`: 26 layers,
  `COMP_+_TOP` first, `USER.4` last). Each row's `TYPE`, `ROW`, `CONTEXT`, and `POLARITY` are
  shown; all eleven exports have positive polarity.
- What the reader does with each type: `SIGNAL` is copper (numbered from the top, the outer two
  with their side), `SOLDER_MASK` is mask openings on the side its place among the copper rows
  gives, `SILK_SCREEN` (context `BOARD`) is silkscreen, `DRILL` is plated or unplated holes
  (plated unless every tool of its `tools` file is `NON_PLATED`: `k10-one-thru-hole-pads/` has
  `DRILL_PLATED_F.CU-B.CU` and `DRILL_NON-PLATED_F.CU-B.CU`), and the `DOCUMENT` layer
  `EDGE.CUTS` is the outline. `SOLDER_PASTE`, the other `DOCUMENT` layers (`F.FAB`, `USER.1`
  and the like), `COMPONENT` (read as parts) and `DIELECTRIC` (read into the stack) are not drawn
  unless a layer mapping names a paste or document layer.
- Counts are by the record letter of each `features` file (`L` lines, `A` arcs, `S` surfaces, `P`
  pads) and, for a drill layer, its `P` hits, shown as pads. `k10-one-resistor/`: `F.CU` 2 pads,
  `F.MASK` 2, `F.PASTE` 2, `F.SILKSCREEN` 16 lines, `F.FAB` 28 lines, `EDGE.CUTS` 4 lines; each of
  them equals the `F <n>` line of its file. A component layer (its records are
  in `components`, read as parts) and a dielectric have no counts.

## Bodies (step 9)

We looked in every file of all eleven exports for a component body, a model reference, or a height:
`matrix/matrix`, `misc/info`, `steps/pcb/stephdr`, `profile`, `eda/data`, `netlists/cadnet/netlist`,
and for each layer `attrlist`, `features`, and for `COMP_+_TOP` and `COMP_+_BOT` also `components`.
Nothing carries one.

- `components` has only `CMP`, `PRP`, and `TOP` records. `CMP` is the package index, X, Y, angle,
  mirror, reference, and footprint (`k10-model-placements/.../comp_+_top/components`:
  `CMP 0 138.0 -125.0 270.0 N U4 test_Part ;0=0`). `PRP` names are only `Datasheet`,
  `Description`, and `Value` (21 records in all exports). `TOP` is a pin. The only attribute name
  is `.comp_mount_type`, an index, not a length.
- `eda/data` has `PKG` records with five numbers: pitch and the package's bounding box in X, Y
  (`PKG R_0603 1.60 -1.834696 -1.021556 1.834697 1.021557;` in `k10-one-resistor/`), then the
  `CT`/`OB`/`OS`/`OE`/`CE` contour and `PIN` records in the plane. The numbers are 2D; no record
  gives a Z.
- The attribute lists name only `.material`, `.layer_dielectric`, `.copper_weight`,
  `.dielectric_constant`, `.loss_tangent` (the stack, step 2), `.drill`, `.pad_usage`, `.string`,
  `.geometry`, `.smd` (features) and `.comp_mount_type`. None is a height.
- The source board of `k10-model-placements` gives its parts a model (`(model "box.step"` with an
  offset, a scale, and a rotation), as the IPC-2581 finding says for the same board; its ODB++ export
  has no trace of any model, offset, scale, or rotation.

So, as for IPC-2581, the reader gives each part no model and no height, and one note per package
says "No 3D body available for package <name>" (`k10-model-placements/`: one note, `test_Part`).
The command supplies bodies for it as for other formats without them.

## Via protection in our original export

The two tenting layers are described with the solder mask, above. We observed `FILLING_F.CU-B.CU`, `FILLING_F.CU-IN1.CU`,
`CAPPING_F.CU-B.CU`, `PLUGGING_FRONT`, and `PLUGGING_BACK` in
`crates/odbpp/tests/boards/k10-via-fill.tgz`, exported from our original CC0
KiCad 10.0.8 board. These positive DOCUMENT layers carry round `P` features
at protected via centers. Filling and capping layers name their copper span
in `START_NAME` and `END_NAME`. We match centers within 0.001 mm and require
the filling or capping span to match the drill span. A feature asserts the
corresponding property; absence leaves it unknown.

`crates/odbpp/tests/cases/k10-via-protection`, exported by KiCad 10.0.9, also has
`COVERING_FRONT` and `COVERING_BACK`, whose pads we read the same way. They have the
size of the via, not that of the drill. Covering says nothing about the mask: the vias
on these layers have no opening, as the board's own setting says.

The pads of the covering and tenting layers carry `.pad_usage` 1, which marks a via's own pad; those of
plugging, filling, and capping do not. We read the protection from both kinds.

## Solder paste, and what is still not read

- A paste layer is a matrix row with `TYPE=SOLDER_PASTE` and `CONTEXT=BOARD`. Its side is by its
  place among the copper rows, as for the solder mask.
- Its `features` records are positive pads with the symbols and orientation words of copper
  (`k10-one-resistor/` `f.paste`, `k10-one-bottom-resistor/` `b.paste`, `k10-model-placements/`
  both). Each is an opening of the stencil. Against the source boards' `.kicad_pcb` pads on
  `F.Paste` and `B.Paste`, each center and size agrees within 0.001 mm. A line, arc, or surface there
  is in no export, so it is counted, not read.
- A line (`L`) or a surface (`S`) on a mask or paste layer is what KiCad writes for a drawing
  there (`tests/cases/k10-fab-cases`: a 0.5 line on `b.mask`, a filled triangle on `f.mask` and on
  `f.paste`). The line is an opening with round ends, the surface an opening with its holes.
- An arc there is `A <xs> <ys> <xe> <ye> <xc> <yc> <sym> P 0 Y`, clockwise from its start, as on
  copper, and a circle that is not filled is a pad with a `donut_r<outer>x<inner>` symbol
  (`tests/cases/k10-mask-arcs`). A filled circle is a round pad record.
- The reader puts each opening on a paste layer of the board as a filled area. A conversion keeps
  them. A package leaves them out, since it draws paste only when a layer mapping asks for it, and
  a note counts them.

The notes "feature(s) on ... layer(s) are omitted" and "copper record(s) are omitted" that a package
gets from the exports listed below. "Lines" and "pads" are record letters `L` and `P`. A conversion
reads the documentation layers (next section).

| Export | Documentation layers not read | Copper records not read |
|---|---|---|
| `k10-empty-outline` | none | none |
| `k10-four-layer-stackup` | none | none |
| `k10-model-placements` | none | none |
| `k10-one-bottom-resistor` | `B.FAB`: 28 lines | none |
| `k10-one-resistor` | `F.FAB`: 28 lines | none |
| `k10-one-thru-hole-pads` | none | none |
| `k10-one-track-arc-via` | none | none |
| `k10-one-zone` | none | none |
| `k10-outline-shapes` | none | none |
| `k10-silkscreen` | none | none |
| `k10-via-tenting-spans` | none | none |

Paste was the other unread kind: `F.PASTE` 2 pads in `k10-one-resistor`, `B.PASTE` 2 pads in
`k10-one-bottom-resistor`, and 4 pads on each side in `k10-model-placements`.

In these exports each line of a fab layer is a stroke of the part value's text (attribute `.string`, `10K`).

## Documentation layers

`tests/cases/fab-layers` is an export of our own board `fab-layers.kicad_pcb`, which holds a 0.12 mm line
in a row of its own, a text, and shapes on each such layer. Every coordinate and width below agrees with that board's
README within 0.001 mm.

- Each is a matrix row with `TYPE=DOCUMENT` and `CONTEXT=MISC`, named after what KiCad shows for the layer:
  `USER.DRAWINGS`, `USER.COMMENTS`, `USER.ECO1`, `USER.ECO2`, `MARGIN`, `F.COURTYARD`, `B.COURTYARD`, `F.FAB`, `B.FAB`,
  `F.ADHESIVE`, `B.ADHESIVE`, `USER.1`. A layer that the designer named takes that name: the board's `F.Fab` is called
  "Top assembly" there and `TOP_ASSEMBLY` here, and `User.3` is `BUILD_NOTES`. Nothing else in the row says
  what the layer is for, so only the names of the courtyard, fabrication, and adhesive layers give a purpose and a side.
- The records are those of the silkscreen: `L`, `A`, `P`, `S`. A filled rectangle is a `rect` pad with its line around it
  (`rect4000.0x2000.0` and four `r100.0` lines), a filled circle a round pad as wide as the circle with its line (`r900.0`), an
  open circle a `donut_r3100.0x2900.0` pad, and a filled polygon a surface and its lines.
- A text is `L` records with the attribute `.string`, whose value is the text in capitals with `_` for a space.
- A part's drawings lie on the same layers, turned and placed, with nothing that says whose they are.

## Package outlines

`eda/data` numbers its `PKG` records from 0 in file order, and `CMP <n>` names one. The `CT` ... `CE` between a
`PKG` and its first `PIN` is a closed line of `OB` and `OS` points.

- **Placement.** `k10-model-placements` has the same footprint four times. `PIN 1` of package 0 is at (-2, -0.5), and
  `CMP 0 138.0 -125.0 270.0 N U4` has its `TOP 0` at (138.5, -127): the package point turned by minus the record's angle and
  added to the part's place. Package 1 is the same footprint for the bottom, with Y negated (`PIN 1` at (-2, 0.5));
  `CMP 1 125.0 -115.0 90.0 M U2` has its `TOP 0` at (125.5, -113), by the same rule and without another mirror.
- **What it is.** The contour goes around everything in the footprint: the pads alone in `k10-one-resistor` (2.5 by 0.95), and
  also the fabrication, courtyard, and text drawings in `fab-layers`. So it is no courtyard.
- No record gives the line a width.
- The contour after each `PIN` is the copper outline of its pad: in `tests/cases/k10-pad-corners`, `PIN 6` has the five
  corners of the turned pad with one cut corner. The copper layers hold the same, so we do not read it.

## Unsourced

None of our boards shows what these mean, so they are not read. Each gets a note where it occurs.

- Tool settings other than those in our exports: a `TYPE2` that is not `STANDARD`, tolerances that are not 0, a `BIT`,
  a `THICKNESS`, and `USER_PARAMS`.
- Features of negative polarity, and matrix rows that are not positive.
- Records with the letters `T`, `B`, and `OC`.
- Symbols other than the ones in this page, pad orientation words other than `8` and `9`, and arcs whose last word is not `Y`.
- A package contour given by another record than `OB` and `OS`.
- Part heights and bodies, and jobs with more than one step.

## Export kind audit

We inventory every expanded CC0 export under `crates/odbpp/tests/boards`, including
`k10-via-fill` (the expanded copy of `k10-via-fill.tgz`). We include `profile` surface
records as well as layer `features`. Matrix kinds mean the layer row's `TYPE`;
symbol families omit the numeric size suffix. Attribute names come from `attrlist`
keys and `features` name tables, excluding component-file attributes.

We mark a kind read in part when its handling depends on the layer or when some
of its data is omitted. Noted as dropped means a counted note; skipped means the
named data is ignored without a dedicated note. Code paths are in `crates/odbpp/src/`.
This inventory describes the exports, not every kind the reader might accept.
In particular, no export holds feature records `T`, `B`, or surface arcs `OC`, so
we give them no rows. `F` is a count, and `$`, `@`, and `&` introduce tables rather
than geometry records. The guard test compares observed kinds and rows in both
directions, so a new kind or a stale row requires review.

| Category | Kind | Status | Reader code path and limits |
|---|---|---|---|
| `matrix` | `SIGNAL` | read | `copper::read`, `stack::read` |
| `matrix` | `SOLDER_MASK` | read | `mask::read`, `stack::read` |
| `matrix` | `SOLDER_PASTE` | read | `paste::read` |
| `matrix` | `SILK_SCREEN` | read | `silk::read` (BOARD context) |
| `matrix` | `DRILL` | read | `drills::read` |
| `matrix` | `DIELECTRIC` | read | `stack::read` |
| `matrix` | `COMPONENT` | read in part | `parts::read`; no body data is available |
| `matrix` | `DOCUMENT` | read in part | `outline::parse_edges`, `protection::read`, `documents::read` (a conversion, or a layer that a mapping names); `Job::not_read` counts other documentation |
| `record` | `L` | read in part | `copper::parse_as`, `outline::parse_edges`, `drills::read`; mask and paste accept pads, lines, and arcs; `documents::read` or `Job::not_read` for documentation |
| `record` | `A` | read in part | `copper::parse_as`, `outline::parse_edges`, `drills::read`; mask and paste accept pads, lines, and arcs; `documents::read` or `Job::not_read` for documentation |
| `record` | `P` | read in part | `copper::parse_as`, `outline::parse_edges`, `drills::read`; mask and paste accept pads, lines, and arcs; `documents::read` or `Job::not_read` for documentation |
| `record` | `S` | read in part | `outline::parse_profile`, `copper::parse_as`; mask and paste read surfaces as openings |
| `record` | `OB` | read in part | `outline::parse_profile`, `copper::parse_as`; mask and paste read surfaces as openings |
| `record` | `OS` | read in part | `outline::parse_profile`, `copper::parse_as`; mask and paste read surfaces as openings |
| `record` | `OE` | read in part | `outline::parse_profile`, `copper::parse_as`; mask and paste read surfaces as openings |
| `record` | `SE` | read in part | `outline::parse_profile`, `copper::parse_as`; mask and paste read surfaces as openings |
| `symbol` | `r` | read in part | `copper::symbol`; `drills::read` accepts round symbols; `documents::read` or `Job::not_read` for documentation |
| `symbol` | `rect` | read in part | `copper::symbol`; `drills::read` accepts round symbols; `documents::read` or `Job::not_read` for documentation |
| `symbol` | `oval` | read in part | `copper::symbol`; `drills::read` accepts round symbols; `documents::read` or `Job::not_read` for documentation |
| `symbol` | `donut_r` | read in part | `outline::donut_radius`, `copper::ring_symbol` through `silk::read`, `mask::read`, and `paste::read` |
| `attrlist` | `.layer_dielectric` | read | `stack::read_sheet` on stack rows |
| `attrlist` | `.copper_weight` | read in part | `stack::read_sheet` compares it with the thickness; non-stack attrlists are skipped |
| `attrlist` | `.dielectric_constant` | read | `stack::read_sheet` on stack rows |
| `attrlist` | `.loss_tangent` | read | `stack::read_sheet` on stack rows |
| `attrlist` | `.material` | read in part | `stack::read_sheet` on stack rows; silkscreen attrlists are skipped |
| `attribute` | `.pad_usage` | read in part | `copper::parse_as` identifies vias and surface-mount pads; other layer uses are skipped |
| `attribute` | `.smd` | read in part | `copper::parse_as` identifies vias and surface-mount pads; other layer uses are skipped |
| `attribute` | `.string` | read in part | `copper::parse_as`, `silk::read` retain strokes and match references; `documents::read` does so in a conversion, else `Job::not_read` counts fab features |
| `attribute` | `.drill` | read in part | `drills::read` takes each hit's kind from it; `copper::parse_as` ignores the name |
| `attribute` | `.geometry` | skipped | `copper::parse_as` ignores these names; `drills::read` uses tools and hits instead |

## Part fields

Each `PRP NAME 'VALUE'` of a component is a data field of the part; `Value` is its value. KiCad
10.0.9, exporting a copy of our board `k10-all-features` with fields put on it, wrote every field,
an empty one as `''`, wrote a space in a name as `_` (`Part_Number`), and left quotes in a value
unescaped (`'A 'B' C'`), so the value is what stands between the first quote and the last.

## Two sides with one reference

KiCad keeps references apart within a side only: on an openly licensed board `comp_+_top` and
`comp_+_bot` both list `REF**`. Ownership goes by the reference, so the second gets `_1`, with a
note.
