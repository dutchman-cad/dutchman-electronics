# Fritzing support

We read the board view of a Fritzing sketch: a `.fzz` file, which carries the parts that are not in Fritzing's own library, or a plain `.fz` file. The breadboard and schematic views are used only for the connections they state.

We learned the format from published sketches with open licenses ([sources](../fritzing/sources.md)). The [plan](../fritzing/plan.md) says which sketch shows each fact, and which facts are still to confirm. Our tests use two sketches that we wrote by hand. We have not compared a board with Fritzing's own Gerber export: No measured bound now.

**Pads of library parts are missing.** A sketch does not hold the drawings of the parts in Fritzing's library, and we never guess a pad. Such a part keeps its name, place, turn, and side, and a note counts them.

| Item | Label | What we do |
|---|---|---|
| Outline of a rectangular board | Read exactly | Width and height in millimeters |
| Outline of a board with a shape of its own | Approximated | Curves become short straight lines. Shapes inside the outline are read as cutouts, with a note |
| More than one board in a sketch | Noted and left out | The largest board is used. What lies on the others stays in its place |
| Traces | Read exactly | Both ends, width, and side |
| Curved traces | Noted and left out | No sketch that we have seen shows one. A trace with unknown data is drawn straight |
| Vias | Read exactly | Place, hole, and ring |
| Holes | Read exactly | Place and diameter, without plating. The ring is left out, with a note |
| Copper fills | Read exactly | The finished copper as saved, with its openings. The sketch names no net for it |
| Parts | Read exactly | Name, kind, place, turn, side, and data fields. The place is the upper left corner of the part's drawing |
| Pads of parts that the file carries | Read exactly | Round and rectangular pads, rings with their holes, and square frames around rings. Filled shapes with curves are approximated |
| Pads of library parts | Noted and left out | Not in the file |
| Pads that differ on the two sides, for a part on the bottom | Noted and left out | No sketch shows which side is which |
| Pads that are skewed, clipped, painted by a style sheet, with an opening that is not one round hole, or in a drawing without a unit | Noted and left out | The note gives the reason |
| Texts on the board | Approximated | Drawn in our own letters |
| Pictures on silkscreen or copper | Approximated | Filled areas and lines. Curves become short straight lines |
| Silkscreen drawings of parts that the file carries | Approximated | Lines, filled areas, and texts, for parts on the top. Texts are drawn in our own letters |
| Silkscreen drawings of parts on the bottom, and the printed names of all parts | Noted and left out | |
| Areas that keep copper out | Read exactly | Place, size, and side. They keep saved fills out; whether they also keep out traces, vias, or parts is not known. A package shows nothing for them, and a conversion keeps them |
| Shapes and texts beside the outline in a board's drawing | Noted and left out | No sketch shows whether they are printed |
| Copper on the top of a board that states one copper layer | Read exactly | A note counts it: the sketch contradicts itself |
| Data fields of parts | Read exactly | Up to 100 fields of a part, with 200 letters each. A note counts what is cut |
| Nets | Approximated | Made from the stated connections, with the names of net labels and voltages. A library part can join pins in a way that the file does not say, and a note counts those parts |
| Board thickness | Approximated | Not in the file: 1.6 mm is assumed, with a note |
| Solder mask and solder paste | Noted and left out | Not in the file |
| Net and part data of the breadboard and schematic views | Not read | |

The [reader coverage table](coverage.md) repeats this list for all formats:

| Neutral-model item | Status |
|---|---|
| Outline | read |
| Cutouts | read |
| Thickness | not in the format |
| Stack | not in the format |
| Track | read |
| TrackArc | noted |
| Via | read |
| Pad | read |
| PolygonPad | read |
| Region | read |
| Pours | read |
| Holes | read |
| Slots | noted |
| Mask | not in the format |
| Paste | not in the format |
| Silkscreen | read |
| Courtyards | not in the format |
| Components | read |
| Nets | read |
| Text | read |
| Dimensions | not in the format |

A `.fzz` file is refused when it is damaged, encrypted, holds more than one sketch, or unpacks to more than 256 MiB. A sketch without a board is refused, and so is one whose board shape comes from a library part. A single item with a bad number is left out and counted.
