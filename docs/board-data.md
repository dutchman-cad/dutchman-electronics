# Board data

We write a second file beside the design when we find LEDs, connectors, test points, buttons,
jumpers, encoders, switches, relays, buzzers, displays, motors, or haptics. It tells a viewer or simulation where an LED
shines and which net switches it, where a connector sits and which net each pin reaches, where to
probe the board, which pins a button connects, and which jumper positions the drawing shows. It
also says what a knob or a switch connects, which pins a relay joins, and which net sounds a
buzzer. The shapes stay in the design.

With a table of your own (`--module-map`) it also lists the sockets and plugs of the board, so
that a program can put one board into another: a motor driver module into a printer board, or a
shield onto a processor board. See [Sockets, plugs, and thickness](#sockets-plugs-and-thickness).

The file's `schema` is `dutchman.board-data/1`, and
[schemas/dutchman.board-data-1.schema.json](../schemas/dutchman.board-data-1.schema.json) is its
JSON Schema.

## When it is written

| Command | File |
|---|---|
| `read <board> --out DIR` | `DIR/board-data.json`. The manifest names it: `"board_data": {"schema": "dutchman.board-data/1", "file": "board-data.json"}` |
| `convert <board> --to … --out FILE` | `<name>.board-data.json` beside `FILE`, where `<name>` is the output's file name without its ending |

An existing file of that name with exactly the same bytes is left as it is. A different one is
replaced only with `--force`.

When we find none of these parts, we write no board data file and leave the rest of the output
unchanged. With a [module map](#the-module-map) or a [heat sink map](#surfaces), for a format whose
sockets or surfaces we look for, we always write the file.

### What we look for in each format

We follow the same rules in every format. A list goes into the file of a format only when its
reader gives us what the list needs: each pad's part, number, net, place, and side, and for heat
sinks also the pours with their nets. Otherwise the list is left out instead of written empty.

| Format | LEDs | Connectors, test points, buttons, and jumpers | Sockets and plugs | `thickness` | Heat sink surfaces |
|---|---|---|---|---|---|
| KiCad | yes | yes | yes | from the file, when it states one | yes |
| Eagle and Fusion Electronics | yes | yes | yes | from the file, when it states one | yes |
| Altium | yes | yes, without pin names | yes | the sum of the layer stack, when each layer has its thickness | yes; a pour that was never filled counts as no copper, and the notes tell how many there are |
| IPC-2581 | yes | yes, without pin names | yes | from the file, when it states one | yes |
| ODB++ | yes | yes, without pin names | yes | the sum of the layer stack | yes |
| GenCAD | yes | yes, without pin names | yes | `null`: the file has none | left out: the file has no pours |
| LibrePCB | yes | yes, without pin names | yes | from the board | yes, but the file never holds the copper of a plane |
| Fritzing | yes | yes, without pin names | yes | `null`: the sketch has none | left out: a sketch does not say which net a copper fill is on |
| tscircuit | yes | yes, without pin names | yes | from the file, when it states one | yes |
| EasyEDA Standard | no | no: we read the outline and cutouts only | no | left out | no |
| Gerber | no | no: we do not look in these files | no | left out | no |

We look for encoders, switches, relays, and buzzers in KiCad, Eagle, and Fusion Electronics boards only,
and leave their four lists out for the other formats. One case is an exception: in a Circuit JSON
file, a part whose `ftype` is `simple_switch` is listed in `switches`, and the other three lists stay
out.

A conversion to Circuit JSON reads the new file back. A part of `buttons` that this read does not
list gets the `ftype` `simple_push_button`, and a part of `switches` `simple_switch`; a button that
the file's names already show stays as it is. A note names each control that the file then still
does not list, or says less about, such as which pins close. The board data file beside the new file
is made from the source.

When a board has no connector, the file of a KiCad, Eagle, or Fusion Electronics board has an empty
`connectors` list, and the file of any other board has none.

### How we find LEDs

We use the same LED rules for every format. We start with the part reference, package name,
value, and numbered pads. We follow the nets on those pads and use the body for the position
of the light. A body color alone never tells us what color the LED emits.

| Format | What we can use | What stays unknown |
|---|---|---|
| KiCad | Footprint, value, fields, pad nets, pin functions, and a matching schematic | Pin roles that neither file names |
| Eagle and Fusion Electronics | Package, value, attributes, pad nets, and a matching schematic | Pin roles without pad names or a matching symbol |
| Altium | Footprint, comment, pad nets, and placed bodies | Polarity from numbered pads alone |
| LibrePCB | Package, resolved component value, and connected pads | Polarity when the package gives only numbers |
| Fritzing | Module name, value, color properties, and pads from parts in the sketch archive | No LED entry when the sketch lacks the part and its pads |
| GenCAD | Shape, pin names, signals, and the component or device value | Color when no name or value gives it |
| IPC-2581 | Layout package and pad nets, plus values and fields from the parts list | Color without a named color or a known protocol |
| ODB++ | Package, component value, and pads linked to pins and nets | Rail without a connection to a supply |
| tscircuit | Component kind, footprint, displayed value, and pad nets | A component kind such as `simple_led` gives no color or polarity |
| EasyEDA Standard | Outline and cutouts only | No LED section because we have no parts or pads |
| Gerber | We skip LED detection | No LED section |

The `read` command enables Altium board data. When we build a package directly in Rust,
`Selection::altium_board_data` defaults to false to preserve existing Altium package hashes.
Conversion always checks for LEDs.

## One rule

Nothing is guessed. What the files do not prove and the parts table does not state is
`null` or `"unknown"`. A reference such as D7
says nothing about a color, and neither does the usual color of anything.

A version that adds a field keeps `/1`, so a reader ignores names it does not know. A field that
is renamed or removed means `/2`. A missing section can mean that the version that wrote the file
did not look for it; an empty list means that it looked and found none.

## Fields

### Top level

| Field | Meaning |
|---|---|
| `schema` | `dutchman.board-data/1` |
| `board` | The board's name |
| `units` | `mm` |
| `source.format` | The input format ID from the manifest |
| `source.files` | The board file, project folder, or archive name and any schematic files we used |
| `led_types` | The kinds of LED on the board, by name |
| `leds` | One entry for each LED |
| `connectors` | One entry for each connector |
| `test_points` | Where to probe the board |
| `buttons` | Push buttons and the contacts they close |
| `jumpers` | Jumper pins, positions, and drawn states |
| `encoders` | Rotary encoders, with their nets and push button |
| `switches` | Slide, toggle, DIP, and rotary switches, and what each position joins |
| `relays` | Relays, with their coil and contacts |
| `buzzers` | Buzzers and speakers, and the net that sounds them |
| `displays` | Screens with stated dimensions, technology, controllers, bus nets, backlight, and touch |
| `motors` | Stepper, DC, and servo motors, with named pin roles |
| `haptics` | Vibration parts, with named pin roles and the net that switches them |
| `thickness` | The bare board's thickness in mm, or `null` when the file does not state it. Only with a module map, like the next two. See [the table](#what-we-look-for-in-each-format) for each format |
| `sockets` | One entry for each socket that takes a module |
| `plugs` | One entry for each plug that goes into a socket |
| `surfaces` | Where heat sinks can sit; only with `--heatsink-map` |

Coordinates are those of the design, the same as in `manifest.json`: millimeters, X to the
right, Y up, Z up, with the bottom face of the board at z = 0.

A KiCad board file counts Y down, while the places here count Y up, also beside a converted KiCad
board.

### `connectors[]`

| Field | Meaning |
|---|---|
| `body` | The name of the body in the design, or `null` when there is none |
| `ref` | The reference on the board |
| `at` | Center of the footprint at board level, in `[x, y, z]` order |
| `side` | `top` or `bottom` |
| `rotation_deg` | Counterclockwise turn of the footprint in the design |
| `facing` | `up`, `down`, `horizontal`, or `unknown` |
| `from` | The source of the identification (`connector`) and of `facing` |
| `pins` | One entry for each distinct nonempty pad number, sorted as text |

We take the midpoint of the smallest and largest numbered pad centers along each axis.
A footprint origin can be on pin 1. Both the center and pin points lie on the face of the
board solid, at its top height or at zero on the bottom. They stay available with
`--bodies none`. We use the pad positions in the design, including the turn and flip.
If we lack the height or have no numbered pads, the center is `null`. All numbered pads
contribute to the center, even when several share a number.

Each pin gives its `number` as text, its `name`, its board `net`, and its pad center `at`.
The pin's `from` gives the source of `name` and `net`. We use the KiCad layout's pin function
or the matching schematic pin name. If both give different names we leave the name unknown.
An Eagle pad name serves as its number. We use the schematic's pad mapping for the pin name.
The other formats have no pin names apart from the pad numbers, so `name` is `null` there.
Missing names, nets, points, and sources are `null`. When pads with one number have different
nets or centers, we leave that answer unknown. We assign no pins to a shared reference.

We list up to 10,000 connectors and 100,000 pins in all, with up to 512 pins per connector
and 256 bytes each for a pin number, pin name, or net name. Notes report omissions.

### Test points, buttons, and jumpers

When we find any of these parts, we include all three lists in board order. We omit the
three lists together on LED-only boards to keep the file unchanged. We list up to 10,000
controls in total and report omissions in the notes.

Each entry has a `ref` and a `body` (the design name or `null`). The `from` object gives
the source of each answer by field name. We use `layout` for facts on the board,
`schematic` when we need the matching schematic, and `null` for unknown answers.
`from.part` tells which file identifies the part. We check complete words in names
and values without regard to case. We allow a number at the end of a word.
We leave out parts with conflicting roles. A part that we list as an
[encoder, a switch, a relay, or a buzzer](#encoders-switches-relays-and-buzzers) is in none of
these three lists.

#### `test_points[]`

Some files give a pad that goes through the board once for each copper layer. We count it once and
take the layer on the part's own face.

We recognize a numbered `TP` reference or a name such as `TestPoint`, `TestPad`,
`Test Point`, or `Test Pad`. For a single pad, `copper` is its pad number or name
within `ref`, even when the design has no body. We give its `net` and the pad center
`at` as `[x, y, z]` on the outer copper surface of its `side` (`top` or `bottom`).
We include any offset from the footprint origin. We use the design's solid copper
thickness (0.035 mm by default) and the [extra pad copper](kicad-stackup.md) of
0.005 mm on KiCad boards. We exclude the surface finish and assembly gap.
When an IPC-2581, ODB++, or GenCAD file gives the thickness of its copper, we use that instead.
We use `null` for missing names, nets, or coordinates. We need a unique pad to
give these answers. The board supplies the pad and side. We record `from.net` and `from.at`.

#### `buttons[]`

We recognize numbered `BTN` and `PB` references and names such as `PushButton`,
`Button`, `SW_Push`, and `Tactile Switch`. A switch reference alone is insufficient.
We ignore button names in a description of a battery, cell, or holder.
Buttons and jumpers have `pins`, a list of objects such as `{"pin":"1","net":"RESET"}`.
We group the board's pads by number or name, up to 512 per part. Missing or conflicting
nets give `null`. We record `from.pins` for the list.

`closes` gives the pair of pins joined on a press, or `"unknown"`. We look for one
common contact (`COM` or `COMMON`) and one normally open contact (`NO` or `N.O.`),
in that order. On a two-pin button an explicit normally open marking also suffices.
We check the pad names and the pin names in both files. Conflicting contact names,
incomplete pad lists, and numbers alone leave the action unknown.
`from.closes` records the source.

#### `jumpers[]`

We recognize numbered `JP` and `SJ` references and jumper or solder bridge names.
A header alone is insufficient. We give `kind` as `header` for a named header,
`solder` for an SJ reference or named solder jumper or bridge, and `unknown` otherwise.

`positions` lists neighboring pad pairs in the drawing. Two distinct pads give one
pair. For a header or solder jumper with three distinct pads in a horizontal or vertical
row we give the pairs in increasing X or Y order, for example `[["1","2"],["2","3"]]`.
Other arrangements give `"unknown"`.

`state` describes the jumper as drawn. An explicit `Open` or `Unbridged` gives `open`,
and `Closed` or `Bridged` gives `closed`. We look for these markings alone or in a
jumper name. A label such as `OPEN_DRAIN` gives no evidence. Missing or conflicting markings give
`unknown`. Neither equal nets nor different nets tell us whether a shunt is fitted.
We record `from.kind`, `from.positions`, and `from.state`.

### Displays, motors, and haptics

We look for these parts in KiCad, Eagle, and Fusion Electronics boards only. When we find
one, we write `displays`, `motors`, and `haptics` together in board order. We omit all three
on other boards, preserving their existing board-data output. Every entry has the same
`ref`, `body`, `at`, `side`, `rotation_deg`, `pins`, and `from` fields as an encoder.
`from` gives each answer's source; `nets` gives sources by role, and `bus` and `touch` give
sources by their nested field names. Unknown answers have a null source.

We require whole words in the footprint or device name, value, fields, or matching schematic
symbol. Library names prove nothing, and neither does a reference alone: a part named `LCD` or
`X-STEPPER` is mostly the plug for one. `display`, `screen`, `LCD`, `OLED`, `TFT`,
and `epaper` identify screens. `motor`, `stepper`, and `servo` identify motors. `haptic`,
`haptics`, `vibration`, `vibrator`, `ERM`, and `LRA` identify haptics; a vibration motor is a
haptic only. `motorized` and `undisplayed`
are near misses. A display connector or motor connector remains a connector.
A footprint named only by rows and pins, such as `1X22`, is a pin header, whatever its value says. A display
controller or motor driver chip remains a chip. We exclude connector and chip references,
and parts whose own text says connector, header, socket, plug, driver, controller, chip,
IC, interface, or adapter. An explicitly named `Controller` field describes the module's
controller and does not make the module a chip.

#### `displays[]`

| Field | Meaning |
|---|---|
| `kind` | `graphic`, `character`, `segment`, or `unknown` |
| `tech` | `lcd`, `oled`, `tft`, `epaper`, or `unknown` |
| `pixels` | Stated `[width, height]` in pixels, or `null` |
| `character` | Stated `{cols, rows}`, or `null` |
| `digits` | A stated positive count beside `digit` or `digits`, or in a `Digits` field; otherwise `null` |
| `controller` | A stated controller name, preserving spelling, or `null` |
| `bus` | `{type, nets}` with `type` of `spi`, `i2c`, `parallel`, or `unknown` and nets by `clock`, `data`, `select`, `reset`, and `dc` |
| `backlight` | An array in the same form as LED `channels`, using the same pin and circuit code, or `null` |
| `touch` | `null`, or `{kind, controller, nets}`; kind is `capacitive`, `resistive`, or `unknown`, with nets by `clock`, `data`, `select`, `reset`, and `interrupt` |
| `window`, `active` | Always `null`: no board file states the display window or active area |

A size such as `128x64` or `20x4` counts only in text that also names a display. With the
word `character` it gives columns and rows; with OLED, TFT, epaper, graphic, or pixels text,
it gives pixels. A plain LCD size has no proven unit and remains null.
OLED, TFT, epaper, or graphic text proves a graphic display. A plain LCD
without dimensions or a kind word has unknown kind. TFT refines LCD when both occur in the
same text. Counts and dimensions range from 1 to 100,000. We never derive dimensions from a
controller identifier. We keep `SSD1306` when the part states it, and any nonempty name in
an explicit `Controller` field. A `Touch controller` field similarly keeps the touch controller.

Only whole pin names or functions prove roles: `SCL`, `SCK`, `CLK`, or `CLOCK` for clock;
`SDA`, `MOSI`, `DATA`, or `DIN` for data; `CS` or `SELECT`; `RST` or `RESET`; and `DC` or
`D/C`. Both SCL and SDA prove I2C; both SCK and MOSI prove SPI. Text may explicitly name
parallel. We retain every pin in `pins` even when its role is unknown. Backlight pins are
`LED+`/`LED-`, `BL+`/`BL-`, `LEDA`/`LEDK`, `BLA`/`BLK`, or `A+`/`K-`; `LED_R+`,
`LED_G+`, and `LED_B+` (also with `BL_`) name color channels. Touch pin names use `T_`. `T_SCL` or `T_CLK` gives clock; `T_SDA` or `T_MOSI` gives data;
`T_CS` gives select; `T_RST` gives reset; and `T_IRQ` or `T_INT` gives interrupt. Net names alone prove no pin role.

For example, `OLED 128x64 SSD1306 I2C` with GND, VCC, SCL, and SDA pins gives graphic kind,
OLED technology, `[128, 64]` pixels, the stated controller, and the named clock and data nets.
Its backlight is null.

#### `motors[]` and `haptics[]`

A motor's `kind` is `stepper`, `dc`, `servo`, or `unknown`. Its `nets` has `plus`, `minus`,
`a_plus`, `a_minus`, `b_plus`, `b_minus`, `signal`, `power`, and `ground` roles, each nullable.
Names `+`, `PLUS`, `M+`, or `MOTOR+` prove plus, with matching minus names. `A+`, `A-`, `B+`,
and `B-` prove winding roles. `PWM` or `SIGNAL` proves signal, `VCC`, `VDD`, or `POWER`
proves power, and `GND` or `GROUND` proves ground.

A haptic's `kind` is `erm`, `lra`, or `unknown`, with `plus` and `minus` net roles. `on_when`
and `net` use the buzzer circuit code: `low`, `high`, `always`, or `unknown`, and the driving
net or `null`. We do not infer a winding, driver timing, motion, or vibration strength.

Contradictory kind or bus words give `unknown`; contradictory dimensions or controller names
give `null`. Grouped notes report conflicts. A pin with contradictory role names invalidates
role answers; multiple pads claiming one role must agree on the net. We keep up to 10,000
entries across the three lists, 512 pins per part, 16 fields per source, and 256 bytes per
reference, field, pin name, or net name. Grouped notes report omissions and unknown roles.
Repeated references have no assigned pins or center. Format-reader limits still apply.

### Encoders, switches, relays, and buzzers

When a board has any of these parts, we include the four lists `encoders`, `switches`, `relays`,
and `buzzers` together, each in board order. On other boards we leave all four out, so their file
does not change. An empty list means that we looked and found none.

Every entry has these fields:

| Field | Meaning |
|---|---|
| `ref` | The reference on the board |
| `body` | The name of the body in the design, or `null` when there is none |
| `at` | Center of the footprint at board level as `[x, y, z]`, worked out as in [`connectors[]`](#connectors), or `null` |
| `side` | `top` or `bottom` |
| `rotation_deg` | Counterclockwise turn of the footprint in the design |
| `pins` | The pads by number or name with their nets, as in [`buttons[]`](#buttons) |
| `from` | The source of each answer by field name: `layout`, `schematic`, or `null` for an unknown answer. `from.part` tells which file says what the part is |

#### What counts as one of these parts

The reference, the footprint, the value, or the name of the matching schematic symbol or device
has to say it in whole words. We ignore case, and `RotaryEncoder` counts as two words.

| Part | Words |
|---|---|
| Encoder | `rotary encoder`, or `encoder with` followed by `switch` or `button` |
| Slide switch | `slide` beside `switch` or `SW` |
| DIP switch | `DIP` beside `switch` or `SW`. `Switch DIP-8` alone does not count: it can be a chip in a DIP package |
| Rotary switch | `rotary` beside `switch` or `SW` |
| Toggle switch | `toggle` |
| Relay | `relay` |
| Buzzer | `buzzer`, `beeper`, `sounder`, `speaker`, or `loudspeaker` |

- A reference such as `SW1` or `RL3` alone proves nothing, and neither does the name of a library.
- A part is something else when its reference has the letters of a resistor, a capacitor, a coil,
  a connector, a diode, a transistor, a chip (`U`, `IC`), a jumper, or a test point, or when a
  name calls it a connector, a header, a socket, a holder, a driver, a controller, a regulator, an
  amplifier, or the like. An encoder whose name says `chip`, `sensor`, `magnetic`, or `hall` is a
  chip. An LED with the value `RELAY` is an LED.
- A part that is also named as a push button, a jumper, or a test point stays in that list. A rotary
  encoder with a push button is in `encoders` only.
- When two names call the part different things, such as a relay and a buzzer, we leave it out with
  a note.

A pin's role comes from the pad's number when it is a word, from the pin function that a KiCad
board stores, or from the matching schematic. The word has to be the whole name; dots, spaces,
and underscores do not count. When two names of one pad contradict each other, all answers that
need a role stay unknown, and a note says so.

We list up to 10,000 of these parts, with up to 512 pins each and 256 bytes for a pin's name or a
net's name. Notes report what we leave out. When several parts share a reference, they have no
pins and no center.

#### `encoders[]`

| Field | Meaning |
|---|---|
| `nets` | The nets of the pins named `A`, `B`, and `C`, `COM`, or `COMMON`, as `a`, `b`, and `common`; each can be `null` |
| `switch` | The pair of pins that the push button joins: `S1` and `S2`, or `SW1` and `SW2`. `null` when the encoder has no button: every pin is an A, B, or common pin or a mounting tab (`MP`), and no name speaks of a switch. Otherwise `"unknown"` |
| `detents_per_turn` | A whole number, or `null` when no text states it |
| `pulses_per_turn` | The same for pulses |

The two numbers come from the value or a field in words, such as `24 detents`,
`12 pulses per turn`, or `15 PPR`, or from a field named `Detents` or `Pulses per turn` that holds a
number. A part number such as `EC11-24` says nothing, and neither do `12/24 pulses`. When two texts
give different numbers, the answer is `null`, with a note.

#### `switches[]`

| Field | Meaning |
|---|---|
| `kind` | `slide`, `toggle`, `dip`, or `rotary`; `unknown` when the names differ |
| `ways` | The number of switches that move by themselves: 1 for a slide or toggle switch, and the number of levers of a DIP switch. `null` when `positions` is unknown |
| `positions` | What each position joins, as a list of pin pairs, or `"unknown"` |

For a DIP switch, `positions` has one entry for each way, in order: the pair of pins that this way
joins when it is on. We take it from the numbers and places of the pads. They have to run from 1 to
n along one row, and from n + 1 to 2n back along the other, so that pad 1 faces pad 2n. Any other
numbering, and a DIP switch called SPDT, DPST, or DPDT, stays unknown.

For the other switches, `positions` has two entries:

- With a common contact (`COM`, `COMMON`, or `C`) and contacts named `NC` and `NO`, the first
  position joins the common contact with `NC`, and the second joins it with `NO`. Several poles have
  numbers, as in `COM1` and `NO1`, and move together. Every pin needs such a name.
- A switch that a name calls SPST, with two pads, is open in the first position (an empty list)
  and joins its pads in the second.

Numbered throws, as on most rotary switches, and a switch with a middle position that is off stay
unknown.

#### `relays[]`

| Field | Meaning |
|---|---|
| `coil` | The two pins of the coil, or `"unknown"`. They are named `COIL`, or `COIL` with `1` and `2`, `+` and `-`, `P` and `N`, or `A` and `B`, and we give the first of these first. A relay with two coils stays unknown |
| `contacts` | One entry for each pole: the pins `common` (`COM`, `COMMON`, `C`), `open` (`NO`: open while the coil has no current), and `closed` (`NC`), each of which can be `null` |

A number at the end tells the poles apart, as in `COM2` and `NO2`. We list a pole when at least two
of its three pins are known. When two pins have the same name, that answer is `null`. Contact
numbers such as 11, 12, and 14 are not words, so they prove nothing.

#### `buzzers[]`

| Field | Meaning |
|---|---|
| `kind` | `active` or `passive` when a name says so, `speaker`, or `unknown` |
| `plus`, `minus` | The pins named `+`, `P`, `PLUS`, `POS`, or `POSITIVE`, and `-`, `N`, `MINUS`, `NEG`, or `NEGATIVE`, or `null`. On a part with two pads, one named end proves the other |
| `on_when` | The level that puts the supply across the part: `low` or `high` of `net`, `always` while the supply has power, or `unknown` |
| `net` | The net that something drives; `null` if unknown and for `always`. `from.on_when` is its source too |

We follow the nets exactly as for an LED; see [What lights it](#what-lights-it). The plus pin takes
the place of the anode. Without named pins we try a part with two pads both ways round, since only
one of them can lead from a supply to ground. A diode or a resistor directly beside the buzzer, on
the same two nets, does not stand in the way.

An active buzzer sounds at that level. A passive buzzer or a speaker only has current then: it needs
a signal that changes.

#### Example

```json
{
  "ref": "BZ1", "body": "BZ1", "at": [45.0, -28.0, 1.51], "side": "top", "rotation_deg": 0.0,
  "pins": [{"pin": "1", "net": "+5V"}, {"pin": "2", "net": "BZ_N"}],
  "kind": "active", "plus": "1", "minus": "2", "on_when": "high", "net": "BEEP",
  "from": {
    "part": "layout", "at": "layout", "pins": "layout", "kind": "layout",
    "plus": "layout", "minus": "layout", "on_when": "layout"
  }
}
```

### Sockets, plugs, and thickness

We write `thickness`, `sockets`, and `plugs` when you give a [module map](#the-module-map), for
every format whose parts and pads we read. A missing field means that we did not look; an empty
list means that no row of the table gave a socket or plug. For EasyEDA and Gerber files, a note
says that the table is not used.

`thickness` comes from the layer stack or the board's own thickness. When a reader has to assume
one, as for GenCAD and Fritzing, it is `null`. The heights of the pins then follow from the
thickness that the design has.

| Field | Meaning |
|---|---|
| `ref` | `sockets` only: the reference of the part, or of all parts joined with a plus sign, such as `J1+J2` for a socket made of two rows |
| `label` | `sockets` only: the one silkscreen text of the parts that is not a reference, a value, or a number; `null` when there is none or more than one |
| `interface` | The name in the interface file |
| `side` | `top` or `bottom`: the face that the holes of a socket are on, or that the pins of a plug stick out of |
| `seat_z` | `sockets` only: the height of the socket's upper face in the design, or `null` |
| `shoulder` | `plugs` only: how far the header's plastic reaches from the face `side` of the module's board solid, or `null` |
| `pins` | One entry for each pad, sorted by the name of its position |
| `from` | The source of each answer: `map` (the module map), `layout`, `schematic`, or `null` |

| Field of a pin | Meaning |
|---|---|
| `position` | A name from the interface file |
| `name` | What this board calls the pin, as in `connectors[]`, or `null` |
| `net` | The net of the pad, or `null` |
| `at` | The pad's center as `[x, y, z]` on the face `side`: 0 on the bottom, and the top of the board solid on the top |
| `pad` | The part's `ref` and the pad's `number` |

Join the pins of a plug and a socket by `position`. The boards may use other names for the same
pin, and we never compare names.

`seat_z` and `shoulder` stay `null` unless the board file itself holds the 3D body that proves
them. Each part needs exactly one body, and all parts of a socket or plug must give the same
height to 0.01 mm. A body from your computer, from KiCad's libraries, from your own table of
models, or of our own making does not count. Neither does an assembly file.

- For `seat_z` we take the highest point of the body, on the side of the holes.
- For `shoulder` we take only a plain block. A header with its pins in one file does not say
  where the plastic ends.

When `seat_z`, `shoulder`, and the pins' `at` are known, two boards lie `shoulder` plus the height
of the seat above the carrier's face apart.

#### The module map

`--module-map FILE.csv` for `read` and `convert` names a table of your own. We never guess which
part is a socket. The table reads like the one for `--model-map`: the first line names the
columns, in any order, a line that starts with `#` is a comment, and the first row that matches a
part counts. Rows right after it with the same `board`, `reference`, and `footprint` count for the
same part too, so a stacking header can be a socket and a plug.

| Column | Meaning |
|---|---|
| `board`, `reference`, `footprint` | Which parts the row is for. An empty cell matches every part, `*` stands for any text, and case does not count. A row needs a reference or a footprint |
| `kind` | `socket` or `plug` |
| `interface` | An interface file, looked up from the table's folder |
| `group` | Parts of one board with the same group, kind, and interface make one socket or plug, such as two single rows. Without a group each part stands by itself |
| `anchor` | `PAD=POSITION` for a pad of the parts that the row is for, or `REF.PAD=POSITION` for a pad of the group, such as `1=EN` or `J1.1=EN` |
| `side` | `top` or `bottom`. Without it a socket is on the side of its part, and the pins of a plug stick out of the opposite side |

#### The interface file

The interface file names the places of the contacts. Both boards use the same one.

```json
{
  "interface": "GRID16",
  "units": "mm",
  "seen": "looking down onto the socket",
  "positions": {
    "EN": {"at": [0, 0]},
    "MS1": {"at": [0, -2.54]}
  }
}
```

X counts to the right and Y counts up, seen looking down onto the socket. `units` and `seen` have
to read exactly like this. A name has at most 64 bytes, numbers go from -1000 to 1000, and two
positions are at least 0.1 mm apart. We read at most 1 MB and 1000 positions, and ignore other
keys. A name given twice is an error.

#### How pads get their positions

We look for the turn, at any angle, and the shift that lay every numbered pad on a position of its
own, within 0.25 mm. We never mirror a part to make it fit: a socket on the bottom and a plug
whose pins stick out of the top are mirror images in the design, and the other two are not.

- When the pads fit in more than one way, the anchor decides. A grid of 2 x 8 also fits turned by
  half a turn, so it needs one. Without an anchor, or with one that does not fit, we write no
  socket, and a note names the parts and the reason.
- A pad that lies on no position means no socket, with a note.
- Positions without a pad are fine, as on an older shield. A note gives their count and the first
  five names.
- Pads without a number, such as mounting holes, take no part, and a note says so.
- Pads of one part that share a number each need a position of their own. When they lie at one
  place, they count as one pad. A note tells of both.

We match at most 1000 pads for one socket or plug, and write at most 1000 of them for a board.

#### Example

A table for a board with a socket made of the rows J1 and J2, and a module whose pins stick out
of the bottom:

```csv
board,reference,footprint,kind,interface,group,anchor,side
carrier.*,J1,,socket,grid.json,X,J1.1=EN,
carrier.*,J2,,socket,grid.json,X,,
module.*,J1,,plug,grid.json,,16=EN,
```

`dutchman-electronics read carrier.kicad_pcb --out carrier --module-map modules.csv` then writes
this into `carrier/board-data.json`, here with two of the 16 pins:

```json
{
  "thickness": 1.6,
  "plugs": [],
  "sockets": [{
    "ref": "J1+J2",
    "label": "X-AXIS",
    "interface": "GRID16",
    "side": "top",
    "seat_z": null,
    "pins": [
      {"position": "EN", "name": null, "net": "XA1", "at": [120, -130, 1.51], "pad": {"ref": "J1", "number": "1"}},
      {"position": "VM", "name": null, "net": "XA9", "at": [120, -117.3, 1.51], "pad": {"ref": "J2", "number": "1"}}
    ],
    "from": {"interface": "map", "side": "layout", "position": "map", "name": null, "net": "layout", "at": "layout", "label": "layout", "seat_z": null}
  }]
}
```

### `surfaces[]`

We never guess which chip needs a heat sink. You say so in a table of your own, and we work out
where the sink sits. Pass the table to `read` or `convert` with `--heatsink-map FILE.csv`. We do
this for KiCad, Eagle, Fusion Electronics, Altium, IPC-2581, ODB++, LibrePCB, and tscircuit boards.
For the other formats a note says that the table is not used.

```csv
board,reference,footprint,value,kind
,U3,,,copper
old-board.brd,,*SOIC*,AMP*,chip
```

| Column | Meaning |
|---|---|
| `board`, `reference`, `footprint`, `value` | Which parts a line is for. An empty cell matches every part, `*` stands for any text, and case does not count. A line needs at least one of the last three |
| `kind` | `chip`: the sink sits on the chip's lid. `copper`: the chip gives its heat through vias to copper on the board's other face, and the sink sits there |

The columns come in any order. The first line that matches a part decides. A line right after it
with the same first four cells can add the other kind. A line we cannot use stops the command, and
the error gives its number. Notes name the lines and columns that were not used.

| Field | Meaning |
|---|---|
| `ref` | The chip's reference |
| `label` | The name printed beside it, as for an LED; else `null` |
| `kind` | `chip` or `copper` |
| `body` | The name of the chip's body in the design, or `null` |
| `at` | `[x, y, z]`: the center of the surface |
| `normal` | The direction in which the sink stands off: `[0, 0, 1]` up or `[0, 0, -1]` down |
| `along` | The direction of the surface's own x axis, which is the part's, as a unit vector |
| `size` | The surface's length along that axis and across it, in mm |
| `chip` | Only for `copper`: the chip's reference again |
| `net` | Only for `copper`: the net of the copper, or `null` |
| `bare` | Only for `copper`: `true` when the solder mask is open over the whole surface, `false` when it covers all of it, and `null` when it is open in part or the file does not say |
| `beside` | Only for `copper`: the other nets with copper on that face within 1 mm of the surface, sorted. A metal sink that is larger than the surface may touch them |
| `from` | The source of each answer by field name: `map` for `kind`, `layout` for what the board and its bodies give, and `null` for an unknown answer |

For example:

```json
{
  "ref": "U1", "label": "HOT", "kind": "copper", "body": "U1",
  "at": [20.0, -20.0, -0.035], "normal": [0.0, 0.0, -1.0], "along": [1.0, 0.0, 0.0],
  "size": [12.0, 8.0],
  "chip": "U1", "net": "HEAT1", "bare": false, "beside": ["NEAR"],
  "from": {
    "kind": "map", "label": "layout", "at": "layout", "size": "layout",
    "net": "layout", "bare": "layout", "beside": "layout"
  }
}
```

**On the chip.** We take the flat top of the chip's body in the design when that body is one
simple box along the part's own axes. A standard body has the typical size of its package. For
several bodies, any other shape, a box of an assumed height, or no body, `at` and `size` are
`null`, and a note says why.

**On copper.** We take the chip's largest pad with at least one via or plated hole of its own net
in it. The pad's own hole does not count. On the other face we join the pads, pours, and tracks of
that net with the rings of those holes. The surface is the largest rectangle along the part's axes
that lies wholly in this copper, covers the middle of those holes, and stays within 5 mm of the
thermal pad's outline. In detail:

- Holes up to 0.6 mm wide do not count as gaps. Wider ones do.
- `at` lies on the outer copper face, or on the pad's when the surface touches a pad. It includes
  neither the solder mask nor the finish.
- We try 400 lines on which the rectangle can start and end. Along slanted or round copper it can
  therefore be a few hundredths of a millimeter smaller than the largest one.
- We take a pour as the file saves it. An Eagle or Fusion file saves no fill, so we work it out from
  the design rules.
- A LibrePCB file never holds the copper of a plane. When a plane has the chip's net, the surface is
  unknown, as for a pour that was never filled. When a plane of another net may lie within 1 mm of
  the surface, `beside` is empty with the source `null`, and a note says so. Copper that is drawn
  as pads and traces works as in the other formats.
- With no such via, no such copper, or a pour of the net that was never filled, `at`, `size`, and
  `bare` are `null` and `beside` is empty with the source `null`. A note says why and names the
  part.

We list up to 1,000 surfaces, look at up to 20,000 copper shapes for each, and name up to 100 nets
beside each. Notes report when a limit is reached.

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
| `from` | For `color`, `circuit` (`lit_when`, `net`, and `rail`), and `series_ohm`: `schematic`, `parts list`, `layout`, or `null` when the answer is unknown. For `color`, `parts table` is also allowed. We use `parts list` for IPC-2581 values and fields |

The optional `light` column of `--model-map` states a single-channel LED's emitted color.
It accepts the color words in `channels[].color`, in any case, and takes precedence over
file evidence. We set `from.color` to `"parts table"` and build the type key and `on` look
from that color, just as for a color named in the files. A differing file color receives an
Info note naming the part and both colors. The independent `color` column only colors the
unlit body. An empty model with `light` keeps the body; `none` still removes it.
Non-LED parts, LEDs with several channels, and addressable LEDs receive a Warning with
the part and the table line, and keep their channel data. Tables without `light` keep
exactly the previous board data bytes. Both `read` and `convert` use these rules for
every format that writes board data, including the table's `board` selector.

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

## What counts as proof

### Is a part a connector

We require a numbered `J`, `X`, `CN`, `P`, `CON`, or `CONN` reference together with a
connector footprint name. A matching schematic symbol can prove the part is a connector
on its own. For Eagle we check the symbol of a gate with a confirmed pin connection.
A library name, a value, or a row of pads alone proves nothing. The kind that a tscircuit file
gives a part, such as `simple_pin_header`, counts as a footprint name.

We check whole words in the footprint or symbol name, ignoring case. We recognize
`connector`, `conn` (also followed by digits), `pinheader`, `pinsocket`, `header`,
`terminalblock`, `boxheader`, `jst`, `usbc`, `rj45`, and `rj11`. Punctuation separates words.

A footprint marked `Vertical` faces up on top and down on the bottom. `Horizontal`,
`RightAngle`, and `Right Angle` establish a horizontal opening. We cannot tell which
edge it faces from the turn alone. Missing or conflicting marks give `unknown`.

### Is a part an LED

A part is an LED when one of these holds:

- its footprint and pads are drawn as an LED body (the same decision that draws the body; the
  letters `led` at the end of `filled`, `sealed`, `controlled`, or `pulled` do not count);
- its reference is `LED` and a number;
- a footprint, library, symbol, or device name, or a value, has a word that begins with `led`,
  or holds `chipled`, `smdled`, `smtled`, `smartled`, or `rgbled`;
- it is a `D` reference whose whole value is a color, such as `GREEN`;
- a name or a value names a WS2812 or an SK6812.

A `D` reference alone is not enough. A part with the reference letters of a resistor, a
capacitor, a coil, a connector, a switch, a transistor, a fuse, or a test point is not an LED,
whatever it is called, and neither is a part called a driver, a controller, an OLED, or an LCD,
or one with fewer than two or more than eight pad numbers. `U` and `IC` parts are LEDs only when
they are addressable.

### Color and lens

A color comes from a word in the value, in a footprint, library, symbol, or device name, or in a
field whose name says color: `red`, `orange` (`org`, `orn`), `amber` (`amb`), `yellow` (`yel`,
`ylw`), `green` (`grn`), `blue` (`blu`), `purple`, `pink`, `white` (`wht`), and `rgb` or `rgbw`.
When two texts name different colors, we take none. A part number does not give a color: we have
no table from a source that we could check.

### Which pad is the anode

A pad's name can be the pad's number in the footprint (Eagle's pads are often named `A` and
`C`), the pin name that a KiCad board stores with the pad (`pinfunction`), or the pin name of
the schematic's symbol. `A`, `AN`, `ANODE`, and `+` name an anode. `K`, `C`, `CATHODE`,
`KATHODE`, and `-` name a cathode. On a part with two pads, one named end proves the other.
`1` and `2` prove nothing, and then `lit_when` is `unknown`.

For a part with several colors, the pins must name them: either an anode and a cathode for each
(`RA` with `RK`, and `GA` with `GK`), or one common `A` or `K` and a pin for each color (`R`, `G`,
`B`, or the color's word).

### Supplies and ground

A net's name tells what it is. A KiCad sheet path in front of the name (`/Power/+3V3`) is left
off.

| Net | Names |
|---|---|
| Ground | `GND` (also with a number or an underscore and more, such as `GND2`), `AGND`, `DGND`, `PGND`, `SGND`, `CGND`, `GNDA`, `GNDD`, `GNDPWR`, `VSS`, `AVSS`, `DVSS`, `0V` |
| Supply | A voltage (`5V`, `3V3`, `3.3V`), the same after a `+` (`+3V3`, `+12V_MOTOR`), `+BATT`, and `VCC`, `VDD`, `AVCC`, `AVDD`, `DVDD`, `IOVDD`, `VBUS`, `VUSB`, `VIN`, `VBAT`, `VSYS`, or `VMOT`, alone, with a number, or with an underscore and a voltage (`VDD_3V3`). `VCC_EN` is a signal |

A net is also a supply when a KiCad board stores a `power_out` pin on it, or when the schematic
has a power symbol for it. A name that says ground is ground even then. A net whose name
begins with `-`, or holds `GND`, `VSS`, `VEE`, or `EARTH`, is never taken for a supply.

### What lights it

From each end of the LED we go through resistors that are alone on their net, at most eight,
until we reach a supply, ground, or a net that something drives (a chip, a connector, a
switch). We pass no resistor twice. A diode, a coil, a fuse, a solder jumper, or a resistor
array in the way ends the walk, and so does a second LED in series.

| Anode side | Cathode side | `lit_when` | `net` | `rail` |
|---|---|---|---|---|
| supply | ground | `always` | `null` | the supply |
| supply | driven net | `low` | that net | the supply |
| driven net | ground | `high` | that net | `null` |
| supply | transistor to ground | `high` | the net on its base or gate | the supply |
| transistor to a supply | ground | `low` | the net on its base or gate | that supply |
| anything else | | `unknown` | `null` | the supply, when one side reaches one |

A transistor is passed only when the pin names of all its pads say which is the base or gate
(`B`, `G`), the collector or drain (`C`, `D`), and the emitter or source (`E`, `S`). Its
emitter or source must be on ground (on the cathode side) or on a supply (on the anode side).
On the way to the net that drives its base or gate, resistors to ground or to a supply are taken
to hold its level only.

A logic gate or a buffer is a chip like any other: `net` is its output.

### Addressable LEDs

`data_in_net` and `data_out_net` are the nets of the pins named `DIN` (or `DI`, `IN`) and
`DOUT` (or `DO`, `OUT`); `rail` is that of `VDD` (or `VCC`, `5V`, `+5V`). Without pin names they
are `null`. The chain is followed from each data output through series resistors.

### `from`

`schematic` means the answer needed the schematic; `layout` means the board file alone gives
it.

## Schematics

The schematic of a board is the file of the same name beside it (`board.sch` for `board.brd`).
When it is there, `source.files` names it
(for KiCad, `board.kicad_sch` and the sheet files below it). Without it, we answer from the board alone.

From an Eagle or Fusion schematic (`.sch`) we read which pad of each part is which pin of its
symbol, and each part's value and its library, device set, and device names. The nets are the
board's. A part whose package differs from the board's is taken to be another part, and the
schematic is not used for it.

We do not read supply symbols from an Eagle schematic: supplies and ground go by the names of
their nets. A connection of one pin to several pads is left out with a note. Both wait for a
schematic of our own that has them.

From a KiCad schematic (`.kicad_sch`, with its sheets, read as in
[the schematic reader](support/kicad-schematic.md)) we read each part's value, its library and symbol
names, its color fields, the fields that speak of detents or pulses, and the name and number of each pin that is on a net. The nets are the
board's. A part whose `Footprint` field names another footprint than the board's is taken to be
another part. A power symbol makes the net of its value a supply: on every sheet for a global
symbol, and on its own sheet for a local one. The name rules for ground and for negative supplies
still hold.

A standard chip LED has the height that the board file gives the part. Where the file gives
none, we use a typical one: 0.7 mm for 0603 and 1206, and 0.75 mm for 0805. `at` is the top of
that body above the top part plane, or the mirrored point below the bottom part plane. Other
sizes keep their previous heights.
