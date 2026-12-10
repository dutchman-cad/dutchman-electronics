# IPC-2581 sources

We plan a reader for whole-board fabrication and assembly XML. This is a
research ledger, not a verified description of the XML layout. See the
[reader plan](plan.md) and [fixture plan](fixtures.md).

## Verification status — December 7, 2026

We checked by web search on December 7, 2026, and by running the exporter.

- **The standard is sold, not published openly.** IPC sells IPC-2581C as a
  single-device download ([IPC shop](https://shop.electronics.org/ipc-2581/ipc-2581-standard-only/Revision-c/english),
  $198 for non-members; resellers sell DRM-protected PDFs). Its schema is part
  of that standard. A paid, copy-protected document is not "public vendor
  documentation with no restriction on use" under LEGAL.md, so we do not use it,
  and we do not buy it for this plan.
- **The schema location is public, its terms are not established.** Our exports
  name `http://webstds.ipc.org/2581/IPC-2581C.xsd` as their schema location. We
  have not fetched it and found no published terms for it; it stays unused unless
  terms with no restriction on use are found and quoted.
- **Companion documents.** Search results describe the sectional standard IPC-2588
  as a free download; we have not read it or its terms.

So the reader is derived from our own exports: files we are entitled to possess,
observed byte by byte and compared in pairs that differ by one thing (LEGAL.md,
allowed sources). XML element and attribute names are taken from those files, and
each claim cites the export it was observed in.

| Candidate description | URL and publisher | Revision and date | Terms as found | Decision under LEGAL.md |
|---|---|---|---|---|
| IPC-2581 standard | IPC, [shop listing](https://shop.electronics.org/ipc-2581/ipc-2581-standard-only/Revision-c/english) | Revision C | Sold; DRM-protected download | Not used. |
| XSD schema | `http://webstds.ipc.org/2581/IPC-2581C.xsd`, named in our exports | C | No published terms found | Not used unless unrestricted terms are found and quoted. |
| Guidelines, companion standards (IPC-2588) | IPC | Unverified | Unverified | Not used until read and cleared. |

We do not commit a standard or schema.

## Evidence we can use now

The [fixture plan](fixtures.md) names existing original boards and their
README measurements. Each has the CC0 declaration required by
[CONTRIBUTING.md](../../CONTRIBUTING.md). We have exported two of them
(the empty outline and the via-span board) to confirm the exporter runs; the
others are not yet exported. Under [LEGAL.md](../../LEGAL.md), we may observe those
exports as files we are entitled to possess, comparing controlled changes.
They will establish observed exporter behavior, not universal standard rules.

The [neutral model](../../crates/board-model/src/lib.rs) is the source for
our destination types and units, not for IPC-2581 syntax. No external format
source has been approved in this change. Every proposed file mapping therefore
remains “to measure” against a numbered fixture.

We never fetch or read GPL, LGPL, or AGPL importer/exporter code, including
KiCad's IPC-2581 exporter and all KiCad source, or vendor SDKs, scripting API
documentation for reader research, decompiled programs, or confidential material.
Running an installed exporter as a program is allowed; its source is not evidence.
