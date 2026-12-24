# Gerber sets end to end

We take every Gerber test set of ours that has an outline through the neutral document, write it
as a KiCad board and as Circuit JSON, and read both files back
(`crates/dutchman-electronics/tests/gerber_neutral_round_trip.rs`). Each object must come back
within 0.001 mm, or a note must name it. Nothing may come back that the set does not have.

A Gerber set is a picture of each layer and a list of holes. It does not say what a shape is for,
so much of what a design file holds is not there to be kept.

## What a set can carry

| Content | In the set | What we get from it |
|---|---|---|
| Outline and cutouts | The profile file | Lines and arcs |
| Thickness | Only the job file | The thickness, or none. Without a job file our reader places the copper as in a board of 1.6 mm |
| Copper | One file for each layer | A filled shape for each flash, stroke, and region. A track is a stroke like any other, so it is not a track anymore |
| Holes | Excellon drill files | Place, size, plating, and the layers a hole joins |
| Vias | When a drill tool or a flash says so, when a plain round land is not opened by the mask, or when a hole stops inside the board | Place, drill, and span. The via is as wide as its lands when every layer it joins flashes the same circle; otherwise the lands are filled shapes and it is as wide as its drill |
| Net names | Only when the file has net attributes | A net on shapes, pads, and holes |
| Parts | Only when the set has component layers | Designator, footprint name, value, place, turn, and side |
| Through-hole pads | Flashes on both outer layers at a plated through hole | Pads with the shape of each face |
| Pads of parts | Only when the copper names the part and the pad, and every pad of that part is a flash that can be taken whole | Pads with their number and outline. All others stay filled shapes |
| Silkscreen and solder mask | One file for each side | Filled shapes |
| Texts, zones, variants, and design rules | Never. Texts and zones are only drawn | Nothing |
| Via filling, capping, plugging, and covering | Not in our sets | A note |

## What is kept

| Gerber content | In KiCad | In Circuit JSON |
|---|---|---|
| Outline and cutouts | Lines and arcs | Lines; arcs become chords within 0.0001 mm, with a `geometry.approximated` note. Round cutouts stay exact |
| Thickness | Kept. When the set gives none, the file gives none either | Kept. When the set gives none, the distance between the outer copper faces, with a `source.recovery_applied` note |
| Copper shapes | Kept on every layer. Holes join the edge through zero-width bridges. The net is kept | Kept on every layer, with exact holes and the net |
| Vias | Through, blind, and buried | The same |
| Unplated round holes and slots | Each is a pad of the hole's own size, without copper | Each is a `pcb_hole`, which our reader gives back as a cutout |
| Plated holes that no via and no pad takes | Each is a pad of the hole's own size, without a ring. **A square one is left out, with a note** | Each is a plated hole with a pad of the hole's own size, with a note. The copper around them is kept. **A square one is left out, with a note** |
| Surface pads of parts | Kept with number, net, and outline | Kept with number, net, and outline. The arcs of a drawn pad become chords, with a note |
| Parts | Designator, footprint name, value, place, turn, and side | The same. A footprint name of more than 256 bytes gets a note |
| Holes without a part | Each comes back without one. In KiCad, a footprint marked as no part holds it | Each comes back without one, and no part is written |
| Silkscreen | Kept as filled shapes | Filled rectangles at any turn and whole circles are kept. Every other shape is left out, each with a note |
| Solder mask openings | Kept as filled shapes | A note for each |

`convert` also keeps the solder paste (on the pads whose own shape an opening is, else as filled
shapes), the assembly and fabrication drawings, and the part data fields of the component layers
(`crates/dutchman-electronics/tests/gerber_design_convert.rs`).

## The second trip

What comes back is converted again: a board from Circuit JSON goes on to KiCad, and a board from
KiCad goes on to Circuit JSON and to KiCad a second time. The same checks hold for the second trip.
A KiCad board that is written again must say the same as the first one, or a note must name what
differs: also part fields, locks, groups, mask and paste settings, zone settings, stack sheets, and
drawings on other layers (`crates/dutchman-electronics/tests/support/board_difference.rs`).

## The plated holes

A drill file gives a hole and its plating, not the pad around it. That pad is a shape on a
copper layer. A flash centered on a plated through hole, on both outer layers, is its land, and
the reader makes them one through-hole pad. For every other hole we do not guess which shape
belongs to it, and the neutral document says that the hole has no copper of its own.

Both writers get such a hole as a pad that is exactly as wide as the hole, so it is only the
wall. A square hole has no form in either and is left out, with a note.

| Set | Plated holes without a pad or a via |
|---|---|
| `altium-all-features` | None: 51 vias and 11 through-hole pads |
| `kicad-all-features` and `kicad-all-features-plain` | None |
| `kicad-oval-drills`, with drilled or routed slots | The three slots whose pads' copper is set off from the hole |
| `k10-via-fill` | None |
