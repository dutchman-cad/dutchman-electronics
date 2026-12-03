# Formats and sources

## Existing readers

We move the existing readers behind the proposed model through explicit adapters
first. These are physical/3D capabilities today, not full editable-design support.
The baseline is the current source and measurement documents, not an exhaustive
conformance claim. New neutral fields remain unknown until backed by source evidence.

| Reader | What it fills today | Gaps before design round trips |
|---|---|---|
| [Altium PCB/project](../../crates/altium-pcbdoc/src/lib.rs) | Outline/cutouts, thickness, layers and copper positions, tracks/arcs, pads including some inner/bottom shapes, vias and spans, fills/regions/planes, drawn mask openings, text and embedded fonts, placements and multiple bodies/free bodies, embedded/linked models, appearance, project text parameters and fitted/value variants | Complete material stackup and layer roles; designed pours and priorities instead of only copper results; net registry, pad/via connectivity, netclasses and rules; complete padstack thermals/paste; back-drill semantics; groups, locks, dimensions and other annotations; raw variable expressions. No native writer |
| [KiCad PCB](../../crates/kicad-pcb/src/lib.rs) | KiCad 9/10 outline and cutouts, stack-derived physical planes, layers, placements/DNP and model links, tracks/arcs, pads/custom shapes and some padstack overrides, vias, saved zone fill, text/graphics/fonts, appearance and project text-variable resolution | Complete dielectric/material stack; designed zone rules; complete padstacks, back-drills, nets/classes/rules/net ties; keepouts, fab/courtyard objects, groups and locks; editable tables/dimensions/barcodes; exact Béziers currently approximated in drawing. No native writer |
| [tscircuit Circuit JSON](../../crates/tscircuit-json/src/lib.rs) | Board rectangle/polygon and thickness, holes/cutouts, plated holes, vias, SMT pads, traces, pours, silkscreen, placements and model references; surrounding command resolves/generated bodies and appearance | Complete semantic connectivity and rule transfer, source-to-PCB identity, layer/material fidelity, padstacks and designed pours, annotations and exact curve inventory. Compiled JSON is the reader input; compiling executable source must remain an explicit separate operation. No writer |

The current `Board` retains optional net names on tracks, not a complete net
registry or pad/via net assignments. Regions preserve copper shape, not pour
intent. Some texts are already resolved and some graphics flattened; an adapter
cannot reconstruct their expressions or editable types. It must report this
incompleteness, not infer intent from geometry.

Evidence for known limits and measurements:
[KiCad feature gaps](../kicad-feature-gaps.md),
[padstacks and zones](../kicad-padstack-zone.md),
[stackup observations](../kicad-stackup.md),
[KiCad layer comparison](../kicad-layer-comparison.md),
[Altium STEP comparison](../altium-step-comparison.md),
[model formats](../model-formats.md), and [tscircuit](../tscircuit.md).
An audited feature/version matrix must eventually distinguish decoded intent,
derived geometry, opaque retention, dropped content, and write support.

## Candidate source register: all to check

We have not fetched or reviewed these external documents or their current terms
for this proposal. The titles below identify candidates to locate and clear,
not approved sources or evidence of a binary layout. Record exact edition,
publisher URL, retrieval date, terms, and allowed use before analysis. Availability
without payment or login alone does not establish unrestricted use.

| Candidate | Source documents or evidence to check | Terms and gate to check |
|---|---|---|
| EasyEDA / LCEDA | Public Standard PCB JSON/file-format descriptions and separate Pro format documentation if published; our controlled saves for each edition | Documentation reuse/use restrictions, Standard versus Pro coverage, save-file inspection rights; never infer one edition from the other |
| Eagle / Fusion Electronics | Public EAGLE XML file-format description and DTD; published Fusion Electronics interchange documentation; our XML/native saves | Autodesk publication/DTD terms and save inspection rights; no SDK, no assumption that Fusion native internals equal EAGLE XML |
| OrCAD / Allegro | Public vendor ASCII/interchange format specifications if available; our one-change saves and authorized text exports | Cadence terms for publication and derived descriptions; reject NDA, toolkit, or restricted exporter specifications; no promised native binary path |
| PADS | Public PADS ASCII design-format documentation, with declared release; our controlled ASCII and native saves | Siemens publication and redistribution/use terms; ASCII evidence does not define native binary format |
| IPC-2581 | IPC-2581 published standard, revision-specific XML schemas, public consortium guidance and our exports | IPC/consortium copyright, schema distribution and implementation permissions; access terms and revision coverage; do not assume an openly readable PDF is unrestricted |
| ODB++ | Public ODB++ Design Format Specification for a named revision and our exported jobs | Siemens specification and trademark terms, implementation and example redistribution rights; no format toolkit; fabrication job coverage is not full editable design coverage |

If no acceptable publication exists, we use only our controlled saves with known
numbers and an evidence log, or defer the format. Every reader addition needs a
bounded feature/version scope, legally cleared sources, and focused CC0 fixtures.

## Writers

Every writer declares target format/release and a capability matrix, plans losses
before writing, validates the input, and returns encode notes. Native target limits
must not reshape the neutral model. Deterministic output means identical document,
resources, target release, and options produce identical bytes on every platform.

| Target | Required behavior and explicit boundary |
|---|---|
| Neutral file | Canonical JSON with a published schema first; optional deterministic CBOR later. Preserves every core value, unknown state, extension, note, and embedded resource without semantic loss |
| KiCad project | Write editable `.kicad_pcb` and `.kicad_pro`, plus required resource files, from KiCad's published file-format documentation and our saves only. Verify documentation coverage for the project file before implementing its fields. Preserve footprints, nets, arcs, zones as designed, rules and annotations within a named target envelope. Report unsupported features. KiCad-compatible applications open/import the emitted project through their own support; we do not claim every application accepts every version |
| IPC-2581 | Write revision-specific validated XML after terms clearance. Preserve fabrication/assembly/net data that revision supports. Report missing editing semantics, unsupported rules, and unresolved assets; never advertise this as a complete native-design round trip |
| Gerber X2 / Excellon | Write layer artwork with attributes, drill/rout files by plating and supported span, and a manifest of layer roles, units, origin and precision. Preserve circular interpolation where allowed. Curves requiring approximation need an explicit bound. Unknown/stale fills require refusal or an explicit refill step. These outputs lose editable components, rules, pour intent, and much connectivity; name each domain lost. Unrepresentable square holes or back-drills require a supported route/process description or refusal, never an invented round drill |
| STEP | Exact substrate, cutouts, holes and supported analytic bodies; placed models and selected material layers where supported. Preserve true analytic geometry. Electrical/design intent and many annotations do not survive; name those losses. Mesh-only components need a declared separate conversion path or a note, never a claim of exact solids |
| Existing parts package | Preserve today's `dutchman.parts/1` external contract through an adapter: board/plating STEP, placed body resources, transforms, overlays and notes. This is an assembly/display projection, not the neutral editable design file |

Before implementing Gerber/Excellon or STEP extensions, check the published Ucamco
Gerber X2 specification, an unrestricted Excellon drilling/routing description,
and the applicable STEP exchange specification and terms. Existing STEP behavior
remains backed by our current tests. No new external wire-layout claims appear here.

## Clean-room boundary

We follow [LEGAL.md](../../LEGAL.md). KiCad knowledge comes only from its published
file-format documentation and our own controlled saves and exports. We never read,
fetch, clone, browse, or search KiCad's source, including its importers or mirrors.
We apply the same prohibition to any GPL, LGPL, or AGPL PCB application's source.
Using an application to save our test design or compare its exports does not permit
reading its implementation. We do not use vendor SDKs, scripting documentation for
reader knowledge, decompiled programs, NDA material, or access-control bypasses.
Test-board builders remain separate from readers.

Every layout claim needs an allowed publication or controlled-file observation,
exact known numbers, and provenance. We do not open customer or employer boards,
upload boards, or treat anonymous sample files as evidence. If forbidden material
is encountered, stop, delete fetched material, and record the incident in
[the provenance log](../provenance-log.md). No forbidden material was used for
this proposal. Permissive source reuse needs attribution and retained notices.
