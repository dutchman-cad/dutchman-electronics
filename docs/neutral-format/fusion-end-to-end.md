# Fusion boards end to end

We take every Fusion Electronics board of ours through the neutral document, write it as a KiCad
board and as Circuit JSON, and read both files back
(`crates/dutchman-electronics/tests/fusion_neutral_round_trip.rs`). Each object must come back
within 0.001 mm, or a note must name it. Nothing may come back that the file does not have. The
boards at the end of each way are also measured against their `expected.json`.

The 12 boards are in `crates/eagle-brd/tests/boards/fusion`. What the reader takes from each one is
in [our notes on Fusion](../eagle/fusion.md). Every single field, with its note, is in
[Eagle boards to Circuit JSON](eagle-to-tscircuit.md).

## What our files carry

| Content | In the file | What we get from it |
|---|---|---|
| Outline and holes | Lines, arcs, and circles | The same |
| Thickness and layers | A thickness for each copper layer and each sheet between them | The same |
| Tracks | Lines and arcs, with width and net | The same |
| Vias | Drill, ring, net, and the layers they join | The same. A ring that the file does not give comes from the design rules |
| Pads of parts | In the library, with a place and a turn for each part | Pads on the board, with number and net |
| Pours | A boundary, a clearance, and settings, but no poured copper | The boundary and the settings, and copper that we compute |
| Parts | Designator, value, package, place, turn, side, and fields | The same |
| Silkscreen | Lines and texts | The same lines. Texts are in a stroke font of ours, with a note |
| Design rules | Named values | Those that we read. A note names the others |

## What is kept

| Content | In KiCad | In Circuit JSON |
|---|---|---|
| Outline | Lines and arcs | Lines; arcs become chords within 0.0001 mm, with a `geometry.approximated` note |
| Holes without copper | A pad of the hole's own size, without copper | A `pcb_hole`, which our reader gives back as a cutout |
| Thickness and copper layers | Kept | Kept. The sheets of the stack and the names of the layers get notes |
| Tracks | Lines and arcs | Lines; arcs become chords, with a note |
| Vias | Place, drill, ring, net, and layers | The same. Mask settings get a note |
| Pads | Number, net, shape, size, turn, and drill | The same. A through pad with smaller rings inside comes back with one more pad on each inner layer |
| Pours | A zone with its settings, and our computed copper | Our computed copper with its net. The boundary and each setting get a note |
| Parts | Designator, footprint name, value, place, turn, and side | The same |
| Part fields | Kept | The part number of the maker is kept. A note names each other field |
| Silkscreen | Lines and texts | The same, but in the font of Circuit JSON, with notes |
| Design rules | A note for each rule | A note for each rule |

## Numbers that are not in `expected.json`

- **Library lengths are multiplied by 0.0254.** Fusion saved the pads of our scripted library this
  much smaller. [Our notes on Fusion](../eagle/fusion.md) have the evidence.
- **A board with four copper layers is 1.5225 mm thick, not 1.505 mm.** The file saves 0.035 mm for
  one inner copper layer that we designed with 0.0175 mm.
- **One via of `f13-via-rings` has a ring as wide as its hole.** The file saves a ring of 0.254 mm
  around a hole of 0.508 mm. This number is our choice. It proves nothing about Fusion.

## The second trip

What comes back is converted again: a board from Circuit JSON goes on to KiCad, and a board from
KiCad goes on to Circuit JSON and to KiCad a second time. The same checks hold for the second trip.
A KiCad board that is written again must say the same as the first one, or a note must name what
differs: also part fields, locks, groups, mask and paste settings, zone settings, stack sheets, and
drawings on other layers (`crates/dutchman-electronics/tests/support/board_difference.rs`). Our
Altium boards go through the same checks (`altium_neutral_round_trip.rs` in the same `tests` folder).
Some differences are no loss and have no note: an empty part field, KiCad's own spelling of
`Datasheet` and `Description`, and Circuit JSON's one name for the maker's part number.

## What our files do not show

These are outside of what we promise, because no Fusion board of ours has them:

- **Pads inside a pour of their own net.** We join them solidly, and a note says so.
- **Hatched pours.** We fill them solid, with a note.
- **Buried vias that join two inner layers.** Our boards have through and blind vias.
- **Locked parts, dimensions, and drawings on documentation layers.** Boards written by hand in
  `crates/eagle-brd/tests` cover them, not files that Fusion saved.
- **Keepouts and the rules between net classes.** We do not read them. A note says so.
