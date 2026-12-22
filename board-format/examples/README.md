# Hand-sized examples

Every file here is written by hand for the neutral format. They come from no board, no
application, and no customer. We release them under CC0-1.0, so anyone may copy them into their
own tests.

## Valid examples

| File | What it shows |
|---|---|
| `valid/tscircuit-envelope.json` | A straight 50 x 30 mm board, thickness 1.6 mm, with a component pad, a via, and a fixed-width trace; exact numbers in README.txt |
| `valid/four-layer-vias.json` | Four copper layers with blind and buried vias at (130, -115) and (135, -115), diameter 0.8, drill 0.4; a top microvia at (130, -150), diameter 0.5, drill 0.2; all on SIG, dimensions in millimeters |
| `valid/minimal.json` | The smallest document: an envelope and a project, with every collection left out |
| `valid/outline-arcs.json` | A board edge of exact lines and arcs, a full-circle cutout traversed clockwise, and a second material island |
| `valid/curves.json` | Every curve family kept exact: line; circle; arc; ellipse; elliptical arc; quadratic Bézier; cubic Bézier; a rational spline; a trimmed and reversed use; and a joined path |
| `valid/tscircuit-envelope.json` | The objects the tscircuit writer supports, at hand-picked positions: a 50 by 30 mm board, R1 with a rectangular SMT pad and a circular plated pad, a through via, a straight top route, a circular cutout, an unplated hole, a silkscreen line, and a copper polygon |
| `valid/schematic-two-resistors.json` | A schematic linked to its board: one sheet, one symbol definition, two resistors, three nets, wires, a junction, and labels; the board has two footprints with matching pads and nets; exact numbers below |
| `valid/unknown-values.json` | What a source did not say stays unknown: no stack; an unknown body mode; an unknown via type and span; an unknown drill span and plating; an unknown fill validity; an unresolved text expression; a linked resource; and an unmapped layer |
| `valid/two-layer-board.json` | One small board that uses every object family: layers; stack; appearance; nets; rules; footprints with every pad shape; drills and a back-drill; components with placement transforms and 3D models; variants; groups; routes; vias; a zone with a saved fill; a copper region; keepouts; text; graphics; a frame; a table; a barcode; a dimension; free bodies; resources; a source-fidelity record; an extension; and a note |

Every valid example decodes, has no findings, writes back equal, and writes the same canonical
bytes again.

## Invalid examples

`invalid-cases.json` is a list of invalid documents, each written as a small edit of a valid
example so the one thing that is wrong stands out:

```json
{ "name": "route-net-missing", "family": "nets", "expect": "ref.missing", "base": "two-layer-board",
  "ops": [ { "op": "replace", "path": "/boards/b1/routes/r1/net", "value": { "state": "net", "id": "nope" } } ] }
```

`ops` are `add`, `replace`, and `remove` on JSON pointers, applied to the base example. Each
resulting document has the right shape (the schema accepts it and it decodes), and the validator
reports the finding code named in `expect`. Together the cases name every finding code that a
JSON document can reach, in every object family. The few that need a value JSON cannot carry
(not a number) or are refused while decoding (an unsupported version) are tested in code.

## The tscircuit writer example

The numbers the writer tests check in `valid/tscircuit-envelope.json`: the polygon is a 50 x 30 mm rectangle centered at (0, 0), thickness 1.6 mm. R1 is at (-12, 0), top side, with a 1 x 0.8 mm rectangular pad at local (1, 0). The pad's board position is (-11, 0). The through via is at (0, 8), outer diameter 0.6 mm, drill diameter 0.3 mm. The top route goes from (-11, 0) to (11, 0), width 0.15 mm. All rotations are zero degrees. The circular cutout is centered at (10, 0), radius 2 mm. The unplated mounting hole is at (-20, 0), diameter 3 mm. A circular plated pad is at local (3, 0), board (-9, 0), outer diameter 0.6 mm, drill 0.3 mm. The top silkscreen line is from (-5, -10) to (5, -10), width 0.1 mm. The copper polygon corners are (15, 5), (20, 5), (20, 10), and (15, 10).

### Circuit JSON shape extension

We constructed `valid/tscircuit-shapes.json` from `tscircuit-envelope.json` with
these additional local pads, all at Y = 3 mm: a 2 by 1 mm rounded rectangle
(radius 0.2 mm) at X = 8 mm, a triangle at X = 10 mm with vertices
(-1, -1), (1, -1), and (0, 1) mm, a 2 by 1 mm rectangular plated pad
at X = 12 mm with a 0.3 mm round hole, and a 3 by 1.5 mm oval plated pad
at X = 14 mm with a 2 by 0.5 mm slot along X. The component translates
X by -12 mm, so the board pad centers are -4, -2, 0, and 2 mm.
A top trace of width 0.2 mm follows a 270 degree counterclockwise arc
about (0, 0), radius 5 mm, from (5, 0) to (0, -5).
We use the same CC0 dedication as the other original examples.

### Circuit JSON connectivity and annotations

We release `valid/tscircuit-connectivity.json` under CC0 1.0. We use the
envelope board's dimensions, pads, route, and via, assigning them to SIGNAL.
Nine labels have anchors in reading order, at (0 through 8, 4) mm, height
1 mm; the last label is copper. The silk circle is centered at (3, 6) mm
with radius 2 mm. The unfilled silk rectangle follows the 50 by 30 mm
boundary, centered at (0, 0); the additional path follows its first two edges.
All strokes are 0.1 mm. The explicit original font and bold style test loss.

## The schematic example

`valid/schematic-two-resistors.json` is CC0 1.0 like the other examples. It connects
IN - R1 - MID - R2 - OUT. All lengths are millimeters.

The one symbol, `resistor`, has pin 1 at local (-5, 0) and pin 2 at local (5, 0).

| Symbol | Value | Sheet position | Rotation | Pin 1 | Pin 2 |
|---|---|---|---|---|---|
| R1 | 10k | (50, 100) | 0 degrees | (45, 100), IN | (55, 100), MID |
| R2 | 4k7 | (70, 95) | 270 degrees | (70, 100), MID | (70, 90), OUT |

| Net | Wires | Label |
|---|---|---|
| IN | (35, 100) to (45, 100) | "IN" at (35, 100) |
| MID | (55, 100) to (70, 100), and (62, 100) to (62, 108), with a junction at (62, 100) | "MID" at (62, 108), 90 degrees |
| OUT | (70, 90) to (70, 80) to (85, 80) | "OUT" at (85, 80) |

The board is 20 by 10 mm with its lower left corner at (0, 0), thickness 1.6 mm. Both parts are
on the top side, not rotated.

| Component | Position | Pads (width by height) | Pad 1 | Pad 2 |
|---|---|---|---|---|
| R1 | (6, 5) | 0.8 by 0.9 | (5.2, 5), IN | (6.8, 5), MID |
| R2 | (14, 5) | 0.5 by 0.6 | (13.5, 5), MID | (14.5, 5), OUT |

A top track of width 0.25 mm joins the MID pads, from (6.8, 5) to (13.5, 5).
