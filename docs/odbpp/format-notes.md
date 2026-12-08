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

## What step 1 reads and leaves out

We read the units and version, the program names, the step name, and every layer's row,
context, type, name and polarity (with dielectric type and drill span). We list every matrix
layer as left out (nothing is drawn yet) and say so in a note. Everything else in the tree
(outline, copper, drills, parts) is not read; the unused keys and blocks of these two files
are counted in a note. A matrix with a layer of non-positive polarity gets a warning.
