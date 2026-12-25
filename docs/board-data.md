# Board data

A board that has LEDs gets a second file beside its design: what the board's files say about
each LED, such as its color, the net that switches it, and where its light comes from. The
shapes are not in it. A simulation or a viewer can use it to light the LEDs of the design.

The file's `schema` is `dutchman.board-data/1`, and
[schemas/dutchman.board-data-1.schema.json](../schemas/dutchman.board-data-1.schema.json) is its
JSON Schema.

## When it is written

| Command | File |
|---|---|
| `read <board> --out DIR` | `DIR/board-data.json`. The manifest names it: `"board_data": {"schema": "dutchman.board-data/1", "file": "board-data.json"}` |
| `convert <board> --to … --out FILE` | `<name>.board-data.json` beside `FILE`, where `<name>` is the output's file name without its ending |

We look for LEDs in KiCad boards (`.kicad_pcb`) and in Eagle and Fusion Electronics boards
(`.brd`). For every other format we write no file. A board in which we find no LED gets no file
either, and its output is what it would be without this feature.

## One rule

Nothing is guessed. What the files do not prove is `null` or `"unknown"`. A reference such as D7
says nothing about a color, and neither does the usual color of anything.

A version that adds a field keeps `/1`, so a reader ignores names it does not know. A field that
is renamed or removed means `/2`. A missing section means that the version that wrote the file
did not look for it; an empty list means that it looked and found none.

## Fields

### Top level

| Field | Meaning |
|---|---|
| `schema` | `dutchman.board-data/1` |
| `board` | The board's name |
| `units` | `mm` |
| `source.format` | The input format, as in the manifest (`kicad_pcb`, `eagle_brd`) |
| `source.files` | The names of the files that were read: the board, and its schematic when it was used |
| `led_types` | The kinds of LED on the board, by name |
| `leds` | One entry for each LED |

Coordinates are those of the design, the same as in `manifest.json`: millimeters, X to the
right, Y up, Z up, with the bottom face of the board at z = 0.

### `leds[]`

| Field | Meaning |
|---|---|
| `body` | The name of the LED's body in the design; `null` when the design has no body for it (`--bodies none`) |
| `ref` | The part's reference, such as `D7` |
| `label` | The name printed beside it, when the board says which text is the LED's own; else `null` |
| `type` | A key of `led_types` |
| `at` | `[x, y, z]`: the center of the top of the lens, where the light comes from. For an LED on the bottom face this is its lowest point. `null` when the LED has no body or we do not know how high the body is |
| `rotation_deg` | The part's turn, counter-clockwise |
| `side` | `top` or `bottom` |
| `protocol` | `null` for a plain LED; `ws2812` or `sk6812` for an addressable LED that the files name so |
| `chain` | `null`, or an addressable LED's `data_in_net`, `data_out_net`, and `index`: its place in the chain, from 1. `index` is `null` when the chain has no start, as in a ring |
| `channels` | One entry for each light in the part; a plain LED has one |

`at` comes from the body in the design. A standard body has the typical size of its package, not
one maker's numbers. A model file gives its own size. A plain box over a footprint has a height
that we only assume, so `at` is then `null`, and a note says so.

### `channels[]`

| Field | Meaning |
|---|---|
| `color` | `red`, `orange`, `amber`, `yellow`, `green`, `blue`, `purple`, `pink`, `white`, or `unknown` |
| `net` | The net whose level lights the channel; `null` if unknown, and for a channel that is always lit |
| `rail` | The supply net; `null` if unknown |
| `lit_when` | `low`: lit while `net` is low. `high`: lit while `net` is high. `always`: lit while the supply has power. `unknown` |
| `series_ohm` | The sum of the resistors in series with the LED, in ohms; `null` when there is none or a value cannot be read |
| `through` | The references of the parts between the LED and the net or supply, such as `["R3", "Q2"]` |
| `from` | For `color`, `circuit` (`lit_when`, `net`, and `rail`), and `series_ohm`: `schematic`, `parts list`, `layout`, or `null` when the answer is unknown. This version reads no parts list |

An addressable LED has the channels red, green, and blue (and white for an RGBW part), with
`net` `null` and `lit_when` `unknown`: data drives them, not a level.

### `led_types`

| Field | Meaning |
|---|---|
| `package` | The size or package, such as `0805`, `3mm`, or `5050` |
| `lens` | `clear` or `diffused` when a name or a value in the files says so; else `unknown` |
| `off` | The unlit body's `color` and `opacity`, as the design draws it; `null` when the body comes from a model file or is missing |
| `on` | For each channel color, the lit look: `color` and `strength`. A color that is not here is unknown: draw the channel unlit |

A reader finds the lit look of a channel as `led_types[type].on[channel.color]`. `strength` is
for full brightness; a simulation multiplies it by its own level from 0 to 1.

The lit colors are our own choice, not a measurement of any part:

| Channel color | Lit color |
|---|---|
| `red` | `#ff2a1a` |
| `orange` | `#ff7a00` |
| `amber` | `#ffae00` |
| `yellow` | `#ffd800` |
| `green` | `#20ff40` |
| `blue` | `#2060ff` |
| `purple` | `#9020ff` |
| `pink` | `#ff40a0` |
| `white` | `#ffffff` |
