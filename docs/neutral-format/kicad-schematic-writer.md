# KiCad schematic writer

We write one sheet of a neutral [schematic](schematic.md) as a KiCad 10 `.kicad_sch` file, file
version `20260306`. The code is
[`schematic.rs`](../../board-format/crates/dutchman-board-format-kicad/src/schematic.rs), beside
the [board writer](kicad-writer.md). Its entry point is `encode_schematic`, and the command is:

```text
dutchman-board write-kicad-schematic board.json --out board.kicad_sch
```

## What we write

| Neutral object | In the file |
|---|---|
| Symbol definition | A library symbol `neutral:<symbol ID>` with its pins: name, number, and position. Pins have the type `unspecified` and length 0, because the model states neither. There is no body drawing |
| Placed symbol | Position, rotation in steps of 90 degrees, mirror, reference, and value |
| Wire | One KiCad wire for each segment, since a KiCad wire has two points |
| Junction | A junction of the default size |
| Label | A local label, turned in steps of 90 degrees |
| Net | Nothing of its own: a KiCad schematic has no net list. KiCad works its nets out from the drawing, and we check the result first (see below) |

The page is A4, 297 by 210 mm, because the model has no sheet size. The neutral origin is its
lower left corner, so `x_file = x` and `y_file = 210 - y`. A drawing larger than the page runs
over its edge; nothing is scaled. The places of the reference and value texts, 2.54 mm above
and below the symbol origin, are our drawing choice.

KiCad names a local label's net with the sheet path in front, so the label `IN` gives the net
`/IN`. We leave that as it is: a global label would claim a scope the model does not state.

Everything else gets a `target.feature_dropped` note with its path: the project, boards, links to
components, pads, and board nets, the names of sheets and symbols, attributes, source references,
and lock flags. Every document has a project, so strict mode always refuses, as the board writer does.

## Signs and turns

A symbol's local frame has Y up in the file too; only the sheet has Y down. KiCad turns a symbol
counterclockwise as seen on the sheet, as the model does. It turns first and mirrors last, while
the model mirrors first. So a mirrored symbol of rotation `r` is written as rotation `360 - r`
with `(mirror y)`, which is the neutral `x -> -x`.

## IDs

KiCad needs a UUID for the sheet, and we give one to each junction, wire segment, label, symbol,
and placed pin. Each is a version 8 UUID from the SHA-256 of the project ID, the schematic ID, the kind
of object, and its neutral ID. A wire segment adds its number, and a pin its occurrence ID. The
same document always gives the same bytes, and a changed reference, value, or position keeps
the UUID. The neutral IDs themselves are not in the file.

A symbol ID may hold characters that KiCad refuses in a name. We keep ASCII letters, digits,
`_`, `-`, and `.`, and write every other byte as `%` and two hexadecimal digits.

## Nets are never changed silently

The model's nets are pin lists, and KiCad's nets come from the drawing. Before returning any
bytes we work out which pins KiCad would connect, by these rules, each seen in KiCad's own
netlist:

- Pins, wire ends, junctions, and labels at the same point connect.
- A junction connects every wire it lies on, and a pin at the same point. It must lie on the
  wire exactly.
- A label connects every wire it lies on, also where two wires cross. It still does so 0.0001 mm
  beside the wire, and up to 0.00016 mm beside a sloping one. It did not at 0.0002 mm.
- Labels with the same text connect. Upper and lower case differ.
- Wires that cross, overlap in line, or end in the middle of another wire do not connect without
  a junction. Neither does a wire that passes over a pin.

Then we compare:

| The drawing | Result |
|---|---|
| Joins two nets, or joins a pin that no net lists to a net or to another pin | Refusal `kicad.schematic_net` |
| Leaves pins of one net apart, or a pin was not written | Note at the net's `pins` |
| Has no label for a net, or a label that says something else than the net's name | Note at the net's `net_name` |

A label up to 0.0003 mm from a wire counts as joined for the refusal, and only up to 0.0001 mm for
the notes, because in between the result depends on the slope.

The check covers what KiCad reads from the file. An edit in KiCad may join wires that overlap.

## Envelope limits

| Input | Result |
|---|---|
| No schematic, or several | Refusal `kicad.envelope` |
| No sheet, or several | Refusal `kicad.schematic_sheets` |
| A symbol at another angle, or with a pin beyond 100,000 mm | The symbol is left out, with a note |
| A label at another angle | Written at 0 degrees, with a note at its `rotation` |
| A label with no text, or with control characters, braces, or brackets | Left out, with a note: KiCad reads these as variables, escapes, overbars, or buses |
| A reference, value, or pin name with control characters or braces | Written empty, or left out for a value, with a note |
| A pin number that is unknown, or has white space, control characters, braces, or brackets | Written empty, with a note. KiCad expands `[5,6]` to two pins and changes a space to `_` |
| A reference that is empty, starts with `#`, or is used twice; a pin number used twice in a symbol | Written, with a note: KiCad replaces it, leaves it out of the netlist, or cannot tell the two apart |
| Coordinates between KiCad's steps of 0.0001 mm | Rounded, with the note `numeric.quantized` |

Several sheets, buses, global labels, hierarchical labels, power symbols, symbol drawings, and
parts with several units are outside this envelope, as they are outside the
[model](schematic.md#left-for-later).

## Token evidence

We use KiCad's published file-format documentation and KiCad run as a program. We never read its
source code, its symbol libraries, or schematics made by others. The pages are the
[S-expression introduction](https://dev-docs.kicad.org/en/file-formats/sexpr-intro/) (intro) and
the [schematic file format](https://dev-docs.kicad.org/en/file-formats/sexpr-schematic/)
(schematic).

| Written tokens | Documented page |
|---|---|
| Parentheses, quoted strings, and decimal numbers | intro |
| `at`, `pts`, `xy`, `stroke`, `width`, `type`, `effects`, `font`, `size`, `justify`, `uuid`, `paper`, and `property` | intro |
| Library `symbol` and its unit `symbol`, `pin`, `unspecified`, `line`, `length`, `name`, `number`, `in_bom`, and `on_board` | intro |
| `kicad_sch`, `version`, `generator`, and `lib_symbols` | schematic |
| `junction`, `diameter`, `wire`, and `label` | schematic |
| Placed `symbol`, `lib_id`, `mirror`, `unit`, placed `pin`, `instances`, `project`, `path`, and `reference` | schematic |
| `sheet_instances` and `page` | schematic |

The page column says where KiCad publishes each token. That KiCad 10.0.9 reads the token as we mean
it is measured, as described next. The version number is the one that KiCad 10.0.9 writes when it saves a schematic.

We checked the form with KiCad 10.0.9 (`kicad-cli sch export netlist`), before writing the
encoder's tests, on two files that a separate small script of ours wrote:

| File | KiCad's nets |
|---|---|
| [`two-resistors.kicad_sch`](../../board-format/crates/dutchman-board-format-kicad/tests/schematics/two-resistors.kicad_sch), from the [two-resistor example](schematic.md#example) | `/IN`: R1.1. `/MID`: R1.2 and R2.1. `/OUT`: R2.2 |
| [`turned-symbols.kicad_sch`](../../board-format/crates/dutchman-board-format-kicad/tests/schematics/turned-symbols.kicad_sch), one symbol in all eight ways to turn and mirror it | 16 nets with one pin each, every pin on the label at the position worked out by hand |

KiCad also saved both files again (`kicad-cli sch upgrade --force`) and kept every UUID and label,
and the same placements. The tests require the encoder's bytes to equal these files. The numbers
are in the
[README](../../board-format/crates/dutchman-board-format-kicad/tests/schematics/README.txt).
CI does not run KiCad.
