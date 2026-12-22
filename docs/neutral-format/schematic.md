# Schematics

This page describes the smallest useful schematic in the [neutral format](README.md): sheets,
symbols with pins, wires, junctions, labels, and electrical nets, with links to the board. It is
the first step of milestone 7 in [the plan](plan.md). The types and the validator exist in
[`schematic.rs`](../../board-format/crates/dutchman-board-model/src/schematic.rs). No reader
fills them yet. The [KiCad schematic writer](kicad-schematic-writer.md) writes one sheet. The
KiCad board writer and the Circuit JSON writer report a schematic as `target.feature_dropped` at
`/schematics`, and strict mode refuses it.

## Where it lives

A document has an optional `schematics` map, by schematic ID. It is left out when it is empty,
unlike the older collections, so every file without a schematic stays valid and keeps the same
canonical bytes. A schematic may name the one board it describes. It may also stand alone, and a
missing schematic never prevents board conversion.

```text
Schematic
  board            the board it describes, optional
  symbols          definitions: pins with a name, a number, and a local position
  sheets           an ordered list
    occurrences    placed symbols: reference, value, placement, component, pads by pin
    wires          points in order, net
    junctions      position, net
    labels         text, position, rotation, net
  nets             name, connected pins, board net
```

## Units and placement

Sheet coordinates and symbol-local coordinates are millimeters, Y up. Angles are degrees,
counterclockwise. For a local point, the mirror `(x, y) -> (-x, y)` applies first, then the
rotation, then the translation. Sheets have no side and no Z, so a symbol does not use the
board's placement type. A pin's position is the point where a wire attaches.

## Nets come from pins, not from the drawing

A net's pin list states the electrical connection. Wires, junctions, and labels are the drawing
of it, and each may name its net. We never infer a connection from lines that touch, from equal
label text, or from matching names. A reader that has to work out the connections from a drawing
does so by its source format's rules and writes the result as pins. The validator does not check
that a drawing and its nets agree.

A net spans all sheets. A label's text is what was drawn and may differ from the net's name.

## Links to the board

Every link uses IDs. References, values, pin numbers, and net names are labels, so renaming a
part or a net on one side breaks nothing.

| Schematic | Board | Field |
|---|---|---|
| Schematic | Board | `Schematic.board` |
| Symbol occurrence | Component | `SymbolOccurrence.component` |
| Pin of an occurrence | One or more footprint pads | `SymbolOccurrence.pads`, by pin ID |
| Net | Net | `SchematicNet.board_net` |

The pin-to-pad link belongs to the occurrence, because the same symbol can stand for parts with
different footprints. One pin may have several pads; one pad has at most one pin.

`Component.schematic` (`SchematicIdentity`) is the link in the other direction. When a schematic
describes the board, its `id` is the occurrence ID and its `sheet`, when given, is the sheet ID.
Without a schematic it keeps the source's own identity, as before.

A missing link means unknown. It is not an error.

## What the validator checks

| Rule | Finding |
|---|---|
| Sheet IDs are unique. Occurrence, wire, junction, and label IDs are each unique across all sheets | `id.duplicate` |
| Every named board, symbol, pin, occurrence, component, pad, and net exists | `ref.missing` |
| A pin is on at most one net | `schematic.pin_net` |
| A board, component, pad, and board net is each linked at most once, both directions of a component link agree, and pads are named only for a linked component | `schematic.link` |
| Linked nets have the same pins | `schematic.net_mismatch` |
| A wire has at least two points and no segment of zero length | `path.empty`, `curve.invalid` |

The general rules for empty IDs, finite numbers, and the coordinate limit apply too.

The net comparison runs in both directions, as far as the links reach. The board's side comes
from its net's pin list and from the nets of its components' pads. A pad whose net the board does
not state is unknown and gives no finding, unless the board net lists pins and leaves that pad
out. A pad with no linked pin, such as one of a part that is only on the board, gives no finding.
The comparison uses the base design, not the variants.

## Example

[`schematic-two-resistors.json`](../../board-format/examples/valid/schematic-two-resistors.json)
connects IN - R1 - MID - R2 - OUT on one sheet and on a board. Its exact numbers are in the
[examples README](../../board-format/examples/README.md#the-schematic-example). The invalid
examples of the family `schematics` break one rule each.

## Left for later

- Buses and their members.
- Hierarchy: sheets inside sheets, repeated sheets, and sheet pins.
- Multi-unit symbols. For now one component has one occurrence. The validator does not flag two
  equal references, since units of one part will share theirs.
- Power flags, power symbols, and the scope of a label (one sheet or the whole schematic).
- Symbol graphics.
- Pin length, direction, and electrical type.
- Text placement and style.
- Sheet size, title blocks, no-connect marks, electrical rules, and simulation data.

Until a feature has a place here, a reader reports it with a note.

## Evidence for readers

These are our own CC0 test files. They show what a first reader could be tested against; the
neutral types above do not depend on either format.

### Fusion Electronics `.sch`

The ten files are under
[`crates/eagle-brd/tests/boards/fusion`](../../crates/eagle-brd/tests/boards/fusion). The
[Eagle schematic plan](../eagle/schematic-plan.md) describes the XML of f08 to f12. Library pins
count definitions, not placed pins.

| File | Sheets | Parts | Library pins | Nets | Buses |
|---|---|---|---|---|---|
| `f03-smd.sch` | 1 | 1 | 2 | 0 | 0 |
| `f04-tht.sch` | 1 | 2 | 4 | 0 | 0 |
| `f05-bottom-rotated.sch` | 1 | 6 | 4 | 0 | 0 |
| `f06-polygon.sch` | 1 | 6 | 4 | 0 | 0 |
| `f08-4layer.sch` | 1 | 6 | 4 | 0 | 0 |
| `f09-blind-buried.sch` | 1 | 6 | 4 | 0 | 0 |
| `f10-custom-part.sch` | 1 | 7 | 7 | 0 | 0 |
| `f11-schematic.sch` | 2 | 7 | 7 | 2 | 1 |
| `f12-design-rules.sch` | 2 | 7 | 7 | 2 | 1 |
| `f13-via-rings.sch` | 1 | 0 | 0 | 0 | 0 |

They show sheets, symbols with pins, placed symbols with references and values, and the library's
pin-to-pad connections. In f11 and f12, the nets D0 and D1 have one wire each. None of the
files has a pin on a net, a junction, a label, or a rotated symbol, so they cannot test
electrical connections.

### Altium `.SchDoc`

There is one file,
[`variants.SchDoc`](../../crates/altium-pcbdoc/tests/boards/variants-project/variants.SchDoc).
Its [README](../../crates/altium-pcbdoc/tests/boards/variants-project/README.txt) gives its
numbers. It has one sheet, one two-pin symbol (`RES-TEST`) placed twice as R1 (10k) and R2
(4k7), three wires, and two net labels, IN and OUT. The matching board has the nets IN, NetR1_2,
and OUT, and each of its components names its schematic part's unique ID. The file has no
junction, bus, or second sheet, and it stores no list of nets: a reader would have to work the
connections out from the wires.

### Still needed

A Fusion schematic with wired pins, a junction, and a label; an Altium schematic with a junction
and a second sheet; and, for both, a rotated and a mirrored symbol. Each needs a written table of
its nets and positions. The KiCad schematics among our test files were written by our own
script for the [KiCad schematic writer](kicad-schematic-writer.md), not saved by KiCad.
