# Hand-sized examples

Every file here is written by hand for the neutral format. They come from no board, no
application, and no customer. We release them under CC0-1.0, so anyone may copy them into their
own tests.

## Valid examples

| File | What it shows |
|---|---|
| `valid/tscircuit-envelope.json` | A straight 50 x 30 mm board, thickness 1.6 mm, with a component pad, a via, and a fixed-width trace; exact numbers in README.txt |
| `valid/minimal.json` | The smallest document: an envelope and a project, with every collection left out |
| `valid/outline-arcs.json` | A board edge of exact lines and arcs, a full-circle cutout traversed clockwise, and a second material island |
| `valid/curves.json` | Every curve family kept exact: line; circle; arc; ellipse; elliptical arc; quadratic Bézier; cubic Bézier; a rational spline; a trimmed and reversed use; and a joined path |
| `valid/tscircuit-envelope.json` | The objects the tscircuit writer supports, at hand-picked positions: a 50 by 30 mm board, R1 with a rectangular SMT pad and a circular plated pad, a through via, a straight top route, a circular cutout, an unplated hole, a silkscreen line, and a copper polygon |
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
