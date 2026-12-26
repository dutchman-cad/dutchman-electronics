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

For rotated rectangles and offset pads we compared SparkFun boards (CC BY-SA 4.0) with the Gerber
files beside them; [the measured boards](../../fixtures/eagle/MEASURED.md) lists each with its
commit and SHA-256, and [the rectangle](format-notes.md#rotated-rectangles) and
[offset pad](format-notes.md#offset-pads) notes name the board for each claim.

That we close an open board edge with a package's Dimension wires is a rule of our own, tested
with boards that we wrote by hand
([format notes](format-notes.md#board-edge-drawn-in-a-part)).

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

## Legend measurements

For turned texts and the size of the vector font we compared SparkFun boards (CC BY-SA 4.0) with
the Gerber files beside them. [The measured boards](../../fixtures/eagle/MEASURED.md) lists each
with its commit and SHA-256. We commit none of them and copy no artwork or letter shapes. The
results, with the board for each claim, are under
[Readable right-angle text](format-notes.md#readable-right-angle-text).

For the choice of printed part layers, we also use the supplied comparisons of
Acrobotic Ai_Breakout_RN52 and Ai_Breakout_TXB0108 (CC BY-SA 4.0), hendersa BESCape
(CC0 1.0), and NorthernWidget Project-Ophiura (CC BY-SA 4.0). Their board and legend
file paths, commits, SHA-256 checksums, makers, and licenses are in the two tables
of [the measurement register](../../fixtures/eagle/MEASURED.md). The results are
under [Which part texts are printed](format-notes.md#which-part-texts-are-printed).
These comparisons establish that different exports print different layer sets;
they do not supply a way to infer that choice from a board's visible flags or
saved version. We commit no board, export, artwork, or font data from these
sources. The implementation tests use hand-written XML of our own, with its
CC0 declaration and known numbers in
[the fixture README](../../crates/eagle-brd/tests/written-boards/part-text/README.txt).

For `_tsilk` and `_bsilk`, we use no export evidence. Selecting finished
silkscreen by these exact names, ignoring case, and replacing the
normal layers only when it draws half the parts again, or adding to them, are our choices. We have no licensed artwork that
proves such a layer was printed. We do not infer a pairing rule for custom
layers; mirrored packages keep the named side as an assumption. The format
syntax stays as documented here; policy tests use only
[our hand-written CC0 boards](../../crates/eagle-brd/tests/written-boards/made-silk/README.txt).
See [the coverage policy](format-notes.md#finished-silkscreen-layers).
