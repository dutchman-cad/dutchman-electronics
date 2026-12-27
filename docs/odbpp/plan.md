# ODB++ reader plan

Steps 1 to 9 are done. We follow the shape of the IPC-2581 reader
([its plan](../ipc2581/plan.md)): a new crate `crates/odbpp` that depends only on
`board-model`, learns only from our own exports ([sources](sources.md)), and is tested
against the [fixtures](fixtures.md) within 0.001 mm.

## Input

An ODB++ job is a folder tree, or the same tree in a `.zip` or `.tgz`. The command reads
the folder, the ZIP, and the tar or gzip-compressed tar (`.tar`, `.tgz`, `.tar.gz`), by the
job's `matrix/matrix` and `misc/info` at the archive's root or in its one top-level folder; a
tar that holds no job is read as a Gerber set. Hostile input: bound the
number of files, their sizes, line lengths, and every count; refuse paths that leave the tree.

## Small runnable steps

1. **Detect and info (done).** Recognize a job by `matrix/matrix` and `misc/info` (folder or
   archive); read units, version, and the step. `dutchman-electronics detect` and `info` name it,
   and `layers` lists the matrix layers.
2. **Outline and stack (done).** The profile and cutouts with exact arcs (F1, F2), and the
   layer matrix order, copper count, and thickness (F10). `read` writes the board body from a
   folder or ZIP; parts, silkscreen, and mask are counted notes.
3. **Copper (done).** Tracks, exact arcs, pads by symbol (round, rectangle, oval, turned by
   multiples of 90 degrees), surfaces (saved fill) per copper layer (F3, F5, F7, F8, inner
   layers), net names of tracks and arcs from `eda/data`. Via pads are handed to step 4.
4. **Drills and vias (done).** Drill layers and their tools, plating, and spans (F3, F4, F7).
   A hit gives the through pads at its position their hole and plating, a via takes its ring from
   the via pads there, and a hole with no pad is a round pad of its own size, as in IPC-2581.
5. **Parts (done).** Components at their placements with pad ownership and BOM values (F5, F6, F11).
6. **Silkscreen and text (done).** The `SILK_SCREEN` layers, top and bottom: lines, arcs, ring
   pads (circles), other pads and surfaces as silkscreen graphics, and text as the strokes the
   export already holds (F9). A stroke of text is counted in a note; its string, font, and anchor
   are not read.
7. **Mask and tenting (done).** The pads of the solder mask layers are the openings, kept as
   explicit contours as in IPC-2581 (F4, F5, F7); a via is tented on a side where no opening lies
   at its center. Each opening is measured against the copper under it (0.000 mm in all three).
   Paste openings are read since, and the package draws them when a layer mapping asks for it.
8. **Layers listing (done).** `layers` lists every matrix layer in matrix order with its type,
   row, context, and polarity, and what the reader does with it: drawn (copper, drill, mask,
   silkscreen, outline) or counted (paste, documents, others), with the feature counts.
9. **Bodies (done).** None of our exports carries a body or a height (see the format notes,
   "Bodies"), so the parts stay body-less and each package gets a note, as for IPC-2581.

Each step ships with its tests, a counted note for everything it leaves out, and its lines
in the support page and `docs/odbpp/format-notes.md`.
