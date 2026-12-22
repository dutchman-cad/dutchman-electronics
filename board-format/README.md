# Neutral board format

This folder holds the neutral PCB design format: typed model objects, a validator, canonical
JSON with a generated schema, the registry of stable note codes, semantic comparison, and a
small command. It is milestone 1 of [the plan](../docs/neutral-format/plan.md). The
specification is in [docs/neutral-format](../docs/neutral-format/README.md).

The format has no public name yet. The crates are named `dutchman-board-*` and are not
published. They depend on no other crate of this repository, and their tests pass without any
other part of it. The code is Apache-2.0 ([LICENSE](LICENSE)).

| Crate | Responsibility |
|---|---|
| `dutchman-board-core` | Notes and the stable code registry, validation findings, typed refusals, command reports, and resource budgets |
| `dutchman-board-model` | The document: every object family, exact curves, units, the semantic validator, and semantic comparison |
| `dutchman-board-format-neutral` | Bounded, strict decoding of canonical JSON (RFC 8785), its encoding, and the generated JSON Schema |
| `dutchman-board-format-tscircuit` | Circuit JSON geometry writer with explicit encode loss notes |
| `dutchman-board-format-kicad` | KiCad 10 board writer and one-sheet schematic writer with explicit encode loss notes |
| `dutchman-board-cli` | The `dutchman-board` command: `decode`, `dump`, `check`, `schema`, `write-tscircuit`, `write-kicad`, and `write-kicad-schematic` |

## What this milestone covers, and what it does not

We now include the milestone 2 [Circuit JSON writer](../docs/neutral-format/tscircuit-writer.md),
the [KiCad board writer](../docs/neutral-format/kicad-writer.md), and the
[KiCad schematic writer](../docs/neutral-format/kicad-schematic-writer.md).
Altium, KiCad, Gerber, and the other readers keep their own crates. Every example in [examples](examples/README.md) is hand-written for this format.

Units are millimeters and degrees, Y up, counterclockwise. A curve stays the curve the source
had: a circle stays a circle, an arc an arc, and a Bézier or spline keeps its control points,
weights, and knots. What a source does not say stays unknown, and an absent lock flag means
unknown, not unlocked.

## The command

```text
dutchman-board decode board.json --out board.name.json   # canonical form, with a report
dutchman-board dump board.json                           # canonical bytes on standard output
dutchman-board check board.json --json                   # findings and notes, one JSON report
dutchman-board schema --out schema/name.pcb-1.0.schema.json --overwrite
```

`decode` parses and normalizes; it does not claim the document is valid. `check` validates and
lists findings (errors, with stable codes) and notes (what was lost, retained, or left unknown).
`--json` prints exactly one report object on standard output and nothing else. `--strict`
refuses any note that says content was degraded or dropped. Output is staged beside the target
and renamed into place, an existing file is replaced only with `--overwrite`, and a refusal
leaves nothing behind.

Exit codes: 0 done, 1 invalid input, 2 usage, 3 unsupported (or strict) refusal, 4 input/output failure
failure, 5 a limit was exceeded, 6 an internal failure.

## The schema

[schema/name.pcb-1.0.schema.json](schema/name.pcb-1.0.schema.json) is generated from the same
public types the library uses (JSON Schema Draft 2020-12, identifier `https://schemas.dutchman.invalid/name.pcb/1.0/schema.json`).
A test fails when it differs from the generated schema. After an intended change to the model,
regenerate it with the `schema` command above and review the difference.

The schema decides shape: closed core fields, types, and required members. The validator decides
meaning: references; ownership; finite and ranged numbers; curve parameters; region closure and
winding; stack order; layer spans; resource lengths and digests; and transforms. A document can
pass the schema and still have findings; neither replaces the other.

## Testing

```text
cargo test -p dutchman-board-core -p dutchman-board-model -p dutchman-board-format-neutral -p dutchman-board-cli
```

The tests read only [examples](examples/README.md) and build everything else in code.
