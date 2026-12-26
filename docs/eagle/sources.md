# Eagle XML source register

We plan an XML `.brd` reader for Eagle and Fusion Electronics. This is a
research register, not an approved file-format specification. We apply
[LEGAL.md](../../LEGAL.md) separately to documentation, parser code, and boards.
Public availability alone does not establish permission to reuse a source.

## Verification status — December 7, 2026

- Autodesk's [EAGLE announcement and FAQ](https://www.autodesk.com/eagleannouncement)
  says EAGLE Free remained available until June 7, 2026, and that the free
  electronics environment continues in Autodesk Fusion for personal use. The last
  standalone release was 9.6.2 (May 2020).
- We do not use the `eagle.dtd` that Eagle installations ship, and we open no file
  from an Eagle or Fusion installation.

## What the reader learns from

Eagle XML boards are self-describing: element and attribute names, units, and
layer numbers are in each file. We learn the format only from:

- **Openly licensed published boards**, listed with their licenses in the
  [test-board plan](fixtures.md): we compare boards and count their elements.
  LEGAL.md allows files whose terms allow inspection and sharing what we learn.
- **Public vendor documentation with no restriction on use**, if we cite one,
  with its URL, date, and the terms as published.

Each claim the reader relies on names the board (or boards) it was observed on.

That we close an open board edge with a package's Dimension wires is a rule of our own, tested
with boards that we wrote by hand
([format notes](format-notes.md#board-edge-drawn-in-a-part)).

## What we read of a schematic

For the board data file ([board-data.md](../board-data.md)) we read a few elements of an Eagle or
Fusion `.sch`. What shows them is our own CC0 board
[f11-schematic](../../crates/eagle-brd/tests/boards/fusion/f11-schematic), in
`f11-schematic.sch` (its root says `<eagle version="9.7.0">`). All paths below start at
`eagle/drawing/schematic`.

| Element (under `libraries/library`, unless said) | Attributes we use | What f11 shows |
|---|---|---|
| `libraries/library` | `name` | One library, `fixtures` |
| `symbols/symbol` | `name` | `R`, `CONN2`, and `FIXT3` |
| `symbols/symbol/pin` | `name` | Pins named `1`, `2`, and `3` |
| `devicesets/deviceset` | `name` | `R0603`, `TH2`, and `FIXT3` |
| `devicesets/deviceset/gates/gate` | `name`, `symbol` | One gate `G$1` in each set; its `symbol` is the name of a symbol of the library |
| `devicesets/deviceset/devices/device` | `name`, `package` | `name=""`; the `package` of R1's device, `R0603`, is R1's package on the board |
| `devices/device/connects/connect` | `gate`, `pin`, `pad` | `gate="G$1" pin="1" pad="1"`; in every one of them the pin and the pad are the same text |
| `parts/part` (under the schematic) | `name`, `library`, `deviceset`, `device`, `value` | Seven parts with the board's references, such as `R1` with `value="10k"` and `device=""` |

We do not read the sheets, nets, instances, or a pin's `direction`.

The following are assumptions that f11 cannot show. Each waits for a test board of our own,
`f14-led-schematic`, which we have not made yet:

- `pin` of a `connect` is the name of the symbol's pin and `pad` the name of the package's pad,
  also when the two differ (an LED with the pins `A` and `C` on the pads `2` and `1`).
- A gate's `symbol` picks the right symbol when a part has several gates.
- A device whose `name` is not empty is chosen by the part's `device`.
- A `pad` that lists several pads separates them with white space. We omit such a connection and
  say so in a note.
- A library from an online library has a `urn`, and a part names it in `library_urn`, as in board
  files.
- A part without a `value` has no value of its own.
- Supply symbols, nets, labels, and part attributes such as a color: we read none of them.

## Parser dependency and forbidden sources

We propose [quick-xml](https://crates.io/crates/quick-xml), published by the
quick-xml contributors, as a generic Rust XML tokenizer, **not** an Eagle format
source. Its expected MIT license must be confirmed for the pinned release,
including its license notice and transitive dependencies, before adding it.
Release date, exact license quote, and checksum remain unverified in this change.
Streaming events allow explicit depth, byte, and object limits without building
an unbounded XML tree. No dependency or code is added here.

We have selected no third-party Eagle parser. A parser independently verified
as MIT, Apache-2.0, or BSD may be considered later with its exact version,
license quote, and attribution; none is approved or read in this change.

We explicitly forbid and have not fetched or read:

- KiCad's Eagle importer and **all KiCad source**, including source mirrors;
- any GPL, LGPL, or AGPL Eagle parser or importer in any other tool;
- Autodesk SDKs, format toolkits, restrictive ULP-derived code, vendor samples,
  and decompiled programs; confidential or NDA material;
- downloaded third-party boards, employer boards, and customer boards.

Any automation of the authoring application must stay separate from reader
research. We will check the applicable policy and terms before using electronics
scripting. A builder can supply coordinates and export a board; its API or ULP
implementation cannot become a format specification. We will write our own
builder, copy no vendor sample, and derive reader behavior only from the saved
CC0 board and its recorded numbers.

## Legend and pad measurements

We also inspected published boards with the Gerber files that the program wrote, supplied
locally for measurement only. We copied no boards, artwork, or letter shapes. We matched
routed geometry after allowing for CAM translation and checked text positions against the
export rather than treating a file name as proof of the same saved state. The measurements
and the CC0 exports still needed are in [the format notes](format-notes.md#readable-right-angle-text).

The paired exports did not establish the offset pad's extension. Its fallback and the
CC0 reference still needed are in [the offset pad notes](format-notes.md#offset-pad-fallback).

The paired mask artwork establishes a rectangle's midpoint pivot at right angles.
[The rectangle notes](format-notes.md#rotated-rectangles) distinguish that measurement from
the general-angle geometric extension and list the CC0 exports still needed.
