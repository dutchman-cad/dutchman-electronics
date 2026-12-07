# Eagle XML source register

We plan an XML `.brd` reader for Eagle and Fusion Electronics. This is a
research register, not an approved file-format specification. We apply
[LEGAL.md](../../LEGAL.md) separately to documentation, parser code, and boards.
Public availability alone does not establish permission to reuse a source.

## Verification status — December 7, 2026

We could not reach Autodesk: an HTTPS request to the download page failed
with DNS resolution failure. No external document, DTD, installer, parser code,
or board was downloaded or read for this plan. Consequently we cannot quote
unseen license lines, claim that current installers exist, or approve Autodesk
material under LEGAL.md. The URLs below are research starting points, not
verified citations for format facts. Publication dates and exact license quotes
remain required before those sources can inform a reader. We do not substitute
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
| Eagle 9.x free for Linux | [Free download](https://www.autodesk.com/products/eagle/free-download), Autodesk | A currently published official Linux installer URL, version, checksum, supported platform, activation availability, and download date. Quote the exact free-license clause permitting our fixture-making purpose, and its size/layer/use restrictions. No installer availability or free-license permission is established here. |
| Fusion Electronics on macOS | [Fusion](https://www.autodesk.com/products/fusion-360/overview), Autodesk | Exact installed build and account entitlement, terms permitting our own test exports, and ability to save/export XML `.brd`. An existing installation alone does not establish export capability or sharing rights. |
| Applicable Autodesk terms | [General terms](https://www.autodesk.com/company/terms-of-use/en/general-terms), Autodesk | Exact effective date and product-specific terms, with verbatim relevant clauses. We have no verified quote. Marketing descriptions of “free” are insufficient. |

The Linux route is conditional, not a promise that a discontinued product can
still be downloaded, activated, or used free for this purpose. We will not use
unofficial installer mirrors or bypass activation. If free use excludes these
fixtures or limits layers, we will use an entitled Fusion installation for the
affected boards. Neither route may export customer boards.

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
