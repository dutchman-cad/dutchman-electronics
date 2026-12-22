# Checking our KiCad boards with KiCad

Our round-trip tests read a written KiCad board back with our own reader. Two matching
mistakes, one in the writer and one in the reader, would pass such a test. So we also give the
written boards to KiCad itself and compare what it says with the neutral document.
We run the published KiCad 10.0.9 container as a program; we never read KiCad's source code.

## Run it

The `test` job of `.github/workflows/ci.yml` runs the check, so a pull request that writes a
board KiCad cannot open cannot merge. It runs on `main` and on every pull request that touches
the board format, the adapter, the board model, the Altium reader, or the check. It converts
every Altium test board, shows the table in the job summary, and keeps the table, the JSON, and
the converted boards as the `written-boards` artifact. By hand, with Podman:

```sh
cargo build -p board-neutral --example board_to_targets
mkdir -p output/converted
find crates/altium-pcbdoc/tests/boards -name '*.PcbDoc' \
  -exec target/debug/examples/board_to_targets {} output/converted \;
podman run --rm --network none --user 0 -v "$PWD/scripts:/scripts:ro,z" -v "$PWD/output:/output:Z" \
  docker.io/kicad/kicad@sha256:95b9db852c7025111dcbe2cd774e2a102522fad71d74c0257807368513180793 \
  python3 /scripts/kicad_acceptance.py /output/converted /output
```

A board that a project file (`.PrjPcb`) in its folder lists is converted with that project's
assembly variants. For each board the example writes `NAME.kicad_pcb`, `NAME.circuit.json`, `NAME.neutral.json`,
`NAME.source.json`, and `NAME.notes.json`. The notes file lists the notes of reading and adapting the source
(`document`), of the KiCad writer (`kicad`), and of the Circuit JSON writer (`circuit_json`).

## What each column compares

| Column | What KiCad prints | Compared with the neutral document |
|---|---|---|
| loads | `pcb drc --format json` | KiCad must read the file and write its report. Rule violations are counted in the JSON; they are not failures |
| nets | `pcb export ipcd356` | One record per pad and via: position, net, reference, and pin |
| stackup | The job file of `pcb export gerbers` | Board thickness, number of copper layers, and the order, names, and thicknesses of copper, dielectric, and solder mask |
| drills | `pcb export drill --format excellon` | Every hole: position, diameter, slot ends, and plating |
| zones | Its own saved copy, `pcb drc --refill-zones --save-board` | Number of copper zones and the net of each, and [every copper region](#copper-regions). A file without either needs no saved copy |
| notes | Nothing | Number of notes from reading and from writing |

Lengths must agree within 0.001 mm. The netlist counts in steps of 0.0001 inch, so its positions
must agree within one step, 0.00254 mm.

## What a cell says

- `right`: everything we compared agrees. The table on top also counts the cells that are right
  only because the board has nothing to compare.
- `wrong: ...`: a difference no loss note explains, with numbers. The table shows the first three;
  the JSON has all of them. When KiCad cannot load a board, its other cells are `wrong` because
  nothing could be measured.
- `noted: ...`: every difference has a KiCad writer note at the path of that object, or of a field
  in question. It is a declared loss, so it is never `right`.
- `not written`: the document has a stackup, and the file has none; or it has zones or copper
  regions, and the file has neither a zone nor a filled shape on copper.

The writer also puts one note on every nonempty collection of a board, such as
`/boards/board/vias`, whatever happened to its members. That note names no object, so it explains
no single difference. A pad on no net is written without a net, and the cell is `right` when
KiCad agrees. A pad whose net is unknown in the source is written the same way. That is not the
same statement, so the cell is `noted`, not `right`.

The check fails only when KiCad cannot load a board (exit code 1) or when the check itself breaks
(exit code 2), for example on a line it does not know. Wrong cells are results.

## Copper regions

An Altium pour, plane, fill, or region is final copper. We write it as a filled shape and not as
a [zone](kicad-writer.md#copper-regions-zones-and-keepouts), so KiCad never fills it again. The
file then has no zone, and that is not a loss.

We compare every piece of every region with the filled polygons and circles on copper that KiCad
saved: layer, net, area, place, and size. Every corner of the document must also be a corner in KiCad's
copy. KiCad's outline may have more corners, where a bridge to a hole starts. Lengths must agree
within 0.001 mm and areas within 0.001 mm², plus the length of the outline times one step of
KiCad's grid, 0.000001 mm. On our test boards no area differs by more than 0.0001 mm².

Thirteen of our Altium boards have copper regions, 62 in all with 741 holes. KiCad 10.0.9 saved
each of them with the right layer, net, and outline. Filled drawings on copper are written in the same
form. We do not compare drawings, so on a layer that has one we report no extra shape.

## The netlist fields we read

We have no public description of IPC-D-356 that we may use, so we read only the fields below.
We found each by exporting our own boards with KiCad 10.0.9 and comparing the lines with
the numbers we had written down. Columns count from 1.

| Field | Columns | Evidence |
|---|---|---|
| Record code | 1 to 3 | `317` for a via or a plated pad, `327` for a surface pad, `367` for an unplated hole, and `307` followed by `027` for a blind or buried via (`k10-all-features`) |
| Net name | 4 to 17 | `GND` on the via of `k10-one-track-arc-via`; `N/C` on pads without a net (`k10-all-features`) |
| Reference | 21 to 26 | `J1`, `U1`, and `R1` of `k10-all-features`; `VIA` for a via. A longer reference is cut |
| Pin | 28 to 31 | Pads 1 to 9 of U1 on `k10-all-features`. A longer pin is cut, and an unplated hole has none |
| X and Y | 43 to 49 and 51 to 57 | `X+055118Y-047244` for the via at page position (140, 120) mm: steps of 0.0001 inch, Y up. We accept only files that say `UNITS CUST 0`, as these do |

A small board with one via per name showed how net names are printed. They are in upper case, and
a space or a letter outside ASCII becomes `?`. A name of more than 14 characters
is replaced by `M0000`, `M0001`, and so on, and a line `P  NNAMEM0000 NAME` gives it in full.
We change the neutral name the same way before we compare, so two nets that differ only in
upper and lower case look the same here. We read no other column.

For drill files and the job file we follow [the Gerber sources page](../gerber-sources.md).

## What this does not check

- Track, graphic, text, and pad shapes, the saved fill of a zone, and the layers a via or drill
  connects.
- Copper layers of a board whose stackup is not written: the cell is `not written`.
- KiCad's own edit and save of our boards. The Circuit JSON output has
  [its own comparison](circuit-json-acceptance.md).

## The same for Circuit JSON

[Comparing our Circuit JSON with its source](circuit-json-acceptance.md) says whether the written
files are the right boards.

The job also reads every written Circuit JSON file with `circuit-json`, the parser tscircuit
publishes (ISC license), pinned in `scripts/circuit-json-check`. CI alone uses it; nothing we ship
does. The job fails when the parser refuses an element. The parser drops a key it does not know
without a word, so the table names such keys; tscircuit's own exports have some, so they are no
failure. By hand, after the commands above:

```sh
npm ci --ignore-scripts --prefix scripts/circuit-json-check
node scripts/circuit-json-check/check.mjs output/converted
```
