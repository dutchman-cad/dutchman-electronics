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
| Vias | Only when a drill tool says so, or when a hole stops inside the board | Place, drill, and span. The ring is a filled shape of the copper layer, so the via is as wide as its drill |
| Net names | Only when the file has net attributes | A net on shapes, pads, and holes |
| Parts | Only when the set has component layers | Designator, footprint name, value, place, turn, and side |
| Pads of parts | Only when the copper names the part and the pad, and every pad of that part on the layer is a surface pad | Pads with their number and outline. All others stay filled shapes |
| Silkscreen and solder mask | One file for each side | Filled shapes |
| Texts, zones, variants, and design rules | Never. Texts and zones are only drawn | Nothing |
| Via filling, capping, plugging, and covering | Not in our sets | A note |

## What is kept

| Gerber content | In KiCad | In Circuit JSON |
|---|---|---|
| Outline and cutouts | Lines and arcs | Lines; arcs become chords within 0.0001 mm, with a `geometry.approximated` note. Round cutouts stay exact |
| Thickness | Kept. When the set gives none, the file gives none either | Kept. When the set gives none, the distance between the outer copper faces, with a `source.recovery_applied` note |
| Copper shapes | Kept on every layer. Holes join the edge through zero-width bridges. Our KiCad reader does not read the net back | Kept on every layer, with exact holes and the net |
| Vias | Through, blind, and buried | The same |
| Unplated round holes and slots | Each is a pad of the hole's own size, without copper | Each is a `pcb_hole`, which our reader gives back as a cutout |
| Plated holes that no via and no pad takes | **Left out, with a note at each.** The copper around them is kept | Each is a plated hole with a pad of the hole's own size, with a note. The copper around them is kept. **A square one is left out, with a note** |
| Surface pads of parts | Kept with number, net, and outline | Kept with number, net, and outline. The arcs of a drawn pad become chords, with a note |
| Parts | Designator, footprint name, value, place, turn, and side | Designator, place, turn, and side. The footprint name and the value get notes |
| Holes without a part | Each comes back without one. In KiCad, a footprint marked as no part holds it | Each comes back without one, and no part is written |
| Silkscreen | Kept as filled shapes | Filled rectangles at any turn and whole circles are kept. Every other shape is left out, each with a note |
| Solder mask openings | Kept as filled shapes | A note for each |

## The plated holes

A drill file gives a hole and its plating, not the pad around it. That pad is only a shape on a
copper layer, and we do not guess which shape belongs to which hole. So the neutral document says
that the hole has no copper of its own.

In Circuit JSON a plated hole has a pad. We write one that is exactly as wide as the hole, so it is
only the wall. That needs no guess about the shapes around it, and the hole is not missing from the
board. A note at the pad's `padstack/layers` says so. A square hole has no form there and is left
out.

None of our KiCad boards has a plated hole without copper, so there the hole is left out, and a note
names it.

| Set | Plated holes without a pad |
|---|---|
| `altium-all-features` | All 62: 59 round, two slots, and one square. Altium's drill files do not say which holes are vias |
| `kicad-all-features` and `kicad-all-features-plain` | The three 0.8 mm component holes |
| `kicad-oval-drills`, with drilled or routed slots | The eight plated slots |
| `k10-via-fill` | None |
