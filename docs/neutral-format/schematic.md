# Schematics

This page describes the smallest useful schematic in the [neutral format](README.md): sheets,
symbols with pins, wires, junctions, labels, and electrical nets, with links to the board. It is
the first step of milestone 7 in [the plan](plan.md). The types and the validator exist in
[`schematic.rs`](../../board-format/crates/dutchman-board-model/src/schematic.rs). One reader
fills them, for [Fusion Electronics `.sch`](#from-a-fusion-electronics-sch) files, and no writer
writes them. The KiCad and Circuit JSON writers report a schematic
as `target.feature_dropped` at `/schematics`, and strict mode refuses it.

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

## From a Fusion Electronics `.sch`

[`eagle_brd::schematic::read`](../../crates/eagle-brd/src/schematic.rs) reads the file into plain
types of its own.
[`board_neutral::schematic::add_eagle_schematic`](../../crates/board-neutral/src/schematic.rs)
adds the result to a document, with or without the board converted from the matching `.brd`. The
command does not read schematics yet; both are library calls.

| File | Neutral schematic |
|---|---|
| Sheet | Sheet, in file order |
| Library symbol and its pins | Symbol; the pin's name and position. The pin number stays unknown |
| Placed gate of a part | Symbol occurrence: reference, value, position, rotation, and mirror |
| Net on a sheet | Net, with the pins its `pinref` elements name |
| Wire, junction, and label of a net | Wire, junction, and label, each naming its net |

**Links.** We link only what has exactly one match, and only when nothing contradicts it:

- A symbol links to the component with its reference.
- A pin links to the pads the library connects it to, by pad name. The component's footprint must
  have the name of the device's package. If one of a pin's pads has no single match, or two pins
  claim one pad, those pins get no pads at all.
- A net links to the board net of its name when each of the two names is used once and their
  linked pins and pads agree.

Every other link stays unknown, with the note `schematic.link_unresolved`.

**Kept, but only in part**

| In the file | What we do |
|---|---|
| Part with several gates | Each placed gate is a symbol of its own, with its pins and nets. None is linked to the component (`target.feature_dropped`) |
| Symbol without a package, such as a power symbol | A plain symbol with no board link. Any power meaning is left out (`target.feature_dropped`) |
| Nets of one name on several sheets, or repeated on one | Separate nets, none linked to the board (`source.recovery_applied`) |
| A pin on more than one net | On none (`source.recovery_applied`) |

**Left out, each with a note:** buses and what is drawn in them, attributes, text placement, symbol
graphics, library packages, curved wires, wires of zero length, a label's mirroring, how a net is
split into segments, gate offsets, and parts that are on no sheet. Two more notes list the
attributes and elements we do not read, such as a pin's direction or a net's class.

**Limits.** 256 MiB of input, 2,000,000 XML elements, 64 levels, 200,000 kept objects, 1,024 bytes
for a name or value, 100,000 mm for a coordinate, and 2,000,000 library connections and pins over
all placed symbols.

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
pin-to-pad connections. Tests check every number in this table, and every symbol's position
against the script that placed it. In f11 and f12, the nets D0 and D1 have one wire each. None of the
files has a pin on a net, a junction, a label, or a rotated symbol, so they cannot test
electrical connections. We test those with short XML written by hand, which shows that our code
does what we meant, not that Fusion saves them that way.
[The format notes](../eagle/format-notes.md#schematics) list what we assumed.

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

For Altium, a schematic with a junction, a second sheet, a rotated symbol, and a mirrored symbol.
For Fusion, these files, each with its `.brd` and a written table of its nets and positions:

1. Two resistors wired IN - R1 - MID - R2 - OUT, with a junction and a label on MID.
2. One symbol at each of R90, R180, R270, MR0, MR90, MR180, and MR270, each with a wire that ends
   on a pin. MR90 and MR270 settle whether a symbol turns or mirrors first.
3. One net name on two sheets, and the same name on two separate pieces of one sheet.
4. A part with two gates, one of them with its own offset in the library, and a power symbol.
5. A pin connected to two pads, a curved wire, and a bus with a member net that has pins. We have no KiCad schematic among our test files.
