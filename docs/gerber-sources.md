# Gerber reader: the specifications it follows

The `gerber` crate (issue #198) reads Gerber X2 layer files, XNC (Excellon) drill files and the
Gerber job file. Everything it knows about these formats comes from the three public
specifications below, published by Ucamco on ucamco.com, and from Gerber and drill files we
exported ourselves from our own CC0 test boards (Altium Designer 26.12.2 and KiCad 10.0.8).
No other reader's code was used.

The PDFs are not in this repository: their terms forbid passing them on (see below). Download
them from Ucamco's site; the SHA-256 lets you check you have the same file.

| Specification | Revision | Pages | SHA-256 of the PDF |
|---|---|---|---|
| The Gerber Layer Format Specification | 2026.05 | 219 | `ac9e9899f573d69e472b2112f1ae879c70f6cd13e17db41a1c885caf69961662` |
| The Gerber Job Format Specification | 2020.08 | 30 | `9e15ca9986c6de8e2a96a5236afc3aa0dfa092381f68652011738a5438c8aeaa` |
| XNC, the PCB CAD to CAM Exchange NC format (a subset of IPC-NC-349, aka Excellon) | 2021.11 | 21 | `e583ad3bece77b8f5b00dca90027b2b13bd16991bbfd4e899ac4e8ba2a61e4be` |

File names as downloaded: `gerber-layer-format-specification-revision-2026-05_en.pdf`,
`gerber-job-format-specification-revision-2020-08_en.pdf`,
`xnc-format-specification-revision-2021-11_en.pdf`.

## What their terms say, in short

Each document is © Ucamco NV, Gent, Belgium, with all rights reserved. In our own words:

- **The documents themselves** may not be redistributed, reproduced, published or translated
  without Ucamco's written permission (Layer Format section 1.4, Job Format section 5, XNC's
  closing "Copyright" page). XNC adds one exception: the software organizations named on its
  front page may publish it unchanged.
- **No licence is granted** to the intellectual property in the Layer and Job Format
  specifications by publishing them.
- **Developers of software interfaces** that use the name Gerber Format or the specifications
  agree, per the Layer and Job Format texts, to make a reasonable effort to follow the latest
  revision (including the Layer Format's conformance section 2.12), and not to rename the
  format, associate it with data that does not conform, make derivative versions or extensions
  without Ucamco's approval, interpret the data differently, or suggest Ucamco does not own it.
- **Gerber Format** is a registered trademark of Ucamco.
- All three are provided as is, without warranty.

## What we do because of that

- We never commit the PDFs, and we do not copy their text into code, comments or docs. Code
  names commands and attributes by their identifiers (`%FS`, `G36`, `.FileFunction`) and cites
  the section, for example "Layer Format 4.10".
- The reader follows the latest revision we have (table above). When Ucamco publishes a new
  one, we update this table and the reader.
- We read only what the specifications define. Anything else a file contains is a `Note`, and
  we add no extensions of our own to the format.
- We call the format by its own name and use "Gerber Format" only to say which files the reader
  works with (see LEGAL.md, Trademarks).

## Open question for LEGAL.md

LEGAL.md allows "public vendor documentation with no restriction on use". These
specifications are public and free to download, and Ucamco asks software developers to
implement them, but they do attach the conditions above to anyone who builds a software
interface on them. Before the reader is merged, LEGAL.md should say whether that counts as an
allowed source, and name these three documents (as it names KiCad's file-format
documentation).
