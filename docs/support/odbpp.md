# ODB++ support

Steps 1 to 9 of [our plan](../odbpp/plan.md). We learn the format only from our own CC0 exports
(see [sources](../odbpp/sources.md) and [format notes](../odbpp/format-notes.md)).

We recognize an ODB++ job given as a folder, or as a ZIP, a tar, or a gzip-compressed
tar (`.zip`, `.tar`, `.tgz`, `.tar.gz`) holding the same tree, by its `matrix/matrix` and
`misc/info` files. They may lie in the folder or archive root itself or in its one top-level
folder. An archive that holds no job is read as a Gerber set.

`detect` names the job (`odbpp`). `layers` lists every layer of the job's matrix in matrix order,
one line each, with the layer's matrix type (`SIGNAL`, `SOLDER_MASK`, `DRILL`, and the like), its row,
context, and polarity, what the reader does with it, and its feature counts. Drawn: copper layers
(numbered from the top, the outer ones with their side), solder mask (`mask-top`, `mask-bottom`),
silkscreen, drill layers (`plated-holes`, or `unplated-holes` when every tool is unplated, with the
hits counted as pads) and the `EDGE.CUTS` outline. Counted but not drawn (`left-out`, with their
counts): solder paste (read as openings; a conversion keeps them, a package does not draw them), documents (`F.FAB`, `USER.1` and the like) and other layers; component
layers are read as parts and dielectrics into the stack. `--json` gives the same fields as for the
other formats, with `role_source` carrying the matrix row, context, polarity, and what the reader
does.

We read jobs in millimeters and in inches, with the same result: nine of our boards, exported in both
units, give the same objects, names, and nets, with every length within 0.001 mm
([regressions](../../crates/odbpp/tests/inches.rs)). A file of the job that states its own unit is read in
that one, a file that states none in the job's. Any other unit is refused with an error that names it, and so is a
file that states two. [What scales and what does not](../odbpp/format-notes.md#units).

`read` writes the board's body: its outline with exact arcs and circles, its cutouts, its
thickness and its physical stack (copper layer count and order, each layer's thickness). The
board's frame is the exports' own (the KiCad source's X, Y written as 100 + X, -(100 + Y)), the same
numbers our IPC-2581 reader gives for the same board. The outline's contours come from the
job's `profile` (which one is the board, which are cutouts); where `EDGE.CUTS` gives the exact
lines, arcs, and circles, they replace the profile's straight segments, and a note says when they
cannot. A job whose stack cannot be read gets a default 1.6 mm stack and a warning.

`read` also reads the copper of each signal layer: tracks (width from the symbol), exact arcs,
pads (round, rectangle, rounded rectangle, and oval symbols, at any angle; a mirrored pad,
orientation 9, only by multiples of 90 degrees), the saved pour fill
(surfaces, with holes), and the net names of tracks, arcs, pads, vias, and pours from `eda/data`. `layers` gives
each copper layer's counts. A record we cannot place (an unknown symbol, a negative polarity, an
arc that is not `Y`) is counted in
a note. So are a surface with a contour inside another, a component or pin record we cannot read,
and a cadnet netlist or a document layer's attributes that cannot be counted; none of them
refuses the job.

We read round finished drill holes and oval slots, their plating, and via spans from the drill layers and
their tools, using the export coordinates and finished sizes, as for the IPC-2581 holes. A hole
at a through pad's center gives that pad its hole and plating; a via takes its ring diameters,
layer by layer, from the via pads at its center (a package draws each via at its top size, with a
note); a hole with no copper pad becomes a pad of the hole's
size and shape. A via and a pad drilled with one size are told apart by the hit's `.drill`
attribute. Through, blind, and buried vias keep their copper endpoints. A via pad that no hit matches,
and a hit with no pad, are counted in notes. Unrecognized drill
records are counted in notes. A drill tool whose drill size is not the
finished size keeps its holes at the finished size, with a note; a hit may name either size. A tool
without a readable finished size or a type is not used: its hits are left out and counted, as are
hits that match no one tool. Second types other than the standard one, tolerances, bit names, and other tool header lines are counted
and left out. A note about a left-out hit says that it can open a net. A missing drill file or
span still refuses the job.

`read` also reads the silkscreen of the top and bottom silkscreen layers: lines, exact arcs,
circles (ring symbols), pads and surfaces, as drawings on the layer (the layer's side comes from its
place above the first or below the last copper layer). The export has no text records: its letters
are already strokes, so text is drawn as those strokes, exactly as in our IPC-2581 reader, and a note
counts the strokes and names the first strings (for example "27 silkscreen stroke(s) spell text
(HELLO)"). The text's font, height, and anchor are not read, and a text that spells the designator of a part on its side belongs to that part, and the rest of the
silkscreen has no owner. `layers` lists each silkscreen layer as such, with counts.

Every other `PRP` property is a data field of its part ([format notes](../odbpp/format-notes.md#part-fields)).

We read component references, footprint names, quoted BOM values, positions, rotations,
and sides from the measured top and bottom component layers. Explicit pin-to-feature
links assign copper pads to their components. Unlinked pads stay unowned with a count.
Package contours are counted as unread. None of our exports carries a 3D body, a model
reference, or a height, so the parts have none, and a note says so once for each package ("No 3D
body available for package ..."), as for IPC-2581; the command supplies bodies as for other formats
without them.

We read the solder mask layers' pads as the mask's openings, kept as drawn (the board's expansion rule is set to the measured one when it is the same everywhere; none is
added otherwise), and tent a via on each side where no opening lies at its center. A note gives the
number of openings per side and how much larger each is than the copper pad or via under it (our
exports: exactly as large). Lines, arcs, rings, and surfaces on a mask layer are openings too; a via
in the box of one is not said to be tented on that side. A mask layer between copper layers, a side
with no mask layer (its vias' tenting is unknown), and a via in such a box are counted in notes.

The reader reads the pads of the solder paste layers as the stencil's openings, on a paste layer of
the board for each side. A conversion to KiCad, Circuit JSON, or the neutral document keeps them.
The package does not draw them, because a layer mapping does not apply to a job yet, and a note
counts them.

A note counts what each other kind of
layer declares (for example "28 documentation feature(s) on 1 layer(s) are not read yet"), and says when
the job's separate cadnet netlist is left out. The [copper connectivity check](../connectivity.md) finds no short between nets on any of
our eleven exports. A ZIP or tar reads like its folder. An archive that names a path that leaves the tree, an
absolute path, a file twice, or more than 100,000 entries is refused, as is one larger than
256 MiB once inflated or with a damaged gzip or tar frame. The files are read
with bounded sizes, line lengths, and counts, and a name that could not be a folder name is
never opened. This coverage is established from our eleven exports, not from general ODB++
compliance. A layer mapping (`--layer`) does not apply to a job yet.

We check geometry and stack values in the [export regressions](../../crates/odbpp/tests/exports.rs),
mask behavior in the [mask regressions](../../crates/odbpp/tests/mask.rs),
and paste openings on both sides in the [paste regressions](../../crates/odbpp/tests/paste.rs).
We retain paste geometry even though the package does not draw it.
These fixture checks do not establish a measured worst difference for arbitrary jobs.
The default 1.6 mm stack and archive size limits above are implementation choices,
not measured accuracy bounds.

## Neutral-model coverage

We use the [coverage labels](coverage.md) for this compact inventory.
The descriptions above give the supported cases and limits.

| Neutral-model item | Coverage |
|---|---|
| Outline | read |
| Cutouts | read |
| Thickness | read |
| Stack | read |
| Track | read |
| TrackArc | read |
| Via | read |
| Pad | read |
| PolygonPad | read |
| Region | read |
| Pours | read |
| Holes | read |
| Slots | read |
| Mask | read |
| Paste | read |
| Silkscreen | read |
| Courtyards | noted |
| Components | read |
| Nets | read |
| Text | noted |
| Dimensions | noted |
