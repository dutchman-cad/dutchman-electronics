# Fusion Electronics

Fusion Electronics saves the Eagle XML board format, so `eagle-brd` reads its
`.brd` export. We measure the reader on original CC0 test boards that a
contributor made in Fusion Electronics from scripts, one feature apart (see
[the test boards](fixtures.md)). `crates/eagle-brd/tests/fusion.rs` reads every
folder under `crates/eagle-brd/tests/boards/fusion/` and compares the model with
that folder's `expected.json` within 0.001 mm. Features we do not read yet are
recorded, not failed; the test lists the features that must be complete.

## What we read, per feature

Designs present: f01-outline, f02-track-via (Fusion Electronics 2707.1.23).

| Feature | Read |
|---|---|
| Outline size (width, height, area net of cut-outs) | 2 of 2 |
| Outline arcs (center, radius, ends) | 2 of 2 |
| Circular cut-outs (center, diameter) | 2 of 2 |
| Copper layer count | 2 of 2 |
| Net names | 1 of 1 |
| Tracks (straight and arc) | 3 of 3 |
| Track length per layer | 2 of 2 |
| Track width classes | 2 of 2 |
| Vias (position, drill, span) | 1 of 1 |
| Via diameter | 0 of 1 |
| Stack thickness | 0 of 2 |

Not in these designs yet, so not measured: parts and placements, holes,
polygons, copper text, four-layer stacks, blind and buried vias, a custom part
with a 3D package, a schematic and design rules. Each is measured when its
design folder is added.

The two gaps:

- **Via diameter** (the gap above). The via is saved with drill 0.3 and diameter 0.6. We raise a
  saved diameter that is smaller than the ring the design rules ask for
  (`rvViaOuter`, `rlMinViaOuter`), so we read 0.706 mm. We keep that rule
  because the public boards led to it; whether Fusion's own tools draw 0.6 mm
  here is not settled by these files.
- **Stack thickness.** The designs list 1.6 mm as nominal. The saved design
  rules (`mtCopper`, `mtIsolate`, layer setup `(1*16)`) add up to 1.57 mm (two
  35 micron copper layers and a 1.5 mm core), which is what we read. The files
  do not say 1.6 mm anywhere.

## What the XML export carries

From the two exports:

- The outline is Dimension (layer 20) wires, with a corner arc as a curved
  wire; a circular cut-out is a `<circle>` on layer 20 (see
  [format notes](format-notes.md)).
- The stack is in the design rules: `layerSetup`, `mtCopper`, `mtIsolate`. The
  inner layers 2 and 15 are declared but inactive on a two-layer board.
- Tracks and vias are in `<signals>` under the net name.
- The `<libraries>`, `<elements>`, `<attributes>` and `<variantdefs>` sections
  are empty in these designs, since they place no parts.
- Neither `.brd` has a `package3d` element or any 3D model link. A design with
  placed parts is needed to see whether Fusion's export links 3D packages.
- The `.brd` has no schematic. These designs have none, so we cannot yet say
  what the export drops from a design that has one.

## What the 3D export carries

Fusion's own `.step` export of the same design holds products named Board,
Packages, 1-copper, 64-copper, 1-soldermask and 64-soldermask: the board solid
and the copper and mask layers as separate parts. The `.brd` itself has no
link to it. We do not read these STEP files with `eagle-brd`; they are kept as
the reference for later comparison with our 3D output.

## Still not read

Cloud library links and manufacturing settings, which the contributor expects
the XML export to drop (to be confirmed in Fusion); the autorouter and design
rule sections (counted as not read); everything in the list above that no
design covers yet.
