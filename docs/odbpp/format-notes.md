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
  (`README.txt`). We read only `MM`; any other value is refused as not yet supported, since
  we have not measured one.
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
- Each `features` and `profile` file starts with `UNITS=MM`, then `#` comment lines. We read
  only `MM` there too.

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

- The `BOARD`-context layers of types `SOLDER_MASK`, `SIGNAL` and `DIELECTRIC` are the stack,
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
  have `.material=not_specified` only; paste, component and outline layers have empty
  attrlists. We do not use any of these and count them in a note.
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

## What steps 1 and 2 read and leave out

We read the units and version, the program names, the step name, every layer's row, context,
type, name and polarity (with dielectric type and drill span), the profile, the `EDGE.CUTS`
layer, the thickness of each stack layer, and the first line of each layer's features file,
`F <n>`, the number of records it declares. We list every matrix layer, with copper layers
(numbered from the top, outer ones given their side) and `EDGE.CUTS` as drawn, and the rest as left
out. Everything else is a counted note: the declared feature records per kind of layer (copper,
solder mask, solder paste, silkscreen, component, drill, documentation), the `eda/data` and
netlist files that exist, the unused stack attributes, and the unused keys and blocks of
`misc/info` and `matrix/matrix`. A matrix with a layer of non-positive polarity gets a warning.

## Drills (step 4)

- Compared with `k10-empty-outline/matrix/matrix` (no drill row),
  `k10-one-track-arc-via/matrix/matrix` adds a `TYPE=DRILL` row with
  `START_NAME=F.CU`, `END_NAME=B.CU`. Its `steps/pcb/layers/drill_plated_f.cu-b.cu/features`
  has `$0 r400.0` and a positive pad at (140,-120), matching the source's 0.4 mm drill.
- That layer's `tools` has a `TOOLS` block with `NUM=1`, `TYPE=VIA`, `TYPE2=STANDARD`,
  zero tolerances, empty BIT, and equal `FINISH_SIZE=0.40`, `DRILL_SIZE=0.40`.
  We match round symbol diameter (in thousandths of mm) to a unique finished tool size;
  we do not infer a symbol-to-tool index relationship. We use finished sizes, which equal
  the hole diameters our IPC-2581 reader reads for these boards; unequal sizes are unmeasured and refused.
- `k10-via-tenting-spans/matrix/matrix` and `steps/pcb/layers/drill_plated_*/features`
  separate five through hits (x=105 through 125, y=-115), one F.CU–IN1.CU hit at x=130,
  and one IN1.CU–IN2.CU hit at x=135. All three `tools` files use VIA and 0.40 mm.
- `k10-one-thru-hole-pads/steps/pcb/layers/drill_plated_f.cu-b.cu/{features,tools}`
  pairs round symbols 1000 and 800 with PLATED tools of 1.0 and 0.80 mm, at (120,-115)
  and (125,-115). The neighboring `drill_non-plated_f.cu-b.cu/{features,tools}` uses
  NON_PLATED, 2.0 mm, at (130,-115). Their matrix rows both span F.CU–B.CU.
- In those features, `@0 .drill` and hit suffixes `;0=0`, `;0=1`, `;0=2` correlate with
  plated, nonplated and via tools respectively. We use tool types for classification.
  Via files also carry `.geometry` strings; we do not infer copper pad dimensions from them.
  Drill layer `attrlist` files are empty. No slots were observed in these fixtures.
- We preserve holes as round pads and vias in the neutral model. Copper pad diameters and
  ownership await copper matching; placeholders equal the hole diameter and receive a note.
  Tenting remains unknown. Unsupported drill feature records receive counted notes.
