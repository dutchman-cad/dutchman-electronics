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


## Circular pour pens and thermal screening

We use only XML and copper Gerber files whose SHA-256 matches
[fixtures/eagle/MEASURED.md](../../fixtures/eagle/MEASURED.md), under its stated
CC BY-SA 4.0 terms. We read local files without downloading anything and commit
none of them. No installation files, SDKs, importers, or vendor program code
supply these rules. The [pen observations](format-notes.md#circular-fill-pens)
state the saved-version scope. They report agreement, disagreement, and
projected area differences. They also state the limits of the thermal screening. Individual hashes and
measurements remain in the local hand-off.

The tests are original CC0 XML written by hand, with exact dimensions in
[their README](../../crates/eagle-brd/tests/written-boards/pen-fit/README.txt).
They check the geometry and warnings, and do not serve as export evidence.
The circular opening uses the existing permissively licensed `geo` dependency;
we add no dependency or external source code.
