# Hand-sized examples

Every file here is written by hand for the neutral format. They come from no board, no
application, and no customer. We release them under CC0-1.0, so anyone may copy them into their
own tests.

## Valid examples

| File | What it shows |
|---|---|
| `valid/tscircuit-envelope.json` | A straight 50 x 30 mm board, thickness 1.6 mm, with a component pad, a via, and a fixed-width trace; exact numbers in README.txt |
| `valid/four-layer-vias.json` | Four copper layers with blind and buried vias at (130, -115) and (135, -115), diameter 0.8, drill 0.4; a top microvia at (130, -150), diameter 0.5, drill 0.2; all on SIG, dimensions in millimeters |
| `valid/six-layer-board.json` | Six copper layers with two inner tracks; through, blind, and buried vias; a bottom microvia; and a plane; exact numbers below |
| `valid/copper-areas.json` | A plain zone, a zone with a hole, a copper region, and a keepout on a two-layer board; exact numbers below |
| `valid/minimal.json` | The smallest document: an envelope and a project, with every collection left out |
| `valid/outline-arcs.json` | A board edge of exact lines and arcs, a full-circle cutout traversed clockwise, and a second material island |
| `valid/curves.json` | Every curve family kept exact: line; circle; arc; ellipse; elliptical arc; quadratic Bézier; cubic Bézier; a rational spline; a trimmed and reversed use; and a joined path |
| `valid/tscircuit-envelope.json` | The objects the tscircuit writer supports, at hand-picked positions: a 50 by 30 mm board, R1 with a rectangular SMT pad and a circular plated pad, a through via, a straight top route, a circular cutout, an unplated hole, a silkscreen line, and a copper polygon |
| `valid/unknown-values.json` | What a source did not say stays unknown: no stack; an unknown body mode; an unknown via type and span; an unknown drill span and plating; an unknown fill validity; an unresolved text expression; a font named without its file; a linked resource; and an unmapped layer |
| `valid/project-rules.json` | Net classes, a differential pair, board rules, and project attributes; exact numbers below |
| `valid/two-layer-board.json` | One small board that uses every object family: layers; stack; appearance; nets; net classes; a differential pair; rules; footprints with every pad shape; drills and a back-drill; components with placement transforms and 3D models; variants; groups; routes; vias; a zone with a saved fill; a copper region; keepouts; text; graphics; a frame; a table; a barcode; a dimension; free bodies; resources; a source-fidelity record; an extension; and a note |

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

## Feature examples

`feature-cases.json` has the same form, without `expect`. Each case adds one feature to a valid
example and stays valid, so every part of the writers has a small document to start from. The
fuzz target `neutral_document` uses them.

| Case | What it adds |
|---|---|
| `part-fields` | A value, properties, assembly marks, a lock, a schematic link, and a net tie |
| `component-classes` | Two component classes that share a part, and a group in a group |
| `dimensions` | The records of an aligned dimension and a center mark, beside the lines and text that show them |
| `layer-stack` | Solder mask, two dielectric sheets that touch, colors, finish, and what is asked of the board maker |
| `mask-and-paste-margins` | Margins that the board, the footprint, or the pad states, paste turned off, and tented vias |
| `models-of-no-part` | A STEP model on a part, two that belong to no part, one of them hidden, and a pad of no part |
| `zones-without-a-fill` | A zone on one layer and a hatched one with a hole on two, both without a saved fill |
| `pairs-and-class-rules` | Three differential pairs, net classes with an order, rules for a class or a net, and a KiCad project's own minimums and severities |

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

### Copper areas

We release `valid/copper-areas.json` under CC0 1.0. The board is a 50 by 30 mm
rectangle with one corner at (0, 0), 1.6 mm thick, with two copper layers. All
contours are straight lines, in millimeters:

- Zone `plain`: bottom copper, net GND, (5, 5) to (45, 25), 800 mm2.
- Zone `with_hole`: top copper, net SIG, (5, 5) to (25, 25) with a hole
  (10, 10) to (20, 20), 400 - 100 = 300 mm2.
- Both zones: clearance 0.5, minimum width 0.25, thermal relief with gap 0.5 and
  spoke width 0.5, solid. Each saved fill is current and equals the boundary.
  Priority and island removal are unknown.
- Copper region `ell`: top copper, no net, corners (30, 5), (40, 5), (40, 8),
  (33, 8), (33, 12), and (30, 12), 42 mm2.
- Keepout `quiet`: top copper, (30, 18) to (36, 24), 36 mm2. It prohibits tracks,
  vias, and pours.

### Six copper layers

We release `valid/six-layer-board.json` under CC0 1.0. The board is a 40 by 30 mm
rectangle with one corner at (0, 0), 1.6 mm thick. All numbers are millimeters.
The layer IDs are not in physical order when sorted, so only the strata tell the order:

| Copper layer, top to bottom | Thickness | Dielectric below | Depth of its top below the laminate's top |
|---|---|---|---|
| `top_cu` | 0.035 | 0.1 | -0.035 |
| `gnd` | 0.0175 | 0.4 | 0.1 |
| `sig_a` | 0.0175 | 0.46 | 0.5175 |
| `sig_b` | 0.0175 | 0.4 | 0.995 |
| `pwr` | 0.0175 | 0.1 | 1.4125 |
| `bot_cu` | 0.035 | none | 1.53 |

- Route `inner_signal`: `sig_b`, net SIG, (5, 12) to (35, 12), width 0.25.
- Route `inner_power`: `pwr`, net VCC, (5, 16) to (5, 22), width 0.4.
- Via `through`: (10, 25), net GND, diameter 0.8, drill 0.4, all six layers.
- Via `blind`: (15, 25), net SIG, diameter 0.8, drill 0.4, `top_cu` to `sig_a`.
- Via `buried`: (20, 25), net GND, diameter 0.8, drill 0.4, `gnd` to `pwr`.
- Via `micro`: (25, 25), net VCC, diameter 0.5, drill 0.2, `pwr` to `bot_cu`.
- Zone `plane`: `gnd`, net GND, (5, 2) to (35, 8), 180 mm2, clearance 0.5, minimum
  width 0.25, thermal relief with gap 0.5 and spoke width 0.5, solid. The saved fill
  is current and equals the boundary.

### Project rules

We release `valid/project-rules.json` under CC0 1.0. The board is a 40 by 20 mm
rectangle with one corner at (0, 0). All lengths are in millimeters:

- Project attributes: PCB_NUMBER is `DN-0200`, and BOARD_ID is `${PCB_NUMBER}-A`.
- Net class Default, for GND: clearance 0.2, track width 0.25, via 0.6, drill 0.3.
- Net class USB, for USB_P and USB_N: clearance 0.15, track width 0.2, via 0.5,
  drill 0.25, pair width 0.18, pair gap 0.16. Net SPARE is in no class.
- Differential pair USB: positive net USB_P, negative net USB_N.
- Rules for everything: clearance 0.15, track width 0.15, via 0.5 with drill 0.25,
  and one expression of another program. The rule for class USB has gap 0.16,
  width 0.18, and largest skew 0.5.
