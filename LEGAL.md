# Legal and provenance policy

Dutchman Electronics reads circuit-board files written by other programs. We build those readers clean-room: everything a reader knows about a format must trace back to files we are entitled to have and to public information. This page says which sources are allowed, which are not, and how to raise a concern. It applies to every contribution. If something you want to contribute does not fit it, don't contribute it yet: open an issue and ask.

This is a working policy written by engineers, not legal advice.

## Two separate declarations

We ask for two different statements, for two different things:

1. **Provenance of reader code and format specs** (this page). Every pull request that adds or changes a format reader or a format description carries the provenance sentence below.
2. **Test boards** (CONTRIBUTING.md). Every committed test board carries the CC0 declaration line in its README.txt. The one exception is the open-hardware boards made by others (`crates/kicad-pcb/tests/open-hardware`): each keeps its own accepted Creative Commons license (CC0, CC-BY 4.0 or CC-BY-SA 4.0), named in its README.txt with its source and attribution. A test enforces both.

## Allowed sources

A reader, or a written description of a format, may be derived only from:

- **Files you are legally entitled to possess**, above all boards you designed yourself, or files whose terms allow inspection and sharing what you learn from them.
- **Observing those files' bytes**: hex views, structure listings, and comparing files you made with one controlled change between them.
- **Public information**: open standards, published papers, and public vendor documentation with no restriction on use.
- **Open-source code under a permissive license** (MIT, ISC, BSD, Apache-2.0), with attribution: name the source in the pull request, and keep its license and copyright notice wherever code is reused. ISC is allowed for the same reason as MIT: it asks only for the copyright and permission notice to be kept, with no copyleft.

### KiCad

The KiCad reader (`.kicad_pcb`) is derived only from KiCad's published file-format documentation (the "File Formats" section of KiCad's developer documentation) and from real board files: boards we make in KiCad ourselves, and openly licensed open-hardware boards. Never from KiCad's source code, which is GPL (see below).

The KiCad schematic reader (`.kicad_sch`) is derived only from the same documentation, from schematics we make ourselves, and from the netlists that KiCad, run as a program, writes for them.

### Eagle

The planned Eagle XML reader (`.brd`) is derived only from openly licensed open-hardware boards published by their makers (CC0 1.0, CC BY 4.0 or CC BY-SA 4.0, as CONTRIBUTING.md accepts), and from public vendor documentation with no restriction on use. We commit none of those boards: `fixtures/eagle/fetch.sh` downloads them, pinned by commit and SHA-256, with attribution in `fixtures/eagle/ATTRIBUTION.md`. Never from the DTD or any other file of an Eagle or Fusion installation, and never from another tool's Eagle importer (see below). See [the plan](docs/eagle/plan.md).

### Fritzing

The Fritzing reader (`.fzz`, `.fz`) is derived only from published sketches with an open license (CC0 1.0, CC BY 4.0, or CC BY-SA 4.0), pinned by commit and SHA-256 in [docs/fritzing/sources.md](docs/fritzing/sources.md), and from the W3C's SVG 1.1 and CSS 2.1 Recommendations. We commit none of those sketches. Never from Fritzing's program code (GPL), and never from another program that reads the format. Its parts library (CC BY-SA 3.0) is not used, and no part of it is committed.

### DipTrace

The DipTrace reader (`.dipxml`) is derived only from the XML format specification that DipTrace's maker publishes on its own site, and from boards we made ourselves in DipTrace Freeware, with the Gerber and drill files it exported from them. The specification states no license and no restriction on use; we quote single lines beside the facts they prove and do not commit the document. Its address, its SHA-256, and what we took from it are in [docs/diptrace/sources.md](docs/diptrace/sources.md). Never from KiCad's DipTrace importer or any other program that reads the format, and never from the files of a DipTrace installation.

### ODB++

The planned ODB++ reader is derived only from ODB++ exports we make ourselves from our own CC0 test boards, with KiCad used as a program. The ODB++ specification is offered by Siemens under terms that limit its use, so we do not use it; [docs/odbpp/sources.md](docs/odbpp/sources.md) records what we checked. Never from KiCad's ODB++ exporter source or any other ODB++ reader's or writer's code.

### LibrePCB

The LibrePCB reader (`crates/librepcb`) is derived only from projects that their makers publish under CC0 1.0, CC BY 4.0, or CC BY-SA 4.0, with the Gerber and drill files published beside them, including the sample projects that LibrePCB publishes separately under CC0 1.0 (`librepcb-test-data`), and from the Layers page of the LibrePCB user manual (CC0 1.0). [docs/librepcb/sources.md](docs/librepcb/sources.md) lists each board with its license, commit, and SHA-256; we commit none of them. Never from LibrePCB's source code, which is GPL, nor from the developer documentation generated from it, nor from another reader of the format.

### GenCAD

The GenCAD reader (`crates/gencad`) is derived only from GenCAD exports we make ourselves from our own CC0 test boards, with KiCad used as a program. We found no published specification with terms that allow its use ([docs/gencad/sources.md](docs/gencad/sources.md)), so we use none. Never from KiCad's GenCAD exporter source or any other GenCAD reader's or writer's code.

### Gerber and XNC

The Gerber reader (`crates/gerber`) is derived only from three documents Ucamco publishes on ucamco.com, and from Gerber, job, and drill files we exported ourselves from our own CC0 test boards:

- The Gerber Layer Format Specification, revision 2026.05
- The Gerber Job Format Specification, revision 2020.08
- XNC, the PCB CAD to CAM Exchange NC format, revision 2021.11

Their SHA-256 checksums and a summary of their terms are in [docs/gerber-sources.md](docs/gerber-sources.md). These documents are free to read but not free of conditions, and we follow them: we never commit the PDFs, copy none of their text into code, comments, or docs (code names commands by their identifiers and cites sections), follow the latest revision, read only what they define, add no extensions of our own, and use "Gerber Format", Ucamco's trademark, only to say which files the reader works with. Never from another Gerber or drill reader's code (gerbv and KiCad's GerbView are GPL).

Some writers put things in their files that these documents do not define. The reader accepts only the ones listed in docs/gerber-sources.md ("What we learned from our own exports"), each with the export we observed it in.

The file roles the reader accepts, compared without regard to case: `Copper`, `Plated`, `NonPlated`, `Profile`, `Soldermask`, `Legend`, `Paste`, and `Component`, as the Layer Format Specification spells them; and `SolderMask` and `SolderPaste`, which KiCad 10.0.8 writes in its job files (our export `crates/gerber/tests/boards/kicad-all-features`).

### ZIP archives

A Gerber set may come as one ZIP. The command reads the archive itself (`crates/dutchman-electronics/src/zip.rs`), derived only from PKWARE's public ZIP specification, APPNOTE.TXT version 6.3.10. Its terms allow using it to write programs that read and write ZIP files and forbid copying or passing on the document, so we never commit it, copy none of its text, and cite sections. Deflate data is inflated with the `miniz_oxide` crate (MIT, Zlib, or Apache-2.0). Never from another ZIP reader's code. Details are in [docs/gerber-sources.md](docs/gerber-sources.md).

### Tar and gzip archives

We read tar and gzip framing in `crates/dutchman-electronics/src/tar.rs`. Sources are
[RFC 1952](https://www.rfc-editor.org/rfc/rfc1952), section 2.3.1 (member header,
optional fields, flags, CRC32, and ISIZE), and
[RFC 1951](https://www.rfc-editor.org/rfc/rfc1951), section 3 (deflate, decoded by
our existing miniz_oxide dependency). The openly published Open Group
[pax utility specification](https://pubs.opengroup.org/onlinepubs/9699919799/utilities/pax.html),
“ustar Interchange Format” and “pax Interchange Format,” describes the 512-byte
headers, octal sizes, checksum, type flags, prefix paths, and extended records.
We use no other archive reader's code. Tests construct archives from bytes and
our existing CC0 Gerber fixtures. GNU long-name records use the `././@LongLink`
name and type `L`; they supply the next entry's path. Unsupported metadata and
special file types receive notes. We never extract files to disk.


## Forbidden sources

Reader code and format descriptions must not be derived from, and must not contain, any of these:

1. **Vendor SDKs and toolkits**: Altium's SDK, its scripting API documentation, headers, type libraries, and sample code, and any other vendor's format toolkit. (Test-board builder scripts may use Altium's scripting; see below. Reader code may not learn from it.)
2. **Decompiled or disassembled vendor programs.** You may study the files a program writes, never the program that writes them.
3. **Confidential material**: anything under NDA, internal vendor documents, leaked specifications, or anything obtained by breaking an agreement or an access control.
4. **Copyleft code**: anything under GPL, LGPL, or AGPL. This explicitly includes KiCad's Altium importer (`pcbnew/plugins/altium`, GPL-3), every other copyleft Altium parser, and all of KiCad's own source code (GPL). Do not read such code at all while working on reader code, not even as a hint.
5. **Files you may not possess or share**, including any employer's or customer's boards.
6. **Circumventing protection.** We do not decode content protected by encryption, license enforcement, or other access controls, and we accept no keys, tools, or format knowledge whose purpose is getting around such a measure.

## Conflict-of-knowledge rule

If what you know about a format could reasonably have come from a forbidden source (for example you are or were under NDA covering it, or you worked with the vendor's SDK for it), do not contribute reader code or format descriptions for that format. Working the same thing out again yourself does not fix this: each claim must trace back to an allowed source, not to memory. Every other part of the project (other formats, the board model, tooling, docs, test boards) is open to you.

## Provenance sentence

Every pull request that adds or changes a reader (a format crate's `src/`) or a format description (`docs/formats/`) must include this sentence in its description, ticked in the pull-request template, and only if it is true:

> I derived this contribution solely by analyzing files I am legally entitled to possess and from publicly available information. I did not use vendor SDKs, decompiled binaries, confidential or NDA-covered material, or any source listed as forbidden in LEGAL.md.

A CI check refuses such a pull request without it. If you cannot truthfully say it, the contribution cannot be accepted as it stands.

## Test-board builder scripts

Scripts that make test boards inside Altium may use Altium's built-in scripting: they only place objects at given coordinates and save the result. They never feed knowledge of the file format into the reader. The reader learns only from the saved files and the numbers each board was made with. The same holds for KiCad: scripts that make test boards may use KiCad's own board scripting (pcbnew's Python module) and its command-line exports (for example the VRML export, to measure where KiCad puts a 3D model). We run KiCad only as a program; we never read its source code, and the reader learns only from the saved files and from what those exports show. Builder scripts live apart from reader code (in a `fixtures/` folder, or outside this repository) and must be our own code, not copies of vendor examples.

## Trademarks

Altium, Altium Designer, KiCad, and the other product and format names mentioned in this repository are trademarks of their owners. We use them only to say which files a reader works with. Dutchman Electronics is not affiliated with, endorsed by, or sponsored by any of them.

## Raising a concern or asking for a takedown

If you believe something here came from a forbidden source, infringes a right you hold, or breaks this policy:

- Open an issue for anything that can be discussed in public. For anything private, use this repository's private reporting: [Security tab → Report a vulnerability](https://github.com/dutchman-cad/dutchman-electronics/security/advisories/new).
- Name the files, commits, or sections concerned and why.
- We review every report. If a concern holds up, we remove or revert the material while its provenance is checked, and re-derive it from allowed sources if needed.

Good-faith reports are welcome and will not be held against anyone.

---

Adapted from cadmpeg's [LEGAL.md](https://github.com/cadmpeg/cadmpeg/blob/main/LEGAL.md) (CC-BY-4.0).
