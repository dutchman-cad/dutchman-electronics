# IPC-2581 sources

We plan a reader for whole-board fabrication and assembly XML. This is a
research ledger, not a verified description of the XML layout. See the
[reader plan](plan.md) and [fixture plan](fixtures.md).

## Verification status

On 2026-12-07, an HTTPS request to <https://www.ipc2581.com/> failed with
`Could not resolve host: www.ipc2581.com` (curl exit 6). No page or document
was retrieved. We cannot verify what the Consortium currently publishes for
free, download locations, revision coverage, publication dates, or terms.
We do not substitute remembered terms or XML names for evidence.

| Candidate description | URL and publisher to verify | Revision and date | Published license/access line | Decision under LEGAL.md |
|---|---|---|---|---|
| Standard itself | Consortium entry point: <https://www.ipc2581.com/>; exact document URL and issuing publisher unverified | B/C availability and dates unverified | Unverified; no line retrieved to quote | Not cleared for use yet. Free access alone would not establish unrestricted use. |
| XSD schema | Same entry point; exact XSD URL and publisher unverified | B/C schema revisions and dates unverified | Unverified; no line retrieved to quote | Not cleared yet; inspect schema notices and linked terms before deriving any layout. |
| Implementation/export guidelines | Same entry point; exact guideline URL, title and publisher unverified | Revision coverage and dates unverified | Unverified; no line retrieved to quote | Not cleared yet; public guidance must have no restriction on use. |

For each candidate, we must record the final URL, publisher, title, revision,
publication date and verbatim license/access line as published, including any
linked conditions. We must distinguish permission to read, implement and
redistribute. We do not commit a standard or schema without redistribution
permission. If terms are restrictive or unclear, we leave the candidate unused
and derive behavior from our own exports instead. Nothing in this table asserts
that the standard, schemas or guidelines are free or openly licensed.

## Evidence we can use now

The [fixture plan](fixtures.md) names existing original boards and their
README measurements. Each has the CC0 declaration required by
[CONTRIBUTING.md](../../CONTRIBUTING.md). Their IPC-2581 exports have not yet
been made or inspected. Under [LEGAL.md](../../LEGAL.md), we may observe those
exports as files we are entitled to possess, comparing controlled changes.
They will establish observed exporter behavior, not universal standard rules.

The [neutral model](../../crates/board-model/src/lib.rs) is the source for
our destination types and units, not for IPC-2581 syntax. No external format
source has been approved in this change. Every proposed file mapping therefore
remains “to measure” against a numbered fixture.

We never fetch or read GPL, LGPL or AGPL importer/exporter code, including
KiCad's IPC-2581 exporter and all KiCad source, or vendor SDKs, scripting API
documentation for reader research, decompiled programs or confidential material.
Running an installed exporter as a program is allowed; its source is not evidence.
