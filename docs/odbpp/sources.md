# ODB++ sources

We plan a reader for ODB++, the other whole-board format fabricators take. This page
records which descriptions of the format we may use. See the [reader plan](plan.md) and
[fixture plan](fixtures.md).

## Verification status — December 8, 2026

We checked by web search on December 8, 2026, and by running the exporter.

- **The specification is free to download, but not free of conditions.** Siemens offers the
  "ODB++Design Format Specification" (Release 8.1 Update 4, August 2024, as reported) for
  download after registration on its
  [ODB++ resources page](https://www.siemens.com/en-us/products/pcb/odb-plus-plus/resources/).
  A published guide reports that the document carries a notice that its contents are owned by
  Siemens and that use is limited by the applicable customer agreement. We have not downloaded
  it or accepted those terms. That is not "public vendor documentation with no restriction on
  use" under LEGAL.md, so we do not use it.
- **Earlier editions** were reported to need a non-disclosure agreement; we do not use them
  either.

So the reader is derived from our own exports only: files we are entitled to possess,
observed byte by byte and compared in pairs that differ by one thing (LEGAL.md, allowed
sources). File names, record letters, field orders, and keywords are taken from those files,
and each claim in [format notes](format-notes.md) cites the export it was observed in.

| Candidate description | Publisher | Revision | Terms as found | Decision under LEGAL.md |
|---|---|---|---|---|
| ODB++Design Format Specification | Siemens, after registration | 8.1 Update 4 (reported) | Owned by Siemens; use limited by a customer agreement (reported) | Not used. |
| Earlier specifications | Siemens / Mentor | 7 and earlier | Formerly under NDA (reported) | Not used. |

We do not commit a specification. KiCad's ODB++ exporter is GPL source code and is never
read; KiCad is used only as a program.
