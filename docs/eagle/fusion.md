# Fusion Electronics

Fusion Electronics saves the Eagle XML board format, so `eagle-brd` reads its
`.brd` export. We measure the reader on original CC0 test boards that a
contributor made in Fusion Electronics from scripts, one feature apart (see
[the test boards](fixtures.md)). `crates/eagle-brd/tests/fusion.rs` reads every
folder under `crates/eagle-brd/tests/boards/fusion/` and compares the model with
that folder's `expected.json` within 0.001 mm. Features we do not read yet are
recorded, not failed; the test lists the features that must be complete.

## What we read, per feature

Designs present: f01-outline, f02-track-via, f03-smd, f04-tht,
f05-bottom-rotated, and f06-polygon (Fusion Electronics 2707.1.23). Counts are
items over all six designs ("got of N").

| Feature | Read |
|---|---|
| Outline size (width, height, area net of cut-outs) | 6 of 6 |
| Outline arcs (center, radius, ends) | 6 of 6 |
| Circular cut-outs (center, diameter) | 6 of 6 |
| Copper layer count | 6 of 6 |
| Stack thickness | 6 of 6 |
| Net names carried by tracks | 5 of 5 |
| Net names carried only by a pour (in the pour's note) | 1 of 1 |
| Tracks (straight and arc) | 15 of 15 |
| Track length per layer | 10 of 10 |
| Track width classes | 10 of 10 |
| Vias (position, drill, span) | 5 of 5 |
| Via diameter | 0 of 5 |
| Parts: designator, value, package, position, rotation, side (each, then all) | 15 of 15 |
| Pads per part (count) | 15 of 15 |
| Pad positions | 30 of 30 |
| Pad sizes, shapes, and drills as saved | 30 of 30 |
| Pad sides (SMD, top, or bottom) | 24 of 24 |
| Unplated board holes | 3 of 3 |
| Plated pad drills against expected.json | 0 of 6 |
| Polygon pours reported (left out, with a note) | 1 of 1 |
| Polygon pours drawn as copper | 0 of 1 |

Not measured, because the model has no place for them: the schematic (the
`.sch` is not read) and the design rules beyond the stack and annulus rules we
use. Not in these designs yet: copper text, four-layer stacks; blind and buried
vias, a custom part with a 3D package.

The gaps:

- **Via diameter** (0 of 5). The via is saved with drill 0.3 and diameter 0.6.
  We raise a saved diameter that is smaller than the ring the design rules ask
  for (`rvViaOuter`, `rlMinViaOuter`), so we read 0.706 mm. Fusion's own 3D
  export of this design draws the via ring at 0.60 mm, so we are checking this
  rule against more designs.
- **Plated pad drills** (0 of 6) is not a reader gap. The expected 0.9 mm drill
  is not what the file holds: `f04-tht.brd` saves the package TH2 as
  `<pad name="1" x="0" y="0" drill="0.022859375" diameter="0.040640625"/>`.
  Every length in the saved library is 0.0254 times the number in
  `lib/fixtures.scr` (the SMD `0.8 x 0.95` of R0603 is `dx="0.02031875"
  dy="0.02413125"`; the wire width `0.12` is `0.003046875`; pad 2 sits at
  `x="0.12903125"`, which is 5.08 x 0.0254), as if the script's millimeter
  numbers had been read as mils. Fusion's own 3D export agrees with the file,
  not with expected.json: in `f04-tht.step` (centimeters) the TH2 hole
  cylinders have radius 0.00114281, a drill of 0.0229 mm, and the long pad's
  copper spans 8.06807 to 8.18999 mm in x. We read the file as saved, so the
  pad sizes and drills match the `.brd` (the "pad sizes" row), and the expected
  0.9 is left as the design table gives it.
- **Polygon pours drawn** (0 of 1) and **net names carried only by a pour**
  (1 of 1, in the note). In `f06-polygon.brd` the GND pour is
  `<polygon width="0.2" layer="1" spacing="1.27" pour="solid" isolate="0.5"
  thermals="yes">` with four vertices (28.1, 16.1) to (39.9, 25.9). The
  script drew (28, 16) to (40, 26): Fusion saves the boundary inset by half the
  pour width, and its 3D export of the copper layer spans 28.0 to 40.0 in x and
  16.0 to 26.0 in y. The file holds no computed fill (no `<contour>` or
  cut-out copper around the track, via, or pads), and a boundary drawn as copper
  would short every net inside it, so we draw none and report the pour in a
  note ("1 unresolved polygon pours on layer 1 ... (net GND)"). The model's
  copper region has an optional net name, but with no region drawn the net
  appears only in that note.

What we fixed from these boards: a **long** through-hole pad (`shape="long"`)
was left out with a note; it is now an oval whose length along the pad's own x
axis is the diameter times 1 plus the `psElongationLong` rule over 100 (100 in
these files, so twice the diameter), and whose height is the diameter. The
design rules say 100, and Fusion's 3D export draws pad 2 of J1 as 0.12192 mm
long and 0.060959 mm high for the saved diameter 0.060959.

## What the XML export carries

From the six exports:

- The outline is Dimension (layer 20) wires, with a corner arc as a curved
  wire; a circular cut-out is a `<circle>` on layer 20 (see
  [format notes](format-notes.md)); an unplated hole is a `<hole>` in `<plain>`.
- The stack is in the design rules: `layerSetup`, `mtCopper`, `mtIsolate`. The
  inner layers 2 and 15 are declared but inactive on a two-layer board.
- Tracks, vias, and pours are in `<signals>` under the net name.
- A placed part is an `<element>` with `name`, `library`, `package`, `value`,
  `base_value`, `x`, `y`, `smashed`, and `rot` (`R90`, `MR90` for a part on the
  bottom side, none for zero). The part's package is saved in `<libraries>`,
  with the pads in package coordinates. A bottom-side part is saved mirrored
  (`MR90`, `MR270`), its name and value texts on layers 26 and 28; the
  model's rotation for it is 180 minus the saved turn (R4 `MR90` reads 90, R5
  `MR270` reads 270).
- Nothing in these `.brd` files links a 3D package (no `package3d`): Fusion
  keeps its 3D models outside the XML.
- The `.brd` has no schematic. The matching `.sch` is a separate file that we
  keep with each design and do not read.

## What the 3D export carries

Fusion's own `.step` export of each design holds products named Board,
Packages, 1-copper, 64-copper, 1-soldermask, and 64-soldermask: the board solid
and the copper and mask layers as separate parts, and, once parts are placed,
one product per package (R0603, TH2) under Packages. Lengths are in
centimeters. The `.brd` itself has no link to it. We do not read these STEP files with `eagle-brd`; they are kept as
the reference for later comparison with our 3D output.

## Still not read

Cloud library links and manufacturing settings, which the contributor expects
the XML export to drop (to be confirmed in Fusion); the autorouter and design
rule sections (counted as not read); the `.sch` schematics; everything in the
list above that no design covers yet.
