# Eagle XML source register

We plan an XML `.brd` reader for Eagle and Fusion Electronics. This is a
research register, not an approved file-format specification. We apply
[LEGAL.md](../../LEGAL.md) separately to documentation, parser code, and boards.
Public availability alone does not establish permission to reuse a source.

## Verification status — December 7, 2026

We checked by web search on December 7, 2026; we did not download any Autodesk
file, DTD, parser or board.

- Autodesk's [EAGLE announcement and FAQ](https://www.autodesk.com/eagleannouncement)
  says EAGLE Free remained available until June 7, 2026 and that the free
  electronics environment continues in Autodesk Fusion for personal use. The
  last standalone release was 9.6.2 (May 2020). So the standalone Eagle route
  for making fixtures is closed, and we make every fixture in Fusion.
- `eagle.dtd` shipped in Eagle's `doc` folder with a CadSoft copyright header
  (one copy reads "EAGLE version 6.0.0 DTD", "Copyright (c) 2011 CadSoft Computer
  GmbH"). Search excerpts suggest the header permits using the file to write
  programs that read or write EAGLE files, but we have not read the full header.
  We will quote it verbatim from the copy in our own Fusion installation, if it
  ships one, before deciding.

The URLs below are starting points. Publication dates and exact license quotes
remain required before a source can inform a reader. We do not substitute
remembered layout details for evidence.

| Candidate description | URL and publisher | Date / published license line | LEGAL.md decision |
|---|---|---|---|
| `eagle.dtd` shipped with Eagle, including historical CadSoft distributions | [Autodesk Eagle downloads](https://www.autodesk.com/products/eagle/free-download); Autodesk / CadSoft; record the exact installer and DTD path when acquired | Publication date unverified. License quote unavailable: we have not obtained the DTD or its accompanying terms. A copyright notice alone would not grant reuse. | **Not cleared.** Inspect the DTD's own header and distribution terms before using it. Accept only if the applicable terms permit this use under LEGAL.md; otherwise learn from our own exports. Do not commit the DTD by default. |
| Published Eagle XML format documentation / manual | [Eagle documentation entry point](https://www.autodesk.com/products/eagle/overview), Autodesk / historical CadSoft documentation | Specific XML document, revision, date, and license quote not yet verified. | **Not cleared.** Locate an actual public format description and quote its terms; general product help is not evidence of XML semantics. Do not treat SDK or ULP documentation as a substitute. |
| Fusion Electronics help, including layer and export descriptions | [Fusion help](https://help.autodesk.com/view/fusion360/ENU/), Autodesk | Rolling documentation; publication date and license quote unverified. | **Not cleared.** Public vendor prose is usable only after checking restrictions. This is a discovery URL, not a citation for layer IDs or exported units. |

For each cleared document we will record its direct URL, title, publisher,
revision/publication date (or explicitly “not stated”), retrieval date, checksum,
and the **verbatim license line as published**, including any linked conditions.
We will distinguish permission to read for interoperability from permission to
redistribute text. If no permissive terms can be established, we will keep it
out of the reader's evidence and use controlled exports instead.

## Program access and fixture permissions

| Candidate | URL / publisher | Evidence still required |
|---|---|---|
| Fusion for personal use, electronics environment, on macOS | [EAGLE FAQ](https://www.autodesk.com/eagleannouncement), [Fusion](https://www.autodesk.com/products/fusion-360/overview), Autodesk | Exact installed build, the personal-use terms clause covering our own test boards, and whether Fusion saves or exports an XML `.brd`. |
| Standalone Eagle 9.x free | Autodesk | **Closed:** EAGLE Free ended June 7, 2026. We use no unofficial installer mirrors and bypass no activation. |
| Applicable Autodesk terms | [General terms](https://www.autodesk.com/company/terms-of-use/en/general-terms), Autodesk | Exact effective date and product-specific terms, with verbatim relevant clauses. |

No route may export customer boards.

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
