# KiCad schematic support

We read a KiCad schematic (`.kicad_sch`) with every sheet below it, and work out its parts and nets:

```sh
dutchman-electronics schematic amplifier.kicad_sch
dutchman-electronics schematic amplifier.kicad_sch --json
```

A schematic is not a board: nothing is drawn or converted from it. The reader is the crate
`crates/kicad-sch`, with a small model of its own.

We write **KiCad** below for what KiCad 10.0.9 does. We found that out by running
`kicad-cli sch export netlist` on schematics of our own, never from its source code. The last column of
each table names the proof: one of our CC0 schematics in `crates/kicad-sch/tests/schematics`
(each with the netlist KiCad wrote for it), a **probe** (a small file we gave KiCad and did not
keep), or one of the two published pages:

- **Schematic page**: <https://dev-docs.kicad.org/en/file-formats/sexpr-schematic/>
- **Syntax page**: <https://dev-docs.kicad.org/en/file-formats/sexpr-intro/>

## The JSON reply

| Key | What it holds |
|---|---|
| `schema`, `ok`, `format` | `dutchman.schematic/1`, `true`, and `kicad_sch`. A failure has `ok: false` and `error` |
| `sheets` | Each use of a sheet: `name` (`/`, `/Power/`), `file`, and `page` |
| `parts` | `reference`, `value`, `library`, `symbol`, `in_bom`, `dnp`, `fields` (a list of `name` and `value`), and `units` (`unit`, `sheet`, and `uuid`) |
| `nets` | `name`, and `pins` with `reference`, `pin` (its number), `name`, and `type` |
| `notes` | What was left out or is doubtful: `severity` (`dropped`, `warning`, or `info`) and `message` |

A value that is empty stays empty here; KiCad's netlist writes `~` for it.

## Files

| Rule | Proof |
|---|---|
| We read the headers 20211123 through 20260306 and refuse others with a message. KiCad refuses 20260307 | Probe; `old-header` (20230121) |
| A place is rounded to the nearest 0.0001 mm | Schematic page: "maximum resolution of four decimal places or 0.0001 mm"; `wires` |
| `~` is an empty field or pin name up to header 20250227, and a `~` from 20250318 | `old-header`; probe |
| A sheet's file counts from the folder of the file that names it | `repeated-sheet` |
| We open a sheet's file only inside the first file's folder, links included. A sheet elsewhere is left out with a note | Our own limit |
| A sheet that holds itself is left out with a note | Probe |
| The project file (`.kicad_pro`) of the same name gives the project's name and its text variables | `text-variables` |

## Symbols and parts

| Rule | Proof |
|---|---|
| A pin's place is turned counter-clockwise, then mirrored, with Y up in the library and down on the sheet | `turns` |
| Unit 0 and body style 0 of a library symbol belong to all | Syntax page, "Symbol Unit Identifier"; `units` |
| A symbol that extends another one has its units and pins. KiCad leaves such pins out of the netlist when the schematic itself holds `extends`; we list them, with a note | Syntax page, "Symbols"; probe |
| `lib_name` chooses the file's own copy of a symbol | `units` |
| `alternate` chooses another function of a pin | `units` |
| The pin number `[3-5]` stands for 3, 4, and 5, and `[7,9]` for 7 and 9 | `units` |
| A symbol's reference and unit are those listed for its sheet: of the project beside the schematic, else the last ones with the sheet's path, else the first ones listed, else its own field | Schematic page, "Symbol Section"; `units`, `repeated-sheet` |
| The units of one reference are one part. Its value, footprint, datasheet, and description are the first ones that are not empty, from the lowest unit on; any other field is the first unit's that has it | `units` |
| A sheet that is not on the board, not in the parts list, or not populated makes everything on and below it so | `sheets` |
| References that start with `#`, parts that are not on the board, and symbols without a library symbol in the file are not listed | `pin-names`, `units` |

These text variables are filled in, in fields, labels, sheet names, and sheet pins: `TITLE`, `REVISION`,
`COMPANY`, `ISSUE_DATE`, `COMMENT1` to `COMMENT9`, `SHEETNAME`, `SHEETPATH`, `SHEETFILE`, `FILENAME`,
`PROJECTNAME`, `#`, `##`, the project's own, and in a symbol's fields also `REFERENCE`, `UNIT`, `DNP`,
`EXCLUDE_FROM_BOM`, `EXCLUDE_FROM_SIM`, `SYMBOL_LIBRARY`, `SYMBOL_NAME`, `SYMBOL_DESCRIPTION`,
`SYMBOL_KEYWORDS`, the symbol's fields, and those of another part (`${R1:VALUE}`). Proof: `text-variables`
and probes. Any other name stays as it is written, with a counted note.

## What connects

| Rule | Proof |
|---|---|
| Wire ends, pins, and junctions at one place connect | `wires` |
| A pin or a wire end in the middle of a wire does not connect, and wires that cross do not, unless a junction, a label, or a sheet pin is there | `wires` |
| A pin of the type `no_connect` connects to nothing | `pin-names` |
| Labels and power symbols of the same name connect on one sheet | `label-names`, `power-symbols` |
| Global labels, power symbols, and the names of hidden power input pins connect over all sheets | `sheets`, `power-symbols` |
| A power symbol marked `(power local)` stays on its sheet | `power-symbols` |
| A sheet pin connects to the hierarchical label of its name on the sheet below. Two sheet pins of one name do not connect by it | `sheets` |
| A bus entry connects a wire with a wire. On a bus only the names connect | `buses` |

## Buses

| Rule | Proof |
|---|---|
| `D[0..3]` and `D[3..0]` are D0 to D3. What follows the bracket may only be `P`, `N`, `+`, or `-` | `buses` |
| `USB{DP DM}` is USB.DP and USB.DM, and `{A B}` is A and B. A group may hold vectors and bus aliases, not another group | `buses` |
| `(bus_alias "NAME" (members ...))` of any file counts on every sheet | `buses` (in one file); probe (over files) |
| Two vectors on one bus, or on both sides of a sheet pin, connect by position | `buses`, `bus-sheets` |
| Two groups on one bus connect by the names inside them. A name the stronger group does not have connects to that group's first net | `buses` |
| A group and a vector connect by position, and only through a sheet pin | `bus-sheets` |

## Net names

1. Global names come first. Among them the sheet nearest to the first one wins, then a global label, a power symbol, and a hidden power pin, in that order. They stand without a sheet: `VCC`.
2. Then a local power symbol, a label, a hierarchical label, and a sheet pin, in that order; of the same kind the nearest sheet wins. They carry their sheet: `/Power/EN`. A `/` inside a name is `{slash}`.
3. What is still equal goes by the alphabet, capitals first.
4. A net without any of these is named by a pin: `Net-(U1-OUT)`, or `Net-(R1-Pad1)` when the pin has no name. A name that the unit has on several pins gets its number too: `Net-(U1-GND-Pad4)`. A name without `-Pad` comes before one with it. The unit's letter stands only on a symbol with several units: `Net-(U1A-OUT)`.
5. A net of one pin, or with a no-connect mark on it, is `unconnected-(U1-OUT-Pad1)`.
6. Pins of power symbols and of parts that are not on the board do not name a net when another pin can.
7. A name that is taken already gets `_1`.

Proof: `label-names`, `sheets`, `power-symbols`, `pin-names`, and `units`; the last rule is from a probe.

KiCad itself is not steady in one case: when two sheets of the same depth give one net different
global names, it wrote one name in one run and the other in the next, for the same file. We take
the first in the alphabet and add a note.

## Read, but not in the reply

The crate also keeps the places of all items, texts, junctions, no-connect marks, bus entries, sheet
symbols with their pins and sizes, paper, and title blocks (`SheetFile` in `crates/kicad-sch/src/model.rs`).
The looks of an item (line widths, colors, text sizes, whether something is shown) are not kept, and
have no note.

## Noted and left out

Each of these gets a note with its count:

- drawn shapes, images, text boxes, tables, groups, rule areas, net class flags, and embedded files;
- drawn shapes and texts of library symbols;
- any other item, or setting of a symbol, that we do not know, by its name;
- wires, buses, symbols, labels, and pins whose place cannot be read;
- sheets whose file is missing, broken, or outside the folder;
- symbols without a library symbol in the file, and parts that are not on the board.

## Limits

| Limit | What happens |
|---|---|
| The file size that every reader has, for all files together | Error |
| 1000 uses of sheets | Error |
| 32 sheets deep | The deeper ones are left out with a note |
| 2,000,000 symbols, lines, and labels over all uses of sheets | Error |
| 200,000,000 comparisons of a place with a wire | Error |
| 2,000,000 pin numbers of all placed symbols, and 50,000,000 library pins looked at to find them | Error |
| 1024 nets of one bus label | The others are left out with a note |
| 1,000,000 nets of all bus labels | Error |
| Text variables 10 deep, 16,384 bytes a text, and 200,000 in all | The variable stays as it is written, with a note |
| 32 symbols that extend one another | The symbol has no library symbol, with a note |
| 1000 pins in one stacked number | The number is taken as it is written |

## Unsourced

We found no proof for these. What the file says is not guessed at:

- The `symbol_instances` list of older files. It is left out with a note, and the references may differ.
- Where KiCad 10 keeps the bus aliases of a project. We read them only from the schematic files.
- The variables `NET_NAME`, `SHORT_NET_NAME`, `PIN_NAME`, `SHORT_REFERENCE`, `OP`, `FILEPATH`, `EXCLUDE_FROM_BOARD`, and `CURRENT_DATE`. They stay as they are written.
- The names of nets on parts without a number yet (`R?`). KiCad puts a code into them that we do not know; a note says so.
- Which of two nets with one name gets the `_1`. A note says so.
- The header between 20250227 and 20250318 at which `~` changes. We change at the later one.
- Net classes, design variants, and pins that a symbol joins inside itself (`jumper_pin_groups`).
- A symbol in body style 2 whose library symbol has no `body_styles` list. KiCad leaves its pins out; we list them.
