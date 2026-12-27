# ODB++ jobs end to end

We take every ODB++ export of ours (`crates/odbpp/tests/boards`) through the neutral document,
write it as a KiCad board and as Circuit JSON, and read both files back
(`crates/dutchman-electronics/tests/odbpp_neutral_round_trip.rs`). Each object must come back
within 0.001 mm, or a note must name it. Nothing may come back that the job does not have.

The job is read as the command reads it, from an archive. All our exports come from KiCad 10.0.8,
so this page says nothing about jobs that other programs write.

## What we read from a job

| Content | What our reader gives |
|---|---|
| Outline and cutouts | Lines and arcs |
| Stack | Each sheet with its thickness, material, kind, and dielectric values |
| Thickness | The sum of the stack's layers. `k10-via-fill` rounds each layer to 0.01 mm, so its 1.6 mm board reads as 1.58 mm |
| Tracks, arcs, and filled copper | One object each, with its net |
| Vias | Place, ring, drill, net, span, and tenting. Filling, capping, plugging, and covering where the job has such layers |
| Pads without a hole | Part, number, place, size, and turn |
| Drilled pads | One pad on each copper layer, each with the hole |
| Holes without copper | A pad on the first copper layer that is exactly as wide as the hole |
| Parts | Designator, footprint name, value, place, turn, and side. The job has no 3D models |
| Silkscreen | Lines, arcs, rings, and filled shapes. A text is only its strokes |
| Solder mask | A filled shape for each opening |
| Solder paste | Kept: the openings are drawings on the paste layers |

## What is kept

| ODB++ content | In KiCad | In Circuit JSON |
|---|---|---|
| Outline and cutouts | Lines and arcs | Lines; arcs become chords within 0.0001 mm, with a `geometry.approximated` note. Round cutouts stay exact |
| Thickness | Kept | Kept |
| Sheets of the stack | Kept, with material, kind, and dielectric values | FR-4 is kept as the material of the board. A note for each sheet names the rest |
| Tracks | Kept with layer, width, and net | The same |
| Track arcs | Kept as arcs | Chords, with a `geometry.approximated` note |
| Filled copper | One filled shape on each layer, with its net | Kept with its net |
| Vias | Through, blind, and buried, with ring, drill, and net. Tenting is kept on through and blind vias, and gets a note on buried ones | The same, but tenting gets a note |
| Filling, capping, plugging, and covering of vias | Kept | **Left out, with a note for each setting of a via** |
| Pads without a hole | Kept with number, size, and turn | The same |
| Drilled pads | One pad through all copper, with number, copper, hole, and plating | The same. The oval is written as a rectangle with corners of half its shorter side |
| Unplated holes without copper | Each is a pad of the hole's own size, without copper | Each is a `pcb_hole`, which our reader gives back as a cutout |
| Holes without a part | Each comes back without one. In KiCad, a footprint marked as no part holds it | Each comes back without one, and no part is written |
| Parts | Designator, footprint name, value, place, turn, and side | The same. A footprint name of more than 256 bytes gets a note |
| Silkscreen | Kept as lines, arcs, and filled shapes | Lines and whole circles are written, and arcs as chords. Filled rectangles are kept too, and other filled shapes are left out, each with a note. The owner of a drawing gets a note |
| Solder mask openings | Kept as filled shapes | A note for each |

## The second trip

What comes back is converted again: a board from Circuit JSON goes on to KiCad, and a board from
KiCad goes on to Circuit JSON and to KiCad a second time. The same checks hold for the second trip.
A KiCad board that is written again must say the same as the first one, or a note must name what
differs: also part fields, locks, groups, settings of mask, paste, and zones, stack sheets, and
drawings on other layers (`crates/dutchman-electronics/tests/support/board_difference.rs`).

## One pad for each drilled hole

A job lists the copper of each layer by itself, so a pad with a hole is there once for each copper
layer. KiCad and Circuit JSON have one pad for it, with one hole. When pads on different layers
have the same place, turn, hole, plating, part, number, net, and mask settings, the document gets
one pad that has the copper of each layer. Each pad that was joined to an earlier one has a
`target.intent_flattened` note. Pads that differ in any of these stay apart.

An unplated pad on one layer whose copper is no wider than its round hole has no copper left after
drilling. The document says so on every copper layer, and both writers then keep the hole.

In `k10-one-thru-hole-pads` the job has five pads for three holes: two for each of the plated
pads, and one for the unplated 2 mm hole. Three pads come back from KiCad.
