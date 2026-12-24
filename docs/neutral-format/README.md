# Neutral PCB design format

**Status: approved specification (2026-12-17).** Milestone 1 of [the plan](plan.md) is
built in [board-format](../../board-format/README.md): the model, validator, canonical JSON
with its schema, the code registry, comparison, and a small command. The rest is still to
build, one milestone at a time.
We specify a neutral PCB design format, a converter library, and a command-line
interface. We preserve editable design intent as well as physical geometry.
We can use the same document for board editing, manufacturing exports, and 3D
assembly output. Schematic design follows in a later phase.

We use “must” for a requirement and “may” for an optional capability.
Review approval does not claim that any existing reader meets these requirements.
The first implementation follows only after review, one milestone at a time.

We document the initial reader conversion envelope in [Adapters](adapters.md), and what becomes
of Altium planes in [Internal planes](planes.md). [One page](kicad-acceptance.md) says how we check our
KiCad boards, and [another](circuit-json-acceptance.md) how we check our Circuit JSON.

## Specification map

| Page | Contract |
|---|---|
| [Board model](model.md) | Layers, stackup, geometry, design objects, coordinates, and schematic links |
| [Document and fidelity](document.md) | Serialization, schema, versions, migrations, validation, and loss notes |
| [Formats and sources](formats.md) | Current readers, candidate sources to check, writers, and clean-room limits |
| [Library and CLI](interfaces.md) | Public boundaries, repository packaging, commands, reports, license, and 3D output |
| [Delivery and acceptance](plan.md) | Build order, round-trip equality, and independent export comparisons |

## Design principles

We keep one format-neutral model. Readers produce it; writers consume it. Neither
side owns the model. The model has no source-format switches and no CAD application
types. Source metadata and uninterpreted source bytes live beside it.

We keep exact curve definitions. A circle remains a circle, an arc remains an
arc, and a Bézier remains a Bézier. A display mesh or an export approximation never
replaces that definition. “Exact” means preserving the mathematical carrier and
its parameters at the declared numeric precision, not infinite-precision arithmetic.

We preserve unknown values as unknown. We distinguish source values, inherited
rules, explicit overrides, and derived display values. We report every omission,
substitution, approximation, and unresolved dependency on both decode and encode.
Retaining unknown bytes does not count as understanding their design meaning.

## Basis and scope

We learned the architectural shape from cadmpeg's public project documents:
[README](https://github.com/cadmpeg/cadmpeg/blob/main/README.md),
[architecture](https://github.com/cadmpeg/cadmpeg/blob/main/docs/architecture.md),
[CAD IR](https://github.com/cadmpeg/cadmpeg/blob/main/docs/cad-ir.md), [format
support](https://github.com/cadmpeg/cadmpeg/blob/main/docs/format-support.md),
[source policy](https://github.com/cadmpeg/cadmpeg/blob/main/docs/source-policy.md),
[resource
caps](https://github.com/cadmpeg/cadmpeg/blob/main/docs/decode-resource-caps.md),
[roadmap](https://github.com/cadmpeg/cadmpeg/blob/main/docs/roadmap.md), and [legal
policy](https://github.com/cadmpeg/cadmpeg/blob/main/LEGAL.md). We reviewed local
copies without fetching external material. We adopt the separation of neutral
semantics, source fidelity, codecs, validation, and explicit losses; we do not adopt
mechanical B-rep as the PCB design model or copy its wire format.

The current baseline comes from our [board
model](../../crates/board-model/src/lib.rs), [readers](formats.md#existing-readers),
[README](../../README.md), and the linked measurement documents. This proposal
specifies our own format; it does not claim new knowledge of proprietary file
layouts. Our [legal policy](../../LEGAL.md) and [test-board
policy](../../CONTRIBUTING.md) continue to apply.

## Decisions

Decided:

- Units: binary64 millimeters and degrees, as recommended in [the model](model.md#units-and-precision). Integer nanometers cannot hold Altium's mil-based grid exactly.
- Frame: the proposed top-datum coordinate frame, with explicit migration of current 3D placements.
- Compact form: deterministic CBOR, after JSON is stable.
- First editable KiCad writer: the newest stable KiCad release whose file formats are published.
- Next readers: Eagle / Fusion Electronics XML (learned from published boards only, as [the Eagle sources page](../eagle/sources.md) says), then EasyEDA and GenCAD, learned from openly licensed boards.

Decided by the owner on 2026-12-17:

- Scope and order: the design-format scope and the milestone order in [the plan](plan.md) are approved as written. We start milestone 1.
- License: Apache-2.0 for new code and specification text, the same as the repository.
- Name: no new repository and no public name yet. The format lives in this repository as crates named `dutchman-board-*`; it gets its public name when we first publish it outside the repository.

Decided by the owner on 2026-12-20:

- Order: the first conversion a user can run is an Altium board read into the neutral document and written out as a KiCad board and as a tscircuit board, end to end. Milestone 1 stays its base; the KiCad writer moves forward and a tscircuit writer is added. Other reader adapters and outputs follow. [The plan](plan.md) records the new order.
- Fusion Electronics: added as a reader through `eagle-brd`, since it saves the Eagle XML board format; [the plan](plan.md#fusion-electronics-reader) lists what it still needs.
- Name: "PCB-NF" is proposed and not yet adopted; nothing is renamed.
