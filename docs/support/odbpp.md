# ODB++ support

Steps 1, 2 and 4 of [our plan](../odbpp/plan.md). We learn the format only from our own CC0 exports
(see [sources](../odbpp/sources.md) and [format notes](../odbpp/format-notes.md)).

We recognize an ODB++ job given as a folder, or as a ZIP holding the same tree, by its
`matrix/matrix` and `misc/info` files. They may lie in the folder itself or in its one
subfolder. A `.tgz` is not read, so it is not detected.

`detect` names the job (`odbpp`). `layers` lists every layer of the job's matrix in row order,
with its matrix type (`SIGNAL`, `SOLDER_MASK`, `DRILL` and the like). Copper layers are listed as
copper (numbered from the top, the outer ones with their side) and the `EDGE.CUTS` layer as the
outline; everything else is listed as left out. We read millimeter exports only; other units are
refused as not yet supported.

`read` writes the board's body: its outline with exact arcs and circles, its cutouts, its
thickness and its physical stack (copper layer count and order, each layer's thickness). The
board's frame is the exports' own (the KiCad source's X, Y written as 100 + X, -(100 + Y)), the same
numbers our IPC-2581 reader gives for the same board. The outline's contours come from the
job's `profile` (which one is the board, which are cutouts); where `EDGE.CUTS` gives the exact
lines, arcs and circles, they replace the profile's straight segments, and a note says when they
cannot. A job whose stack cannot be read gets a default 1.6 mm stack and a warning.

We read round finished drill holes, plating, and via spans from the drill layers and tools.
We use the export coordinates and finished sizes, matching the IPC-2581 holes. We leave
copper pad matching to the copper step: placeholder pad diameters equal the hole diameter,
and a note says so. Through, blind and buried vias retain their copper endpoints. Slots
have not been measured; unrecognized drill records are counted in notes.

We do not read copper shapes, parts, silkscreen or mask yet. A note counts what each kind of
layer declares (for example "12 copper feature(s) on 2 layer(s) are not read yet"), and says when
the job's component or net files are left out. A ZIP reads like its folder. The files are read
with bounded sizes, line lengths and counts, and a name that could not be a folder name is
never opened. This coverage is established from our eleven exports, not from general ODB++
compliance. A layer mapping (`--layer`) does not apply to a job yet.
