# Comparing our Circuit JSON with its source

A Circuit JSON file that tscircuit's parser accepts can still be the wrong board: a pad on the wrong
net, or a hole that is not there. So we compare every file we write with the board it came from.
[The KiCad check](kicad-acceptance.md) does the same for our KiCad boards.

The comparison is `scripts/circuit_json_acceptance.py`, in Python's standard library. It reads the
elements straight from the JSON, matches them by position, never by their IDs, and shares no code
with the writer. A mistake in the writer therefore cannot hide itself.

## Run it

The `test` job of `.github/workflows/ci.yml` runs the check after it converts the boards. It shows the
table in the job summary and keeps it in the `written-boards` artifact. By hand:

```sh
cargo build -p board-neutral --example board_to_targets
mkdir -p output/altium
find crates/altium-pcbdoc/tests/boards -name '*.PcbDoc' \
  -exec target/debug/examples/board_to_targets {} output/altium \;
python3 scripts/circuit_json_acceptance.py output output/altium
```

| Boards | The source we compare with |
|---|---|
| Every Altium, KiCad, and Fusion test board | `NAME.source.json`: the board as our reader read it, before the neutral document |
| Four examples from `board-format/examples/valid` | The example itself, which is written by hand |

The source board is what our reader understood. A mistake in a reader is in both files, so this check
does not see it. The tests of each reader compare it with the numbers in the board's README.txt.

## What each column compares

| Column | Compared |
|---|---|
| nets | For each pad and via: its net, its part, and its number. Pads and vias on one net in the source must be on one `source_net`, not on two of the same name |
| drills | For each hole: its place, its size, its turn, whether it is plated, and its first and last layer |
| pads | For each pad on each layer, and for the ring of each via: place, shape, size, corner radius, turn, and layers |
| areas | For each net on each layer: the area that only one of the two files covers. Text on copper is looked for by its place |
| outline | The edge of the board, its width, height, center, and thickness, the number of copper layers, and every cutout |

Lengths must agree within 0.001 mm. We draw arcs as chords at most 0.0001 mm off, and allow twice
that more where we compare drawn edges. An edge of a copper area may move by 0.001 mm, so two areas
may differ by the length of the edges times 0.001 mm. The area is not only a total: copper that moved
counts as missing in one place and as extra in the other.

## What a cell says

- `right`: everything we compared agrees.
- `noted: ...`: the file is different, and a note says exactly that. It is a declared loss.
- `wrong: ...`: a difference without such a note.
- `nothing to compare`: neither file has anything for this column.

A note names the smallest thing that was lost, and a written object can have notes on its fields. So we
read a note narrowly:

| Difference | The note that explains it |
|---|---|
| An object is missing | One at the path of the object |
| One copper layer of a pad is missing | The same, or one at that layer of its padstack |
| A net is unknown in the source and absent in the file | One at the net of that pad, via, or area |
| A pad or via lists a layer where it has no ring | One at its `padstack/layers`. It never explains a layer that is left out |
| The part or the number of a pad | One at its `owner` or `number` |
| Text on copper became plain areas | One at the text |
| The thickness | One at `stackup/nominal_thickness` |
| A wrong net, size, place, or turn | None. It is always wrong |

## Known differences

`scripts/circuit-json-known.json` lists the wrong cells we know and have not fixed yet. Each entry has
a `board`, a `column`, the `difference` as the table prints it, and a `reason`. The job fails when it
finds a difference that is not on the list, and also when one on the list is gone, so the list
stays true. It is empty now.

Exit codes: 0 when there is no new difference and no listed one is gone, 1 otherwise, and 2 when the
check itself broke, for example on a shape it does not know.

## The fields we read

All come from the definitions in [third_party/circuit-json](../../third_party/circuit-json/README.md), in
the files named here.

| What we read | Where it says so |
|---|---|
| The net of a pad | Documented: `pcb/pcb_port.ts` line 13, `source_port_id: z.string(),`; `source/source_trace.ts` line 21, `connected_source_port_ids: z.array(z.string()),`, and line 22, `connected_source_net_ids: z.array(z.string()),` |
| The net of a via | Documented: `pcb/pcb_via.ts` line 31, `source_net_id: z.string().min(1).optional(),`, and line 30, `source_trace_id: z.string().optional(),`. Both must name the same net |
| The net of an area | Documented: `pcb/pcb_copper_pour.ts` line 15, `source_net_id: z.string().optional(),` |
| The part of a pad | Documented: `pcb/pcb_component.ts` line 39, `source_component_id: z.string(),` |
| The number of a pad | Documented: `pcb/pcb_smtpad.ts` line 17, `port_hints: z.array(z.string()).optional(),`. We take the first |
| The span of a via | Documented: `pcb/pcb_via.ts` line 19, `topmost_drill_layer: layer_ref.optional(),` |
| Rings of an area | Documented: `pcb/properties/brep.ts` line 39, `The outer boundary of the shape. Vertices must be in clockwise order.`, and line 43, `Inner boundaries (holes). Vertices must be in counter-clockwise order.` We check the direction |
| A polygon is closed | Documented: `pcb/pcb_copper_pour.ts` line 80, `The polygon should be closed (the last point implicitly connects to the first).` |

The definitions name `bulge` and do not say what it means. We read it as [the writer](tscircuit-writer.md)
and our reader do, so this check cannot confirm that meaning.

## What this does not check

- Silkscreen, solder paste, and the letters of text on copper. We only check that the letters
  are near the place of their text.
- The place and turn of parts, and the generated names of ports.
- Whether tscircuit draws the elements as we understand them.

## Track comparison envelope

We additionally compare `NAME.source.json` copper lines and circular arcs against
wire edges of `pcb_trace`, by layer, net name, width, and position. We consume
edges once, so identical tracks require identical multiplicity. Via route points
split incoming and outgoing layers. Unsupported route point kinds refuse the
check instead of silently disappearing. Neutral routes support fixed widths and untrimmed lines and circular arcs.
Other route curves and trimmed uses refuse comparison.
Silkscreen and paste remain unchecked.

We bucket endpoints by layer and 0.001 mm cells before matching. Circular arcs
are sampled with 0.0001 mm sagitta. Each written chord's ends and midpoint must
follow that open path within 0.0011 mm. A missing track needs a note at its exact
object path; a width, layer, or position difference cannot use that note.

| Fields | Vendored evidence (Measured: repository source) |
|---|---|
| Trace linkage and route | `third_party/circuit-json/src/pcb/pcb_trace.ts`, line 88: `source_trace_id: z.string().optional(),`; line 103: `route: z.array(pcb_trace_route_point).superRefine((route, ctx) => {` |
| Wire geometry | Same file, lines 11–14: `route_type: z.literal("wire"),`, `x: distance,`, `y: distance,`, `width: distance,`; line 22: `layer: layer_ref,` |
| Via transition | Same file, line 54: `route_type: z.literal("via"),`; lines 63–64: `from_layer: layer_ref,`, `to_layer: layer_ref,` |

The hand-written comparison test records two 3 mm segments with 0.5 mm width
and a quarter circle of radius 3 mm. We test missing, extra, duplicated, moved,
wrong-layer, wrong-width, wrong-net, and coarse-chord output independently.
