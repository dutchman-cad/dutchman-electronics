# IPC-2581 files end to end

We take every IPC-2581 test file of ours through the neutral document, write it as a KiCad board
and as Circuit JSON, and read both files back
(`crates/dutchman-electronics/tests/ipc2581_neutral_round_trip.rs`). Each object must come back
within 0.001 mm, or a note must name it. Nothing may come back that the file does not have.

The 13 files are exports of our own KiCad 10 boards. They hold more of the design than a Gerber set
does: tracks, vias, parts, pads, and net names. They are still a description for a factory, so
texts, pours, and mask settings are only drawn.

## What our files carry

| Content | In the file | What we get from it |
|---|---|---|
| Outline and cutouts | Lines and arcs | The same |
| Thickness and layers | The total, and every copper layer in order | The same. The material between the copper layers stays unknown in the neutral document |
| Tracks and vias | Tracks, arcs, and vias, with nets and the layers a via joins | The same |
| Pads of parts | Part, pin, shape, size, and net | The same. A drilled pad is drawn once on each copper layer, and each drawing names the same hole |
| Holes without copper | A hole without plating | A round pad as wide as its hole, on one copper layer |
| Pours and planes | The final copper | Filled shapes with their net, not the settings of the pour |
| Parts | Designator, footprint name, value, place, turn, and side | The same |
| Silkscreen | Lines, arcs, and texts as pen strokes | Strokes. A text cannot be edited anymore |
| Solder mask and solder paste | Openings and paste areas | Filled shapes |
| Via filling, capping, plugging, and covering | When the file has layers for it | Each property by itself, plugging by side. What the file does not say is unknown |

## What is kept

| IPC-2581 content | In KiCad | In Circuit JSON |
|---|---|---|
| Outline and cutouts | Lines and arcs | Lines; arcs become chords within 0.0001 mm, with a `geometry.approximated` note. Round cutouts stay exact |
| Thickness and copper layers | Kept | Kept |
| Tracks | Lines and arcs | Lines; arcs become chords, with a note |
| Vias | Through, blind, and buried | The same |
| Surface pads | Kept with number, net, shape, and turn | The same |
| Round plated pads with a round hole | One pad with one hole | The same |
| Oval plated pads with a round hole | One pad with one hole | The same. The oval is written as a rectangle with corners of half its shorter side |
| Holes without copper | A pad of the hole's own size, without copper | A `pcb_hole`, which our reader gives back as a cutout |
| Holes without a part | Each comes back without one. In KiCad, a footprint marked as no part holds it | Each comes back without one, and no part is written |
| Pours and planes | Filled shapes on every layer, with their net | Kept with their net |
| Parts | Designator, footprint name, value, place, turn, and side | The same. A footprint name of more than 256 bytes gets a note |
| Silkscreen | Kept as strokes | Written as strokes, with arcs as chords. The owner of a drawing gets a note |
| Solder mask openings | Kept as filled shapes | A note for each |
| Solder paste | Kept as filled shapes. Our KiCad reader does not read them back, so the test looks at the written file | A note for each |
| Via protection | Filling, capping, and plugging are kept | A note for each setting of a via |

## The second trip

What comes back is converted again: a board from Circuit JSON goes on to KiCad, and a board from
KiCad goes on to Circuit JSON and to KiCad a second time. The same checks hold for the second trip.
A KiCad board that is written again must say the same as the first one, or a note must name what
differs: also part fields, locks, groups, settings of mask, paste, and zones, stack sheets, and
drawings on other layers (`crates/dutchman-electronics/tests/support/board_difference.rs`).

## Drilled pads

Our boards show a drilled pad once on each copper layer, always with the same hole. The neutral
document joins those drawings into one pad with one drill, and it keeps the shape each layer
draws. Each later drawing gets a `target.intent_flattened` note at its own place in the source.
We join drawings only when their place, turn, hole, plating, part, pad number, net, and mask
settings are all equal.

An unplated round pad that is no wider than its own round hole leaves no copper. The neutral
document says so for every copper layer, and both writers keep the hole.

## What our files do not show

These are outside of what we promise, because no test file of ours has them:

- **A drilled pad on only some copper layers.** The other layers stay unknown. The KiCad writer
  then leaves the pad out, with a note.
- **A drilled pad drawn as a polygon on each layer.** Its drawings are not joined. Each is a pad of
  its own, and the KiCad writer leaves each out with a note.
- **Slots and square holes.** Our reader gives only round holes for this format.
